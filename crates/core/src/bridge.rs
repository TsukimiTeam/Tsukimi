use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    future::Future,
    io,
    net::{Ipv4Addr, SocketAddr},
    pin::Pin,
    sync::{Arc, Mutex, Weak},
    task::{Context, Poll},
    time::Duration,
};

use axum::{
    Router,
    extract::{
        State, WebSocketUpgrade,
        ws::{CloseFrame, Message, WebSocket},
    },
    http::{HeaderMap, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::get,
    serve::Listener,
};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::{TcpListener, TcpStream},
    sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot, watch},
    task::JoinHandle,
    time::{Instant, Sleep, interval, sleep, timeout},
};

use crate::{CoreError, Result, hex, identifier, now};

pub const MAX_MESSAGE_BYTES: usize = 65_536;
const MAX_SEQUENCE: u64 = 9_007_199_254_740_991;
const HEARTBEAT_MS: u64 = 5_000;
const AUTH_TIMEOUT: Duration = Duration::from_secs(3);
const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(5);
const SNAPSHOT_FRESHNESS: Duration = Duration::from_secs(10);
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(15);
const WRITE_TIMEOUT: Duration = Duration::from_secs(1);
const MAX_HISTORY: usize = 256;
const ACTIVE_RESERVATIONS: usize = 24;
const RETAINED_RESERVATIONS: usize = 128;
const REVOKED_HISTORY_WINDOW: Duration = Duration::from_secs(5);
const INITIAL_CONNECT_WINDOW: Duration = Duration::from_secs(30);
const MAX_LOGIN_CHALLENGE_MS: u32 = 60_000;
const GUOBA_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Bridge {
    shared: Arc<Shared>,
    serving: Mutex<Option<JoinHandle<io::Result<()>>>>,
}

struct Shared {
    host: String,
    stopping: watch::Sender<bool>,
    entries: Mutex<HashMap<String, Entry>>,
}

struct Entry {
    generation: String,
    secret: [u8; 32],
    stopped: watch::Sender<bool>,
    connection: Option<String>,
    status: BridgeStatus,
    history: VecDeque<BridgeNotice>,
    accounts_since: BTreeMap<(String, String), i64>,
    sequence_floor: Option<u64>,
    reserved_at: Instant,
    revoked_at: Option<Instant>,
    login_grant: Option<LoginGrant>,
    guoba_tx: Option<mpsc::Sender<GuobaCommand>>,
    guoba_slot: Arc<Semaphore>,
}

pub struct BridgeLaunch {
    pub url: String,
    pub token: String,
    pub instance_id: String,
    pub session_id: String,
    generation: String,
    shared: Weak<Shared>,
}

struct LoginGrant {
    id: String,
    adapter: String,
    account_id: String,
    deadline: Instant,
    notice: Option<(LoginChallenge, Instant)>,
}

pub struct ChallengeRecipient {
    bridge: Weak<Shared>,
    instance_id: String,
    generation: String,
    grant_id: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginChallenge {
    pub kind: LoginChallengeKind,
    pub adapter: String,
    pub account_id: String,
    pub expires_at: i64,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LoginChallengeKind {
    QrCode,
    SliderVerification,
    DeviceVerification,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeStatus {
    pub state: BridgeState,
    pub session_id: String,
    pub runtime_id: Option<String>,
    pub connected_at: Option<i64>,
    pub last_seen_at: Option<i64>,
    pub last_snapshot_at: Option<i64>,
    pub seq: Option<u64>,
    pub revision: u64,
    pub fresh: bool,
    pub reason: Option<String>,
    pub capabilities: Vec<String>,
    pub snapshot: Option<RuntimeSnapshot>,
    pub accounts_observed_since: Vec<AccountObservation>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BridgeState {
    Connecting,
    Ready,
    Stale,
    Revoked,
    Incompatible,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountObservation {
    pub adapter: String,
    pub account_id: String,
    pub observed_since: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeNotice {
    pub revision: u64,
    pub timestamp: i64,
    pub session_id: String,
    pub runtime_id: Option<String>,
    pub kind: String,
    pub seq: Option<u64>,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeSnapshot {
    pub ready: Option<bool>,
    pub plugins: Vec<PluginSnapshot>,
    pub redis: ConnectionState,
    pub metrics: Option<RuntimeMetrics>,
    pub accounts: Vec<AccountSnapshot>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginSnapshot {
    pub name: String,
    pub status: PluginState,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginState {
    Loaded,
    Failed,
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Connected,
    Disconnected,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeMetrics {
    pub uptime_seconds: f64,
    pub rss_bytes: u64,
    pub heap_used_bytes: u64,
    pub heap_total_bytes: u64,
    pub cpu_user_micros: u64,
    pub cpu_system_micros: u64,
    pub event_loop_delay_ms: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccountSnapshot {
    pub adapter: String,
    pub account_id: String,
    pub state: AccountState,
    pub nickname: Option<String>,
    pub avatar_url: Option<String>,
    pub online_since: Option<i64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountState {
    Online,
    Offline,
    Connecting,
    Unknown,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum ClientMessage {
    #[serde(rename_all = "camelCase")]
    Hello {
        protocol_version: u32,
        instance_id: String,
        session_id: String,
        runtime_id: String,
        challenge: String,
        client_nonce: Option<String>,
        proof: String,
        capabilities: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    Response {
        request_id: String,
        seq: u64,
        snapshot: RuntimeSnapshot,
    },
    Snapshot {
        seq: u64,
        snapshot: RuntimeSnapshot,
    },
    Event {
        seq: u64,
        event: Intent,
        source: IntentSource,
    },
    #[serde(rename_all = "camelCase")]
    LoginChallenge {
        seq: u64,
        challenge_kind: LoginChallengeKind,
        adapter: String,
        account_id: String,
        expires_in_ms: u32,
    },
    #[serde(rename_all = "camelCase")]
    GuobaResponse {
        request_id: String,
        method: GuobaMethod,
        ok: bool,
        result: Option<Value>,
        error: Option<GuobaFailure>,
    },
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GuobaMethod {
    Schema,
    Read,
    Validate,
    Resolve,
    Save,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuobaFailure {
    code: String,
}

struct GuobaCommand {
    request_id: String,
    method: GuobaMethod,
    plugin_id: String,
    sha256: String,
    params: Value,
    reply: oneshot::Sender<Result<Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Intent {
    RestartIntent,
    ShutdownIntent,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum IntentSource {
    Framework,
}

struct Authenticated {
    instance_id: String,
    generation: String,
    connection_id: String,
    stopped: watch::Receiver<bool>,
    server_proof: String,
    guoba_rx: mpsc::Receiver<GuobaCommand>,
}

impl Bridge {
    pub async fn start() -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let host = listener.local_addr()?.to_string();
        let shared = Arc::new(Shared {
            host,
            stopping: watch::channel(false).0,
            entries: Mutex::new(HashMap::new()),
        });
        let router = Router::new()
            .route("/bridge", get(upgrade))
            .fallback(reject_http)
            .with_state(shared.clone());
        let mut stopping = shared.stopping.subscribe();
        let serving = tokio::spawn(async move {
            axum::serve(BoundedListener::new(listener), router)
                .with_graceful_shutdown(async move {
                    if !*stopping.borrow_and_update() {
                        let _ = stopping.changed().await;
                    }
                })
                .await
        });
        Ok(Self {
            shared,
            serving: Mutex::new(Some(serving)),
        })
    }

    pub fn reserve(&self, instance_id: &str, session_id: &str) -> Result<BridgeLaunch> {
        if !valid_hex(instance_id, 32) || !valid_hex(session_id, 32) {
            return Err(CoreError::invalid(
                "Bridge identities must be 128-bit lowercase hex",
            ));
        }
        let mut entries = self
            .shared
            .entries
            .lock()
            .map_err(|_| CoreError::internal())?;
        if *self.shared.stopping.borrow() {
            return Err(CoreError::new(
                "BRIDGE_UNAVAILABLE",
                "The Bridge endpoint is stopping",
                503,
            ));
        }
        let replacing_active = entries
            .get(instance_id)
            .is_some_and(|entry| entry.revoked_at.is_none());
        if !replacing_active
            && entries
                .values()
                .filter(|entry| entry.revoked_at.is_none())
                .count()
                >= ACTIVE_RESERVATIONS
        {
            return Err(CoreError::new(
                "BRIDGE_LIMIT",
                "The active Bridge reservation limit was reached",
                429,
            ));
        }
        if entries.len() >= RETAINED_RESERVATIONS && !entries.contains_key(instance_id) {
            let expired = entries
                .iter()
                .filter_map(|(id, entry)| {
                    entry
                        .revoked_at
                        .filter(|revoked| revoked.elapsed() >= REVOKED_HISTORY_WINDOW)
                        .map(|revoked| (id, revoked))
                })
                .min_by_key(|(_, revoked)| *revoked)
                .map(|(id, _)| id.clone());
            let Some(expired) = expired else {
                return Err(CoreError::new(
                    "BRIDGE_LIMIT",
                    "The Bridge history retention window is full",
                    429,
                ));
            };
            entries.remove(&expired);
        }
        let generation = identifier();
        let mut secret = [0_u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut secret);
        let token = hex(&secret);
        let old = entries.remove(instance_id);
        let revision = old.as_ref().map_or(0, |entry| entry.status.revision);
        let history = old.map_or_else(VecDeque::new, |entry| {
            entry.stopped.send_replace(true);
            entry.history
        });
        let mut entry = Entry {
            generation: generation.clone(),
            secret,
            stopped: watch::channel(false).0,
            connection: None,
            status: BridgeStatus {
                state: BridgeState::Connecting,
                session_id: session_id.to_owned(),
                runtime_id: None,
                connected_at: None,
                last_seen_at: None,
                last_snapshot_at: None,
                seq: None,
                revision,
                fresh: false,
                reason: None,
                capabilities: Vec::new(),
                snapshot: None,
                accounts_observed_since: Vec::new(),
            },
            history,
            accounts_since: BTreeMap::new(),
            sequence_floor: None,
            reserved_at: Instant::now(),
            revoked_at: None,
            login_grant: None,
            guoba_tx: None,
            guoba_slot: Arc::new(Semaphore::new(1)),
        };
        entry.notice("reserved", None);
        entries.insert(instance_id.to_owned(), entry);
        Ok(BridgeLaunch {
            url: format!("ws://{}/bridge", self.shared.host),
            token,
            instance_id: instance_id.to_owned(),
            session_id: session_id.to_owned(),
            generation,
            shared: Arc::downgrade(&self.shared),
        })
    }

    pub fn status(&self, instance_id: &str) -> Option<BridgeStatus> {
        self.shared
            .entries
            .lock()
            .ok()?
            .get_mut(instance_id)
            .map(|entry| {
                if entry.status.state == BridgeState::Connecting
                    && entry.connection.is_none()
                    && entry.reserved_at.elapsed() >= INITIAL_CONNECT_WINDOW
                {
                    entry.status.state = BridgeState::Stale;
                    entry.status.reason = Some("handshake_not_observed".into());
                    entry.notice("handshake_not_observed", Some("handshake_not_observed"));
                }
                entry.view()
            })
    }

    pub fn history(&self, instance_id: &str, after_revision: u64) -> Vec<BridgeNotice> {
        self.shared
            .entries
            .lock()
            .ok()
            .and_then(|entries| {
                entries.get(instance_id).map(|entry| {
                    entry
                        .history
                        .iter()
                        .filter(|notice| notice.revision > after_revision)
                        .cloned()
                        .collect()
                })
            })
            .unwrap_or_default()
    }

    pub fn revoke(&self, instance_id: &str, session_id: &str) {
        if let Ok(mut entries) = self.shared.entries.lock()
            && let Some(entry) = entries.get_mut(instance_id)
            && entry.status.session_id == session_id
        {
            entry.revoke();
        }
    }

    pub(crate) async fn guoba(
        &self,
        instance: &str,
        session: &str,
        method: GuobaMethod,
        plugin: String,
        sha256: String,
        params: Value,
    ) -> Result<Value> {
        let (sender, slot) = {
            let entries = self
                .shared
                .entries
                .lock()
                .map_err(|_| CoreError::internal())?;
            let entry = entries
                .get(instance)
                .filter(|entry| {
                    entry.status.session_id == session
                        && entry.status.fresh
                        && entry.status.state == BridgeState::Ready
                        && !*entry.stopped.borrow()
                        && !*self.shared.stopping.borrow()
                })
                .ok_or_else(guoba_offline)?;
            let sender = entry
                .guoba_tx
                .clone()
                .ok_or_else(|| guoba_error("GUOBA_UNSUPPORTED"))?;
            let slot = entry
                .guoba_slot
                .clone()
                .try_acquire_owned()
                .map_err(|_| guoba_error("GUOBA_BUSY"))?;
            (sender, slot)
        };
        let (reply, receive) = oneshot::channel();
        sender
            .try_send(GuobaCommand {
                request_id: identifier(),
                method,
                plugin_id: plugin,
                sha256,
                params,
                reply,
            })
            .map_err(|_| guoba_offline())?;
        let response = match timeout(GUOBA_TIMEOUT, receive).await {
            Ok(Ok(response)) => response,
            _ if method == GuobaMethod::Save => Err(guoba_error("GUOBA_SAVE_UNCERTAIN")),
            _ => Err(guoba_error("GUOBA_TIMEOUT")),
        };
        drop(slot);
        response
    }

    pub fn grant_login_challenge(
        &self,
        instance_id: &str,
        session_id: &str,
        adapter: &str,
        account_id: &str,
        valid_for: Duration,
    ) -> Result<ChallengeRecipient> {
        if adapter != "qq:icqq"
            || !valid_challenge_account(account_id)
            || valid_for.is_zero()
            || valid_for > Duration::from_millis(u64::from(MAX_LOGIN_CHALLENGE_MS))
        {
            return Err(CoreError::invalid(
                "Invalid ICQQ challenge scope or lifetime",
            ));
        }
        let mut entries = self
            .shared
            .entries
            .lock()
            .map_err(|_| CoreError::internal())?;
        let entry = entries
            .get_mut(instance_id)
            .filter(|entry| {
                entry.status.session_id == session_id
                    && entry.status.fresh
                    && entry.connection.is_some()
                    && entry
                        .status
                        .capabilities
                        .iter()
                        .any(|capability| capability == "accounts.challenge")
            })
            .ok_or_else(|| {
                CoreError::conflict(
                    "LOGIN_CHALLENGE_UNAVAILABLE",
                    "The authenticated runtime does not offer login challenges",
                )
            })?;
        if entry
            .login_grant
            .as_ref()
            .is_some_and(|grant| grant.deadline > Instant::now())
        {
            return Err(CoreError::conflict(
                "LOGIN_CHALLENGE_RECIPIENT_BUSY",
                "An authorized recipient is already active for this runtime",
            ));
        }
        let grant_id = identifier();
        entry.login_grant = Some(LoginGrant {
            id: grant_id.clone(),
            adapter: adapter.to_owned(),
            account_id: account_id.to_owned(),
            deadline: Instant::now() + valid_for,
            notice: None,
        });
        Ok(ChallengeRecipient {
            bridge: Arc::downgrade(&self.shared),
            instance_id: instance_id.to_owned(),
            generation: entry.generation.clone(),
            grant_id,
        })
    }

    pub async fn shutdown(&self) {
        self.shared.stopping.send_replace(true);
        if let Ok(mut entries) = self.shared.entries.lock() {
            for entry in entries.values_mut() {
                entry.revoke();
            }
        }
        let serving = self
            .serving
            .lock()
            .ok()
            .and_then(|mut serving| serving.take());
        if let Some(mut serving) = serving
            && timeout(Duration::from_secs(4), &mut serving).await.is_err()
        {
            serving.abort();
            let _ = serving.await;
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.shared.stopping.send_replace(true);
        if let Ok(mut entries) = self.shared.entries.lock() {
            for entry in entries.values_mut() {
                entry.revoke();
            }
        }
        if let Ok(mut serving) = self.serving.lock()
            && let Some(serving) = serving.take()
        {
            serving.abort();
        }
    }
}

impl Drop for BridgeLaunch {
    fn drop(&mut self) {
        if let Some(shared) = self.shared.upgrade()
            && let Ok(mut entries) = shared.entries.lock()
            && let Some(entry) = entries.get_mut(&self.instance_id)
            && entry.generation == self.generation
        {
            entry.revoke();
        }
    }
}

impl ChallengeRecipient {
    pub fn read(&self) -> Option<LoginChallenge> {
        let bridge = self.bridge.upgrade()?;
        let mut entries = bridge.entries.lock().ok()?;
        let entry = entries.get_mut(&self.instance_id)?;
        if entry.generation != self.generation || !entry.status.fresh {
            return None;
        }
        entry.expire_login_challenge();
        let grant = entry
            .login_grant
            .as_ref()
            .filter(|grant| grant.id == self.grant_id)?;
        grant.notice.as_ref().map(|(notice, _)| notice.clone())
    }
}

impl Drop for ChallengeRecipient {
    fn drop(&mut self) {
        if let Some(shared) = self.bridge.upgrade()
            && let Ok(mut entries) = shared.entries.lock()
            && let Some(entry) = entries.get_mut(&self.instance_id)
            && entry.generation == self.generation
            && entry
                .login_grant
                .as_ref()
                .is_some_and(|grant| grant.id == self.grant_id)
        {
            entry.login_grant = None;
        }
    }
}

impl Entry {
    fn view(&self) -> BridgeStatus {
        let mut status = self.status.clone();
        if !status.fresh
            && let Some(snapshot) = status.snapshot.as_mut()
        {
            snapshot.ready = None;
            snapshot.redis = ConnectionState::Unknown;
            for account in &mut snapshot.accounts {
                account.state = AccountState::Unknown;
            }
        }
        status
    }

    fn notice(&mut self, kind: &str, reason: Option<&str>) {
        self.status.revision = self.status.revision.saturating_add(1);
        self.history.push_back(BridgeNotice {
            revision: self.status.revision,
            timestamp: now(),
            session_id: self.status.session_id.clone(),
            runtime_id: self.status.runtime_id.clone(),
            kind: kind.to_owned(),
            seq: self.status.seq,
            reason: reason.map(str::to_owned),
        });
        while self.history.len() > MAX_HISTORY {
            self.history.pop_front();
        }
    }

    fn revoke(&mut self) {
        if self.status.state != BridgeState::Revoked {
            self.stopped.send_replace(true);
            self.secret.fill(0);
            self.connection = None;
            self.revoked_at = Some(Instant::now());
            self.login_grant = None;
            self.guoba_tx = None;
            self.status.state = BridgeState::Revoked;
            self.status.fresh = false;
            self.status.reason = Some("credential_revoked".into());
            self.notice("revoked", Some("credential_revoked"));
        }
    }

    fn expire_login_challenge(&mut self) {
        let now = Instant::now();
        if self
            .login_grant
            .as_ref()
            .is_some_and(|grant| grant.deadline <= now)
        {
            self.login_grant = None;
        } else if let Some(grant) = self.login_grant.as_mut()
            && grant
                .notice
                .as_ref()
                .is_some_and(|(_, deadline)| *deadline <= now)
        {
            grant.notice = None;
        }
    }
}

async fn reject_http() -> Response {
    (StatusCode::FORBIDDEN, [("connection", "close")]).into_response()
}

async fn upgrade(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    uri: Uri,
    upgrade: WebSocketUpgrade,
) -> Response {
    let hosts = headers.get_all("host").iter().collect::<Vec<_>>();
    if hosts.len() != 1
        || hosts[0].as_bytes() != shared.host.as_bytes()
        || uri.query().is_some()
        || uri.scheme().is_some()
        || uri.authority().is_some()
        || [
            "origin",
            "cookie",
            "authorization",
            "forwarded",
            "x-forwarded-host",
            "x-forwarded-for",
            "transfer-encoding",
        ]
        .iter()
        .any(|header| headers.contains_key(*header))
        || headers
            .get("content-length")
            .is_some_and(|value| value.as_bytes() != b"0")
        || *shared.stopping.borrow()
    {
        return reject_http().await;
    }
    upgrade
        .max_message_size(MAX_MESSAGE_BYTES)
        .max_frame_size(MAX_MESSAGE_BYTES)
        .write_buffer_size(0)
        .max_write_buffer_size(MAX_MESSAGE_BYTES * 2)
        .on_upgrade(move |socket| serve_socket(socket, shared))
}

async fn send_json(
    socket: &mut WebSocket,
    value: serde_json::Value,
) -> std::result::Result<(), ()> {
    let text = serde_json::to_string(&value).map_err(|_| ())?;
    timeout(WRITE_TIMEOUT, socket.send(Message::Text(text.into())))
        .await
        .map_err(|_| ())?
        .map_err(|_| ())
}

async fn close(socket: &mut WebSocket, code: u16, reason: &'static str) {
    let _ = timeout(
        WRITE_TIMEOUT,
        socket.send(Message::Close(Some(CloseFrame {
            code,
            reason: reason.into(),
        }))),
    )
    .await;
}

async fn serve_socket(mut socket: WebSocket, shared: Arc<Shared>) {
    let mut challenge = [0_u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut challenge);
    let challenge = hex(&challenge);
    if send_json(
        &mut socket,
        json!({"kind":"challenge","challenge":challenge}),
    )
    .await
    .is_err()
    {
        return;
    }
    let received = timeout(AUTH_TIMEOUT, socket.recv()).await;
    let hello = match received {
        Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str::<ClientMessage>(&text).ok(),
        _ => None,
    };
    let Some(hello) = hello else {
        close(&mut socket, 1008, "authentication_required").await;
        return;
    };
    let authenticated = authenticate(&shared, hello, &challenge);
    let mut authenticated = match authenticated {
        Ok(authenticated) => authenticated,
        Err(reason) => {
            close(&mut socket, 1008, reason).await;
            return;
        }
    };
    let capabilities = access(&shared, &authenticated, |entry| {
        entry.status.capabilities.clone()
    });
    if send_json(&mut socket, json!({"kind":"welcome","protocolVersion":1,"heartbeatMs":HEARTBEAT_MS,"maxMessageBytes":MAX_MESSAGE_BYTES,"capabilities":capabilities.unwrap_or_default(),"proof":authenticated.server_proof})).await.is_err() {
        disconnected(&shared, &authenticated, "write_failed");
        return;
    }
    let reason = run_authenticated(&mut socket, &shared, &mut authenticated).await;
    disconnected(&shared, &authenticated, reason);
    close(&mut socket, 1008, reason).await;
}

fn authenticate(
    shared: &Shared,
    message: ClientMessage,
    expected_challenge: &str,
) -> std::result::Result<Authenticated, &'static str> {
    let ClientMessage::Hello {
        protocol_version,
        instance_id,
        session_id,
        runtime_id,
        challenge,
        client_nonce,
        proof,
        mut capabilities,
    } = message
    else {
        return Err("authentication_required");
    };
    if challenge != expected_challenge
        || !valid_hex(&instance_id, 32)
        || !valid_hex(&session_id, 32)
        || !valid_hex(&runtime_id, 32)
        || !valid_hex(&proof, 64)
        || client_nonce
            .as_ref()
            .is_some_and(|nonce| !valid_hex(nonce, 64))
        || capabilities.len() > 5
    {
        return Err("authentication_failed");
    }
    capabilities.sort();
    if capabilities.windows(2).any(|pair| pair[0] == pair[1])
        || !capabilities
            .iter()
            .any(|capability| capability == "runtime.snapshot")
        || (capabilities
            .iter()
            .any(|capability| capability == "accounts.challenge")
            && !capabilities
                .iter()
                .any(|capability| capability == "accounts.observe"))
        || capabilities.iter().any(|capability| {
            !matches!(
                capability.as_str(),
                "runtime.snapshot"
                    | "accounts.observe"
                    | "runtime.lifecycle"
                    | "accounts.challenge"
                    | "guoba.config"
            )
        })
    {
        return Err("capability_rejected");
    }
    let guoba = capabilities
        .iter()
        .any(|capability| capability == "guoba.config");
    if guoba && client_nonce.is_none() {
        return Err("authentication_failed");
    }
    let mut entries = shared.entries.lock().map_err(|_| "unavailable")?;
    let entry = entries
        .get_mut(&instance_id)
        .ok_or("authentication_failed")?;
    if entry.status.session_id != session_id || *entry.stopped.borrow() || *shared.stopping.borrow()
    {
        return Err("authentication_failed");
    }
    let mut message = format!(
        "tsukimi-bridge-v1\n{challenge}\n{instance_id}\n{session_id}\n{runtime_id}\n{}",
        capabilities.join(",")
    );
    if let Some(nonce) = client_nonce {
        message.push('\n');
        message.push_str(&nonce);
    }
    let mut verifier =
        Hmac::<Sha256>::new_from_slice(&entry.secret).map_err(|_| "authentication_failed")?;
    verifier.update(message.as_bytes());
    let proof = decode_hex(&proof).ok_or("authentication_failed")?;
    verifier
        .verify_slice(&proof)
        .map_err(|_| "authentication_failed")?;
    let server_message = message.replacen("tsukimi-bridge-v1", "tsukimi-bridge-server-v1", 1);
    let mut signer =
        Hmac::<Sha256>::new_from_slice(&entry.secret).map_err(|_| "authentication_failed")?;
    signer.update(server_message.as_bytes());
    let server_proof = hex(&signer.finalize().into_bytes());
    if protocol_version != 1 {
        if entry.connection.is_none() {
            entry.status.state = BridgeState::Incompatible;
            entry.status.fresh = false;
            entry.status.reason = Some("protocol_incompatible".into());
            entry.notice("incompatible", Some("protocol_incompatible"));
        }
        return Err("protocol_incompatible");
    }
    if entry.connection.is_some() {
        return Err("connection_already_active");
    }
    let event = match entry.status.runtime_id.as_deref() {
        None => "connected",
        Some(old) if old == runtime_id => "reconnected",
        Some(_) => {
            entry.status.seq = None;
            entry.sequence_floor = None;
            entry.status.snapshot = None;
            entry.status.last_snapshot_at = None;
            entry.accounts_since.clear();
            entry.status.accounts_observed_since.clear();
            "runtime_replaced"
        }
    };
    let connection_id = identifier();
    let (guoba_tx, guoba_rx) = mpsc::channel(1);
    entry.guoba_tx = guoba.then_some(guoba_tx);
    entry.connection = Some(connection_id.clone());
    entry.status.state = BridgeState::Connecting;
    entry.status.runtime_id = Some(runtime_id);
    entry.status.connected_at = Some(now());
    entry.status.last_seen_at = Some(now());
    entry.status.reason = None;
    entry.status.fresh = false;
    entry.status.capabilities = capabilities;
    entry.notice(event, None);
    Ok(Authenticated {
        instance_id,
        generation: entry.generation.clone(),
        connection_id,
        stopped: entry.stopped.subscribe(),
        server_proof,
        guoba_rx,
    })
}

fn access<T>(
    shared: &Shared,
    authenticated: &Authenticated,
    operation: impl FnOnce(&mut Entry) -> T,
) -> Option<T> {
    let mut entries = shared.entries.lock().ok()?;
    let entry = entries.get_mut(&authenticated.instance_id)?;
    if entry.generation != authenticated.generation
        || entry.connection.as_deref() != Some(&authenticated.connection_id)
        || *entry.stopped.borrow()
    {
        return None;
    }
    Some(operation(entry))
}

fn disconnected(shared: &Shared, authenticated: &Authenticated, reason: &str) {
    access(shared, authenticated, |entry| {
        entry.connection = None;
        entry.status.state = BridgeState::Stale;
        entry.status.fresh = false;
        entry.login_grant = None;
        entry.guoba_tx = None;
        entry.status.reason = Some(reason.to_owned());
        entry.notice("disconnected", Some(reason));
    });
}

async fn run_authenticated(
    socket: &mut WebSocket,
    shared: &Shared,
    authenticated: &mut Authenticated,
) -> &'static str {
    let mut request = Some((identifier(), Instant::now()));
    if request_snapshot(socket, &request).await.is_err() {
        return "write_failed";
    }
    let mut heartbeat = interval(Duration::from_millis(HEARTBEAT_MS));
    heartbeat.tick().await;
    let mut pulse = interval(Duration::from_millis(250));
    let mut last_received = Instant::now();
    let mut last_snapshot = None::<Instant>;
    let mut rate_start = Instant::now();
    let mut rate_count = 0_u32;
    let mut stopping = shared.stopping.subscribe();
    let mut guoba_enabled =
        access(shared, authenticated, |entry| entry.guoba_tx.is_some()).unwrap_or(false);
    let mut guoba_pending: Option<(GuobaCommand, Instant)> = None;
    loop {
        tokio::select! {
            _ = authenticated.stopped.changed() => return "credential_revoked",
            _ = stopping.changed() => return "owner_stopped",
            command = authenticated.guoba_rx.recv(), if guoba_enabled && guoba_pending.is_none() => {
                let Some(mut command) = command else { guoba_enabled = false; continue; };
                if command.reply.is_closed() { continue; }
                if access(shared, authenticated, |entry| entry.status.fresh) != Some(true) {
                    let _ = command.reply.send(Err(guoba_offline()));
                    continue;
                }
                let params = std::mem::take(&mut command.params);
                if send_json(socket, json!({"kind":"guobaRequest","requestId":command.request_id,"method":command.method,"pluginId":command.plugin_id,"sha256":command.sha256,"params":params})).await.is_err() {
                    return "write_failed";
                }
                guoba_pending = Some((command, Instant::now()));
            }
            _ = pulse.tick() => {
                if *authenticated.stopped.borrow() { return "credential_revoked"; }
                if last_received.elapsed() > HEARTBEAT_TIMEOUT { return "heartbeat_timeout"; }
                if request.as_ref().is_some_and(|(_, started)| started.elapsed() > SNAPSHOT_TIMEOUT) { return "snapshot_timeout"; }
                if guoba_pending.as_ref().is_some_and(|(command, sent)| command.reply.is_closed() || sent.elapsed() > GUOBA_TIMEOUT) { return "guoba_timeout"; }
                access(shared, authenticated, Entry::expire_login_challenge);
                if last_snapshot.is_some_and(|observed| observed.elapsed() > SNAPSHOT_FRESHNESS) && request.is_none() {
                    access(shared, authenticated, |entry| {
                        entry.status.state = BridgeState::Stale;
                        entry.status.fresh = false;
                        entry.login_grant = None;
                        entry.status.reason = Some("snapshot_stale".into());
                        entry.notice("snapshot_stale", Some("snapshot_stale"));
                    });
                    request = Some((identifier(), Instant::now()));
                    if request_snapshot(socket, &request).await.is_err() { return "write_failed"; }
                }
            }
            _ = heartbeat.tick() => {
                if !matches!(timeout(WRITE_TIMEOUT, socket.send(Message::Ping(Vec::new().into()))).await, Ok(Ok(()))) { return "write_failed"; }
            }
            incoming = socket.recv() => {
                let message = match incoming { Some(Ok(message)) => message, _ => return "connection_closed" };
                if rate_start.elapsed() >= Duration::from_secs(1) { rate_start = Instant::now(); rate_count = 0; }
                rate_count += 1;
                if rate_count > 30 { return "rate_limited"; }
                last_received = Instant::now();
                access(shared, authenticated, |entry| entry.status.last_seen_at = Some(now()));
                match message {
                    Message::Close(_) => return "connection_closed",
                    Message::Ping(_) | Message::Pong(_) => (),
                    Message::Binary(_) => return "text_frames_required",
                    Message::Text(text) => {
                        let Ok(message) = serde_json::from_str::<ClientMessage>(&text) else { return "invalid_message"; };
                        if let ClientMessage::GuobaResponse { request_id, method, ok, result, error } = message {
                            let Some((command, _)) = guoba_pending.take() else { return "unknown_request"; };
                            if request_id != command.request_id || method != command.method || access(shared, authenticated, |_| ()).is_none() {
                                return "unknown_request";
                            }
                            let outcome = match (ok, result, error) {
                                (true, Some(result), None) if result.is_object() => Ok(result),
                                (false, None, Some(error)) if known_guoba_error(&error.code) => Err(guoba_error(&error.code)),
                                _ => return "invalid_message",
                            };
                            let _ = command.reply.send(outcome);
                            continue;
                        }
                        let response = match &message { ClientMessage::Response { request_id, .. } => Some(request_id), _ => None };
                        if let Some(response) = response {
                            if !request.as_ref().is_some_and(|(expected, _)| expected == response) { return "unknown_request"; }
                            request = None;
                        }
                        let authoritative = response.is_some();
                        let snapshot_message = matches!(message, ClientMessage::Snapshot { .. } | ClientMessage::Response { .. });
                        let accepted = access(shared, authenticated, |entry| apply_message(entry, message, authoritative, request.is_some()));
                        match accepted {
                            Some(Ok(true)) => {
                                if request.is_none() {
                                    request = Some((identifier(), Instant::now()));
                                    if request_snapshot(socket, &request).await.is_err() { return "write_failed"; }
                                }
                            }
                            Some(Ok(false)) if snapshot_message => last_snapshot = Some(Instant::now()),
                            Some(Ok(false)) => (),
                            Some(Err(reason)) => return reason,
                            None => return "credential_revoked",
                        }
                    }
                }
            }
        }
    }
}

async fn request_snapshot(
    socket: &mut WebSocket,
    request: &Option<(String, Instant)>,
) -> std::result::Result<(), ()> {
    let Some((request_id, _)) = request else {
        return Ok(());
    };
    send_json(
        socket,
        json!({"kind":"request","requestId":request_id,"method":"snapshot.get"}),
    )
    .await
}

fn apply_message(
    entry: &mut Entry,
    message: ClientMessage,
    authoritative: bool,
    awaiting_snapshot: bool,
) -> std::result::Result<bool, &'static str> {
    let seq = match &message {
        ClientMessage::Snapshot { seq, .. }
        | ClientMessage::Response { seq, .. }
        | ClientMessage::Event { seq, .. }
        | ClientMessage::LoginChallenge { seq, .. } => *seq,
        ClientMessage::Hello { .. } => return Err("duplicate_hello"),
        ClientMessage::GuobaResponse { .. } => return Err("unknown_request"),
    };
    if seq > MAX_SEQUENCE {
        return Err("invalid_sequence");
    }
    if entry.sequence_floor.is_some_and(|previous| seq <= previous) {
        return Err("sequence_regressed");
    }
    entry.sequence_floor = Some(seq);
    if !authoritative
        && (entry.status.seq.is_none()
            || awaiting_snapshot
            || entry.status.seq.is_some_and(|previous| seq != previous + 1))
    {
        if !awaiting_snapshot {
            entry.status.state = BridgeState::Stale;
            entry.status.fresh = false;
            entry.login_grant = None;
            entry.status.reason = Some("sequence_gap".into());
            entry.notice("resync_required", Some("sequence_gap"));
        }
        return Ok(true);
    }
    match message {
        ClientMessage::Snapshot { mut snapshot, .. }
        | ClientMessage::Response { mut snapshot, .. } => {
            validate_snapshot(&snapshot)?;
            if !snapshot.accounts.is_empty()
                && !entry
                    .status
                    .capabilities
                    .iter()
                    .any(|capability| capability == "accounts.observe")
            {
                return Err("capability_rejected");
            }
            let timestamp = now();
            snapshot.accounts.sort_unstable_by(|left, right| {
                (&left.adapter, &left.account_id).cmp(&(&right.adapter, &right.account_id))
            });
            let previously_fresh = entry.status.fresh;
            let accounts_changed = entry.status.snapshot.as_ref().map_or_else(
                || !snapshot.accounts.is_empty(),
                |previous| previous.accounts != snapshot.accounts,
            );
            entry.accounts_since = snapshot
                .accounts
                .iter()
                .map(|account| {
                    let key = (account.adapter.clone(), account.account_id.clone());
                    let observed_since =
                        entry.accounts_since.get(&key).copied().unwrap_or(timestamp);
                    (key, observed_since)
                })
                .collect();
            entry.status.accounts_observed_since = entry
                .accounts_since
                .iter()
                .map(|((adapter, account_id), timestamp)| AccountObservation {
                    adapter: adapter.clone(),
                    account_id: account_id.clone(),
                    observed_since: *timestamp,
                })
                .collect();
            let was_ready = entry
                .status
                .snapshot
                .as_ref()
                .and_then(|snapshot| snapshot.ready)
                == Some(true);
            let is_ready = snapshot.ready == Some(true);
            entry.status.snapshot = Some(snapshot);
            entry.status.seq = Some(seq);
            entry.status.state = BridgeState::Ready;
            entry.status.last_snapshot_at = Some(timestamp);
            entry.status.fresh = true;
            entry.status.reason = None;
            if is_ready && !was_ready {
                entry.notice("ready", None);
            } else if previously_fresh && was_ready && !is_ready {
                entry.notice("readiness_lost", None);
            } else if !previously_fresh {
                entry.notice("snapshot_reconciled", None);
            }
            if accounts_changed {
                entry.notice("accounts_changed", None);
            }
        }
        ClientMessage::Event {
            event,
            source: IntentSource::Framework,
            ..
        } => {
            if !entry
                .status
                .capabilities
                .iter()
                .any(|capability| capability == "runtime.lifecycle")
            {
                return Err("capability_rejected");
            }
            entry.status.seq = Some(seq);
            entry.notice(
                match event {
                    Intent::RestartIntent => "restart_intent",
                    Intent::ShutdownIntent => "shutdown_intent",
                },
                None,
            );
        }
        ClientMessage::LoginChallenge {
            seq,
            challenge_kind,
            adapter,
            account_id,
            expires_in_ms,
        } => {
            if !entry
                .status
                .capabilities
                .iter()
                .any(|capability| capability == "accounts.challenge")
            {
                return Err("capability_rejected");
            }
            if adapter != "qq:icqq"
                || !valid_challenge_account(&account_id)
                || !(1..=MAX_LOGIN_CHALLENGE_MS).contains(&expires_in_ms)
            {
                return Err("invalid_challenge");
            }
            entry.status.seq = Some(seq);
            entry.expire_login_challenge();
            if entry.status.fresh
                && let Some(grant) = entry.login_grant.as_mut()
                && grant.adapter == adapter
                && grant.account_id == account_id
            {
                let instant = Instant::now();
                let deadline = grant
                    .deadline
                    .min(instant + Duration::from_millis(u64::from(expires_in_ms)));
                let remaining_ms = deadline.saturating_duration_since(instant).as_millis() as i64;
                grant.notice = Some((
                    LoginChallenge {
                        kind: challenge_kind,
                        adapter,
                        account_id,
                        expires_at: now() + remaining_ms,
                    },
                    deadline,
                ));
            }
        }
        ClientMessage::Hello { .. } => return Err("duplicate_hello"),
        ClientMessage::GuobaResponse { .. } => return Err("unknown_request"),
    }
    Ok(false)
}

fn known_guoba_error(code: &str) -> bool {
    matches!(
        code,
        "GUOBA_UNAUTHORIZED"
            | "GUOBA_UNSUPPORTED"
            | "GUOBA_SOURCE_CHANGED"
            | "GUOBA_FAILED"
            | "GUOBA_INVALID"
            | "GUOBA_CONFLICT"
            | "GUOBA_BUSY"
            | "GUOBA_TIMEOUT"
            | "GUOBA_SAVE_UNCERTAIN"
            | "GUOBA_LIMIT"
    )
}

fn guoba_error(code: &str) -> CoreError {
    let (status, message) = match code {
        "GUOBA_UNAUTHORIZED" => (
            403,
            "The actual plugin source or sensitive action lacks a current grant",
        ),
        "GUOBA_SAVE_UNCERTAIN" => (
            409,
            "The callback outcome is uncertain; reload configuration and do not replay the save",
        ),
        "GUOBA_CONFLICT" | "GUOBA_SOURCE_CHANGED" => (
            409,
            "The configuration revision or approved plugin source changed",
        ),
        "GUOBA_BUSY" => (429, "A configuration callback is already in progress"),
        "GUOBA_TIMEOUT" => (503, "The configuration callback did not complete in time"),
        _ => (
            422,
            "The configuration callback is unsupported, invalid or failed; no plugin diagnostic text is exported",
        ),
    };
    CoreError::new(code, message, status)
}

pub(crate) fn guoba_offline() -> CoreError {
    CoreError::new(
        "GUOBA_OFFLINE",
        "A fresh authorized Bridge session is required; use the offline configuration editor when applicable",
        503,
    )
}

fn validate_snapshot(snapshot: &RuntimeSnapshot) -> std::result::Result<(), &'static str> {
    if snapshot.plugins.len() > 256
        || snapshot.accounts.len() > 256
        || snapshot.metrics.as_ref().is_some_and(|metrics| {
            !metrics.uptime_seconds.is_finite()
                || metrics.uptime_seconds < 0.0
                || metrics.rss_bytes > MAX_SEQUENCE
                || metrics.heap_used_bytes > MAX_SEQUENCE
                || metrics.heap_total_bytes > MAX_SEQUENCE
                || metrics.cpu_user_micros > MAX_SEQUENCE
                || metrics.cpu_system_micros > MAX_SEQUENCE
                || metrics
                    .event_loop_delay_ms
                    .is_some_and(|delay| !delay.is_finite() || delay < 0.0)
        })
        || snapshot
            .plugins
            .iter()
            .any(|plugin| !clean_text(&plugin.name, 128))
        || snapshot.accounts.iter().any(|account| {
            !clean_text(&account.adapter, 128)
                || !clean_text(&account.account_id, 128)
                || account
                    .nickname
                    .as_deref()
                    .is_some_and(|nickname| !clean_text(nickname, 256))
                || account.avatar_url.as_deref().is_some_and(|url| {
                    !clean_text(url, 2_048)
                        || !url.starts_with("https://")
                        || url.contains('@')
                        || url.contains('?')
                        || url.contains('#')
                })
                || account
                    .online_since
                    .is_some_and(|timestamp| timestamp < 0 || timestamp > now() + 5_000)
        })
    {
        return Err("invalid_snapshot");
    }
    let mut identities = std::collections::HashSet::new();
    if snapshot
        .accounts
        .iter()
        .any(|account| !identities.insert((&account.adapter, &account.account_id)))
    {
        return Err("duplicate_account_identity");
    }
    Ok(())
}

fn clean_text(text: &str, maximum: usize) -> bool {
    !text.is_empty() && text.len() <= maximum && !text.chars().any(char::is_control)
}

fn valid_challenge_account(account: &str) -> bool {
    (5..=15).contains(&account.len())
        && account.bytes().all(|byte| byte.is_ascii_digit())
        && !account.starts_with('0')
}

fn valid_hex(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let digit = |byte: u8| (byte as char).to_digit(16).map(|value| value as u8);
            Some(digit(pair[0])? * 16 + digit(pair[1])?)
        })
        .collect()
}

struct BoundedListener {
    listener: TcpListener,
    sockets: Arc<Semaphore>,
}

impl BoundedListener {
    fn new(listener: TcpListener) -> Self {
        Self {
            listener,
            sockets: Arc::new(Semaphore::new(32)),
        }
    }
}

impl Listener for BoundedListener {
    type Io = BoundedIo;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            match self.listener.accept().await {
                Ok((stream, address)) => {
                    if !address.ip().is_loopback() {
                        continue;
                    }
                    let Ok(permit) = self.sockets.clone().try_acquire_owned() else {
                        continue;
                    };
                    return (
                        BoundedIo {
                            stream,
                            _permit: permit,
                            deadline: Some(Box::pin(sleep(AUTH_TIMEOUT))),
                        },
                        address,
                    );
                }
                Err(_) => sleep(Duration::from_millis(50)).await,
            }
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }
}

struct BoundedIo {
    stream: TcpStream,
    _permit: OwnedSemaphorePermit,
    deadline: Option<Pin<Box<Sleep>>>,
}

impl AsyncRead for BoundedIo {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if let Some(deadline) = self.deadline.as_mut()
            && deadline.as_mut().poll(context).is_ready()
        {
            return Poll::Ready(Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Bridge HTTP handshake expired",
            )));
        }
        Pin::new(&mut self.stream).poll_read(context, buffer)
    }
}

impl AsyncWrite for BoundedIo {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &[u8],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.stream).poll_write(context, buffer);
        if let Poll::Ready(Ok(count)) = result
            && count > 0
        {
            self.deadline = None;
        }
        result
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}
