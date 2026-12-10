use std::{
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration,
};

use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::{Row, Sqlite, Transaction};
use tsukimi_runtime::{Provider, inspect_host_read_only};

use crate::{
    CoreError, Engine, Result,
    config_files::ensure_project_idle,
    hex,
    instances::{blocking, configuration, detail, input, open_registered, require_confirmation},
    now, record,
};

const PLAN_LIFETIME_MS: i64 = 5 * 60 * 1000;
const REPAIR_ACTION: &str = "useAutomaticManagedDatabasePort";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RepairInput {
    expected_revision: u64,
    expires_at: i64,
    token: String,
    confirmed: bool,
}

fn check(
    id: &'static str,
    observation: (&'static str, &'static str, &'static str),
    evidence: Value,
    suggestion: Option<&'static str>,
) -> Value {
    let (status, code, confidence) = observation;
    json!({"id":id,"status":status,"code":code,"confidence":confidence,"evidence":evidence,"suggestion":suggestion})
}

fn listening(port: u16) -> bool {
    TcpStream::connect_timeout(
        &SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        Duration::from_millis(200),
    )
    .is_ok()
}

fn stale_plan() -> CoreError {
    CoreError::conflict(
        "DIAGNOSTIC_PLAN_CHANGED",
        "The reviewed repair is invalid, expired, or the evidence changed; run diagnostics again",
    )
}

impl Engine {
    fn diagnostic_seal(&self, id: &str, revision: u64, port: u16, expires_at: i64) -> [u8; 32] {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.inner.diagnostic_key)
            .expect("HMAC accepts a fixed 32-byte key");
        mac.update(b"diagnostic:managed-port:v1:");
        mac.update(id.as_bytes());
        mac.update(&revision.to_be_bytes());
        mac.update(&port.to_be_bytes());
        mac.update(&expires_at.to_be_bytes());
        mac.finalize().into_bytes().into()
    }

    pub(crate) async fn instance_diagnostics(&self, id: &str, export: bool) -> Result<Value> {
        let mut connection = self.pool().acquire().await?;
        let row = detail(&mut connection, id).await?;
        let state: String = row.try_get("observed_state")?;
        let desired: String = row.try_get("desired_state")?;
        let settings = configuration(&row)?;
        let process = sqlx::query("SELECT database_process FROM instance_processes WHERE instance_id=? AND ended_at IS NULL")
            .bind(id).fetch_optional(&mut *connection).await?;
        let recorded_database = process
            .map(|process| process.try_get::<Option<String>, _>("database_process"))
            .transpose()?
            .flatten()
            .is_some();
        let has_logs: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM instance_logs WHERE instance_id=?)")
                .bind(id)
                .fetch_one(&mut *connection)
                .await?;
        let pruned = row.try_get::<i64, _>("logs_pruned_through")? > 0;
        let mut eligible = cfg!(windows)
            && settings.database.mode == "managed"
            && settings.database.port != 0
            && desired == "stopped"
            && matches!(state.as_str(), "stopped" | "failed");
        if eligible && let Err(error) = ensure_project_idle(&mut connection, id, "").await {
            if error.status != 409 {
                return Err(error);
            }
            eligible = false;
        }
        let bindings = sqlx::query("SELECT r.provider,r.ownership,r.health FROM runtime_bindings b JOIN runtime_inventory r ON r.id=b.runtime_id WHERE b.scope IN (?, '') ORDER BY b.scope='' LIMIT 16")
            .bind(id).fetch_all(&mut *connection).await?;
        drop(connection);

        let port = settings.database.port;
        let data_root = self.inner.root.clone();
        let (host, project, manifest, conflict) = blocking(move || {
            let host = inspect_host_read_only(&data_root);
            let project = open_registered(&row);
            let project_status = match &project {
                Ok(_) => ("ok", "PROJECT_IDENTITY_VERIFIED", "verified"),
                Err(error) if error.code == "PROJECT_IDENTITY_CHANGED" => {
                    ("issue", "PROJECT_IDENTITY_CHANGED", "verified")
                }
                Err(_) => ("unknown", "PROJECT_UNREADABLE", "unknown"),
            };
            let manifest_status = match project
                .as_ref()
                .ok()
                .and_then(|root| root.read_bytes("package.json", 256 * 1024).ok())
            {
                Some(bytes)
                    if serde_json::from_slice::<Value>(&bytes)
                        .is_ok_and(|value| value.is_object()) =>
                {
                    ("ok", "PACKAGE_MANIFEST_VALID", "verified")
                }
                Some(_) => ("issue", "PACKAGE_MANIFEST_INVALID", "verified"),
                None => ("unknown", "PACKAGE_MANIFEST_UNREADABLE", "unknown"),
            };
            Ok((
                host,
                project_status,
                manifest_status,
                project.is_ok() && eligible && listening(port),
            ))
        })
        .await?;

        let redis = if cfg!(windows) {
            Provider::RedisWindows
        } else {
            Provider::Valkey
        };
        let mut checks = Vec::new();
        for (category, provider) in [
            ("node", Provider::Node),
            ("pnpm", Provider::Pnpm),
            ("git", Provider::Git),
            ("redis", redis),
            ("browser", Provider::Browser),
            ("fonts", Provider::Fonts),
        ] {
            let binding = bindings
                .iter()
                .find(|row| row.get::<&str, _>("provider") == provider.id());
            let observation = match binding {
                Some(row)
                    if row
                        .try_get::<Option<String>, _>("health")?
                        .and_then(|encoded| serde_json::from_str::<Value>(&encoded).ok())
                        .is_some_and(|value| value["healthy"] == true) =>
                {
                    ("ok", "RUNTIME_HEALTH_PREVIOUSLY_VERIFIED", "recorded")
                }
                Some(_) => ("unknown", "BOUND_RUNTIME_UNVERIFIED", "recorded"),
                None if host.candidates.contains(&provider) => {
                    ("unknown", "UNVERIFIED_SYSTEM_CANDIDATE", "observed")
                }
                None => ("unknown", "NO_RUNTIME_BINDING", "recorded"),
            };
            checks.push(check(
                category,
                observation,
                json!(binding.is_some()),
                Some("reviewRuntimeInventory"),
            ));
        }
        checks.push(check(
            "abi",
            if host.architecture_matches {
                ("ok", "NATIVE_PROCESS_ARCHITECTURE", "observed")
            } else {
                ("issue", "PROCESS_ARCHITECTURE_MISMATCH", "observed")
            },
            json!(host.architecture_matches),
            None,
        ));
        checks.push(check(
            "nativeModules",
            ("unknown", "NO_NATIVE_MODULE_EXECUTION", "unknown"),
            Value::Null,
            Some("reviewNativeModuleCompatibility"),
        ));
        checks.push(check(
            "projectAccess",
            project,
            Value::Null,
            Some("reviewProjectAccess"),
        ));
        checks.push(check(
            "configuration",
            manifest,
            Value::Null,
            Some("reviewProjectConfiguration"),
        ));
        let disk = host
            .available_bytes
            .map(|bytes| bytes.min(9_007_199_254_740_991));
        checks.push(check(
            "disk",
            match disk {
                Some(bytes) if bytes < 64 * 1024 * 1024 => {
                    ("issue", "LOW_MANAGER_DISK_SPACE", "observed")
                }
                Some(_) => ("ok", "MANAGER_DISK_SPACE_OBSERVED", "observed"),
                None => ("unknown", "DISK_SPACE_UNAVAILABLE", "unknown"),
            },
            json!(disk),
            Some("reviewStorageCapacity"),
        ));
        checks.push(check(
            "port",
            if conflict {
                ("issue", "MANAGED_PORT_ACCEPTS_CONNECTION", "observed")
            } else if eligible {
                ("unknown", "PORT_NOT_CONFIRMED_AVAILABLE", "unknown")
            } else {
                ("unknown", "PORT_INSPECTION_NOT_APPLICABLE", "unknown")
            },
            json!(conflict.then_some(true)),
            conflict.then_some(REPAIR_ACTION),
        ));
        checks.push(check(
            "databaseOwner",
            if recorded_database {
                ("unknown", "DATABASE_OWNER_RECORDED_NOT_PROBED", "recorded")
            } else {
                (
                    "unknown",
                    "NO_ACTIVE_DATABASE_OWNER_OBSERVATION",
                    "recorded",
                )
            },
            json!(recorded_database),
            None,
        ));
        checks.push(check(
            "process",
            match state.as_str() {
                "running" => ("ok", "PROCESS_RUNNING_RECORDED", "recorded"),
                "stopped" => ("ok", "PROCESS_STOPPED_RECORDED", "recorded"),
                "failed" => ("issue", "PROCESS_FAILED_RECORDED", "recorded"),
                _ => ("unknown", "PROCESS_STATE_NOT_TERMINAL_OR_READY", "recorded"),
            },
            Value::Null,
            Some("reviewSupervisorState"),
        ));
        let bridge = self.read_bridge(id).await?;
        let fresh = bridge["runtime"]["fresh"] == true;
        checks.push(check(
            "bridge",
            if fresh {
                ("ok", "BRIDGE_SNAPSHOT_FRESH", "observed")
            } else {
                ("unknown", "NO_FRESH_BRIDGE_SNAPSHOT", "observed")
            },
            json!(fresh),
            Some("reviewBridgeConnectivity"),
        ));
        checks.push(check(
            "logs",
            if pruned {
                ("issue", "LOG_RETENTION_GAP", "recorded")
            } else if has_logs {
                ("ok", "LOGS_PRESENT", "recorded")
            } else {
                ("unknown", "NO_PERSISTED_LOGS", "recorded")
            },
            json!(has_logs),
            Some("reviewLogsLocally"),
        ));
        let network = self.read_runtime(&["network", "settings"], "").await?;
        let overridden = network["manager"]["sourceOverrides"]
            .as_object()
            .is_some_and(|values| !values.is_empty());
        let explicit_proxy = network["manager"]["proxy"]["mode"] == "manual";
        checks.push(check(
            "proxy",
            ("unknown", "PROXY_NOT_TESTED_OFFLINE", "recorded"),
            json!(explicit_proxy),
            Some("reviewNetworkSettings"),
        ));
        checks.push(check(
            "mirrors",
            ("unknown", "MIRRORS_NOT_TESTED_OFFLINE", "recorded"),
            json!(overridden),
            Some("reviewNetworkSettings"),
        ));

        let report = json!({"schemaVersion":1,"capturedAt":now(),"checks":checks});
        if export {
            return Ok(report);
        }
        let repair = if conflict {
            let expires_at = now().saturating_add(PLAN_LIFETIME_MS);
            let token = hex(&self.diagnostic_seal(id, settings.revision, port, expires_at));
            json!({"action":REPAIR_ACTION,"expectedRevision":settings.revision,"expiresAt":expires_at,"currentPort":port,"proposedPort":0,"token":token})
        } else {
            Value::Null
        };
        Ok(json!({"report":report,"repairPlan":repair}))
    }

    pub(crate) async fn repair_diagnostic(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &str,
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        let request: RepairInput = input(body)?;
        require_confirmation(request.confirmed)?;
        let row = detail(transaction, id).await?;
        let mut settings = configuration(&row)?;
        let port = settings.database.port;
        let current = now();
        let matches_token =
            hex(&self.diagnostic_seal(id, settings.revision, port, request.expires_at));
        if !cfg!(windows)
            || request.expected_revision != settings.revision
            || request.expires_at <= current
            || request.expires_at > current.saturating_add(PLAN_LIFETIME_MS)
            || !matches!(
                row.try_get::<&str, _>("observed_state")?,
                "stopped" | "failed"
            )
            || row.try_get::<&str, _>("desired_state")? != "stopped"
            || settings.database.mode != "managed"
            || port == 0
            || request.token != matches_token
        {
            return Err(stale_plan());
        }
        ensure_project_idle(transaction, id, "").await?;
        if !blocking(move || Ok(open_registered(&row).is_ok() && listening(port))).await? {
            return Err(stale_plan());
        }
        settings.database.port = 0;
        let saved = self
            .save_instance_configuration(transaction, id, actor, settings)
            .await?;
        record(
            transaction,
            actor,
            "instance.diagnosticRepair",
            Some(id),
            None,
            json!({"action":REPAIR_ACTION,"revision":saved.revision}),
        )
        .await?;
        Ok(json!({"action":REPAIR_ACTION,"revision":saved.revision,"port":0}))
    }
}
