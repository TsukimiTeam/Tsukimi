use std::{
    collections::BTreeMap,
    fmt, io,
    path::{Component, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc as blocking_channel,
    },
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::{ManagedProcess, matches_identity};
#[cfg(windows)]
pub use windows::{ManagedProcess, matches_identity};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TerminalSize {
    pub columns: u16,
    pub rows: u16,
}

impl Default for TerminalSize {
    fn default() -> Self {
        Self {
            columns: 120,
            rows: 30,
        }
    }
}

impl TerminalSize {
    pub(crate) fn validate(self) -> io::Result<()> {
        if self.columns == 0 || self.rows == 0 || self.columns > 1000 || self.rows > 1000 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Terminal dimensions must be in 1..=1000",
            ));
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct LaunchSpec {
    pub executable: PathBuf,
    pub allow_windows_executable_hardlinks: bool,
    pub arguments: Vec<String>,
    pub cwd: PathBuf,
    pub environment: BTreeMap<String, String>,
    pub inherit_environment: bool,
    pub terminal_size: TerminalSize,
}

impl fmt::Debug for LaunchSpec {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LaunchSpec")
            .field("executable", &self.executable)
            .field(
                "allow_windows_executable_hardlinks",
                &self.allow_windows_executable_hardlinks,
            )
            .field("argument_count", &self.arguments.len())
            .field("cwd", &self.cwd)
            .field("environment_keys", &self.environment.keys())
            .field("inherit_environment", &self.inherit_environment)
            .field("terminal_size", &self.terminal_size)
            .finish()
    }
}

impl LaunchSpec {
    pub(crate) fn validate(&self) -> io::Result<()> {
        self.terminal_size.validate()?;
        if !self.executable.is_absolute()
            || !self.cwd.is_absolute()
            || self.arguments.len() > 256
            || self.environment.len() > 256
            || [&self.executable, &self.cwd]
                .into_iter()
                .any(|path| path.components().any(|part| part == Component::ParentDir))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Absolute executable/cwd and bounded arguments/environment are required",
            ));
        }
        if self.executable.as_os_str().to_string_lossy().contains('\0')
            || self.cwd.as_os_str().to_string_lossy().contains('\0')
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Paths cannot contain NUL",
            ));
        }
        if self
            .arguments
            .iter()
            .any(|value| value.contains('\0') || value.len() > 32768)
            || self.arguments.iter().map(String::len).sum::<usize>() > 65536
            || self.environment.iter().any(|(key, value)| {
                key.is_empty() || key.contains(['\0', '=']) || value.contains('\0')
            })
            || self
                .environment
                .iter()
                .map(|(key, value)| key.len() + value.len())
                .sum::<usize>()
                > 65536
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid or oversized argument/environment block",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub creation_token: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExitStatus {
    pub code: Option<u32>,
    pub signal: Option<i32>,
}

impl ExitStatus {
    pub fn success(&self) -> bool {
        self.code == Some(0) && self.signal.is_none()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProcessStats {
    pub processes: Vec<ProcessIdentity>,
    pub resident_bytes: u64,
    pub cpu_time_ms: u64,
    pub uptime_ms: u64,
    pub complete: bool,
    pub limitations: Vec<String>,
}

const CHANNEL_POLL: Duration = Duration::from_millis(5);

#[derive(Default)]
struct WorkerState {
    stopping: AtomicBool,
    error: Mutex<Option<String>>,
}

impl WorkerState {
    fn stopping(&self) -> bool {
        self.stopping.load(Ordering::Acquire)
    }

    fn set_error(&self, action: &str, error: &io::Error) {
        if !self.stopping()
            && let Ok(mut failure) = self.error.lock()
        {
            *failure = Some(format!("Process {action} failed: {:?}", error.kind()));
        }
    }

    fn error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|error| error.clone())
    }
}

struct Worker {
    state: Arc<WorkerState>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Worker {
    fn spawn(name: &str, work: impl FnOnce(&WorkerState) + Send + 'static) -> io::Result<Self> {
        let state = Arc::new(WorkerState::default());
        let worker_state = state.clone();
        let handle = thread::Builder::new()
            .name(name.into())
            .spawn(move || work(&worker_state))?;
        Ok(Self {
            state,
            handle: Some(handle),
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.state.stopping.store(true, Ordering::Release);
        let Some(handle) = self.handle.take() else {
            return;
        };
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::System::IO::CancelSynchronousIo;
            let deadline = std::time::Instant::now() + Duration::from_millis(250);
            while !handle.is_finished() {
                unsafe { CancelSynchronousIo(handle.as_raw_handle()) };
                if std::time::Instant::now() >= deadline {
                    return;
                }
                thread::sleep(CHANNEL_POLL);
            }
        }
        let _ = handle.join();
    }
}

pub(crate) struct InputWriter {
    sender: Option<blocking_channel::SyncSender<Vec<u8>>>,
    worker: Worker,
}

impl InputWriter {
    pub fn spawn(mut writer: impl io::Write + Send + 'static) -> io::Result<Self> {
        let (sender, receiver) = blocking_channel::sync_channel::<Vec<u8>>(16);
        let worker = Worker::spawn("tsukimi-process-input", move |state| {
            while !state.stopping() {
                let Ok(frame) = receiver.recv() else {
                    break;
                };
                let mut pending = frame.as_slice();
                while !pending.is_empty() && !state.stopping() {
                    match writer.write(pending) {
                        Ok(0) => {
                            state.set_error("input", &io::ErrorKind::WriteZero.into());
                            return;
                        }
                        Ok(count) => pending = &pending[count..],
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(CHANNEL_POLL)
                        }
                        Err(error) => {
                            state.set_error("input", &error);
                            return;
                        }
                    }
                }
            }
        })?;
        Ok(Self {
            sender: Some(sender),
            worker,
        })
    }

    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() > 16384 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Process input exceeds frame limit",
            ));
        }
        let sender = self.sender.as_ref().ok_or(io::ErrorKind::BrokenPipe)?;
        sender
            .try_send(bytes.to_vec())
            .map_err(|error| match error {
                blocking_channel::TrySendError::Full(_) => io::ErrorKind::WouldBlock.into(),
                blocking_channel::TrySendError::Disconnected(_) => io::ErrorKind::BrokenPipe.into(),
            })
    }

    pub fn error(&self) -> Option<String> {
        self.worker.state.error()
    }
}

impl Drop for InputWriter {
    fn drop(&mut self) {
        self.worker.state.stopping.store(true, Ordering::Release);
        self.sender.take();
    }
}

pub(crate) struct OutputReader {
    pub receiver: Option<mpsc::Receiver<Vec<u8>>>,
    discarding: Arc<AtomicBool>,
    worker: Worker,
}

impl OutputReader {
    pub fn spawn(mut reader: impl io::Read + Send + 'static) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel(64);
        let discarding = Arc::new(AtomicBool::new(false));
        let worker_discarding = discarding.clone();
        let worker = Worker::spawn("tsukimi-process-output", move |state| {
            let mut buffer = [0u8; 8192];
            while !state.stopping() {
                let count = match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(count) => count,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(CHANNEL_POLL);
                        continue;
                    }
                    Err(error) if error.kind() == io::ErrorKind::BrokenPipe => break,
                    #[cfg(unix)]
                    Err(error) if error.raw_os_error() == Some(libc::EIO) => break,
                    Err(error) => {
                        state.set_error("output", &error);
                        break;
                    }
                };
                let mut chunk = buffer[..count].to_vec();
                while !state.stopping() && !worker_discarding.load(Ordering::Acquire) {
                    match sender.try_send(chunk) {
                        Ok(()) => break,
                        Err(mpsc::error::TrySendError::Full(returned)) => {
                            chunk = returned;
                            thread::sleep(CHANNEL_POLL);
                        }
                        Err(mpsc::error::TrySendError::Closed(_)) => {
                            worker_discarding.store(true, Ordering::Release);
                            break;
                        }
                    }
                }
            }
        })?;
        Ok(Self {
            receiver: Some(receiver),
            discarding,
            worker,
        })
    }

    pub fn error(&self) -> Option<String> {
        self.worker.state.error()
    }

    pub fn discard(&self) {
        self.discarding.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_validation_and_debug_do_not_expose_values() {
        let mut request = LaunchSpec {
            executable: std::env::current_exe().unwrap(),
            allow_windows_executable_hardlinks: false,
            arguments: vec!["secret-argument".into()],
            cwd: std::env::current_dir().unwrap(),
            environment: BTreeMap::from([("TOKEN".into(), "secret-environment".into())]),
            inherit_environment: false,
            terminal_size: TerminalSize::default(),
        };
        request.validate().unwrap();
        let debug = format!("{request:?}");
        assert!(!debug.contains("secret-argument") && !debug.contains("secret-environment"));
        request.arguments.push("nul\0argument".into());
        assert_eq!(
            request.validate().unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert!(
            TerminalSize {
                columns: 0,
                rows: 30
            }
            .validate()
            .is_err()
        );
    }
}
