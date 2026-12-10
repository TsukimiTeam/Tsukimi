use std::{
    net::{Ipv4Addr, TcpListener},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use rand::{RngCore, rngs::OsRng};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    task::JoinHandle,
    time::{Instant, sleep, timeout},
};
use tsukimi_runtime::{CancellationToken, DatabaseStorage};
use tsukimi_supervisor::{
    LaunchSpec, ManagedProcess, ProcessIdentity, TerminalSize, matches_identity,
};

use crate::{
    CoreError, Result,
    instances::{blocking, cancelled},
    lifecycle::{
        ProcessCleanup, cleanup_process, operating_environment, process_fault, retry_cleanup,
    },
};

#[path = "redis_admin.rs"]
pub(crate) mod redis_admin;

pub(crate) struct OwnedDatabase {
    process: ManagedProcess,
    output: JoinHandle<()>,
    storage: DatabaseStorage,
    port: u16,
    cursor_key: [u8; 32],
}

pub(crate) struct DatabaseStop {
    pub(crate) saved: bool,
    pub(crate) cleanup: ProcessCleanup,
    pub(crate) port: u16,
    pub(crate) storage: Option<DatabaseStorage>,
}

impl DatabaseStop {
    pub(crate) async fn retry(mut self) -> Self {
        self.cleanup = retry_cleanup(self.cleanup, Duration::from_secs(8)).await;
        if self.cleanup.tree_cleaned {
            self.storage.take();
        }
        self
    }
}

pub(crate) struct DatabaseStartFailure {
    pub(crate) error: CoreError,
    pub(crate) stopped: Option<Box<DatabaseStop>>,
}

impl From<CoreError> for DatabaseStartFailure {
    fn from(error: CoreError) -> Self {
        Self {
            error,
            stopped: None,
        }
    }
}

impl OwnedDatabase {
    pub(crate) async fn start(
        root: PathBuf,
        id: String,
        binary: PathBuf,
        requested_port: u16,
        cancellation: &CancellationToken,
    ) -> std::result::Result<Self, DatabaseStartFailure> {
        if !cfg!(windows) {
            return Err(CoreError::new(
                "DATABASE_OWNER_UNSUPPORTED",
                "Managed database socket ownership is verified only on Windows",
                422,
            )
            .into());
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, requested_port)).map_err(|_| {
            CoreError::conflict(
                "DATABASE_PORT_UNAVAILABLE",
                "The requested loopback database port is unavailable",
            )
        })?;
        let port = listener.local_addr().map_err(CoreError::from)?.port();
        let (storage, mut process) = blocking(move || {
            let storage = DatabaseStorage::prepare(&root, &id, port)?;
            let cwd = storage.directory().to_owned();
            drop(listener);
            let process = ManagedProcess::spawn_piped(LaunchSpec {
                cwd,
                executable: binary,
                allow_windows_executable_hardlinks: false,
                arguments: vec!["redis.conf".into()],
                environment: operating_environment(),
                inherit_environment: false,
                terminal_size: TerminalSize::default(),
            })
            .map_err(process_fault)?;
            Ok((storage, process))
        })
        .await?;
        let mut receiver = process.take_output().ok_or_else(CoreError::internal)?;
        let diagnostic = Arc::new(Mutex::new(Vec::new()));
        let tail = diagnostic.clone();
        let output = tokio::spawn(async move {
            while let Some(bytes) = receiver.recv().await {
                if let Ok(mut buffer) = tail.lock() {
                    let capacity = 8192usize.saturating_sub(buffer.len());
                    buffer.extend_from_slice(&bytes[..bytes.len().min(capacity)]);
                }
            }
        });
        let mut cursor_key = [0; 32];
        OsRng.fill_bytes(&mut cursor_key);
        let mut database = Self {
            process,
            output,
            storage,
            port,
            cursor_key,
        };
        let startup = async {
            loop {
                if database.exited()? {
                    return Err(CoreError::new(
                        "DATABASE_EXIT",
                        "The owned database exited before health was established",
                        422,
                    ));
                }
                if let Ok(socket) = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await {
                    DatabaseStorage::verify_connection(&socket, database.identity().pid).await?;
                    database.verify_process_identity()?;
                    let mut stream = BufReader::new(socket);
                    if !reply(&mut stream, &["PING"]).await?.starts_with("-NOAUTH") {
                        return Err(CoreError::new(
                            "DATABASE_AUTH_REQUIRED",
                            "The managed database did not require authentication",
                            422,
                        ));
                    }
                    authenticate(&mut stream, database.credential()).await?;
                    if reply(&mut stream, &["PING"]).await? == "+PONG" {
                        return Ok(());
                    }
                    return Err(unhealthy());
                }
                sleep(Duration::from_millis(40)).await;
            }
        };
        let result = tokio::select! {
            _ = cancellation.cancelled() => Err(cancelled()),
            result = timeout(Duration::from_secs(10), startup) => result.unwrap_or_else(|_| Err(unhealthy())),
        };
        if let Err(mut error) = result {
            let credential = database.credential().to_owned();
            let stopped = database.stop(Duration::from_secs(1)).await;
            if let Ok(output) = diagnostic.lock() {
                error.detail = serde_json::json!({"diagnostic":String::from_utf8_lossy(&output).replace(&credential, "[redacted]")});
            }
            return Err(DatabaseStartFailure {
                error,
                stopped: Some(Box::new(stopped)),
            });
        }
        Ok(database)
    }

    pub(crate) fn identity(&self) -> &ProcessIdentity {
        self.process.identity()
    }
    pub(crate) fn port(&self) -> u16 {
        self.port
    }
    pub(crate) fn credential(&self) -> &str {
        self.storage.credential()
    }
    pub(crate) fn cursor_key(&self) -> &[u8; 32] {
        &self.cursor_key
    }
    pub(crate) fn exited(&mut self) -> Result<bool> {
        Ok(self.process.try_wait().map_err(process_fault)?.is_some())
    }

    pub(crate) async fn authenticated_connection(&self) -> Result<BufReader<TcpStream>> {
        self.verify_process_identity()?;
        let socket = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port))
            .await
            .map_err(|_| unhealthy())?;
        DatabaseStorage::verify_connection(&socket, self.identity().pid).await?;
        self.verify_process_identity()?;
        socket.set_nodelay(true).map_err(|_| unhealthy())?;
        let mut stream = BufReader::new(socket);
        authenticate(&mut stream, self.credential()).await?;
        Ok(stream)
    }

    fn verify_process_identity(&self) -> Result<()> {
        if !matches!(matches_identity(self.identity()), Ok(true)) {
            return Err(unhealthy());
        }
        Ok(())
    }

    pub(crate) async fn stop(mut self, grace: Duration) -> DatabaseStop {
        let deadline = Instant::now() + grace;
        let mut saved = false;
        if matches!(self.exited(), Ok(false)) {
            let shutdown = async {
                let mut stream = self.authenticated_connection().await?;
                send(&mut stream, &["SHUTDOWN", "SAVE"]).await?;
                loop {
                    if let Some(status) = self.process.try_wait().map_err(process_fault)? {
                        return Ok::<bool, CoreError>(status.success());
                    }
                    sleep(Duration::from_millis(30)).await;
                }
            };
            saved = matches!(
                tokio::time::timeout_at(deadline, shutdown).await,
                Ok(Ok(true))
            );
        }
        let cleanup =
            cleanup_process(self.process, Some(self.output), Duration::from_secs(8)).await;
        DatabaseStop {
            saved,
            storage: (!cleanup.tree_cleaned).then_some(self.storage),
            cleanup,
            port: self.port,
        }
    }
}

pub(crate) async fn check_external(port: u16) -> Result<()> {
    let ping = async {
        let socket = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        if reply(&mut BufReader::new(socket), &["PING"]).await? != "+PONG" {
            return Err(CoreError::new(
                "EXTERNAL_DATABASE_UNAVAILABLE",
                "The external database requires separately managed credentials or did not answer PING",
                422,
            ));
        }
        Ok(())
    };
    timeout(Duration::from_secs(2), ping)
        .await
        .unwrap_or_else(|_| Err(unhealthy()))
}

async fn authenticate(stream: &mut BufReader<TcpStream>, credential: &str) -> Result<()> {
    if reply(stream, &["AUTH", credential]).await? != "+OK" {
        return Err(unhealthy());
    }
    Ok(())
}

async fn send(stream: &mut BufReader<TcpStream>, parts: &[&str]) -> Result<()> {
    let mut payload = format!("*{}\r\n", parts.len());
    for part in parts {
        payload.push_str(&format!("${}\r\n{part}\r\n", part.len()));
    }
    stream
        .get_mut()
        .write_all(payload.as_bytes())
        .await
        .map_err(|_| unhealthy())?;
    Ok(())
}

async fn reply(stream: &mut BufReader<TcpStream>, parts: &[&str]) -> Result<String> {
    send(stream, parts).await?;
    let mut line = Vec::new();
    loop {
        line.push(stream.read_u8().await.map_err(|_| unhealthy())?);
        if line.ends_with(b"\r\n") {
            line.truncate(line.len() - 2);
            return String::from_utf8(line).map_err(|_| unhealthy());
        }
        if line.len() >= 1024 {
            return Err(unhealthy());
        }
    }
}

fn unhealthy() -> CoreError {
    CoreError::new(
        "DATABASE_HEALTH_FAILED",
        "The loopback database did not pass the bounded health check",
        422,
    )
}
