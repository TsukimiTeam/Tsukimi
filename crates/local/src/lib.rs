use std::{
    env,
    fs::File,
    future::Future,
    io::{self, Read},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
    time::Duration,
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::Semaphore,
    task::JoinSet,
    time::{sleep, timeout},
};

#[cfg(unix)]
#[path = "unix.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;

#[cfg(windows)]
mod server_installation;
#[cfg(windows)]
pub use server_installation::ServerInstallation;
#[cfg(windows)]
mod desktop_update;
#[cfg(windows)]
pub use desktop_update::{
    DesktopUpdateStorage, OfflineOwner, desktop_probe_ready, desktop_probe_root,
    mark_desktop_probe_ready,
};

const LIMIT: usize = 1024 * 1024;
const DEADLINE: Duration = Duration::from_secs(10);
const DISCOVERY: &str = "discovery.json";
const BOOTSTRAP: &str = "bootstrap.secret";
const SHUTDOWN_RECEIPT: &str = "owner.shutdown.result.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LocalRequest {
    pub method: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalResponse {
    pub status: u16,
    pub body: Value,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Discovery {
    version: u32,
    server_pid: u32,
    #[serde(default)]
    owner_generation: String,
    endpoint: String,
    token: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwnerIdentity {
    pub server_pid: u32,
    pub owner_generation: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnerShutdownStatus {
    Succeeded,
    Failed,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwnerShutdownReceipt {
    pub server_pid: u32,
    pub owner_generation: String,
    pub status: OwnerShutdownStatus,
    pub error_code: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    version: u32,
    token: String,
    request: LocalRequest,
}

pub struct LocalOwner {
    listener: platform::Listener,
    discovery: Discovery,
    _lock: File,
    root: platform::SecureRoot,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn denied(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

fn random_hex(bytes: usize) -> io::Result<String> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer).map_err(io::Error::other)?;
    Ok(buffer.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn checked_path(path: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute()
        || path.to_str().is_none_or(|text| {
            text.split(['\\', '/'])
                .any(|part| part == "." || part == "..")
        })
        || path
            .components()
            .any(|component| matches!(component, Component::ParentDir | Component::CurDir))
    {
        return Err(invalid(
            "data directory must be an absolute normalized path",
        ));
    }
    Ok(path.to_path_buf())
}

pub fn resolve_root(explicit: Option<&Path>) -> io::Result<PathBuf> {
    let executable = env::current_exe()?;
    resolve_with_executable(explicit, &executable)
}

pub fn resolve_with_executable(explicit: Option<&Path>, executable: &Path) -> io::Result<PathBuf> {
    if let Some(path) = explicit {
        return checked_path(path);
    }
    let parent = executable
        .parent()
        .ok_or_else(|| invalid("executable has no directory"))?;
    match std::fs::symlink_metadata(parent.join("tsukimi.portable")) {
        Ok(metadata) => {
            if !metadata.is_file() || platform::is_link(&metadata) {
                return Err(denied("portable marker must be a regular file"));
            }
            return checked_path(&parent.join("data"));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    checked_path(&platform::default_root()?)
}

impl LocalOwner {
    pub fn acquire(root: &Path) -> io::Result<Self> {
        tokio::runtime::Handle::try_current()
            .map_err(|_| invalid("LocalOwner requires an active Tokio runtime"))?;
        let root = platform::SecureRoot::open(&checked_path(root)?, true)?;
        let lock = root.open_file("owner.lock", true)?;
        fs2::FileExt::try_lock_exclusive(&lock).map_err(|error| {
            if error.kind() == io::ErrorKind::WouldBlock || error.raw_os_error() == Some(33) {
                io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "data directory already has an owner",
                )
            } else {
                error
            }
        })?;
        let listener = platform::Listener::bind(&root, &random_hex(16)?)?;
        let discovery = Discovery {
            version: 1,
            server_pid: std::process::id(),
            owner_generation: random_hex(16)?,
            endpoint: listener.endpoint().to_owned(),
            token: random_hex(32)?,
        };
        let payload = serde_json::to_vec(&discovery).map_err(io::Error::other)?;
        root.write_atomic(DISCOVERY, &payload)?;
        Ok(Self {
            root,
            _lock: lock,
            discovery,
            listener,
        })
    }

    pub fn root(&self) -> &Path {
        self.root.path()
    }

    pub fn tls_material(&self) -> io::Result<(Vec<u8>, Vec<u8>)> {
        let read = |name| {
            const LIMIT: u64 = 64 * 1024;
            let mut bytes = Vec::new();
            self.root
                .open_file(name, false)?
                .take(LIMIT + 1)
                .read_to_end(&mut bytes)?;
            if bytes.is_empty() || bytes.len() as u64 > LIMIT {
                return Err(invalid("TLS material size is outside the permitted bounds"));
            }
            Ok(bytes)
        };
        Ok((read("tls-chain.pem")?, read("tls-key.pem")?))
    }

    pub fn secret(&self) -> &str {
        &self.discovery.token
    }

    pub fn write_shutdown_receipt(&self, error_code: Option<&str>) -> io::Result<()> {
        if error_code.is_some_and(|code| !valid_shutdown_error(code)) {
            return Err(invalid("shutdown error must be a bounded public code"));
        }
        let receipt = OwnerShutdownReceipt {
            server_pid: self.discovery.server_pid,
            owner_generation: self.discovery.owner_generation.clone(),
            status: if error_code.is_some() {
                OwnerShutdownStatus::Failed
            } else {
                OwnerShutdownStatus::Succeeded
            },
            error_code: error_code.map(str::to_owned),
        };
        self.root.write_atomic(
            SHUTDOWN_RECEIPT,
            &serde_json::to_vec(&receipt).map_err(io::Error::other)?,
        )
    }

    pub fn write_bootstrap(&self, value: &str) -> io::Result<()> {
        if value.is_empty() || value.len() > 4096 || constant_equal(value, self.secret()) {
            return Err(invalid(
                "bootstrap secret must be distinct and within its size limit",
            ));
        }
        self.root.write_atomic(BOOTSTRAP, value.as_bytes())
    }

    pub fn clear_bootstrap(&self) -> io::Result<()> {
        self.root.remove_file(BOOTSTRAP)
    }

    pub fn admin_password_hash(&self) -> io::Result<Option<String>> {
        let file = match self.root.open_file("admin.phc", false) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut bytes = Vec::new();
        file.take(513).read_to_end(&mut bytes)?;
        let phc = String::from_utf8(bytes).map_err(|_| invalid("invalid stored password hash"))?;
        validate_phc(&phc)?;
        Ok(Some(phc))
    }

    pub fn install_admin_password_hash(&self, phc: &str) -> io::Result<()> {
        validate_phc(phc)?;
        if self.admin_password_hash()?.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "administrator already initialized",
            ));
        }
        self.root.write_atomic("admin.phc", phc.as_bytes())
    }

    pub async fn serve<F, Fut>(&self, handler: F) -> io::Result<()>
    where
        F: Fn(LocalRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = LocalResponse> + Send + 'static,
    {
        self.serve_until(handler, std::future::pending::<()>())
            .await
    }

    pub async fn serve_until<F, Fut, Stop>(&self, handler: F, stopping: Stop) -> io::Result<()>
    where
        F: Fn(LocalRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = LocalResponse> + Send + 'static,
        Stop: Future<Output = ()>,
    {
        let handler = Arc::new(handler);
        let permits = Arc::new(Semaphore::new(32));
        let mut clients = JoinSet::new();
        tokio::pin!(stopping);
        loop {
            while clients.try_join_next().is_some() {}
            let accept = async {
                let permit = permits
                    .clone()
                    .acquire_owned()
                    .await
                    .map_err(io::Error::other)?;
                let stream = self.listener.accept().await?;
                Ok::<_, io::Error>((permit, stream))
            };
            let (permit, stream) = tokio::select! {
                biased;
                () = &mut stopping => break,
                accepted = accept => accepted?,
            };
            let token = self.discovery.token.clone();
            let handler = handler.clone();
            clients.spawn(async move {
                let _permit = permit;
                let _result = handle_client(stream, &token, handler).await;
            });
        }
        while clients.join_next().await.is_some() {}
        Ok(())
    }
}

impl Drop for LocalOwner {
    fn drop(&mut self) {
        let _ = self.root.remove_file(DISCOVERY);
    }
}

fn constant_equal(left: &str, right: &str) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.as_bytes()
        .iter()
        .zip(right.as_bytes())
        .fold(0u8, |difference, (left, right)| difference | (left ^ right))
        == 0
}

fn validate_phc(phc: &str) -> io::Result<()> {
    let parts: Vec<&str> = phc.split('$').collect();
    let valid = phc.len() <= 512
        && phc.is_ascii()
        && parts.len() == 6
        && parts[..3] == ["", "argon2id", "v=19"]
        && parts[3].split(',').count() == 3
        && parts[3]
            .split(',')
            .zip(["m=", "t=", "p="])
            .all(|(value, prefix)| {
                value
                    .strip_prefix(prefix)
                    .is_some_and(|number| number.parse::<u32>().is_ok_and(|value| value > 0))
            })
        && parts[4..].iter().all(|part| {
            part.len() >= 8
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/'))
        });
    if valid {
        Ok(())
    } else {
        Err(invalid("expected a bounded Argon2id PHC password hash"))
    }
}

fn error_response(status: u16, code: &str) -> LocalResponse {
    static NEXT_ERROR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let request_id = random_hex(16).unwrap_or_else(|_| {
        format!(
            "local-{}-{}",
            std::process::id(),
            NEXT_ERROR.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        )
    });
    LocalResponse {
        status,
        body: json!({"code": code, "message": "Local transport rejected the request",
            "detail": {}, "retryable": false, "suggestedActions": [], "requestId": request_id}),
    }
}

fn valid_request(request: &LocalRequest) -> bool {
    let route = request
        .path
        .split_once('?')
        .map_or(request.path.as_str(), |(route, _)| route);
    matches!(
        request.method.as_str(),
        "GET" | "POST" | "PUT" | "PATCH" | "DELETE"
    ) && request.path.starts_with("/api/v1/")
        && route["/api/v1/".len()..]
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'/'))
        && request.path.len() <= 8192
        && !request
            .path
            .chars()
            .any(|character| character.is_control() || matches!(character, '\\' | '#'))
        && request.idempotency_key.as_ref().is_none_or(|key| {
            !key.is_empty()
                && key.len() <= 200
                && key.bytes().all(|byte| (33..=126).contains(&byte))
        })
}

async fn handle_client<S, F, Fut>(mut stream: S, token: &str, handler: Arc<F>) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
    F: Fn(LocalRequest) -> Fut,
    Fut: Future<Output = LocalResponse>,
{
    let envelope: Envelope = match timeout(DEADLINE, read_frame(&mut stream))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "IPC request read timed out"))?
    {
        Ok(envelope) => envelope,
        Err(error) => {
            let _ = timeout(
                DEADLINE,
                write_frame(&mut stream, &error_response(400, "INVALID_FRAME")),
            )
            .await;
            return Err(error);
        }
    };
    let response = if envelope.version != 1 {
        error_response(400, "PROTOCOL_VERSION_UNSUPPORTED")
    } else if !constant_equal(&envelope.token, token) {
        error_response(401, "UNAUTHENTICATED")
    } else if !valid_request(&envelope.request) {
        error_response(400, "INVALID_REQUEST")
    } else {
        handler(envelope.request).await
    };
    timeout(DEADLINE, async {
        write_frame(&mut stream, &response).await?;
        stream.shutdown().await
    })
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "IPC response write timed out"))?
}

async fn read_frame<S: AsyncRead + Unpin, T: DeserializeOwned>(stream: &mut S) -> io::Result<T> {
    let length = stream.read_u32().await? as usize;
    if length == 0 || length > LIMIT {
        return Err(invalid("IPC frame size exceeded"));
    }
    let mut bytes = vec![0u8; length];
    stream.read_exact(&mut bytes).await?;
    serde_json::from_slice(&bytes).map_err(|_| invalid("invalid IPC frame"))
}

async fn write_frame<S: AsyncWrite + Unpin, T: Serialize>(
    stream: &mut S,
    value: &T,
) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    if bytes.len() > LIMIT {
        return Err(invalid("IPC response size exceeded"));
    }
    stream.write_u32(bytes.len() as u32).await?;
    stream.write_all(&bytes).await?;
    stream.flush().await
}

fn discover(root: &platform::SecureRoot) -> io::Result<Discovery> {
    let file = root.open_file(DISCOVERY, false)?;
    let mut bytes = Vec::new();
    file.take(8193).read_to_end(&mut bytes)?;
    if bytes.len() > 8192 {
        return Err(invalid("discovery record too large"));
    }
    let discovery: Discovery =
        serde_json::from_slice(&bytes).map_err(|_| invalid("invalid discovery record"))?;
    if discovery.version != 1
        || discovery.server_pid == 0
        || (!discovery.owner_generation.is_empty()
            && !valid_owner_generation(&discovery.owner_generation))
        || discovery.token.len() != 64
        || !discovery.token.bytes().all(|byte| byte.is_ascii_hexdigit())
        || !platform::valid_endpoint(root, &discovery.endpoint)
    {
        return Err(invalid("invalid discovery identity or protocol"));
    }
    Ok(discovery)
}

fn valid_owner_generation(generation: &str) -> bool {
    generation.len() == 32
        && generation
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn valid_shutdown_error(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 128
        && code
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

fn discovery_identity(discovery: &Discovery) -> io::Result<OwnerIdentity> {
    if !valid_owner_generation(&discovery.owner_generation) {
        return Err(denied(
            "owner does not support generation-bound shutdown receipts",
        ));
    }
    Ok(OwnerIdentity {
        server_pid: discovery.server_pid,
        owner_generation: discovery.owner_generation.clone(),
    })
}

pub fn owner_identity(root: &Path) -> io::Result<OwnerIdentity> {
    let root = platform::SecureRoot::open(&checked_path(root)?, false)?;
    discovery_identity(&discover(&root)?)
}

pub fn read_shutdown_receipt(
    root: &Path,
    expected: &OwnerIdentity,
) -> io::Result<OwnerShutdownReceipt> {
    if expected.server_pid == 0 || !valid_owner_generation(&expected.owner_generation) {
        return Err(invalid("invalid expected owner identity"));
    }
    let root = platform::SecureRoot::open(&checked_path(root)?, false)?;
    let mut bytes = Vec::new();
    root.open_file(SHUTDOWN_RECEIPT, false)?
        .take(2049)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 2048 {
        return Err(invalid("owner shutdown receipt exceeds its size bound"));
    }
    let receipt: OwnerShutdownReceipt =
        serde_json::from_slice(&bytes).map_err(|_| invalid("invalid owner shutdown receipt"))?;
    if receipt.server_pid != expected.server_pid
        || receipt.owner_generation != expected.owner_generation
    {
        return Err(denied(
            "shutdown receipt belongs to a different owner generation",
        ));
    }
    match (&receipt.status, receipt.error_code.as_deref()) {
        (OwnerShutdownStatus::Succeeded, None) => {}
        (OwnerShutdownStatus::Failed, Some(code)) if valid_shutdown_error(code) => {}
        _ => return Err(invalid("inconsistent owner shutdown outcome")),
    }
    Ok(receipt)
}

pub async fn request(root: &Path, request: LocalRequest) -> io::Result<LocalResponse> {
    request_checked(root, None, request).await
}

pub async fn request_for_owner(
    root: &Path,
    expected: &OwnerIdentity,
    request: LocalRequest,
) -> io::Result<LocalResponse> {
    request_checked(root, Some(expected), request).await
}

async fn request_checked(
    root: &Path,
    expected: Option<&OwnerIdentity>,
    request: LocalRequest,
) -> io::Result<LocalResponse> {
    if !valid_request(&request) {
        return Err(invalid("invalid local request"));
    }
    let root = platform::SecureRoot::open(&checked_path(root)?, false)?;
    let discovery = discover(&root)?;
    if let Some(expected) = expected
        && discovery_identity(&discovery)? != *expected
    {
        return Err(denied("local owner generation changed before the request"));
    }
    timeout(DEADLINE, async {
        let mut stream = platform::connect(&discovery.endpoint, discovery.server_pid).await?;
        write_frame(
            &mut stream,
            &Envelope {
                version: 1,
                token: discovery.token,
                request,
            },
        )
        .await?;
        read_frame(&mut stream).await
    })
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "local API timed out"))?
}

fn health() -> LocalRequest {
    LocalRequest {
        method: "GET".into(),
        path: "/api/v1/health".into(),
        body: None,
        idempotency_key: None,
    }
}

pub async fn ensure_daemon(root: &Path) -> io::Result<()> {
    match request(root, health()).await {
        Ok(response) if response.status == 200 => return Ok(()),
        Ok(_) => return Err(denied("existing daemon rejected the health request")),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound
                    | io::ErrorKind::ConnectionRefused
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::ConnectionReset
            ) => {}
        Err(error) => return Err(error),
    }
    let executable = env::current_exe()?;
    let sibling = executable
        .parent()
        .ok_or_else(|| invalid("executable has no directory"))?
        .join(if cfg!(windows) {
            "tsukimi-daemon.exe"
        } else {
            "tsukimi-daemon"
        });
    let metadata = std::fs::symlink_metadata(&sibling)?;
    if !metadata.is_file() || platform::is_link(&metadata) {
        return Err(denied("daemon must be a regular sibling executable"));
    }
    let mut command = Command::new(sibling);
    command
        .arg("--data-dir")
        .arg(checked_path(root)?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    platform::detach(&mut command);
    let mut child = command.spawn()?;
    let result = timeout(Duration::from_secs(15), async {
        loop {
            let _ = child.try_wait()?;
            match request(root, health()).await {
                Ok(response) if response.status == 200 => return Ok(()),
                Ok(_) => return Err(denied("daemon did not authorize the health request")),
                Err(error) if error.kind() == io::ErrorKind::PermissionDenied => return Err(error),
                _ => sleep(Duration::from_millis(80)).await,
            }
        }
    })
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "daemon bootstrap timed out"));
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    result?
}

#[cfg(test)]
mod tests;
