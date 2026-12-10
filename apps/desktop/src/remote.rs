use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{self, Read},
    path::Path,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use reqwest::{
    Certificate, Client, Method, StatusCode, Url,
    header::{self, HeaderMap, HeaderValue},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

const HOST_HEADER: &str = "x-tsukimi-host-id";
const PROTOCOL_HEADER: &str = "x-tsukimi-protocol";
const HOST_PATH: &str = "/api/v1/remote/host";
const RESPONSE_LIMIT: usize = 1024 * 1024;
const CA_LIMIT: u64 = 64 * 1024;
const MAX_CURSOR: u64 = 9_007_199_254_740_991;

#[derive(Default)]
pub(crate) struct RemoteHostConfigs(BTreeMap<String, PendingHost>);

#[derive(Default)]
struct PendingHost {
    origin: Option<String>,
    ca: Option<String>,
    identity: Option<String>,
}

pub(crate) struct RemoteHosts {
    hosts: BTreeMap<String, Host>,
    identities: Mutex<BTreeMap<String, String>>,
}

struct Host {
    origin: Url,
    http: Client,
    state: tokio::sync::Mutex<HostState>,
}

#[derive(Default)]
struct HostState {
    identity: Option<String>,
    session: Option<Session>,
    cursor: Option<u64>,
    status: ConnectionStatus,
}

#[derive(Clone, Copy, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum ConnectionStatus {
    #[default]
    Disconnected,
    Connected,
    Offline,
    AuthenticationRequired,
    IdentityMismatch,
    IncompatibleProtocol,
    ResyncRequired,
    Busy,
}

struct Session {
    cookie: HeaderValue,
    csrf: HeaderValue,
    expires_at: u64,
    role: Role,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Login {
    #[serde(skip_serializing_if = "Option::is_none")]
    username: Option<String>,
    password: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    read_only: Option<bool>,
}

#[derive(Deserialize)]
#[serde(
    deny_unknown_fields,
    tag = "operation",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum RemoteAction {
    List {},
    Probe {
        host: String,
    },
    Login {
        host: String,
        credentials: Login,
    },
    Host {
        host: String,
    },
    Snapshot {
        host: String,
    },
    Events {
        host: String,
        host_id: String,
        after: u64,
        limit: u8,
    },
    Logout {
        host: String,
    },
    Disconnect {
        host: String,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RemoteError {
    code: &'static str,
    status: Option<u16>,
    retryable: bool,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Role {
    Admin,
    Operator,
    Viewer,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct IssuedSession {
    csrf_token: String,
    expires_at: u64,
    role: Role,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct HostInfo {
    host_id: String,
    protocol_version: u64,
    version: String,
    role: Role,
    capabilities: Vec<Capability>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Capability {
    id: String,
    status: CapabilityStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum CapabilityStatus {
    Available,
    Unsupported,
    Blocked,
    Planned,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Snapshot {
    host_id: String,
    items: Vec<Instance>,
    cursor: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Instance {
    id: String,
    index: u64,
    name: String,
    framework: String,
    desired_state: String,
    observed_state: String,
    bridge_connectivity: String,
    created_at: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Events {
    host_id: String,
    items: Vec<Event>,
    cursor: u64,
    has_more: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Event {
    seq: u64,
    timestamp: u64,
    host_id: String,
    instance_id: String,
    task_id: Option<()>,
    #[serde(rename = "type")]
    kind: String,
    data: Empty,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

struct Reply {
    status: StatusCode,
    identity: String,
    cookie: Option<HeaderValue>,
    body: Vec<u8>,
}

impl RemoteHostConfigs {
    pub(crate) fn add(&mut self, flag: &str, value: &str) -> io::Result<()> {
        let (name, value) = value.split_once('=').ok_or_else(bad_config)?;
        if !identifier(name, 48) || value.is_empty() {
            return Err(bad_config());
        }
        if self.0.len() >= 16 && !self.0.contains_key(name) {
            return Err(bad_config());
        }
        let entry = self.0.entry(name.to_owned()).or_default();
        let target = match flag {
            "--remote-host" => &mut entry.origin,
            "--remote-host-ca" => &mut entry.ca,
            "--remote-host-id" if hex_id(value, 32) => &mut entry.identity,
            _ => return Err(bad_config()),
        };
        if target.is_some() {
            return Err(bad_config());
        }
        *target = Some(value.to_owned());
        Ok(())
    }

    pub(crate) fn build(self) -> io::Result<RemoteHosts> {
        let mut hosts = BTreeMap::new();
        let mut origins = BTreeSet::new();
        let mut identities = BTreeMap::new();
        for (name, pending) in self.0 {
            let origin = exact_origin(&pending.origin.ok_or_else(bad_config)?)?;
            if !origins.insert(origin.origin().ascii_serialization()) {
                return Err(bad_config());
            }
            if let Some(identity) = &pending.identity
                && identities.insert(identity.clone(), name.clone()).is_some()
            {
                return Err(bad_config());
            }
            let mut builder = Client::builder()
                .https_only(true)
                .http1_only()
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .no_proxy()
                .connect_timeout(Duration::from_secs(4))
                .timeout(Duration::from_secs(12))
                .pool_max_idle_per_host(1);
            if let Some(path) = pending.ca {
                let certificate = read_ca(Path::new(&path))?;
                builder = builder
                    .tls_built_in_root_certs(false)
                    .add_root_certificate(certificate);
            }
            hosts.insert(
                name,
                Host {
                    origin,
                    http: builder.build().map_err(|_| bad_config())?,
                    state: tokio::sync::Mutex::new(HostState {
                        identity: pending.identity,
                        ..HostState::default()
                    }),
                },
            );
        }
        Ok(RemoteHosts {
            hosts,
            identities: Mutex::new(identities),
        })
    }
}

fn bad_config() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "invalid reviewed remote host configuration",
    )
}

fn exact_origin(value: &str) -> io::Result<Url> {
    let trimmed = value.strip_suffix('/').unwrap_or(value);
    if !(9..=512).contains(&trimmed.len())
        || !trimmed.strip_prefix("https://").is_some_and(|authority| {
            !authority.is_empty()
                && authority
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b".-:[]".contains(&byte))
        })
    {
        return Err(bad_config());
    }
    let url = Url::parse(trimmed).map_err(|_| bad_config())?;
    if url.origin().ascii_serialization() != trimmed
        || url.port() == Some(0)
        || url.host_str().is_none_or(|host| host.ends_with('.'))
    {
        return Err(bad_config());
    }
    Ok(url)
}

fn read_ca(path: &Path) -> io::Result<Certificate> {
    if !path.is_absolute()
        || !path
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.is_file())
    {
        return Err(bad_config());
    }
    let file = File::open(path).map_err(|_| bad_config())?;
    let metadata = file.metadata().map_err(|_| bad_config())?;
    if !metadata.is_file() || metadata.len() > CA_LIMIT {
        return Err(bad_config());
    }
    let mut bytes = Vec::new();
    file.take(CA_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| bad_config())?;
    if bytes.len() as u64 > CA_LIMIT {
        return Err(bad_config());
    }
    let mut certificates = Certificate::from_pem_bundle(&bytes).map_err(|_| bad_config())?;
    if certificates.len() != 1 {
        return Err(bad_config());
    }
    certificates.pop().ok_or_else(bad_config)
}

fn identifier(value: &str, limit: usize) -> bool {
    !value.is_empty()
        && value.len() <= limit
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_".contains(&byte))
}

fn hex_id(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn printable(value: &str, limit: usize) -> bool {
    !value.is_empty() && value.len() <= limit && !value.chars().any(char::is_control)
}

fn epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

impl RemoteError {
    const fn new(code: &'static str, retryable: bool) -> Self {
        Self {
            code,
            status: None,
            retryable,
        }
    }

    const fn invalid_response() -> Self {
        Self::new("REMOTE_INVALID_RESPONSE", false)
    }

    const fn identity() -> Self {
        Self::new("REMOTE_HOST_MISMATCH", false)
    }

    const fn resync() -> Self {
        Self::new("REMOTE_RESYNC_REQUIRED", true)
    }

    fn network(error: reqwest::Error) -> Self {
        Self::new(
            if error.is_timeout() {
                "REMOTE_TIMEOUT"
            } else {
                "REMOTE_CONNECTION_FAILED"
            },
            true,
        )
    }
}

impl Login {
    fn check(&self) -> Result<(), RemoteError> {
        if self.password.is_empty()
            || self.password.len() > 1024
            || self
                .username
                .as_ref()
                .is_some_and(|name| !identifier(name, 48))
        {
            return Err(RemoteError::new("REMOTE_INVALID_CREDENTIAL_INPUT", false));
        }
        Ok(())
    }
}

impl HostState {
    fn session(&self) -> Result<&Session, RemoteError> {
        self.session
            .as_ref()
            .filter(|session| session.expires_at > epoch())
            .ok_or_else(|| RemoteError::new("REMOTE_AUTHENTICATION_REQUIRED", false))
    }

    fn clear(&mut self, status: ConnectionStatus) {
        self.session = None;
        self.cursor = None;
        self.status = status;
    }

    fn failed(&mut self, error: RemoteError) {
        match error.code {
            "REMOTE_AUTHENTICATION_REQUIRED" => {
                self.clear(ConnectionStatus::AuthenticationRequired)
            }
            "REMOTE_HOST_MISMATCH" => self.clear(ConnectionStatus::IdentityMismatch),
            "REMOTE_INCOMPATIBLE_PROTOCOL" => self.clear(ConnectionStatus::IncompatibleProtocol),
            "REMOTE_INVALID_RESPONSE" | "REMOTE_REDIRECT_DENIED" => {
                self.clear(ConnectionStatus::Disconnected)
            }
            "REMOTE_CONNECTION_FAILED" | "REMOTE_TIMEOUT" => {
                self.status = ConnectionStatus::Offline
            }
            "REMOTE_RESYNC_REQUIRED" => {
                self.cursor = None;
                self.status = ConnectionStatus::ResyncRequired;
            }
            _ => {}
        }
    }
}

impl Reply {
    fn success(&self) -> Result<(), RemoteError> {
        let status = self.status.as_u16();
        let (code, retryable) = match status {
            200 => return Ok(()),
            401 => ("REMOTE_AUTHENTICATION_REQUIRED", false),
            403 => ("REMOTE_PERMISSION_DENIED", false),
            409 => match serde_json::from_slice::<Value>(&self.body)
                .ok()
                .as_ref()
                .and_then(|value| value["code"].as_str())
            {
                Some("RESYNC_REQUIRED") => ("REMOTE_RESYNC_REQUIRED", true),
                Some("REMOTE_HOST_MISMATCH") => ("REMOTE_HOST_MISMATCH", false),
                _ => ("REMOTE_HTTP_FAILED", false),
            },
            426 => ("REMOTE_INCOMPATIBLE_PROTOCOL", false),
            429 => ("REMOTE_RATE_LIMITED", true),
            500..=599 => ("REMOTE_HTTP_FAILED", true),
            _ => ("REMOTE_HTTP_FAILED", false),
        };
        Err(RemoteError {
            code,
            status: Some(status),
            retryable,
        })
    }

    fn json<Payload: DeserializeOwned>(&self) -> Result<Payload, RemoteError> {
        self.success()?;
        serde_json::from_slice(&self.body).map_err(|_| RemoteError::invalid_response())
    }
}

fn one_header<'headers>(
    headers: &'headers HeaderMap,
    name: &str,
) -> Result<Option<&'headers HeaderValue>, RemoteError> {
    let values = headers.get_all(name);
    let mut iter = values.iter();
    let first = iter.next();
    if iter.next().is_some() {
        return Err(RemoteError::invalid_response());
    }
    Ok(first)
}

fn sensitive_header(value: &str) -> Result<HeaderValue, RemoteError> {
    let mut value = HeaderValue::from_str(value).map_err(|_| RemoteError::invalid_response())?;
    value.set_sensitive(true);
    Ok(value)
}

fn session_cookie(reply: &Reply) -> Result<HeaderValue, RemoteError> {
    let raw = reply
        .cookie
        .as_ref()
        .and_then(|cookie| cookie.to_str().ok())
        .ok_or_else(RemoteError::invalid_response)?;
    let expected = format!("__Host-tsukimi_{}=", reply.identity);
    let mut parts = raw.split(';').map(str::trim);
    let pair = parts
        .next()
        .filter(|pair| {
            pair.strip_prefix(&expected)
                .is_some_and(|token| hex_id(token, 64))
        })
        .ok_or_else(RemoteError::invalid_response)?;
    let mut names = BTreeSet::new();
    for part in parts {
        let (key, value) = part
            .split_once('=')
            .map_or((part, None), |(key, value)| (key, Some(value)));
        let normalized = key.to_ascii_lowercase();
        if !matches!(
            (normalized.as_str(), value),
            ("secure" | "httponly", None) | ("path", Some("/")) | ("samesite", Some("Strict"))
        ) && !(normalized == "max-age"
            && value.is_some_and(|value| value.parse::<u64>().is_ok_and(|age| age > 0)))
        {
            return Err(RemoteError::invalid_response());
        }
        if !names.insert(normalized) {
            return Err(RemoteError::invalid_response());
        }
    }
    if !["secure", "httponly", "path", "samesite"]
        .into_iter()
        .all(|name| names.contains(name))
    {
        return Err(RemoteError::invalid_response());
    }
    sensitive_header(pair)
}

impl Host {
    async fn preflight(&self, identity: Option<&str>) -> Result<String, RemoteError> {
        let reply = self
            .send(Method::GET, HOST_PATH, identity, None, None::<&()>)
            .await?;
        if reply.status != StatusCode::UNAUTHORIZED {
            reply.success()?;
            return Err(RemoteError::invalid_response());
        }
        Ok(reply.identity)
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        host_id: Option<&str>,
        session: Option<&Session>,
        body: Option<&impl Serialize>,
    ) -> Result<Reply, RemoteError> {
        let target = self
            .origin
            .join(path)
            .map_err(|_| RemoteError::invalid_response())?;
        if target.origin() != self.origin.origin() {
            return Err(RemoteError::identity());
        }
        let write = method != Method::GET;
        let mut request = self
            .http
            .request(method, target)
            .header(header::ACCEPT, "application/json")
            .header(header::ORIGIN, self.origin.origin().ascii_serialization())
            .header(PROTOCOL_HEADER, "1");
        if let Some(host_id) = host_id {
            request = request.header(HOST_HEADER, host_id);
        }
        if let Some(session) = session {
            request = request.header(header::COOKIE, session.cookie.clone());
            if write {
                request = request.header("x-csrf-token", session.csrf.clone());
            }
        }
        if let Some(body) = body {
            request = request.json(body);
        }
        let mut response = request.send().await.map_err(RemoteError::network)?;
        let status = response.status();
        if status.is_redirection() {
            return Err(RemoteError::new("REMOTE_REDIRECT_DENIED", false));
        }
        let identity = one_header(response.headers(), HOST_HEADER)?
            .and_then(|value| value.to_str().ok())
            .filter(|value| hex_id(value, 32))
            .ok_or_else(RemoteError::identity)?
            .to_owned();
        if host_id.is_some_and(|expected| expected != identity) {
            return Err(RemoteError::identity());
        }
        let content_type = one_header(response.headers(), "content-type")?
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next());
        if content_type != Some("application/json")
            || response
                .content_length()
                .is_some_and(|length| length > RESPONSE_LIMIT as u64)
        {
            return Err(RemoteError::invalid_response());
        }
        let cookie = one_header(response.headers(), "set-cookie")?
            .cloned()
            .map(|mut value| {
                value.set_sensitive(true);
                value
            });
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(RemoteError::network)? {
            if chunk.len() > RESPONSE_LIMIT - body.len() {
                return Err(RemoteError::invalid_response());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Reply {
            status,
            identity,
            cookie,
            body,
        })
    }

    async fn metadata(&self, identity: &str, session: &Session) -> Result<HostInfo, RemoteError> {
        self.preflight(Some(identity)).await?;
        let info: HostInfo = self
            .send(
                Method::GET,
                HOST_PATH,
                Some(identity),
                Some(session),
                None::<&()>,
            )
            .await?
            .json()?;
        if info.host_id != identity {
            return Err(RemoteError::identity());
        }
        if info.protocol_version != 1 {
            return Err(RemoteError::new("REMOTE_INCOMPATIBLE_PROTOCOL", false));
        }
        let mut ids = BTreeSet::new();
        if info.role != session.role
            || !printable(&info.version, 128)
            || info.capabilities.len() > 64
            || info.capabilities.iter().any(|capability| {
                !printable(&capability.id, 64)
                    || !ids.insert(&capability.id)
                    || capability
                        .reason
                        .as_ref()
                        .is_some_and(|reason| !printable(reason, 512))
            })
        {
            return Err(RemoteError::invalid_response());
        }
        Ok(info)
    }

    async fn read(&self, state: &HostState, path: &str) -> Result<Reply, RemoteError> {
        let session = state.session()?;
        let identity = state
            .identity
            .as_deref()
            .ok_or_else(RemoteError::identity)?;
        if state.status == ConnectionStatus::Offline {
            self.metadata(identity, session).await?;
        } else {
            self.preflight(Some(identity)).await?;
        }
        self.send(
            Method::GET,
            path,
            Some(identity),
            Some(session),
            None::<&()>,
        )
        .await
    }
}

impl RemoteHosts {
    fn claim_identity(&self, name: &str, identity: &str, claim: bool) -> Result<(), RemoteError> {
        let mut identities = self
            .identities
            .lock()
            .map_err(|_| RemoteError::new("REMOTE_STATE_UNAVAILABLE", false))?;
        if identities
            .get(identity)
            .is_some_and(|existing| existing != name)
        {
            return Err(RemoteError::identity());
        }
        if claim {
            identities.insert(identity.to_owned(), name.to_owned());
        }
        Ok(())
    }

    async fn preflight(
        &self,
        name: &str,
        host: &Host,
        state: &HostState,
    ) -> Result<String, RemoteError> {
        let identity = host.preflight(state.identity.as_deref()).await?;
        self.claim_identity(name, &identity, false)?;
        Ok(identity)
    }

    async fn login(
        &self,
        name: &str,
        host: &Host,
        state: &mut HostState,
        credentials: Login,
    ) -> Result<Value, RemoteError> {
        credentials.check()?;
        if state.session().is_ok() {
            return Err(RemoteError::new("REMOTE_SESSION_ACTIVE", false));
        }
        state.clear(ConnectionStatus::Disconnected);
        let preflight = self.preflight(name, host, state).await?;
        let reply = host
            .send(
                Method::POST,
                "/api/v1/auth/login",
                Some(&preflight),
                None,
                Some(&credentials),
            )
            .await?;
        let issued: IssuedSession = reply.json()?;
        if issued.expires_at <= epoch()
            || issued.expires_at > MAX_CURSOR
            || !hex_id(&issued.csrf_token, 64)
            || credentials.read_only == Some(true) && issued.role != Role::Viewer
        {
            return Err(RemoteError::invalid_response());
        }
        let session = Session {
            cookie: session_cookie(&reply)?,
            csrf: sensitive_header(&issued.csrf_token)?,
            expires_at: issued.expires_at,
            role: issued.role,
        };
        let info = host.metadata(&reply.identity, &session).await?;
        self.claim_identity(name, &reply.identity, true)?;
        state.identity = Some(reply.identity);
        state.session = Some(session);
        state.status = ConnectionStatus::Connected;
        Ok(json!(info))
    }

    async fn snapshot(host: &Host, state: &mut HostState) -> Result<Value, RemoteError> {
        let reply = host.read(state, "/api/v1/remote/snapshot").await?;
        let snapshot: Snapshot = reply.json()?;
        if snapshot.host_id != reply.identity {
            return Err(RemoteError::identity());
        }
        let mut ids = BTreeSet::new();
        if snapshot.cursor > MAX_CURSOR
            || snapshot.items.len() > 256
            || snapshot.items.iter().any(|instance| {
                !hex_id(&instance.id, 32)
                    || !ids.insert(&instance.id)
                    || instance.index > MAX_CURSOR
                    || instance.created_at > MAX_CURSOR
                    || !printable(&instance.name, 512)
                    || !printable(&instance.framework, 128)
                    || !printable(&instance.desired_state, 64)
                    || !printable(&instance.observed_state, 64)
                    || !printable(&instance.bridge_connectivity, 64)
            })
        {
            return Err(RemoteError::invalid_response());
        }
        state.cursor = Some(snapshot.cursor);
        state.status = ConnectionStatus::Connected;
        Ok(json!(snapshot))
    }

    async fn events(
        host: &Host,
        state: &mut HostState,
        host_id: &str,
        after: u64,
        limit: u8,
    ) -> Result<Value, RemoteError> {
        state.session()?;
        if state.identity.as_deref() != Some(host_id) {
            return Err(RemoteError::new("REMOTE_CURSOR_HOST_MISMATCH", false));
        }
        if after > MAX_CURSOR || !(1..=100).contains(&limit) {
            return Err(RemoteError::new("REMOTE_INVALID_CURSOR", false));
        }
        if state.cursor != Some(after) {
            return Err(RemoteError::resync());
        }
        let reply = host
            .read(
                state,
                &format!("/api/v1/remote/events?after={after}&limit={limit}"),
            )
            .await?;
        let events: Events = reply.json()?;
        if events.host_id != reply.identity
            || events
                .items
                .iter()
                .any(|event| event.host_id != reply.identity)
        {
            return Err(RemoteError::identity());
        }
        let mut last = after;
        if events.cursor < after
            || events.cursor > MAX_CURSOR
            || events.has_more && events.cursor == after
            || events.items.len() > usize::from(limit)
            || events.items.iter().any(|event| {
                let invalid = event.seq <= last
                    || event.seq > events.cursor
                    || event.timestamp > MAX_CURSOR
                    || !hex_id(&event.instance_id, 32)
                    || !printable(&event.kind, 128);
                last = event.seq;
                invalid
            })
        {
            return Err(RemoteError::invalid_response());
        }
        state.cursor = Some(events.cursor);
        state.status = ConnectionStatus::Connected;
        Ok(json!(events))
    }

    async fn logout(host: &Host, state: &mut HostState) -> Result<Value, RemoteError> {
        let session = state.session()?;
        let identity = state
            .identity
            .as_deref()
            .ok_or_else(RemoteError::identity)?;
        let reply = async {
            host.preflight(Some(identity)).await?;
            host.send(
                Method::POST,
                "/api/v1/auth/logout",
                Some(identity),
                Some(session),
                Some(&Empty {}),
            )
            .await
        }
        .await;
        state.clear(ConnectionStatus::Disconnected);
        let response: Value = reply?.json()?;
        if response != json!({"ok":true}) {
            return Err(RemoteError::invalid_response());
        }
        Ok(response)
    }

    fn list(&self) -> Value {
        let items = self.hosts.iter().map(|(name, host)| {
            let origin = host.origin.origin().ascii_serialization();
            let Ok(state) = host.state.try_lock() else {
                return json!({"name":name,"origin":origin,"hostId":null,"role":null,"status":ConnectionStatus::Busy});
            };
            json!({"name":name,"origin":origin,"hostId":state.identity,"role":state.session().ok().map(|session| session.role),"status":state.status})
        }).collect::<Vec<_>>();
        json!({"items":items})
    }

    pub(crate) async fn dispatch(&self, action: RemoteAction) -> Result<Value, RemoteError> {
        let name = match &action {
            RemoteAction::List {} => return Ok(self.list()),
            RemoteAction::Probe { host }
            | RemoteAction::Login { host, .. }
            | RemoteAction::Host { host }
            | RemoteAction::Snapshot { host }
            | RemoteAction::Events { host, .. }
            | RemoteAction::Logout { host }
            | RemoteAction::Disconnect { host } => host.clone(),
        };
        let host = self
            .hosts
            .get(&name)
            .ok_or_else(|| RemoteError::new("REMOTE_HOST_NOT_REGISTERED", false))?;
        let mut state = host
            .state
            .try_lock()
            .map_err(|_| RemoteError::new("REMOTE_HOST_BUSY", true))?;
        let result = match action {
            RemoteAction::List {} => unreachable!(),
            RemoteAction::Probe { .. } => self
                .preflight(&name, host, &state)
                .await
                .map(|identity| json!({"observedHostId":identity,"authenticated":false})),
            RemoteAction::Login { credentials, .. } => {
                self.login(&name, host, &mut state, credentials).await
            }
            RemoteAction::Host { .. } => {
                async {
                    let session = state.session()?;
                    let identity = state
                        .identity
                        .as_deref()
                        .ok_or_else(RemoteError::identity)?;
                    let info = host.metadata(identity, session).await?;
                    state.status = if state.status == ConnectionStatus::ResyncRequired {
                        ConnectionStatus::ResyncRequired
                    } else {
                        ConnectionStatus::Connected
                    };
                    Ok(json!(info))
                }
                .await
            }
            RemoteAction::Snapshot { .. } => Self::snapshot(host, &mut state).await,
            RemoteAction::Events {
                host_id,
                after,
                limit,
                ..
            } => Self::events(host, &mut state, &host_id, after, limit).await,
            RemoteAction::Logout { .. } => Self::logout(host, &mut state).await,
            RemoteAction::Disconnect { .. } => {
                state.clear(ConnectionStatus::Disconnected);
                Ok(json!({"disconnected":true,"serverRevocation":"notAttempted"}))
            }
        };
        if let Err(error) = result {
            state.failed(error);
        }
        result
    }
}

#[tauri::command]
pub(crate) async fn remote_host_request(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, RemoteHosts>,
    action: RemoteAction,
) -> Result<Value, RemoteError> {
    if window.label() != "main" {
        return Err(RemoteError::new("LOCAL_WINDOW_NOT_AUTHORIZED", false));
    }
    state.dispatch(action).await
}

#[cfg(test)]
mod tests;
