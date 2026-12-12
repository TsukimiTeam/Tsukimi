use std::{
    collections::BTreeMap,
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Row, Sqlite, SqliteConnection, Transaction, sqlite::SqliteRow};
use tsukimi_framework::ProjectRoot;
use tsukimi_runtime::BridgeArtifact;
use tsukimi_supervisor::LaunchSpec;

use crate::{
    CoreError, Engine, Result, hex,
    instances::{detail, require_confirmation},
    model::page_query,
    now, record,
};

pub(crate) const BRIDGE_SOURCE: &[u8] =
    include_bytes!("../../../packages/manager-bridge/artifact/index.js");
const BRIDGE_PINS: &str = include_str!("../../../packages/manager-bridge/framework-pins.json");
const ADAPTERS: &str = include_str!("../../../manifests/adapters/phase04.json");

pub(crate) fn bridge_install_review() -> Value {
    json!({"version":"0.1.0","sha256":hex(&Sha256::digest(BRIDGE_SOURCE)),"frameworkPinsSha256":hex(&Sha256::digest(BRIDGE_PINS)),"advancedMonitoring":false})
}

pub(crate) struct ActiveBridge {
    pub launch: crate::bridge::BridgeLaunch,
    _artifact: BridgeArtifact,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BridgeConfiguration {
    pub revision: i64,
    pub artifact_sha256: Option<String>,
    pub version: Option<String>,
    pub previous_sha256: Option<String>,
    pub enabled: bool,
    pub advanced_monitoring: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ConfigureBridge {
    revision: i64,
    action: String,
    confirmed: bool,
    advanced_monitoring: Option<bool>,
}

pub(crate) async fn bridge_configuration(
    connection: &mut SqliteConnection,
    id: &str,
) -> Result<BridgeConfiguration> {
    let row = sqlx::query("SELECT b.*,a.version FROM instance_bridge b LEFT JOIN bridge_artifacts a ON a.sha256=b.artifact_sha256 WHERE b.instance_id=?")
        .bind(id).fetch_optional(connection).await?;
    match row {
        Some(row) => Ok(BridgeConfiguration {
            revision: row.try_get("revision")?,
            artifact_sha256: row.try_get("artifact_sha256")?,
            version: row.try_get("version")?,
            previous_sha256: row.try_get("previous_sha256")?,
            enabled: row.try_get("enabled")?,
            advanced_monitoring: row.try_get("advanced_monitoring")?,
        }),
        None => Ok(BridgeConfiguration {
            revision: 0,
            artifact_sha256: None,
            version: None,
            previous_sha256: None,
            enabled: false,
            advanced_monitoring: true,
        }),
    }
}

impl Engine {
    pub fn bridge_listener_available(&self) -> bool {
        self.inner.bridge.is_some()
    }

    pub(crate) async fn prepare_bridge(
        &self,
        id: &str,
        session_id: &str,
        node_version: &str,
        launch: &mut LaunchSpec,
    ) -> Result<Option<ActiveBridge>> {
        let _guard = self.inner.writer.lock().await;
        let mut connection = self.pool().acquire().await?;
        let configuration = bridge_configuration(&mut connection, id).await?;
        if !configuration.enabled {
            return Ok(None);
        }
        let row = detail(&mut connection, id).await?;
        let framework: String = row.try_get("framework")?;
        if node_version != "24.14.1" && !(framework == "trss" && node_version == "24.6.0") {
            return Err(CoreError::new(
                "BRIDGE_NODE_UNSUPPORTED",
                "Select Node 24.14.1 for Bridge, or Node 24.6.0 for TRSS",
                422,
            ));
        }
        let bridge = self.inner.bridge.as_ref().ok_or_else(|| {
            CoreError::new(
                "BRIDGE_UNAVAILABLE",
                "The optional local Bridge endpoint is unavailable",
                503,
            )
        })?;
        let digest = configuration
            .artifact_sha256
            .ok_or_else(CoreError::internal)?;
        let artifact = sqlx::query("SELECT source,pins FROM bridge_artifacts WHERE sha256=?")
            .bind(&digest)
            .fetch_one(&mut *connection)
            .await?;
        let source: Vec<u8> = artifact.try_get("source")?;
        let pins: String = artifact.try_get("pins")?;
        let root = self.inner.root.clone();
        let (project, artifact) = crate::instances::blocking(move || {
            let project = verify_bridge_project(&row, &pins)?;
            let artifact = BridgeArtifact::prepare(&root, &digest, &source)?;
            Ok((project, artifact))
        })
        .await?;
        let project_root = project
            .path()
            .to_str()
            .ok_or_else(|| CoreError::invalid("A Unicode Bridge project root is required"))?;
        let project_root = project_root.strip_prefix("\\\\?\\").unwrap_or(project_root);
        let credentials = bridge.reserve(id, session_id)?;
        let guoba_grants = crate::bridge_guoba::grants(&mut connection, id).await?;
        sqlx::query("UPDATE instance_bridge SET last_error_code=NULL WHERE instance_id=?")
            .bind(id)
            .execute(&mut *connection)
            .await?;
        launch.arguments.splice(
            0..0,
            ["--import".into(), optional_import(artifact.module_url())?],
        );
        for (name, value) in [
            ("TSUKIMI_BRIDGE_URL", credentials.url.clone()),
            ("TSUKIMI_BRIDGE_TOKEN", credentials.token.clone()),
            ("TSUKIMI_BRIDGE_INSTANCE_ID", id.into()),
            ("TSUKIMI_BRIDGE_SESSION_ID", session_id.into()),
            ("TSUKIMI_BRIDGE_FRAMEWORK", framework),
            ("TSUKIMI_BRIDGE_FRAMEWORK_ROOT", project_root.into()),
            (
                "TSUKIMI_BRIDGE_ADVANCED_MONITORING",
                configuration.advanced_monitoring.to_string(),
            ),
            (
                "TSUKIMI_BRIDGE_GUOBA_GRANTS",
                serde_json::to_string(&guoba_grants)?,
            ),
        ] {
            launch.environment.insert(name.into(), value);
        }
        Ok(Some(ActiveBridge {
            launch: credentials,
            _artifact: artifact,
        }))
    }

    pub(crate) async fn bridge_unavailable(&self, id: &str, code: &str) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let changed = sqlx::query(
            "UPDATE instance_bridge SET last_error_code=? WHERE instance_id=? AND enabled=1",
        )
        .bind(code)
        .bind(id)
        .execute(&mut *transaction)
        .await?
        .rows_affected();
        if changed != 0 {
            sqlx::query("UPDATE instances SET bridge_connectivity='incompatible' WHERE id=?")
                .bind(id)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub(crate) async fn recover_bridge(&self) -> Result<()> {
        sqlx::query("UPDATE instances SET bridge_connectivity=CASE WHEN NOT EXISTS(SELECT 1 FROM instance_bridge WHERE instance_id=instances.id AND enabled=1) THEN 'unavailable' WHEN bridge_connectivity IN ('connecting','ready','stale') THEN 'stale' WHEN bridge_connectivity='incompatible' THEN 'incompatible' ELSE 'unavailable' END")
            .execute(self.pool()).await?;
        Ok(())
    }

    pub(crate) fn start_bridge_monitor(&self) {
        let weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(250)).await;
                let Some(inner) = weak.upgrade() else {
                    break;
                };
                if inner.stopping.load(Ordering::Acquire) {
                    break;
                }
                let engine = Engine { inner };
                if let Err(error) = engine.poll_bridge().await {
                    tracing::warn!(code=%error.code, "Bridge history could not be persisted");
                }
            }
        });
    }

    pub(crate) async fn poll_bridge(&self) -> Result<()> {
        let Some(bridge) = &self.inner.bridge else {
            return Ok(());
        };
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let rows = sqlx::query("SELECT instance_id,enabled FROM instance_bridge")
            .fetch_all(&mut *transaction)
            .await?;
        for row in rows {
            let id: String = row.try_get("instance_id")?;
            let enabled: bool = row.try_get("enabled")?;
            let Some(mut status) = bridge.status(&id) else {
                continue;
            };
            if !enabled {
                bridge.revoke(&id, &status.session_id);
                status = bridge.status(&id).unwrap_or(status);
            }
            let previous: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(revision),0) FROM bridge_history WHERE instance_id=? AND session_id=?")
                .bind(&id).bind(&status.session_id).fetch_one(&mut *transaction).await?;
            for notice in bridge.history(&id, previous as u64) {
                sqlx::query("INSERT OR IGNORE INTO bridge_history(instance_id,session_id,timestamp,kind,revision,data) VALUES (?,?,?,?,?,?)")
                    .bind(&id).bind(&notice.session_id).bind(notice.timestamp).bind(&notice.kind).bind(notice.revision as i64)
                    .bind(serde_json::to_string(&notice)?).execute(&mut *transaction).await?;
            }
            if let Some(snapshot) = &status.snapshot {
                let accounts = json!({"accounts":snapshot.accounts,"observedSince":status.accounts_observed_since,"fresh":status.fresh});
                let encoded = serde_json::to_string(&accounts)?;
                let previous_accounts: Option<String> = sqlx::query_scalar("SELECT data FROM bridge_history WHERE instance_id=? AND kind='accounts' ORDER BY seq DESC LIMIT 1")
                    .bind(&id).fetch_optional(&mut *transaction).await?;
                if previous_accounts.as_deref() != Some(&encoded) {
                    sqlx::query("INSERT OR IGNORE INTO bridge_history(instance_id,session_id,timestamp,kind,revision,data) VALUES (?,?,?,'accounts',?,?)")
                        .bind(&id).bind(&status.session_id).bind(now()).bind(status.revision as i64).bind(encoded).execute(&mut *transaction).await?;
                }
            }
            let state = match status.state {
                crate::bridge::BridgeState::Connecting => "connecting",
                crate::bridge::BridgeState::Ready => "ready",
                crate::bridge::BridgeState::Stale => "stale",
                crate::bridge::BridgeState::Revoked => "unavailable",
                crate::bridge::BridgeState::Incompatible => "incompatible",
            };
            let changed = sqlx::query("UPDATE instances SET bridge_connectivity=? WHERE id=? AND bridge_connectivity!=? AND ?=(SELECT session_id FROM instance_processes WHERE instance_id=? ORDER BY generation DESC LIMIT 1)")
                .bind(state).bind(&id).bind(state).bind(&status.session_id).bind(&id).execute(&mut *transaction).await?.rows_affected();
            if changed != 0 {
                record(
                    &mut transaction,
                    "local",
                    "instance.bridgeConnectivity",
                    Some(&id),
                    None,
                    json!({"state":state,"sessionId":status.session_id}),
                )
                .await?;
            }
            sqlx::query("DELETE FROM bridge_history WHERE instance_id=? AND seq NOT IN (SELECT seq FROM bridge_history WHERE instance_id=? ORDER BY seq DESC LIMIT 1000)")
                .bind(&id).bind(&id).execute(&mut *transaction).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub(crate) async fn read_bridge(&self, id: &str) -> Result<Value> {
        let mut connection = self.pool().acquire().await?;
        let row = detail(&mut connection, id).await?;
        let framework: String = row.try_get("framework")?;
        let configuration = bridge_configuration(&mut connection, id).await?;
        let latest_session: Option<String> = sqlx::query_scalar("SELECT session_id FROM instance_processes WHERE instance_id=? ORDER BY generation DESC LIMIT 1").bind(id).fetch_optional(&mut *connection).await?;
        let runtime = self
            .inner
            .bridge
            .as_ref()
            .and_then(|bridge| bridge.status(id))
            .filter(|status| latest_session.as_deref() == Some(&status.session_id));
        let last_error: Option<String> =
            sqlx::query_scalar("SELECT last_error_code FROM instance_bridge WHERE instance_id=?")
                .bind(id)
                .fetch_optional(&mut *connection)
                .await?
                .flatten();
        let registry: Value = serde_json::from_str(ADAPTERS)?;
        let adapters = registry["adapters"]
            .as_array()
            .ok_or_else(CoreError::internal)?
            .iter()
            .filter(|adapter| adapter["framework"] == framework)
            .collect::<Vec<_>>();
        Ok(
            json!({"configuration":configuration,"runtime":runtime,"listenerAvailable":self.bridge_listener_available(),"bundledVersion":"0.1.0","bundledSha256":hex(&Sha256::digest(BRIDGE_SOURCE)),"lastErrorCode":last_error,"accountAdapters":adapters}),
        )
    }

    pub(crate) async fn configure_bridge(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &str,
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        if body
            .get("advancedMonitoring")
            .is_some_and(|value| !value.is_boolean())
        {
            return Err(CoreError::invalid(
                "advancedMonitoring must be boolean when supplied",
            ));
        }
        let input: ConfigureBridge = serde_json::from_value(body)
            .map_err(|_| CoreError::invalid("Invalid Bridge configuration"))?;
        if input.revision < 0 {
            return Err(CoreError::invalid("Bridge revision cannot be negative"));
        }
        require_confirmation(input.confirmed)?;
        let row = detail(transaction, id).await?;
        let mut next = bridge_configuration(transaction, id).await?;
        if input.revision != next.revision {
            return Err(CoreError::conflict(
                "REVISION_CONFLICT",
                "Reload Bridge configuration before saving",
            ));
        }
        if !matches!(input.action.as_str(), "disable" | "revoke") {
            let occupied: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM runtime_leases WHERE instance_id=?) OR EXISTS(SELECT 1 FROM tasks WHERE resource=? AND state IN ('pending','running','cancel_requested','paused'))")
                .bind(id).bind(format!("instance:{id}")).fetch_one(&mut **transaction).await?;
            if occupied
                || matches!(
                    row.try_get::<&str, _>("observed_state")?,
                    "running" | "starting" | "stopping" | "backoff"
                )
            {
                return Err(CoreError::conflict(
                    "INSTANCE_ACTIVE",
                    "Stop and reconcile this instance before changing its Bridge artifact",
                ));
            }
        }
        if input.advanced_monitoring.is_some()
            && input.action != "monitoring"
            && input.action != "install"
        {
            return Err(CoreError::invalid(
                "Monitoring preference is accepted only for install or monitoring",
            ));
        }
        match input.action.as_str() {
            "install" => {
                verify_bridge_project(&row, BRIDGE_PINS)?;
                let digest = hex(&Sha256::digest(BRIDGE_SOURCE));
                BridgeArtifact::prepare(&self.inner.root, &digest, BRIDGE_SOURCE)?;
                if next.artifact_sha256.as_deref() != Some(&digest) {
                    next.previous_sha256 = next.artifact_sha256.take();
                    next.artifact_sha256 = Some(digest.clone());
                }
                next.version = Some("0.1.0".into());
                next.enabled = true;
                next.advanced_monitoring = input.advanced_monitoring.unwrap_or(true);
                // An adapter review can change while the bundled JavaScript stays byte-identical.
                // Refresh the reviewed profiles on explicit install, including older portable stores.
                sqlx::query("INSERT INTO bridge_artifacts(sha256,version,source,pins,installed_at) VALUES (?, '0.1.0', ?, ?, ?) ON CONFLICT(sha256) DO UPDATE SET pins=excluded.pins WHERE bridge_artifacts.source=excluded.source")
                    .bind(&digest).bind(BRIDGE_SOURCE).bind(BRIDGE_PINS).bind(now()).execute(&mut **transaction).await?;
            }
            "enable" | "rollback" => {
                if input.action == "rollback" {
                    if next.previous_sha256.is_none() {
                        return Err(CoreError::conflict(
                            "BRIDGE_ROLLBACK_UNAVAILABLE",
                            "No previously installed artifact is available",
                        ));
                    }
                    std::mem::swap(&mut next.artifact_sha256, &mut next.previous_sha256);
                }
                let digest = next.artifact_sha256.as_deref().ok_or_else(|| {
                    CoreError::conflict(
                        "BRIDGE_NOT_INSTALLED",
                        "Install a reviewed Bridge artifact first",
                    )
                })?;
                let artifact =
                    sqlx::query("SELECT version,pins FROM bridge_artifacts WHERE sha256=?")
                        .bind(digest)
                        .fetch_one(&mut **transaction)
                        .await?;
                verify_bridge_project(&row, &artifact.try_get::<String, _>("pins")?)?;
                next.version = Some(artifact.try_get("version")?);
                next.enabled = true;
            }
            "disable" | "revoke" => next.enabled = false,
            "uninstall" => {
                next.artifact_sha256 = None;
                next.previous_sha256 = None;
                next.version = None;
                next.enabled = false;
            }
            "monitoring" => {
                next.advanced_monitoring = input
                    .advanced_monitoring
                    .ok_or_else(|| CoreError::invalid("Specify advancedMonitoring"))?
            }
            _ => return Err(CoreError::invalid("Unknown Bridge operation")),
        }
        next.revision = next
            .revision
            .checked_add(1)
            .ok_or_else(CoreError::internal)?;
        sqlx::query("INSERT INTO instance_bridge(instance_id,revision,artifact_sha256,previous_sha256,enabled,advanced_monitoring) VALUES (?,?,?,?,?,?) ON CONFLICT(instance_id) DO UPDATE SET revision=excluded.revision,artifact_sha256=excluded.artifact_sha256,previous_sha256=excluded.previous_sha256,enabled=excluded.enabled,advanced_monitoring=excluded.advanced_monitoring,last_error_code=NULL")
            .bind(id).bind(next.revision).bind(&next.artifact_sha256).bind(&next.previous_sha256).bind(next.enabled).bind(next.advanced_monitoring).execute(&mut **transaction).await?;
        if !next.enabled {
            sqlx::query("UPDATE instances SET bridge_connectivity='unavailable' WHERE id=?")
                .bind(id)
                .execute(&mut **transaction)
                .await?;
        }
        record(
            transaction,
            actor,
            "instance.bridgeConfigured",
            Some(id),
            None,
            json!({"revision":next.revision,"action":input.action,"enabled":next.enabled}),
        )
        .await?;
        Ok(serde_json::to_value(next)?)
    }

    pub(crate) async fn read_bridge_history(&self, id: &str, query: &str) -> Result<Value> {
        let (after, limit) = page_query(query)?;
        let mut transaction = self.pool().begin().await?;
        detail(&mut transaction, id).await?;
        let mut rows = sqlx::query(
            "SELECT * FROM bridge_history WHERE instance_id=? AND seq>? ORDER BY seq LIMIT ?",
        )
        .bind(id)
        .bind(after)
        .bind(limit + 1)
        .fetch_all(&mut *transaction)
        .await?;
        let total = rows.len();
        rows.truncate(limit as usize);
        let mut bytes = 0;
        let mut cursor = after;
        let mut items = Vec::new();
        for row in rows {
            let data: String = row.try_get("data")?;
            bytes += data.len() + 256;
            if bytes > 256 * 1024 && !items.is_empty() {
                break;
            }
            cursor = row.try_get("seq")?;
            items.push(json!({"seq":cursor,"instanceId":id,"sessionId":row.try_get::<String,_>("session_id")?,
                "timestamp":row.try_get::<i64,_>("timestamp")?,"kind":row.try_get::<String,_>("kind")?,
                "data":serde_json::from_str::<Value>(&data)?}));
        }
        let has_more = total > items.len();
        transaction.commit().await?;
        Ok(json!({"items":items,"cursor":cursor,"hasMore":has_more}))
    }
}

fn optional_import(url: &str) -> Result<String> {
    use std::fmt::Write;
    let source = format!(
        "try {{ await import({}); }} catch {{ delete process.env.TSUKIMI_BRIDGE_TOKEN; }}",
        serde_json::to_string(url)?
    );
    let mut module = String::from("data:text/javascript,");
    for byte in source.bytes() {
        if byte.is_ascii_alphanumeric() {
            module.push(char::from(byte));
        } else {
            write!(&mut module, "%{byte:02X}").map_err(|_| CoreError::internal())?;
        }
    }
    Ok(module)
}

#[derive(Deserialize)]
struct Pin {
    commit: String,
    files: BTreeMap<String, String>,
    #[serde(default)]
    compatible: Vec<Pin>,
}

fn bridge_source_digest(bytes: &[u8]) -> String {
    // Git for Windows can check out JavaScript with CRLF. Preserve every other byte.
    let mut hash = Sha256::new();
    for line in bytes.split_inclusive(|byte| *byte == b'\n') {
        if let Some(content) = line.strip_suffix(b"\r\n") {
            hash.update(content);
            hash.update(b"\n");
        } else {
            hash.update(line);
        }
    }
    hex(&hash.finalize())
}

impl Pin {
    fn matches(&self, observed: &BTreeMap<String, String>) -> bool {
        // Match an entire reviewed source tree. Never mix files from different releases.
        self.files == *observed
            || self.compatible.iter().any(|pin| {
                pin.files == *observed
                    && pin.commit.len() == 40
                    && pin.commit.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
    }
}

pub(crate) fn verify_bridge_project(row: &SqliteRow, pins: &str) -> Result<ProjectRoot> {
    let framework: &str = row.try_get("framework")?;
    let pins: BTreeMap<String, Pin> = serde_json::from_str(pins)?;
    let pin = pins.get(framework).ok_or_else(|| {
        CoreError::new(
            "BRIDGE_FRAMEWORK_UNSUPPORTED",
            "This framework has no reviewed Bridge adapter",
            422,
        )
    })?;
    let provider: tsukimi_framework::FrameworkProvider = serde_json::from_value(json!(framework))?;
    if pin.files.len() < 3 || pin.commit != tsukimi_framework::framework_info(provider).commit {
        return Err(CoreError::internal());
    }
    let project = crate::instances::open_registered(row)?;
    let mut observed = BTreeMap::new();
    for name in pin.files.keys() {
        let bytes = project.read_bytes(name, 1024 * 1024)?;
        observed.insert(name.clone(), bridge_source_digest(&bytes));
    }
    if !pin.matches(&observed) {
        return Err(CoreError::new(
            "BRIDGE_FRAMEWORK_UNSUPPORTED",
            "Bridge requires a reviewed framework version. Basic controls and logs remain available.",
            422,
        ));
    }
    project.ensure_current()?;
    Ok(project)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_accepts_only_complete_reviewed_profiles_and_git_line_endings() {
        let pins: BTreeMap<String, Pin> = serde_json::from_str(BRIDGE_PINS).unwrap();
        let trss = &pins["trss"];
        assert!(trss.matches(&trss.files));
        let mut imported = trss.compatible[0].files.clone();
        assert!(trss.matches(&imported));
        assert!(!pins["miao"].matches(&imported));
        imported.insert("lib/bot.js".into(), trss.files["lib/bot.js"].clone());
        assert!(!trss.matches(&imported));
        imported.remove("app.js");
        assert!(!trss.matches(&imported));
        assert_eq!(
            bridge_source_digest(b"a\r\nb\r\n"),
            bridge_source_digest(b"a\nb\n")
        );
        assert_ne!(bridge_source_digest(b"a\rb"), bridge_source_digest(b"ab"));
        assert_ne!(
            bridge_source_digest(b"a\nb\n"),
            bridge_source_digest(b"a\nb")
        );
    }
}
