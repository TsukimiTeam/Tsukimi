use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use tsukimi_supervisor::{LaunchSpec, ManagedProcess, TerminalSize, matches_identity};

fn spec(directory: &Path, mode: &str) -> LaunchSpec {
    LaunchSpec {
        executable: std::env::current_exe().unwrap().canonicalize().unwrap(),
        allow_windows_executable_hardlinks: false,
        arguments: vec![
            "--exact".into(),
            "child_entry".into(),
            "--ignored".into(),
            "--nocapture".into(),
        ],
        cwd: directory.canonicalize().unwrap(),
        environment: BTreeMap::from([
            ("TSUKIMI_SUPERVISOR_CHILD".into(), mode.into()),
            ("TSUKIMI_SUPERVISOR_VALUE".into(), "月见 环境值".into()),
        ]),
        inherit_environment: true,
        terminal_size: TerminalSize {
            columns: 110,
            rows: 31,
        },
    }
}

fn output(process: &mut ManagedProcess) -> mpsc::Receiver<Vec<u8>> {
    let mut receiver = process.take_output().unwrap();
    assert!(process.take_output().is_none());
    let (sender, sink) = mpsc::channel();
    thread::spawn(move || {
        while let Some(chunk) = receiver.blocking_recv() {
            if sender.send(chunk).is_err() {
                break;
            }
        }
    });
    sink
}

fn wait_text(receiver: &mpsc::Receiver<Vec<u8>>, expected: &str) -> String {
    wait_text_with(receiver, expected, String::new)
}

fn wait_ready(
    process: &mut ManagedProcess,
    receiver: &mpsc::Receiver<Vec<u8>>,
    expected: &str,
) -> String {
    wait_text_with(receiver, expected, || {
        format!(
            "exit={:?}; output={:?}; sample={:?}",
            process.try_wait(),
            process.output_error(),
            process.stats()
        )
    })
}

fn wait_text_with(
    receiver: &mpsc::Receiver<Vec<u8>>,
    expected: &str,
    mut diagnostic: impl FnMut() -> String,
) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut received = Vec::new();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let chunk = receiver.recv_timeout(remaining).unwrap_or_else(|error| {
            panic!(
                "Expected {expected:?}: {error}; actual {:?}; {}",
                String::from_utf8_lossy(&received),
                diagnostic()
            )
        });
        received.extend_from_slice(&chunk);
        assert!(received.len() < 2 * 1024 * 1024);
        if String::from_utf8_lossy(&received).contains(expected) {
            return String::from_utf8(received).unwrap();
        }
    }
}

fn drain_output(receiver: &mpsc::Receiver<Vec<u8>>) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut received = Vec::new();
    loop {
        match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(chunk) => received.extend(chunk),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return String::from_utf8(received).unwrap();
            }
            Err(mpsc::RecvTimeoutError::Timeout) => panic!(
                "Output EOF missing: {:?}",
                String::from_utf8_lossy(&received)
            ),
        }
        assert!(received.len() < 2 * 1024 * 1024);
    }
}

fn wait_exit(process: &mut ManagedProcess) -> tsukimi_supervisor::ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = process.try_wait().unwrap() {
            return status;
        }
        assert!(Instant::now() < deadline, "Owned child did not exit");
        thread::sleep(Duration::from_millis(10));
    }
}

struct FixtureProcess(Child);

impl FixtureProcess {
    fn spawn(directory: &Path, mode: &str) -> Self {
        let request = spec(directory, mode);
        let mut command = Command::new(request.executable);
        command
            .args(request.arguments)
            .envs(request.environment)
            .current_dir(directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        Self(command.spawn().unwrap())
    }

    #[cfg(windows)]
    fn wait_successfully(&mut self, code: i32) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                assert_eq!(status.code(), Some(code));
                return;
            }
            assert!(Instant::now() < deadline, "Fixture did not exit");
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for FixtureProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
unsafe extern "system" fn handle_interrupt(event: u32) -> i32 {
    if event != windows_sys::Win32::System::Console::CTRL_C_EVENT {
        return 0;
    }
    INTERRUPTED.store(true, Ordering::Relaxed);
    1
}

#[cfg(unix)]
extern "C" fn handle_interrupt(_signal: libc::c_int) {
    INTERRUPTED.store(true, Ordering::Relaxed);
}

#[test]
#[ignore = "Internal real-child fixture; invoked by this test executable with an explicit mode"]
fn child_entry() {
    let mode = std::env::var("TSUKIMI_SUPERVISOR_CHILD").expect("explicit child mode");
    match mode.as_str() {
        "terminal" => {
            println!(
                "PTY_READY|{}|{}",
                std::env::current_dir()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_string_lossy(),
                std::env::var("TSUKIMI_SUPERVISOR_VALUE").unwrap()
            );
            std::io::stdout().flush().unwrap();
            let mut input = String::new();
            std::io::stdin().read_line(&mut input).unwrap();
            println!("PTY_ACK|{}", input.trim_end_matches(['\r', '\n']));
            #[cfg(windows)]
            {
                use windows_sys::Win32::System::Console::*;
                let mut dimensions = CONSOLE_SCREEN_BUFFER_INFO::default();
                assert_ne!(
                    unsafe {
                        GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &mut dimensions)
                    },
                    0
                );
                println!(
                    "PTY_SIZE|{}|{}",
                    dimensions.srWindow.Right - dimensions.srWindow.Left + 1,
                    dimensions.srWindow.Bottom - dimensions.srWindow.Top + 1
                );
            }
            #[cfg(unix)]
            {
                let mut dimensions: libc::winsize = unsafe { std::mem::zeroed() };
                assert_eq!(
                    unsafe { libc::ioctl(1, libc::TIOCGWINSZ as _, &mut dimensions) },
                    0
                );
                println!("PTY_SIZE|{}|{}", dimensions.ws_col, dimensions.ws_row);
            }
        }
        "piped" => {
            #[cfg(windows)]
            {
                use windows_sys::Win32::System::Console::GetConsoleProcessList;
                let mut identifiers = [0; 8];
                assert_eq!(
                    unsafe { GetConsoleProcessList(identifiers.as_mut_ptr(), 8) },
                    0
                );
            }
            #[cfg(unix)]
            assert_eq!(unsafe { libc::isatty(0) }, 0);
            println!("PIPE_READY");
            std::io::stdout().flush().unwrap();
            let mut received = [0; "月见 ordered input".len()];
            std::io::stdin().read_exact(&mut received).unwrap();
            let received = String::from_utf8(received.to_vec()).unwrap();
            println!("PIPE_TAIL_OUT|{received}");
            eprintln!("PIPE_TAIL_ERR|合并标准错误");
        }
        "output-flood" => {
            let text = "月见".repeat(200000);
            std::io::stdout().write_all(text.as_bytes()).unwrap();
            println!("OUTPUT_COMPLETE");
            std::io::stdout().flush().unwrap();
        }
        "interrupt" => {
            #[cfg(windows)]
            {
                use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
                assert_ne!(
                    unsafe { SetConsoleCtrlHandler(Some(handle_interrupt), 1) },
                    0
                );
            }
            #[cfg(unix)]
            assert_ne!(
                unsafe {
                    libc::signal(
                        libc::SIGINT,
                        handle_interrupt as *const () as libc::sighandler_t,
                    )
                },
                libc::SIG_ERR
            );
            println!("INTERRUPT_READY");
            std::io::stdout().flush().unwrap();
            let deadline = Instant::now() + Duration::from_secs(15);
            while !INTERRUPTED.load(Ordering::Relaxed) {
                assert!(Instant::now() < deadline, "native interrupt not received");
                thread::sleep(Duration::from_millis(5));
            }
            println!("INTERRUPT_HANDLED");
        }
        "sleep" => {
            println!("SLEEP_READY|{}", std::process::id());
            std::io::stdout().flush().unwrap();
            thread::sleep(Duration::from_secs(45));
        }
        "tree" => {
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "child_entry", "--ignored", "--nocapture"])
                .env("TSUKIMI_SUPERVISOR_CHILD", "sleep")
                .spawn()
                .unwrap();
            let deadline = Instant::now() + Duration::from_millis(200);
            while Instant::now() < deadline {
                std::hint::spin_loop();
            }
            println!("TREE_CHILD|{}", child.id());
            std::io::stdout().flush().unwrap();
            let _ = child.wait();
        }
        "crashing-owner" => {
            let mut owned =
                ManagedProcess::spawn(spec(&std::env::current_dir().unwrap(), "tree")).unwrap();
            let receiver = output(&mut owned);
            wait_text(&receiver, "TREE_CHILD|");
            let members = owned.stats().unwrap().processes;
            println!("CRASH_OWNED|{}", serde_json::to_string(&members).unwrap());
            std::io::stdout().flush().unwrap();
            let mut trigger = String::new();
            std::io::stdin().read_line(&mut trigger).unwrap();
            assert_eq!(trigger.trim_end(), "exit-owner");
            std::process::exit(88);
        }
        _ => panic!("unknown test child mode"),
    }
}

#[test]
fn actual_terminal_unicode_environment_resize_and_exit() {
    let temporary = tempfile::Builder::new()
        .prefix("月见 supervisor ")
        .tempdir()
        .unwrap();
    let directory = temporary.path().join("月见 空间");
    std::fs::create_dir(&directory).unwrap();
    let original = std::env::var_os("TSUKIMI_SUPERVISOR_VALUE");
    let mut process = ManagedProcess::spawn(spec(&directory, "terminal")).unwrap();
    let receiver = output(&mut process);
    let ready = wait_ready(&mut process, &receiver, "PTY_READY|月见 空间|月见 环境值");
    assert!(ready.contains("PTY_READY"));
    let identity = process.identity().clone();
    assert!(matches_identity(&identity).unwrap());
    let mut different = identity.clone();
    different.creation_token.push('1');
    assert!(!matches_identity(&different).unwrap());
    process
        .resize(TerminalSize {
            columns: 93,
            rows: 27,
        })
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    process.write_input("月见交互输入\r".as_bytes()).unwrap();
    let observed = wait_text(&receiver, "PTY_SIZE|93|27");
    assert!(observed.contains("PTY_ACK|月见交互输入"));
    assert!(wait_exit(&mut process).success());
    assert!(!matches_identity(&identity).unwrap());
    process.close_terminal();
    drain_output(&receiver);
    assert!(process.output_error().is_none());
    drop(process);
    assert_eq!(std::env::var_os("TSUKIMI_SUPERVISOR_VALUE"), original);
    temporary.close().unwrap();
}

#[test]
fn actual_hidden_pipes_preserve_frame_order_and_drain_tail() {
    let temporary = tempfile::Builder::new()
        .prefix("月见 pipes ")
        .tempdir()
        .unwrap();
    let mut process = ManagedProcess::spawn_piped(spec(temporary.path(), "piped")).unwrap();
    let receiver = output(&mut process);
    wait_ready(&mut process, &receiver, "PIPE_READY");
    assert_eq!(
        process.resize(TerminalSize::default()).unwrap_err().kind(),
        std::io::ErrorKind::Unsupported
    );
    assert_eq!(
        process.request_interrupt().unwrap_err().kind(),
        std::io::ErrorKind::Unsupported
    );
    process.write_input("月见".as_bytes()).unwrap();
    process.write_input(b" ordered input").unwrap();
    assert!(wait_exit(&mut process).success());
    process.close_terminal();
    let tail = drain_output(&receiver);
    assert!(
        tail.contains("PIPE_TAIL_OUT|月见 ordered input"),
        "{tail:?}"
    );
    assert!(tail.contains("PIPE_TAIL_ERR|合并标准错误"), "{tail:?}");
    assert!(process.output_error().is_none());
    drop(process);
    temporary.close().unwrap();
}

#[test]
fn actual_output_backpressure_drains_without_lost_bytes() {
    let temporary = tempfile::Builder::new()
        .prefix("月见 output backlog ")
        .tempdir()
        .unwrap();
    let mut process = ManagedProcess::spawn_piped(spec(temporary.path(), "output-flood")).unwrap();
    thread::sleep(Duration::from_millis(200));
    assert!(process.try_wait().unwrap().is_none());
    let receiver = output(&mut process);
    assert!(wait_exit(&mut process).success());
    process.close_terminal();
    let transcript = drain_output(&receiver);
    assert_eq!(transcript.matches("月见").count(), 200000);
    assert!(transcript.contains("OUTPUT_COMPLETE"));
    assert!(process.output_error().is_none());
    drop(process);
    temporary.close().unwrap();
}

#[test]
fn actual_input_backpressure_is_bounded_and_close_cancels_blocked_io() {
    let temporary = tempfile::Builder::new()
        .prefix("月见 backpressure ")
        .tempdir()
        .unwrap();
    let mut process = ManagedProcess::spawn_piped(spec(temporary.path(), "sleep")).unwrap();
    let receiver = output(&mut process);
    wait_ready(&mut process, &receiver, "SLEEP_READY|");
    let frame = vec![b'X'; 16384];
    let began = Instant::now();
    let mut accepted = 0;
    let mut would_block = false;
    for _ in 0..64 {
        match process.write_input(&frame) {
            Ok(()) => accepted += 1,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                would_block = true;
                break;
            }
            Err(error) => panic!("Unexpected write failure: {error}"),
        }
    }
    assert!(would_block && accepted > 0);
    assert!(began.elapsed() < Duration::from_secs(2));
    assert!(process.input_error().is_none());
    let closing = Instant::now();
    process.close_terminal();
    assert!(closing.elapsed() < Duration::from_secs(2));
    assert!(process.try_wait().unwrap().is_none());
    process.terminate_tree().unwrap();
    drain_output(&receiver);
    drop(process);
    temporary.close().unwrap();
}

#[test]
fn actual_graceful_interrupt_reaches_terminal_child() {
    let temporary = tempfile::Builder::new()
        .prefix("月见 interrupt ")
        .tempdir()
        .unwrap();
    let mut process = ManagedProcess::spawn(spec(temporary.path(), "interrupt")).unwrap();
    let receiver = output(&mut process);
    wait_ready(&mut process, &receiver, "INTERRUPT_READY");
    process.request_interrupt().unwrap();
    assert!(wait_exit(&mut process).success());
    process.close_terminal();
    assert!(drain_output(&receiver).contains("INTERRUPT_HANDLED"));
    drop(process);
    temporary.close().unwrap();
}

#[test]
fn actual_tree_metrics_and_owned_cleanup_preserve_other_instance() {
    let temporary = tempfile::Builder::new()
        .prefix("月见 process tree ")
        .tempdir()
        .unwrap();
    let mut external = FixtureProcess::spawn(temporary.path(), "sleep");
    let mut first = ManagedProcess::spawn(spec(temporary.path(), "tree")).unwrap();
    let first_output = output(&mut first);
    wait_text(&first_output, "TREE_CHILD|");
    let mut second = ManagedProcess::spawn(spec(temporary.path(), "sleep")).unwrap();
    let second_output = output(&mut second);
    wait_text(&second_output, "SLEEP_READY|");
    let stats = first.stats().unwrap();
    assert!(stats.processes.len() >= 2, "{stats:?}");
    assert!(stats.processes.contains(first.identity()));
    assert!(!stats.processes.contains(second.identity()));
    assert!(
        !stats
            .processes
            .iter()
            .any(|process| process.pid == external.0.id())
    );
    assert!(
        stats.resident_bytes > 0 && stats.cpu_time_ms > 0 && stats.uptime_ms > 0,
        "{stats:?}"
    );
    first.terminate_tree().unwrap();
    assert!(!wait_exit(&mut first).success());
    for member in &stats.processes {
        assert!(!matches_identity(member).unwrap(), "{member:?}");
    }
    assert!(second.try_wait().unwrap().is_none());
    assert!(
        second
            .stats()
            .unwrap()
            .processes
            .contains(second.identity())
    );
    assert!(external.0.try_wait().unwrap().is_none());
    drop(first);
    second.terminate_tree().unwrap();
    drop(second);
    drop(external);
    temporary.close().unwrap();
}

#[cfg(windows)]
#[test]
fn windows_owner_crash_closes_job_and_reclaims_descendants() {
    use std::{
        io::BufRead,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use windows_sys::Win32::{Foundation::*, System::Threading::*};
    let temporary = tempfile::Builder::new()
        .prefix("月见 owner crash ")
        .tempdir()
        .unwrap();
    let mut child = FixtureProcess::spawn(temporary.path(), "crashing-owner");
    let reader = std::io::BufReader::new(child.0.stdout.take().unwrap());
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for line in reader.lines() {
            let line = line.unwrap();
            if let Some((_, encoded)) = line.split_once("CRASH_OWNED|") {
                sender
                    .send(
                        serde_json::from_str::<Vec<tsukimi_supervisor::ProcessIdentity>>(encoded)
                            .unwrap(),
                    )
                    .unwrap();
                break;
            }
        }
    });
    let members = receiver
        .recv_timeout(Duration::from_secs(10))
        .expect("actual owned process identities");
    assert!(members.len() >= 2);
    let handles = members
        .iter()
        .map(|member| {
            assert!(matches_identity(member).unwrap());
            let handle = unsafe {
                OpenProcess(
                    PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                    0,
                    member.pid,
                )
            };
            assert!(!handle.is_null());
            let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
            assert_eq!(
                unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) },
                WAIT_TIMEOUT
            );
            handle
        })
        .collect::<Vec<_>>();
    child
        .0
        .stdin
        .take()
        .unwrap()
        .write_all(b"exit-owner\n")
        .unwrap();
    child.wait_successfully(88);
    for (handle, member) in handles.iter().zip(&members) {
        assert_eq!(
            unsafe { WaitForSingleObject(handle.as_raw_handle(), 5000) },
            WAIT_OBJECT_0
        );
        assert!(!matches_identity(member).unwrap());
    }
    drop(child);
    temporary.close().unwrap();
}

#[cfg(windows)]
#[test]
fn windows_hardlinked_executable_requires_external_approval() {
    let temporary = tempfile::Builder::new()
        .prefix("月见 hardlink ")
        .tempdir()
        .unwrap();
    let copied = temporary.path().join("fixture.exe");
    let alias = temporary.path().join("alias.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &copied).unwrap();
    std::fs::hard_link(&copied, &alias).unwrap();
    let mut request = spec(temporary.path(), "sleep");
    request.executable = alias;
    assert!(
        matches!(ManagedProcess::spawn(request.clone()), Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied)
    );
    request.allow_windows_executable_hardlinks = true;
    let mut child = ManagedProcess::spawn(request).unwrap();
    child.terminate_tree().unwrap();
    drop(child);
    temporary.close().unwrap();
}
