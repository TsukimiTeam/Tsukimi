pub mod bridge;
mod bridge_guoba;
mod bridge_manager;
mod config_files;
mod diagnostics;
mod instance_backup;
mod instance_database;
mod instance_logs;
mod instance_types;
mod instances;
mod isolation;
mod layout;
mod leveldb;
mod lifecycle;
mod maintenance_backup;
mod managed_launch;
mod market;
mod market_install;
mod model;
mod project_operations;
mod protection;
mod reads;
mod resource_history;
mod runtimes;
mod schedules;
mod selected_runtime;
mod sqlite_data;
mod tasks;
mod writes;

use std::{
    fmt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rand::RngCore;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{
    Row, Sqlite, SqliteConnection, SqlitePool, Transaction,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use tokio::sync::{Mutex, Notify};

pub use layout::StorageLayout;
pub use model::Settings;
pub use tasks::TaskState;

/// Reviewed tools for the same pinned sources consumed by the installation planner.
/// This metadata does not grant installation or execution capabilities.
pub fn framework_requirements() -> Value {
    use tsukimi_framework::{FrameworkProvider, framework_info};
    serde_json::json!(
        [FrameworkProvider::Miao, FrameworkProvider::Trss].map(|provider| {
            let info = framework_info(provider);
            serde_json::json!({
                "framework": provider, "name": info.name, "repository": info.repository,
                "commit": info.commit, "nodeVersion": info.verified_node,
                "pnpmVersion": info.verified_pnpm,
                "nativeAddonRequired": provider == FrameworkProvider::Miao,
            })
        })
    )
}

pub type Result<T> = std::result::Result<T, CoreError>;

tokio::task_local! {
    static REQUEST_ID: String;
}

pub async fn with_request_id<T>(
    request_id: &str,
    operation: impl std::future::Future<Output = Result<T>>,
) -> Result<T> {
    if request_id.is_empty()
        || request_id.len() > 128
        || !request_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._:-".contains(&byte))
    {
        return Err(CoreError::invalid("Invalid server request identifier"));
    }
    REQUEST_ID.scope(request_id.to_owned(), operation).await
}

fn current_request_id() -> Option<String> {
    REQUEST_ID.try_with(Clone::clone).ok()
}

#[derive(Debug)]
pub struct CoreError {
    pub code: String,
    pub message: String,
    pub status: u16,
    pub detail: Value,
    pub retryable: bool,
}

impl CoreError {
    pub fn invalid(message: &str) -> Self {
        Self::new("VALIDATION_ERROR", message, 400)
    }

    pub fn conflict(code: &'static str, message: &str) -> Self {
        Self::new(code, message, 409)
    }

    pub fn new(code: &str, message: &str, status: u16) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            status,
            detail: Value::Null,
            retryable: matches!(status, 429 | 503),
        }
    }

    fn internal() -> Self {
        Self::new(
            "STORAGE_ERROR",
            "The storage operation could not complete",
            500,
        )
    }

    fn forbidden() -> Self {
        Self::new(
            "FORBIDDEN",
            "This principal cannot perform the requested operation",
            403,
        )
    }

    fn not_found() -> Self {
        Self::new("NOT_FOUND", "The resource does not exist", 404)
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for CoreError {}

impl From<sqlx::Error> for CoreError {
    fn from(_: sqlx::Error) -> Self {
        Self::internal()
    }
}

impl From<serde_json::Error> for CoreError {
    fn from(_: serde_json::Error) -> Self {
        Self::internal()
    }
}

impl From<std::io::Error> for CoreError {
    fn from(_: std::io::Error) -> Self {
        Self::internal()
    }
}

#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
}

struct Inner {
    pool: SqlitePool,
    root: PathBuf,
    writer: Mutex<()>,
    protection_gate: tokio::sync::RwLock<()>, // Acquire before writer when both are needed.
    wake: Notify,
    stopping: AtomicBool,
    scheduler_stopped: AtomicBool,
    active: AtomicUsize,
    lifecycle: lifecycle::Lifecycle,
    owner_generation: String,
    bridge: Option<bridge::Bridge>,
    config_queue: config_files::ConfigQueue,
    diagnostic_key: [u8; 32],
    #[cfg(test)]
    market_test_policy: std::sync::Mutex<Option<tsukimi_market::Policy>>,
}

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_initial.sql"),
    include_str!("../migrations/0002_query_indexes.sql"),
    include_str!("../migrations/0003_audit_request_id.sql"),
    include_str!("../migrations/0004_runtime_tasks.sql"),
    include_str!("../migrations/0005_instance_lifecycle.sql"),
    include_str!("../migrations/0006_bridge.sql"),
    include_str!("../migrations/0007_config_file_backups.sql"),
    include_str!("../migrations/0008_resource_history_schedules.sql"),
    include_str!("../migrations/0009_remote_access.sql"),
    include_str!("../migrations/0010_plugin_market.sql"),
    include_str!("../migrations/0011_market_targets.sql"),
    include_str!("../migrations/0012_instance_migration.sql"),
    include_str!("../migrations/0013_plugin_protection.sql"),
    include_str!("../migrations/0014_instance_isolation.sql"),
];

impl Engine {
    pub async fn open(root: &Path) -> Result<Self> {
        let (root, pool) = Self::open_database(root).await?;
        Self::start(root, pool).await
    }

    pub async fn probe_update_database(root: &Path) -> Result<(i64, usize)> {
        let (root, pool) = Self::connect_database(root).await?;
        let result = async {
            let before: i64 = sqlx::query_scalar("PRAGMA user_version")
                .fetch_one(&pool)
                .await?;
            if sqlx::query_scalar::<_, String>("PRAGMA quick_check(1)")
                .fetch_one(&pool)
                .await?
                != "ok"
            {
                return Err(CoreError::new(
                    "UPDATE_SQLITE_CHECK",
                    "The pre-update database copy failed its integrity check",
                    422,
                ));
            }
            migrate(&pool, &root).await?;
            if sqlx::query_scalar::<_, String>("PRAGMA quick_check(1)")
                .fetch_one(&pool)
                .await?
                != "ok"
            {
                return Err(CoreError::new(
                    "UPDATE_SQLITE_CHECK",
                    "The migrated database copy failed its integrity check",
                    422,
                ));
            }
            Ok((before, MIGRATIONS.len()))
        }
        .await;
        close_pool(&pool).await;
        result
    }

    async fn open_database(root: &Path) -> Result<(PathBuf, SqlitePool)> {
        let (root, pool) = Self::connect_database(root).await?;
        if let Err(error) = migrate(&pool, &root).await {
            close_pool(&pool).await;
            return Err(error);
        }
        Ok((root, pool))
    }

    async fn connect_database(root: &Path) -> Result<(PathBuf, SqlitePool)> {
        if unsafe { libsqlite3_sys::sqlite3_libversion_number() } < 3_054_000 {
            return Err(CoreError::new(
                "SQLITE_VERSION_UNSUPPORTED",
                "SQLite 3.54.0 or newer is required before opening manager or project databases",
                503,
            ));
        }
        reject_link(root)?;
        let root = root.canonicalize()?;
        let state = root.join("state");
        reject_link(&state)?;
        std::fs::create_dir_all(&state)?;
        reject_link(&root)?;
        reject_link(&state)?;
        let database = state.join("manager.sqlite");
        check_database_paths(&state)?;
        let options = SqliteConnectOptions::new()
            .filename(&database)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Full)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .acquire_timeout(Duration::from_secs(5))
            .connect_with(options)
            .await?;
        if let Err(error) = reject_link(&root)
            .and_then(|()| reject_link(&state))
            .and_then(|()| check_database_paths(&state))
        {
            close_pool(&pool).await;
            return Err(error);
        }
        Ok((root, pool))
    }

    async fn start(root: PathBuf, pool: SqlitePool) -> Result<Self> {
        let bridge = match bridge::Bridge::start().await {
            Ok(bridge) => Some(bridge),
            Err(_) => {
                tracing::warn!(
                    "Optional Bridge listener is unavailable; base management remains active"
                );
                None
            }
        };
        let mut diagnostic_key = [0; 32];
        rand::rngs::OsRng.fill_bytes(&mut diagnostic_key);
        let engine = Self {
            inner: Arc::new(Inner {
                pool,
                root,
                writer: Mutex::new(()),
                protection_gate: Default::default(),
                wake: Notify::new(),
                stopping: AtomicBool::new(false),
                scheduler_stopped: AtomicBool::new(false),
                active: AtomicUsize::new(0),
                lifecycle: lifecycle::Lifecycle::default(),
                owner_generation: identifier(),
                bridge,
                config_queue: config_files::ConfigQueue::default(),
                diagnostic_key,
                #[cfg(test)]
                market_test_policy: std::sync::Mutex::new(None),
            }),
        };
        engine.recover_runtimes().await?;
        engine.recover().await?;
        engine.recover_instances().await?;
        engine.recover_bridge().await?;
        protection::queue_all(engine.pool()).await?;
        engine.start_scheduler();
        engine.start_instance_monitor();
        engine.start_bridge_monitor();
        engine.start_resource_history();
        engine.start_schedules();
        engine.configure_market_registry().await?;
        engine.start_market_refresh();
        Ok(engine)
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.inner.pool
    }

    pub(crate) fn ensure_accepting(&self) -> Result<()> {
        if self.inner.stopping.load(Ordering::Acquire) {
            return Err(CoreError::new(
                "SHUTTING_DOWN",
                "The owner is shutting down",
                503,
            ));
        }
        Ok(())
    }

    pub async fn call(
        &self,
        method: &str,
        path: &str,
        query: &str,
        body: Value,
        actor: &str,
        key: Option<&str>,
    ) -> Result<Value> {
        self.ensure_accepting()?;
        if !matches!(actor, "local" | "admin" | "viewer") {
            return Err(CoreError::forbidden());
        }
        if path.len() > 256 || query.len() > 256 {
            return Err(CoreError::invalid("Request path or query too long"));
        }
        let endpoint = path
            .strip_prefix("/api/v1/")
            .ok_or_else(CoreError::not_found)?;
        let parts: Vec<_> = endpoint.split('/').collect();
        if parts.iter().any(|part| part.is_empty()) {
            return Err(CoreError::not_found());
        }
        if actor == "viewer" && (method != "GET" || endpoint == "settings") {
            return Err(CoreError::forbidden());
        }
        if instances::is_instance_route(&parts) || parts.starts_with(&["migrations"]) {
            instances::authorize_local(actor)?;
        }
        if method == "GET" {
            if parts == ["isolation", "capabilities"] && query.is_empty() {
                instances::authorize_local(actor)?;
                return Ok(isolation::capabilities());
            }
            if parts == ["migrations", "target"] && query.is_empty() {
                return self.migration_target().await;
            }
            return self.read(&parts, query, actor).await;
        }
        if !query.is_empty() {
            return Err(CoreError::invalid(
                "Mutations do not accept query parameters",
            ));
        }
        let key = key.ok_or_else(|| CoreError::invalid("An Idempotency-Key is required"))?;
        if key.is_empty()
            || key.len() > 128
            || !key.bytes().all(|byte| byte.is_ascii_graphic())
            || serde_json::to_vec(&body)?.len() > 16_384
        {
            return Err(CoreError::invalid(
                "Invalid idempotency key or request size",
            ));
        }
        if let ["instances", id, "files", action @ ("list" | "read")] = parts.as_slice()
            && method == "POST"
        {
            return self.read_project_file(id, action, body).await;
        }
        if let ["instances", id, "database", "leveldb", "inspect"] = parts.as_slice()
            && method == "POST"
        {
            return self.inspect_leveldb(id, body).await;
        }
        if method == "POST" {
            match parts.as_slice() {
                ["instances", id, "database", "sqlite", action] => {
                    return self.read_instance_sqlite(id, action, body).await;
                }
                [
                    "instances",
                    id,
                    "database",
                    "redis",
                    action @ ("scan" | "read" | "write-preview"),
                ] => {
                    return self.read_instance_redis(id, action, body).await;
                }
                ["instances", id, "database", "redis", "write"] => {
                    return self.write_instance_redis(id, body, key).await;
                }
                ["instances", id, "backups", "sqlite", "list"] => {
                    return self.list_sqlite_backups(id, body).await;
                }
                ["instances", id, "backups", "sqlite", "preview"] => {
                    return self.preview_sqlite_restore(id, body).await;
                }
                ["instances", id, "backups", "instance", "list"] => {
                    return self.list_instance_snapshots(id, body).await;
                }
                ["instances", id, "migration", "ticket"] => {
                    return self.migration_ticket(id, body).await;
                }
                _ => {}
            }
        }
        if let [
            "instances",
            id,
            "config",
            "files",
            action @ ("read" | "preview" | "history"),
        ] = parts.as_slice()
            && method == "POST"
        {
            return self.read_config_file(id, action, body).await;
        }
        if let [
            "instances",
            id,
            "config",
            "guoba",
            action @ ("schema" | "read" | "validate" | "resolve"),
        ] = parts.as_slice()
            && method == "POST"
        {
            return self.request_guoba(id, action, body).await;
        }
        self.mutate(method, path, &parts, body, actor, key).await
    }

    pub async fn backup(&self) -> Result<PathBuf> {
        let _guard = self.inner.writer.lock().await;
        consistent_backup(&self.inner.pool, &self.inner.root).await
    }

    pub async fn prepare_desktop_update(&self) -> Result<()> {
        let _barrier = self.inner.writer.lock().await;
        self.ensure_accepting()?;
        let busy: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM instances WHERE desired_state!='stopped' OR observed_state IN ('running','starting','stopping','backoff')) OR EXISTS(SELECT 1 FROM tasks WHERE state IN ('pending','running','paused','cancel_requested')) OR EXISTS(SELECT 1 FROM instance_processes WHERE ended_at IS NULL) OR EXISTS(SELECT 1 FROM runtime_leases) OR EXISTS(SELECT 1 FROM instance_processes p WHERE p.generation=(SELECT MAX(generation) FROM instance_processes WHERE instance_id=p.instance_id) AND p.reason IN ('database_shutdown_unconfirmed','tree_cleanup_unconfirmed'))")
            .fetch_one(self.pool()).await?;
        if busy {
            return Err(CoreError::conflict(
                "OWNER_UPDATE_BUSY",
                "Stop instances cleanly and let active tasks finish before updating",
            ));
        }
        self.inner.stopping.store(true, Ordering::Release);
        self.inner.wake.notify_waiters();
        Ok(())
    }

    pub async fn shutdown(&self) -> Result<()> {
        self.inner.stopping.store(true, Ordering::Release);
        self.inner.wake.notify_waiters();
        {
            let _claim_barrier = self.inner.writer.lock().await;
        }
        while self.inner.active.load(Ordering::Acquire) != 0
            || !self.inner.scheduler_stopped.load(Ordering::Acquire)
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let instance_shutdown = self.shutdown_instances().await;
        if let Some(bridge) = &self.inner.bridge {
            bridge.shutdown().await;
        }
        if let Err(error) = self.poll_bridge().await {
            tracing::warn!(code=%error.code, "Final optional Bridge history could not be persisted");
        }
        let recovered = self.recover().await;
        self.inner.config_queue.lock().await.clear();
        close_pool(&self.inner.pool).await;
        instance_shutdown.and(recovered)
    }
}

async fn close_pool(pool: &SqlitePool) {
    loop {
        pool.close().await;
        if pool.size() == 0 {
            break;
        }
    }
}

fn reject_link(path: &Path) -> Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => {
            let is_link = metadata.file_type().is_symlink();
            #[cfg(windows)]
            let is_link = {
                use std::os::windows::fs::MetadataExt;
                is_link || metadata.file_attributes() & 0x400 != 0
            };
            if is_link {
                return Err(CoreError::new(
                    "UNSAFE_PATH",
                    "A state path contains a link or reparse point",
                    400,
                ));
            }
            if metadata.is_file() && file_link_count(path, &metadata)? > 1 {
                return Err(CoreError::new(
                    "UNSAFE_PATH",
                    "A state file has multiple hard links",
                    400,
                ));
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn check_database_paths(state: &Path) -> Result<()> {
    for name in [
        "manager.sqlite",
        "manager.sqlite-wal",
        "manager.sqlite-shm",
        "manager.sqlite-journal",
    ] {
        reject_link(&state.join(name))?;
    }
    Ok(())
}

#[cfg(unix)]
fn file_link_count(_path: &Path, metadata: &std::fs::Metadata) -> Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(metadata.nlink())
}

#[cfg(windows)]
fn file_link_count(path: &Path, _metadata: &std::fs::Metadata) -> Result<u64> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        GetFileInformationByHandle,
    };
    let handle = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let mut information: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(handle.as_raw_handle(), &mut information) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    if information.dwFileAttributes & 0x400 != 0 {
        return Err(CoreError::new(
            "UNSAFE_PATH",
            "A state file is a reparse point",
            400,
        ));
    }
    Ok(u64::from(information.nNumberOfLinks))
}

#[cfg(not(any(unix, windows)))]
fn file_link_count(_path: &Path, _metadata: &std::fs::Metadata) -> Result<u64> {
    Err(CoreError::new(
        "UNSUPPORTED_PLATFORM",
        "File link checks are unavailable",
        400,
    ))
}

fn migration_checksum(sql: &str) -> String {
    hex(&Sha256::digest(sql.replace("\r\n", "\n").as_bytes()))
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64
}

fn identifier() -> String {
    let mut bytes = [0_u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    hex(&bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

async fn migrate(pool: &SqlitePool, root: &Path) -> Result<()> {
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(pool)
        .await?;
    if version < 0 || version as usize > MIGRATIONS.len() {
        return Err(CoreError::conflict(
            "SCHEMA_TOO_NEW",
            "This database requires a different application version",
        ));
    }
    if version > 0 {
        let rows = sqlx::query("SELECT version, checksum FROM schema_migrations ORDER BY version")
            .fetch_all(pool)
            .await?;
        if rows.len() != version as usize {
            return Err(CoreError::conflict(
                "SCHEMA_MISMATCH",
                "Migration history is incomplete",
            ));
        }
        for (index, row) in rows.into_iter().enumerate() {
            let recorded: i64 = row.try_get("version")?;
            let checksum: String = row.try_get("checksum")?;
            if recorded != index as i64 + 1 || checksum != migration_checksum(MIGRATIONS[index]) {
                return Err(CoreError::conflict(
                    "SCHEMA_MISMATCH",
                    "Migration history does not match this build",
                ));
            }
        }
        if version as usize != MIGRATIONS.len() {
            consistent_backup(pool, root).await?;
        }
    } else {
        let tables: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
        )
        .fetch_one(pool)
        .await?;
        if tables != 0 {
            return Err(CoreError::conflict(
                "UNKNOWN_SCHEMA",
                "Refusing to migrate an unrecognized database",
            ));
        }
    }
    let mut transaction = pool.begin().await?;
    for (index, migration) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        sqlx::raw_sql(*migration).execute(&mut *transaction).await?;
        sqlx::query(
            "INSERT INTO schema_migrations(version, checksum, applied_at) VALUES (?, ?, ?)",
        )
        .bind(index as i64 + 1)
        .bind(migration_checksum(migration))
        .bind(now())
        .execute(&mut *transaction)
        .await?;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "PRAGMA user_version = {}",
            index + 1
        )))
        .execute(&mut *transaction)
        .await?;
    }
    sqlx::query("INSERT OR IGNORE INTO settings(singleton, revision, value) VALUES (1, 0, ?)")
        .bind(serde_json::to_string(&Settings::default())?)
        .execute(&mut *transaction)
        .await?;
    sqlx::query("INSERT OR IGNORE INTO migration_host(singleton,id) VALUES (1,?)")
        .bind(identifier())
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    Ok(())
}

async fn consistent_backup(pool: &SqlitePool, root: &Path) -> Result<PathBuf> {
    let directory = root.join("backups");
    reject_link(&directory)?;
    std::fs::create_dir_all(&directory)?;
    reject_link(root)?;
    reject_link(&directory)?;
    check_database_paths(&root.join("state"))?;
    let target = directory.join(format!("manager-{}-{}.sqlite", now(), identifier()));
    let target_text = target
        .to_str()
        .ok_or_else(|| CoreError::invalid("Backup path is not Unicode"))?;
    sqlx::query("VACUUM INTO ?")
        .bind(target_text)
        .execute(pool)
        .await?;
    reject_link(&directory)?;
    reject_link(&target)?;
    Ok(target)
}

async fn settings(connection: &mut SqliteConnection) -> Result<Settings> {
    let encoded: String = sqlx::query_scalar("SELECT value FROM settings WHERE singleton = 1")
        .fetch_one(connection)
        .await?;
    Ok(serde_json::from_str(&encoded)?)
}

async fn record(
    transaction: &mut Transaction<'_, Sqlite>,
    actor: &str,
    event_type: &str,
    instance_id: Option<&str>,
    task_id: Option<&str>,
    data: Value,
) -> Result<()> {
    let timestamp = now();
    let request_id = match current_request_id() {
        Some(request_id) => Some(request_id),
        None => match task_id {
            Some(id) => {
                sqlx::query_scalar::<_, Option<String>>(
                    "SELECT origin_request_id FROM tasks WHERE id=?",
                )
                .bind(id)
                .fetch_one(&mut **transaction)
                .await?
            }
            None => None,
        },
    };
    let seq: i64 = sqlx::query_scalar(
        "INSERT INTO events(timestamp, event_type, instance_id, task_id, data) VALUES (?, ?, ?, ?, ?) RETURNING seq",
    )
    .bind(timestamp).bind(event_type).bind(instance_id).bind(task_id)
    .bind(serde_json::to_string(&data)?)
    .fetch_one(&mut **transaction).await?;
    sqlx::query("INSERT INTO audit(timestamp, actor, action, resource, outcome, event_seq, request_id) VALUES (?, ?, ?, ?, 'success', ?, ?)")
        .bind(timestamp).bind(actor).bind(event_type).bind(task_id.or(instance_id)).bind(seq).bind(request_id)
        .execute(&mut **transaction).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        future::{Future, poll_fn},
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        task::Poll,
        time::Duration,
    };

    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
    use tokio::sync::Notify;

    #[test]
    fn linked_sqlite_meets_wal_security_floor() {
        assert!(unsafe { libsqlite3_sys::sqlite3_libversion_number() } >= 3_054_000);
    }

    #[tokio::test]
    async fn pool_shutdown_drains_a_connection_returning_after_close_begins() {
        let directory = tempfile::tempdir().unwrap();
        let original = directory.path().join("original");
        let relocated = directory.path().join("relocated");
        std::fs::create_dir(&original).unwrap();
        let armed = Arc::new(AtomicBool::new(false));
        let entered = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let callback_armed = Arc::clone(&armed);
        let callback_entered = Arc::clone(&entered);
        let callback_release = Arc::clone(&release);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .after_release(move |_, _| {
                let armed = Arc::clone(&callback_armed);
                let entered = Arc::clone(&callback_entered);
                let release = Arc::clone(&callback_release);
                Box::pin(async move {
                    if armed.swap(false, Ordering::AcqRel) {
                        entered.notify_one();
                        release.notified().await;
                    }
                    Ok(true)
                })
            })
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(original.join("manager.sqlite"))
                    .create_if_missing(true),
            )
            .await
            .unwrap();
        let mut connection = pool.acquire().await.unwrap();
        sqlx::query("CREATE TABLE shutdown_probe (id INTEGER PRIMARY KEY)")
            .execute(&mut *connection)
            .await
            .unwrap();
        armed.store(true, Ordering::Release);
        drop(connection);
        tokio::time::timeout(Duration::from_secs(5), entered.notified())
            .await
            .unwrap();
        let closing = super::close_pool(&pool);
        tokio::pin!(closing);
        let readiness = poll_fn(|context| Poll::Ready(closing.as_mut().poll(context))).await;
        assert!(readiness.is_pending());
        assert!(pool.is_closed());
        assert_eq!(pool.size(), 1);
        release.notify_one();
        tokio::time::timeout(Duration::from_secs(5), closing)
            .await
            .unwrap();
        assert_eq!(pool.size(), 0);
        std::fs::rename(&original, &relocated).unwrap();
        assert!(relocated.join("manager.sqlite").is_file());
    }

    #[test]
    fn migration_checksums_ignore_checkout_line_endings() {
        let source = "CREATE TABLE sample (id INTEGER);\nINSERT INTO sample VALUES (1);\n";
        assert_eq!(
            super::migration_checksum(source),
            super::migration_checksum(&source.replace('\n', "\r\n"))
        );
    }
}
