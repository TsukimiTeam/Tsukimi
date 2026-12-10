use std::{
    ffi::CString,
    fs::{File, OpenOptions},
    io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
            process::CommandExt,
        },
    },
    path::{Component, Path},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use tokio::sync::mpsc;

use crate::{
    ExitStatus, InputWriter, LaunchSpec, OutputReader, ProcessIdentity, ProcessStats, TerminalSize,
};

pub struct ManagedProcess {
    child: Child,
    identity: ProcessIdentity,
    input: Option<InputWriter>,
    terminal: Option<File>,
    piped: bool,
    output: OutputReader,
    started: Instant,
    reaped: bool,
}

fn checked(result: i32) -> io::Result<()> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn guard_path(path: &Path, directory: bool) -> io::Result<File> {
    let mut components = path.components().peekable();
    if components.next() != Some(Component::RootDir) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut current = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_CLOEXEC | libc::O_DIRECTORY)
        .open("/")?;
    while let Some(part) = components.next() {
        let Component::Normal(part) = part else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let is_directory = components.peek().is_some() || directory;
        let part = CString::new(part.as_bytes())?;
        let flags = libc::O_RDONLY
            | libc::O_NOFOLLOW
            | libc::O_CLOEXEC
            | libc::O_NONBLOCK
            | if is_directory { libc::O_DIRECTORY } else { 0 };
        let descriptor = unsafe { libc::openat(current.as_raw_fd(), part.as_ptr(), flags) };
        checked(descriptor)?;
        let file = unsafe { File::from_raw_fd(descriptor) };
        let metadata = file.metadata()?;
        if metadata.is_dir() != is_directory
            || !is_directory
                && (!metadata.is_file() || metadata.nlink() != 1 || metadata.mode() & 0o111 == 0)
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Executable/cwd has an invalid type, link count or permissions",
            ));
        }
        current = file;
    }
    if current.metadata()?.is_dir() != directory {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(current)
}

fn terminal_pair(size: TerminalSize) -> io::Result<(File, File)> {
    let mut master = -1;
    let mut slave = -1;
    let dimensions = libc::winsize {
        ws_row: size.rows,
        ws_col: size.columns,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    checked(unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null(),
            &dimensions,
        )
    })?;
    let master = unsafe { File::from_raw_fd(master) };
    let slave = unsafe { File::from_raw_fd(slave) };
    for file in [&master, &slave] {
        checked(unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) })?;
    }
    Ok((master, slave))
}

fn nonblocking(file: &File) -> io::Result<()> {
    let descriptor = file.as_raw_fd();
    let flags = unsafe { libc::fcntl(descriptor, libc::F_GETFL) };
    checked(flags)?;
    checked(unsafe { libc::fcntl(descriptor, libc::F_SETFL, flags | libc::O_NONBLOCK) })
}

impl ManagedProcess {
    pub fn spawn(spec: LaunchSpec) -> io::Result<Self> {
        Self::spawn_inner(spec, false)
    }

    pub fn spawn_piped(spec: LaunchSpec) -> io::Result<Self> {
        Self::spawn_inner(spec, true)
    }

    fn spawn_inner(spec: LaunchSpec, piped: bool) -> io::Result<Self> {
        spec.validate()?;
        let executable = guard_path(&spec.executable, false)?;
        let cwd = guard_path(&spec.cwd, true)?;
        #[cfg(target_os = "linux")]
        let mut command = Command::new(format!("/proc/self/fd/{}", executable.as_raw_fd()));
        #[cfg(target_os = "macos")]
        let mut command = Command::new(&spec.executable);
        command
            .arg0(spec.executable.as_os_str())
            .args(&spec.arguments);
        let (terminal, input, reader) = if piped {
            let (child_input, parent_input) = io::pipe()?;
            let (parent_output, child_output) = io::pipe()?;
            command
                .stdin(child_input)
                .stdout(child_output.try_clone()?)
                .stderr(child_output);
            (
                None,
                File::from(OwnedFd::from(parent_input)),
                File::from(OwnedFd::from(parent_output)),
            )
        } else {
            let (master, slave) = terminal_pair(spec.terminal_size)?;
            command
                .stdin(Stdio::from(slave.try_clone()?))
                .stdout(Stdio::from(slave.try_clone()?))
                .stderr(Stdio::from(slave));
            let input = master.try_clone()?;
            let reader = master.try_clone()?;
            (Some(master), input, reader)
        };
        nonblocking(&input)?;
        nonblocking(&reader)?;
        let input = InputWriter::spawn(input)?;
        let output = OutputReader::spawn(reader)?;
        if !spec.inherit_environment {
            command.env_clear();
        }
        command.envs(&spec.environment);
        let directory_descriptor = cwd.as_raw_fd();
        unsafe {
            command.pre_exec(move || {
                checked(libc::fchdir(directory_descriptor))?;
                checked(libc::setsid())?;
                if !piped {
                    checked(libc::ioctl(0, libc::TIOCSCTTY as _, 0))?;
                }
                Ok(())
            });
        }
        let mut child = command.spawn()?;
        drop(command);
        let identity = match sample(child.id()) {
            Ok(sample) => sample.identity,
            Err(error) => {
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                let _ = child.wait();
                return Err(error);
            }
        };
        drop((executable, cwd));
        Ok(Self {
            child,
            identity,
            input: Some(input),
            terminal,
            piped,
            output,
            started: Instant::now(),
            reaped: false,
        })
    }

    pub fn identity(&self) -> &ProcessIdentity {
        &self.identity
    }

    pub fn take_output(&mut self) -> Option<mpsc::Receiver<Vec<u8>>> {
        self.output.receiver.take()
    }

    pub fn output_error(&self) -> Option<String> {
        self.output.error()
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.reaped {
            let status = self
                .child
                .try_wait()?
                .ok_or_else(|| io::Error::other("Reaped child lost its exit status"))?;
            use std::os::unix::process::ExitStatusExt;
            return Ok(Some(ExitStatus {
                code: status.code().map(|code| code as u32),
                signal: status.signal(),
            }));
        }
        let mut information: libc::siginfo_t = unsafe { std::mem::zeroed() };
        checked(unsafe {
            libc::waitid(
                libc::P_PID,
                self.child.id(),
                &mut information,
                libc::WEXITED | libc::WNOWAIT | libc::WNOHANG,
            )
        })?;
        if unsafe { information.si_pid() } == 0 {
            return Ok(None);
        }
        let exited = information.si_code == libc::CLD_EXITED;
        let status = unsafe { information.si_status() };
        Ok(Some(ExitStatus {
            code: exited.then_some(status as u32),
            signal: (!exited).then_some(status),
        }))
    }

    pub fn write_input(&self, bytes: &[u8]) -> io::Result<()> {
        self.input
            .as_ref()
            .ok_or(io::ErrorKind::BrokenPipe)?
            .write(bytes)
    }

    pub fn input_error(&self) -> Option<String> {
        self.input.as_ref().and_then(InputWriter::error)
    }

    fn verify_group(&self) -> io::Result<()> {
        if self.reaped {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Owned leader has been reaped",
            ));
        }
        let current = sample(self.child.id())?;
        if current.identity != self.identity || current.group != self.child.id() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Owned leader identity or process group changed",
            ));
        }
        Ok(())
    }

    pub fn request_interrupt(&mut self) -> io::Result<()> {
        if self.piped {
            return Err(io::ErrorKind::Unsupported.into());
        }
        self.verify_group()?;
        checked(unsafe { libc::kill(-(self.child.id() as i32), libc::SIGINT) })
    }

    pub fn resize(&mut self, size: TerminalSize) -> io::Result<()> {
        if self.piped {
            return Err(io::ErrorKind::Unsupported.into());
        }
        size.validate()?;
        let input = self.terminal.as_ref().ok_or(io::ErrorKind::BrokenPipe)?;
        let dimensions = libc::winsize {
            ws_row: size.rows,
            ws_col: size.columns,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        checked(unsafe { libc::ioctl(input.as_raw_fd(), libc::TIOCSWINSZ as _, &dimensions) })
    }

    pub fn terminate_tree(&mut self) -> io::Result<()> {
        if self.reaped {
            return Ok(());
        }
        self.verify_group()?;
        if let Err(error) = checked(unsafe { libc::kill(-(self.child.id() as i32), libc::SIGKILL) })
            && error.raw_os_error() != Some(libc::ESRCH)
        {
            return Err(error);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if self.try_wait()?.is_some() && !self.group_is_live()? {
                self.child.wait()?;
                self.reaped = true;
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Owned group did not terminate before deadline",
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn group_is_live(&self) -> io::Result<bool> {
        Ok(process_ids()?.into_iter().any(|pid| {
            sample(pid).is_ok_and(|member| member.live && member.group == self.child.id())
        }))
    }

    pub fn close_terminal(&mut self) {
        if self.output.receiver.is_some() {
            self.output.discard();
        }
        self.input.take();
        self.terminal.take();
    }

    pub fn stats(&self) -> io::Result<ProcessStats> {
        if self.reaped {
            return Ok(ProcessStats {
                processes: vec![],
                resident_bytes: 0,
                cpu_time_ms: 0,
                uptime_ms: self.started.elapsed().as_millis() as u64,
                complete: false,
                limitations: vec![
                    "Process group has exited; final resource accounting is unavailable".into(),
                ],
            });
        }
        self.verify_group()?;
        let mut processes = Vec::new();
        let mut resident_bytes = 0u64;
        let mut cpu_time_ms = 0u64;
        for pid in process_ids()? {
            if let Ok(member) = sample(pid)
                && member.live
                && member.group == self.child.id()
            {
                resident_bytes = resident_bytes.saturating_add(member.resident_bytes);
                cpu_time_ms = cpu_time_ms.saturating_add(member.cpu_time_ms);
                processes.push(member.identity);
            }
        }
        Ok(ProcessStats { processes, resident_bytes, cpu_time_ms, uptime_ms: self.started.elapsed().as_millis() as u64, complete: false, limitations: vec!["Unix process-group samples cover observable members; deliberately detached sessions and exited-member CPU are unavailable".into()] })
    }
}

impl Drop for ManagedProcess {
    fn drop(&mut self) {
        self.output.discard();
        let _ = self.terminate_tree();
        self.close_terminal();
    }
}

struct Sample {
    identity: ProcessIdentity,
    group: u32,
    resident_bytes: u64,
    cpu_time_ms: u64,
    live: bool,
}

pub fn matches_identity(identity: &ProcessIdentity) -> io::Result<bool> {
    #[cfg(target_os = "linux")]
    let prefix = "linux:";
    #[cfg(target_os = "macos")]
    let prefix = "macos:";
    if identity.pid == 0 || !identity.creation_token.starts_with(prefix) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid Unix process identity",
        ));
    }
    match sample(identity.pid) {
        Ok(sample) => Ok(sample.live && sample.identity == *identity),
        Err(error)
            if error.kind() == io::ErrorKind::NotFound
                || error.raw_os_error() == Some(libc::ESRCH) =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

#[cfg(target_os = "linux")]
fn sample(pid: u32) -> io::Result<Sample> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))?;
    let fields = stat
        .rsplit_once(") ")
        .ok_or_else(|| io::Error::other("Invalid proc stat"))?
        .1
        .split_whitespace()
        .collect::<Vec<_>>();
    let parse = |index: usize| -> io::Result<u64> {
        fields
            .get(index)
            .ok_or_else(|| io::Error::other("Incomplete proc stat"))?
            .parse()
            .map_err(io::Error::other)
    };
    let frequency = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if frequency <= 0 || page_size <= 0 {
        return Err(io::Error::other("Process accounting units unavailable"));
    }
    static BOOT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let boot = match BOOT.get() {
        Some(boot) => boot,
        None => {
            let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
            BOOT.get_or_init(|| boot)
        }
    };
    let resident_pages: i64 = fields
        .get(21)
        .ok_or_else(|| io::Error::other("Incomplete proc stat"))?
        .parse()
        .map_err(io::Error::other)?;
    Ok(Sample {
        identity: ProcessIdentity {
            pid,
            creation_token: format!("linux:{}:{}", boot.trim(), parse(19)?),
        },
        group: parse(2)? as u32,
        resident_bytes: (resident_pages.max(0) as u64).saturating_mul(page_size as u64),
        cpu_time_ms: parse(11)?.saturating_add(parse(12)?).saturating_mul(1000) / frequency as u64,
        live: !matches!(fields.first(), Some(&"Z" | &"X" | &"x")),
    })
}

#[cfg(target_os = "linux")]
fn process_ids() -> io::Result<Vec<u32>> {
    Ok(std::fs::read_dir("/proc")?
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .collect())
}

#[cfg(target_os = "macos")]
fn sample(pid: u32) -> io::Result<Sample> {
    let mut basic: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    if unsafe {
        libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut basic).cast(),
            size_of::<libc::proc_bsdinfo>() as i32,
        )
    } != size_of::<libc::proc_bsdinfo>() as i32
    {
        return Err(io::Error::last_os_error());
    }
    let live = basic.pbi_status != libc::SZOMB as u32;
    let mut task: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
    if live
        && unsafe {
            libc::proc_pidinfo(
                pid as i32,
                libc::PROC_PIDTASKINFO,
                0,
                (&raw mut task).cast(),
                size_of::<libc::proc_taskinfo>() as i32,
            )
        } != size_of::<libc::proc_taskinfo>() as i32
    {
        return Err(io::Error::last_os_error());
    }
    Ok(Sample {
        identity: ProcessIdentity {
            pid,
            creation_token: format!("macos:{}:{}", basic.pbi_start_tvsec, basic.pbi_start_tvusec),
        },
        group: basic.pbi_pgid,
        resident_bytes: task.pti_resident_size,
        cpu_time_ms: task.pti_total_user.saturating_add(task.pti_total_system) / 1000000,
        live,
    })
}

#[cfg(target_os = "macos")]
fn process_ids() -> io::Result<Vec<u32>> {
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    if count <= 0 || count > 1000000 {
        return Err(io::Error::last_os_error());
    }
    let mut identifiers = vec![0i32; count as usize + 128];
    let count = unsafe {
        libc::proc_listallpids(
            identifiers.as_mut_ptr().cast(),
            (identifiers.len() * size_of::<i32>()) as i32,
        )
    };
    if count < 0 || count as usize > identifiers.len() {
        return Err(io::Error::last_os_error());
    }
    identifiers.truncate(count as usize);
    Ok(identifiers
        .into_iter()
        .filter(|pid| *pid > 0)
        .map(|pid| pid as u32)
        .collect())
}
