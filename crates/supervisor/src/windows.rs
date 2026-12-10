use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs::{File, OpenOptions},
    io,
    mem::{size_of, size_of_val},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Component, Path, PathBuf, Prefix},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};

use tokio::sync::mpsc;
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{Console::*, JobObjects::*, Pipes::CreatePipe, ProcessStatus::*, Threading::*},
};

use crate::{
    ExitStatus, InputWriter, LaunchSpec, OutputReader, ProcessIdentity, ProcessStats, TerminalSize,
};

pub struct ManagedProcess {
    process: OwnedHandle,
    job: OwnedHandle,
    terminal: Option<Terminal>,
    input: Option<InputWriter>,
    output: OutputReader,
    identity: ProcessIdentity,
    started: Instant,
    piped: bool,
    _guards: Vec<File>,
}

fn checked(success: i32) -> io::Result<()> {
    if success == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }
}

fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain(Some(0)).collect()
}

fn working_directory(path: &Path) -> io::Result<PathBuf> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    let encoded = path.as_os_str().encode_wide().collect::<Vec<_>>();
    let encoded = match prefix.kind() {
        Prefix::VerbatimDisk(_) => encoded[4..].to_vec(),
        Prefix::VerbatimUNC(_, _) => [vec![92, 92], encoded[8..].to_vec()].concat(),
        Prefix::Disk(_) | Prefix::UNC(_, _) => encoded,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Unsupported Win32 working directory prefix",
            ));
        }
    };
    if encoded.len() >= MAX_PATH as usize {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Working directory exceeds the Win32 process limit",
        ));
    }
    Ok(PathBuf::from(OsString::from_wide(&encoded)))
}

fn file_identity(file: &File) -> io::Result<(u32, u32, u32)> {
    let mut information = BY_HANDLE_FILE_INFORMATION::default();
    checked(unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut information) })?;
    Ok((
        information.dwVolumeSerialNumber,
        information.nFileIndexHigh,
        information.nFileIndexLow,
    ))
}

fn quote(value: &OsStr) -> Vec<u16> {
    let mut encoded = vec![u16::from(b'"')];
    let mut slashes = 0;
    for unit in value.encode_wide() {
        match unit {
            92 => slashes += 1,
            34 => {
                encoded.extend(std::iter::repeat_n(92, slashes * 2 + 1));
                encoded.push(unit);
                slashes = 0;
            }
            _ => {
                encoded.extend(std::iter::repeat_n(92, slashes));
                encoded.push(unit);
                slashes = 0;
            }
        }
    }
    encoded.extend(std::iter::repeat_n(92, slashes * 2));
    encoded.push(34);
    encoded
}

fn environment(spec: &LaunchSpec) -> io::Result<Vec<u16>> {
    let mut values: BTreeMap<String, (OsString, OsString)> = BTreeMap::new();
    if spec.inherit_environment {
        for (key, value) in std::env::vars_os() {
            values.insert(key.to_string_lossy().to_uppercase(), (key, value));
        }
    }
    for (key, value) in &spec.environment {
        values.insert(
            key.to_uppercase(),
            (OsString::from(key), OsString::from(value)),
        );
    }
    let mut block = Vec::new();
    for (key, value) in values.values() {
        block.extend(key.encode_wide());
        block.push(61);
        block.extend(value.encode_wide());
        block.push(0);
    }
    block.push(0);
    if block.len() == 1 {
        block.push(0);
    }
    if block.len() > 32767 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Environment block exceeds Windows limit",
        ));
    }
    Ok(block)
}

fn guard_path(path: &Path, directory: bool) -> io::Result<Vec<File>> {
    let mut guards = Vec::new();
    for ancestor in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let is_directory = ancestor != path || directory;
        let file = OpenOptions::new()
            .read(true)
            .share_mode(if is_directory {
                FILE_SHARE_READ | FILE_SHARE_WRITE
            } else {
                FILE_SHARE_READ
            })
            .custom_flags(
                FILE_FLAG_OPEN_REPARSE_POINT
                    | if is_directory {
                        FILE_FLAG_BACKUP_SEMANTICS
                    } else {
                        0
                    },
            )
            .open(ancestor)?;
        let metadata = file.metadata()?;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || metadata.is_dir() != is_directory
            || !is_directory && !metadata.is_file()
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Executable or cwd traverses a link or has the wrong type",
            ));
        }
        guards.push(file);
    }
    Ok(guards)
}

struct Terminal(HPCON);

impl Drop for Terminal {
    fn drop(&mut self) {
        unsafe { ClosePseudoConsole(self.0) };
    }
}

struct Attributes(Vec<usize>);

impl Attributes {
    fn new(count: u32) -> io::Result<Self> {
        let mut size = 0;
        unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &mut size) };
        if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER || size == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buffer = vec![0usize; size.div_ceil(size_of::<usize>())];
        checked(unsafe {
            InitializeProcThreadAttributeList(buffer.as_mut_ptr().cast(), count, 0, &mut size)
        })?;
        Ok(Self(buffer))
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.0.as_mut_ptr().cast()) };
    }
}

fn pipe_pair() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let (mut reader, mut writer) = (null_mut(), null_mut());
    checked(unsafe { CreatePipe(&mut reader, &mut writer, null(), 0) })?;
    Ok((owned(reader)?, owned(writer)?))
}

fn process_identity(process: HANDLE, pid: u32) -> io::Result<ProcessIdentity> {
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    checked(unsafe {
        GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user)
    })?;
    let ticks = u64::from(created.dwLowDateTime) | u64::from(created.dwHighDateTime) << 32;
    Ok(ProcessIdentity {
        pid,
        creation_token: format!("win32:{ticks}"),
    })
}

pub fn matches_identity(identity: &ProcessIdentity) -> io::Result<bool> {
    if identity.pid == 0
        || identity
            .creation_token
            .strip_prefix("win32:")
            .and_then(|value| value.parse::<u64>().ok())
            .is_none()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid Win32 process identity",
        ));
    }
    let process = match owned(unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            identity.pid,
        )
    }) {
        Ok(process) => process,
        Err(error) if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) => {
            return Ok(false);
        }
        Err(error) => return Err(error),
    };
    if process_identity(process.as_raw_handle(), identity.pid)? != *identity {
        return Ok(false);
    }
    match unsafe { WaitForSingleObject(process.as_raw_handle(), 0) } {
        WAIT_TIMEOUT => Ok(true),
        WAIT_OBJECT_0 => Ok(false),
        _ => Err(io::Error::last_os_error()),
    }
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
        let mut guards = guard_path(&spec.executable, false)?;
        if !spec.allow_windows_executable_hardlinks {
            let executable = guards.last().ok_or(io::ErrorKind::InvalidInput)?;
            let mut information = BY_HANDLE_FILE_INFORMATION::default();
            checked(unsafe {
                GetFileInformationByHandle(executable.as_raw_handle(), &mut information)
            })?;
            if information.nNumberOfLinks != 1 {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Managed executable must have one filesystem link",
                ));
            }
        }
        let cwd = working_directory(&spec.cwd)?;
        let directory_guards = guard_path(&spec.cwd, true)?;
        if cwd != spec.cwd {
            let ordinary_guards = guard_path(&cwd, true)?;
            if file_identity(directory_guards.last().ok_or(io::ErrorKind::InvalidInput)?)?
                != file_identity(ordinary_guards.last().ok_or(io::ErrorKind::InvalidInput)?)?
            {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Working directory changes identity after Win32 normalization",
                ));
            }
            guards.extend(ordinary_guards);
        }
        guards.extend(directory_guards);
        let mut command = quote(spec.executable.as_os_str());
        for argument in &spec.arguments {
            command.push(32);
            command.extend(quote(OsStr::new(argument)));
        }
        command.push(0);
        if command.len() > 32767 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Command line exceeds Windows limit",
            ));
        }
        let environment = environment(&spec)?;
        let job = owned(unsafe { CreateJobObjectW(null(), null()) })?;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        checked(unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
        })?;
        let (input_reader, input_writer) = pipe_pair()?;
        let (output_reader, output_writer) = pipe_pair()?;
        let input = InputWriter::spawn(File::from(input_writer))?;
        let output = OutputReader::spawn(File::from(output_reader))?;
        let child_handles = [input_reader.as_raw_handle(), output_writer.as_raw_handle()];
        let native_job = job.as_raw_handle();
        let mut attributes = Attributes::new(2)?;
        let attribute_list = attributes.0.as_mut_ptr().cast();
        checked(unsafe {
            UpdateProcThreadAttribute(
                attribute_list,
                0,
                PROC_THREAD_ATTRIBUTE_JOB_LIST as usize,
                (&raw const native_job).cast(),
                size_of::<HANDLE>(),
                null_mut(),
                null_mut(),
            )
        })?;
        let mut terminal = None;
        let mut startup = STARTUPINFOEXW {
            StartupInfo: STARTUPINFOW {
                cb: size_of::<STARTUPINFOEXW>() as u32,
                dwFlags: STARTF_USESTDHANDLES,
                ..Default::default()
            },
            lpAttributeList: attribute_list,
        };
        if piped {
            for handle in child_handles {
                checked(unsafe {
                    SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT)
                })?;
            }
            checked(unsafe {
                UpdateProcThreadAttribute(
                    attribute_list,
                    0,
                    PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                    child_handles.as_ptr().cast(),
                    size_of_val(&child_handles),
                    null_mut(),
                    null_mut(),
                )
            })?;
            startup.StartupInfo.hStdInput = child_handles[0];
            startup.StartupInfo.hStdOutput = child_handles[1];
            startup.StartupInfo.hStdError = child_handles[1];
        } else {
            let mut console = 0;
            let result = unsafe {
                CreatePseudoConsole(
                    COORD {
                        X: spec.terminal_size.columns as i16,
                        Y: spec.terminal_size.rows as i16,
                    },
                    child_handles[0],
                    child_handles[1],
                    0,
                    &mut console,
                )
            };
            if result < 0 {
                return Err(io::Error::other(format!(
                    "CreatePseudoConsole failed: {result:#010x}"
                )));
            }
            terminal = Some(Terminal(console));
            checked(unsafe {
                UpdateProcThreadAttribute(
                    attribute_list,
                    0,
                    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                    console as *const _,
                    size_of::<HPCON>(),
                    null_mut(),
                    null_mut(),
                )
            })?;
        }
        let mut information = PROCESS_INFORMATION::default();
        let flags = EXTENDED_STARTUPINFO_PRESENT
            | CREATE_SUSPENDED
            | CREATE_UNICODE_ENVIRONMENT
            | if piped { DETACHED_PROCESS } else { 0 };
        let creation = checked(unsafe {
            CreateProcessW(
                wide(&spec.executable).as_ptr(),
                command.as_mut_ptr(),
                null(),
                null(),
                i32::from(piped),
                flags,
                environment.as_ptr().cast(),
                wide(&cwd).as_ptr(),
                &startup.StartupInfo,
                &mut information,
            )
        });
        drop((input_reader, output_writer));
        creation?;
        let process = owned(information.hProcess)?;
        let main_thread = owned(information.hThread)?;
        let initialization = (|| {
            let mut membership = 0;
            checked(unsafe {
                IsProcessInJob(
                    process.as_raw_handle(),
                    job.as_raw_handle(),
                    &mut membership,
                )
            })?;
            if membership == 0 {
                return Err(io::Error::other(
                    "Spawned process did not enter its ownership Job",
                ));
            }
            let identity = process_identity(process.as_raw_handle(), information.dwProcessId)?;
            match unsafe { ResumeThread(main_thread.as_raw_handle()) } {
                1 => Ok(identity),
                u32::MAX => Err(io::Error::last_os_error()),
                _ => Err(io::Error::other(
                    "Unexpected initial thread suspension count",
                )),
            }
        })();
        let identity = match initialization {
            Ok(identity) => identity,
            Err(error) => {
                unsafe {
                    TerminateJobObject(job.as_raw_handle(), 1);
                    TerminateProcess(process.as_raw_handle(), 1);
                    WaitForSingleObject(process.as_raw_handle(), 5000);
                }
                output.discard();
                return Err(error);
            }
        };
        Ok(Self {
            process,
            job,
            terminal,
            input: Some(input),
            output,
            identity,
            started: Instant::now(),
            piped,
            _guards: guards,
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
        match unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) } {
            WAIT_TIMEOUT => Ok(None),
            WAIT_OBJECT_0 => {
                let mut code = 0;
                checked(unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) })?;
                Ok(Some(ExitStatus {
                    code: Some(code),
                    signal: None,
                }))
            }
            _ => Err(io::Error::last_os_error()),
        }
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

    pub fn request_interrupt(&mut self) -> io::Result<()> {
        if self.piped {
            return Err(io::ErrorKind::Unsupported.into());
        }
        self.write_input(&[3])
    }

    pub fn resize(&mut self, size: TerminalSize) -> io::Result<()> {
        if self.piped {
            return Err(io::ErrorKind::Unsupported.into());
        }
        size.validate()?;
        let terminal = self
            .terminal
            .as_ref()
            .ok_or_else(|| io::Error::new(io::ErrorKind::BrokenPipe, "Terminal is closed"))?;
        let result = unsafe {
            ResizePseudoConsole(
                terminal.0,
                COORD {
                    X: size.columns as i16,
                    Y: size.rows as i16,
                },
            )
        };
        if result < 0 {
            Err(io::Error::other(format!(
                "ResizePseudoConsole failed: {result:#010x}"
            )))
        } else {
            Ok(())
        }
    }

    pub fn terminate_tree(&mut self) -> io::Result<()> {
        checked(unsafe { TerminateJobObject(self.job.as_raw_handle(), 1) })?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let mut account = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            checked(unsafe {
                QueryInformationJobObject(
                    self.job.as_raw_handle(),
                    JobObjectBasicAccountingInformation,
                    (&raw mut account).cast(),
                    size_of_val(&account) as u32,
                    null_mut(),
                )
            })?;
            if account.ActiveProcesses == 0 {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Owned Job did not terminate before deadline",
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn close_terminal(&mut self) {
        if self.output.receiver.is_some() {
            self.output.discard();
        }
        self.input.take();
        self.terminal.take();
    }

    pub fn stats(&self) -> io::Result<ProcessStats> {
        let mut count = 32usize;
        let members = loop {
            let mut buffer = vec![0usize; count + 2];
            let success = unsafe {
                QueryInformationJobObject(
                    self.job.as_raw_handle(),
                    JobObjectBasicProcessIdList,
                    buffer.as_mut_ptr().cast(),
                    (buffer.len() * size_of::<usize>()) as u32,
                    null_mut(),
                )
            };
            if success == 0 {
                if unsafe { GetLastError() } == ERROR_MORE_DATA && count < 16384 {
                    count *= 2;
                    continue;
                }
                return Err(io::Error::last_os_error());
            }
            let header = unsafe { &*buffer.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>() };
            if header.NumberOfProcessIdsInList as usize > count {
                return Err(io::Error::other("Owned process list exceeded bounds"));
            }
            break unsafe {
                std::slice::from_raw_parts(
                    header.ProcessIdList.as_ptr(),
                    header.NumberOfProcessIdsInList as usize,
                )
            }
            .to_vec();
        };
        let mut processes = Vec::new();
        let mut resident_bytes = 0u64;
        let mut complete = true;
        for member in members {
            let process = match owned(unsafe {
                OpenProcess(
                    PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
                    0,
                    member as u32,
                )
            }) {
                Ok(process) => process,
                Err(_) => {
                    complete = false;
                    continue;
                }
            };
            let mut membership = 0;
            if unsafe {
                IsProcessInJob(
                    process.as_raw_handle(),
                    self.job.as_raw_handle(),
                    &mut membership,
                )
            } == 0
                || membership == 0
            {
                complete = false;
                continue;
            }
            let identity = process_identity(process.as_raw_handle(), member as u32)?;
            let mut memory = PROCESS_MEMORY_COUNTERS {
                cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                ..Default::default()
            };
            if unsafe {
                K32GetProcessMemoryInfo(
                    process.as_raw_handle(),
                    &mut memory,
                    size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                )
            } == 0
            {
                complete = false;
            } else {
                resident_bytes = resident_bytes.saturating_add(memory.WorkingSetSize as u64);
            }
            processes.push(identity);
        }
        let mut account = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        checked(unsafe {
            QueryInformationJobObject(
                self.job.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                (&raw mut account).cast(),
                size_of_val(&account) as u32,
                null_mut(),
            )
        })?;
        Ok(ProcessStats {
            processes,
            resident_bytes,
            cpu_time_ms: (account.TotalUserTime.max(0) as u64
                + account.TotalKernelTime.max(0) as u64)
                / 10000,
            uptime_ms: self.started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
            complete,
            limitations: if complete {
                vec![]
            } else {
                vec!["Some Job members exited or could not be queried during sampling".into()]
            },
        })
    }
}

impl Drop for ManagedProcess {
    fn drop(&mut self) {
        self.output.discard();
        let _ = self.terminate_tree();
        self.close_terminal();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_quoting_preserves_empty_quotes_and_trailing_slashes() {
        for (input, expected) in [
            ("", "\"\""),
            ("plain", "\"plain\""),
            ("a\\\"b", "\"a\\\\\\\"b\""),
            (r"space \", r#""space \\""#),
        ] {
            assert_eq!(
                String::from_utf16(&quote(OsStr::new(input))).unwrap(),
                expected
            );
        }
    }
}
