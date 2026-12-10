use std::{
    env,
    ffi::{OsStr, c_void},
    fs::File,
    io::{self, Read, Write},
    mem::{size_of, size_of_val},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    process,
    ptr::{null, null_mut},
    thread,
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
    System::{
        Console::*, JobObjects::*, Pipes::*, SystemServices::ACCESS_ALLOWED_ACE_TYPE, Threading::*,
    },
};

type Result<T> = io::Result<T>;

fn checked(success: i32) -> Result<()> {
    if success == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn owned(raw: HANDLE) -> Result<OwnedHandle> {
    if raw.is_null() || raw == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
    }
}

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain(Some(0)).collect()
}

fn pipe_name(nonce: &str) -> Result<Vec<u16>> {
    if nonce.len() != 32 || !nonce.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(io::Error::other("expected a 128-bit probe identifier"));
    }
    Ok(wide(format!(r"\\.\pipe\tsukimi-phase00-{nonce}")))
}

struct LocalAllocation(*mut c_void);

impl Drop for LocalAllocation {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

fn private_pipe(nonce: &str) -> Result<File> {
    unsafe {
        let mut token = null_mut();
        checked(OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY,
            &mut token,
        ))?;
        let token = owned(token)?;
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0;
        checked(GetTokenInformation(
            token.as_raw_handle(),
            TokenElevation,
            (&raw mut elevation).cast(),
            size_of_val(&elevation) as u32,
            &mut size,
        ))?;
        if elevation.TokenIsElevated != 0 {
            return Err(io::Error::other("refusing elevated test token"));
        }
        GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut size);
        if GetLastError() != ERROR_INSUFFICIENT_BUFFER || size == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buffer = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
        checked(GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size,
            &mut size,
        ))?;
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut text = null_mut();
        checked(ConvertSidToStringSidW(user.User.Sid, &mut text))?;
        let _sid_text = LocalAllocation(text.cast());
        let mut length = 0;
        while *text.add(length) != 0 {
            length += 1;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        let sddl = wide(format!("D:P(A;;GA;;;{sid})"));
        let mut descriptor = null_mut();
        checked(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        ))?;
        let _security_descriptor = LocalAllocation(descriptor);
        let security = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let file = owned(CreateNamedPipeW(
            pipe_name(nonce)?.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            512,
            512,
            1000,
            &security,
        ))?;
        let mut actual = null_mut();
        let mut acl = null_mut();
        let result = GetSecurityInfo(
            file.as_raw_handle(),
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut acl,
            null_mut(),
            &mut actual,
        );
        if result != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
        let _actual_descriptor = LocalAllocation(actual);
        if acl.is_null() || IsValidAcl(acl) == 0 || (*acl).AceCount != 1 {
            return Err(io::Error::other("expected exactly one effective pipe ACE"));
        }
        let mut ace = null_mut();
        checked(GetAce(acl, 0, &mut ace))?;
        let ace = &*ace.cast::<ACCESS_ALLOWED_ACE>();
        if u32::from(ace.Header.AceType) != ACCESS_ALLOWED_ACE_TYPE
            || EqualSid((&raw const ace.SidStart).cast_mut().cast(), user.User.Sid) == 0
        {
            return Err(io::Error::other("unexpected effective pipe principal"));
        }
        println!(
            "token_elevated={} pipe_dacl=current_sid_only remote=reject",
            elevation.TokenIsElevated
        );
        Ok(File::from(file))
    }
}

fn kill_job() -> Result<OwnedHandle> {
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
    Ok(job)
}

struct Attributes(Vec<usize>);

impl Attributes {
    fn new(count: u32) -> Result<Self> {
        let mut size = 0;
        unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &mut size) };
        if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER || size == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut data = vec![0usize; size.div_ceil(size_of::<usize>())];
        checked(unsafe {
            InitializeProcThreadAttributeList(data.as_mut_ptr().cast(), count, 0, &mut size)
        })?;
        Ok(Self(data))
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.0.as_mut_ptr().cast()) };
    }
}

enum ChildMode<'a> {
    Worker(&'a OwnedHandle),
    Terminal(HPCON),
}

fn spawn_in_job(job: &OwnedHandle, mode: ChildMode<'_>) -> Result<(OwnedHandle, u32)> {
    let executable = env::current_exe()?;
    let mut attributes = Attributes::new(2)?;
    let list = attributes.0.as_mut_ptr().cast();
    let job_handle = job.as_raw_handle();
    let child_handle;
    let (child_arg, attr_key, attr_value, inherit, flags) = match mode {
        ChildMode::Worker(event) => {
            child_handle = event.as_raw_handle();
            (
                format!("worker {}", child_handle as usize),
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                (&raw const child_handle).cast(),
                1,
                CREATE_NO_WINDOW,
            )
        }
        ChildMode::Terminal(terminal) => (
            String::from("pty-child"),
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
            terminal as *const c_void,
            0,
            0,
        ),
    };
    let mut command = wide(format!("\"{}\" {child_arg}", executable.display()));
    unsafe {
        checked(UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_JOB_LIST as usize,
            (&raw const job_handle).cast(),
            size_of::<HANDLE>(),
            null_mut(),
            null_mut(),
        ))?;
        checked(UpdateProcThreadAttribute(
            list,
            0,
            attr_key as usize,
            attr_value,
            size_of::<HANDLE>(),
            null_mut(),
            null_mut(),
        ))?;
        let startup = STARTUPINFOEXW {
            StartupInfo: STARTUPINFOW {
                cb: size_of::<STARTUPINFOEXW>() as u32,
                dwFlags: if attr_key == PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE {
                    STARTF_USESTDHANDLES
                } else {
                    0
                },
                ..Default::default()
            },
            lpAttributeList: list,
        };
        let mut child = PROCESS_INFORMATION::default();
        checked(CreateProcessW(
            wide(&executable).as_ptr(),
            command.as_mut_ptr(),
            null(),
            null(),
            inherit,
            EXTENDED_STARTUPINFO_PRESENT | flags,
            null(),
            null(),
            &startup.StartupInfo,
            &mut child,
        ))?;
        let process = owned(child.hProcess)?;
        drop(owned(child.hThread)?);
        let mut in_job = 0;
        checked(IsProcessInJob(
            process.as_raw_handle(),
            job_handle,
            &mut in_job,
        ))?;
        if in_job == 0 {
            return Err(io::Error::other("child was not assigned at creation"));
        }
        Ok((process, child.dwProcessId))
    }
}

fn wait(handle: HANDLE, timeout: u32) -> Result<()> {
    match unsafe { WaitForSingleObject(handle, timeout) } {
        WAIT_OBJECT_0 => Ok(()),
        WAIT_TIMEOUT => Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Win32 wait expired",
        )),
        _ => Err(io::Error::last_os_error()),
    }
}

fn successful_exit(process: &OwnedHandle) -> Result<()> {
    wait(process.as_raw_handle(), 7_000)?;
    let mut code = 0;
    checked(unsafe { GetExitCodeProcess(process.as_raw_handle(), &mut code) })?;
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!("child exit {code}")))
    }
}

fn daemon(nonce: &str) -> Result<()> {
    thread::spawn(|| {
        thread::sleep(std::time::Duration::from_secs(35));
        process::exit(124);
    });
    let mut pipe = private_pipe(nonce)?;
    let job = kill_job()?;
    let security = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 1,
    };
    let stop = owned(unsafe { CreateEventW(&security, 1, 0, null()) })?;
    let (worker, worker_id) = spawn_in_job(&job, ChildMode::Worker(&stop))?;
    println!(
        "daemon_pid={} worker_pid={worker_id} assigned_to_job=true",
        process::id()
    );
    loop {
        let handle = pipe.as_raw_handle();
        if unsafe { ConnectNamedPipe(handle, null_mut()) } == 0
            && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED
        {
            return Err(io::Error::last_os_error());
        }
        let mut operation = [0u8];
        pipe.read_exact(&mut operation)?;
        match operation[0] {
            b'S' => writeln!(pipe, "v1 {} {worker_id}", process::id())?,
            b'Q' => {
                checked(unsafe { SetEvent(stop.as_raw_handle()) })?;
                successful_exit(&worker)?;
                writeln!(pipe, "stopped")?;
            }
            _ => writeln!(pipe, "unsupported")?,
        }
        checked(unsafe { FlushFileBuffers(handle) })?;
        checked(unsafe { DisconnectNamedPipe(handle) })?;
        if operation[0] == b'Q' {
            println!("worker_exit=0 cooperative_stop=true");
            return Ok(());
        }
    }
}

struct Terminal(HPCON);

impl Drop for Terminal {
    fn drop(&mut self) {
        unsafe { ClosePseudoConsole(self.0) };
    }
}

fn pipe_pair() -> Result<(OwnedHandle, OwnedHandle)> {
    let (mut reader, mut writer) = (null_mut(), null_mut());
    checked(unsafe { CreatePipe(&mut reader, &mut writer, null(), 0) })?;
    Ok((owned(reader)?, owned(writer)?))
}

fn terminal_probe() -> Result<()> {
    let (input_reader, input_writer) = pipe_pair()?;
    let (output_reader, output_writer) = pipe_pair()?;
    let mut console = 0;
    let result = unsafe {
        CreatePseudoConsole(
            COORD { X: 160, Y: 30 },
            input_reader.as_raw_handle(),
            output_writer.as_raw_handle(),
            0,
            &mut console,
        )
    };
    if result < 0 {
        return Err(io::Error::other(format!(
            "CreatePseudoConsole HRESULT {result:#010x}"
        )));
    }
    let console = Terminal(console);
    let (ready, ready_receiver) = std::sync::mpsc::sync_channel(1);
    let output = thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut reader = File::from(output_reader);
        let mut chunk = [0u8; 2048];
        let mut sent = false;
        loop {
            let count = reader.read(&mut chunk)?;
            if count == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..count]);
            if bytes.len() > 65536 {
                return Err(io::Error::other("terminal output limit"));
            }
            if !sent && bytes.windows(9).any(|slice| slice == b"PTY_READY") {
                ready.send(()).map_err(io::Error::other)?;
                sent = true;
            }
        }
        Ok(bytes)
    });
    let job = kill_job()?;
    let (child, _) = spawn_in_job(&job, ChildMode::Terminal(console.0))?;
    drop((input_reader, output_writer));
    ready_receiver
        .recv_timeout(std::time::Duration::from_secs(4))
        .map_err(io::Error::other)?;
    let input = format!("月见输入-{}", process::id());
    let mut writer = File::from(input_writer);
    writer.write_all(format!("{input}\r").as_bytes())?;
    successful_exit(&child)?;
    drop((writer, console));
    let bytes = output
        .join()
        .map_err(|_| io::Error::other("terminal reader panicked"))??;
    let transcript = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
    let expected = format!("PTY_ACK|{input}|月见 空间");
    if !transcript.contains(&expected) {
        return Err(io::Error::other(format!(
            "missing child reply in {transcript:?}"
        )));
    }
    println!(
        "conpty_bytes={} utf8_valid=true reply={expected}",
        bytes.len()
    );
    Ok(())
}

fn terminal_child() -> Result<()> {
    let mut mode = 0;
    if unsafe { GetConsoleMode(GetStdHandle(STD_INPUT_HANDLE), &mut mode) } == 0 {
        let error = io::Error::last_os_error();
        let mut attached = [0u32; 8];
        let count = unsafe { GetConsoleProcessList(attached.as_mut_ptr(), attached.len() as u32) };
        return Err(io::Error::other(format!(
            "GetConsoleMode(STD_INPUT_HANDLE)={error}; console_process_count={count}; stdin_type={} stdout_type={}",
            unsafe { GetFileType(GetStdHandle(STD_INPUT_HANDLE)) },
            unsafe { GetFileType(GetStdHandle(STD_OUTPUT_HANDLE)) }
        )));
    }
    let mut line = String::new();
    println!("PTY_READY");
    io::stdout().flush()?;
    io::stdin().read_line(&mut line)?;
    let directory = env::current_dir()?;
    let basename = directory
        .file_name()
        .ok_or_else(|| io::Error::other("missing cwd basename"))?;
    println!(
        "PTY_ACK|{}|{}",
        line.trim_end_matches(['\r', '\n']),
        basename.to_string_lossy()
    );
    Ok(())
}

fn main() -> Result<()> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments.as_slice() {
        [name, nonce] if name == "daemon" => daemon(nonce),
        [name, event] if name == "worker" => {
            let handle = event.parse::<usize>().map_err(io::Error::other)?;
            wait(handle as HANDLE, 45_000)
        }
        [name] if name == "conpty" => terminal_probe(),
        [name] if name == "pty-child" => terminal_child(),
        _ => Err(io::Error::other("run through run.py")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_external_or_unscoped_pipe_names() {
        for name in ["", r"\\server\pipe\other", "../x", &"z".repeat(32)] {
            assert!(pipe_name(name).is_err());
        }
        let name = pipe_name(&"f".repeat(32)).unwrap();
        assert_eq!(*name.last().unwrap(), 0);
        assert!(String::from_utf16_lossy(&name).starts_with(r"\\.\pipe\tsukimi-phase00-"));
    }
}
