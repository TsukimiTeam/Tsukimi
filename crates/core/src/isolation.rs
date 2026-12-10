use crate::{
    CoreError, Engine, Result,
    config_files::ensure_project_idle,
    instances::{authorize_local, detail, input, require_confirmation},
    now, record,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{Row, Sqlite, Transaction};
use std::{
    collections::BTreeSet,
    net::IpAddr,
    path::{Component, Path},
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ExecutionMode {
    #[default]
    Normal,
    Isolated,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DirectoryGrant {
    path: String,
    #[serde(default)]
    writable: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Protocol {
    Tcp,
    Udp,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NetworkEndpoint {
    address: IpAddr,
    protocol: Protocol,
    port: u16,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PortMapping {
    listen_address: IpAddr,
    host_port: u16,
    guest_port: u16,
    protocol: Protocol,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NetworkPolicy {
    internet: bool,
    lan: Vec<NetworkEndpoint>,
    host: Vec<NetworkEndpoint>,
    inbound: Vec<PortMapping>,
}

impl Default for NetworkPolicy {
    fn default() -> Self {
        Self {
            internet: true,
            lan: Vec::new(),
            host: Vec::new(),
            inbound: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct IsolationPolicy {
    pub mode: ExecutionMode,
    network: NetworkPolicy,
    directories: Vec<DirectoryGrant>,
}

impl Default for IsolationPolicy {
    fn default() -> Self {
        Self {
            mode: ExecutionMode::Normal,
            network: NetworkPolicy::default(),
            directories: Vec::new(),
        }
    }
}

impl IsolationPolicy {
    fn validate(&self) -> Result<()> {
        if self.directories.len() > 32
            || self.network.lan.len() > 64
            || self.network.host.len() > 64
            || self.network.inbound.len() > 32
        {
            return Err(CoreError::invalid(
                "Isolation policy exceeds the grant limit",
            ));
        }
        for endpoint in self.network.lan.iter().chain(&self.network.host) {
            if endpoint.port == 0
                || endpoint.address.is_unspecified()
                || endpoint.address.is_multicast()
            {
                return Err(CoreError::invalid(
                    "A network grant requires a unicast IP address and a nonzero port",
                ));
            }
        }
        let mut listeners = BTreeSet::new();
        for mapping in &self.network.inbound {
            if mapping.host_port == 0
                || mapping.guest_port == 0
                || mapping.listen_address.is_multicast()
                || !listeners.insert(serde_json::to_string(&(
                    mapping.listen_address,
                    mapping.host_port,
                    &mapping.protocol,
                ))?)
            {
                return Err(CoreError::invalid(
                    "Inbound mappings require unique listeners and nonzero ports",
                ));
            }
        }
        for grant in &self.directories {
            let path = Path::new(&grant.path);
            if grant.path.len() > 4096
                || grant.path.chars().any(char::is_control)
                || !path.is_absolute()
                || path
                    .components()
                    .any(|part| matches!(part, Component::ParentDir | Component::CurDir))
            {
                return Err(CoreError::invalid(
                    "Directory grants require absolute paths without traversal",
                ));
            }
        }
        Ok(())
    }
}

pub(crate) fn capabilities() -> Value {
    let (backend, requirements) = if cfg!(windows) {
        (
            "windows-appcontainer-wfp",
            vec![
                "appcontainer_lpac_executor",
                "wfp_policy_helper",
                "native_file_and_network_verification",
            ],
        )
    } else if cfg!(target_os = "linux") {
        (
            "linux-namespaces",
            vec![
                "namespace_executor",
                "seccomp_policy",
                "controlled_network_gateway",
                "native_file_and_network_verification",
            ],
        )
    } else if cfg!(target_os = "macos") {
        (
            "macos-virtualization",
            vec![
                "signed_virtualization_helper",
                "reviewed_guest_image",
                "restricted_directory_sharing",
                "controlled_network_gateway",
                "native_file_and_network_verification",
            ],
        )
    } else {
        ("unsupported", vec!["supported_platform"])
    };
    json!({"policyVersion":1,"platform":std::env::consts::OS,"architecture":std::env::consts::ARCH,
        "backend":backend,"state":"blocked","available":false,"requirements":requirements,
        "reason":"ISOLATION_BACKEND_NOT_IMPLEMENTED","systemChanges":[],"networkDefaults":NetworkPolicy::default()})
}

pub(crate) fn require_execution(mode: ExecutionMode) -> Result<()> {
    if mode == ExecutionMode::Isolated {
        let mut error = CoreError::new(
            "ISOLATION_UNAVAILABLE",
            "The selected isolation backend has no verified execution implementation",
            422,
        );
        error.detail = capabilities();
        return Err(error);
    }
    Ok(())
}

impl Engine {
    pub(crate) async fn read_isolation(&self, id: &str) -> Result<Value> {
        let mut connection = self.pool().acquire().await?;
        detail(&mut connection, id).await?;
        let row = sqlx::query("SELECT revision,policy FROM instance_isolation WHERE instance_id=?")
            .bind(id)
            .fetch_optional(&mut *connection)
            .await?;
        let (revision, policy) = match row {
            Some(row) => (
                row.get::<i64, _>("revision"),
                serde_json::from_str::<IsolationPolicy>(row.get("policy"))?,
            ),
            None => (0, IsolationPolicy::default()),
        };
        Ok(
            json!({"revision":revision,"policy":policy,"status":if policy.mode==ExecutionMode::Normal {"normal"}else{"blocked"},"capabilities":capabilities()}),
        )
    }

    pub(crate) async fn save_isolation(
        &self,
        tx: &mut Transaction<'_, Sqlite>,
        id: &str,
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Request {
            revision: i64,
            policy: IsolationPolicy,
            confirmed: bool,
        }
        authorize_local(actor)?;
        let request: Request = input(body)?;
        require_confirmation(request.confirmed)?;
        request.policy.validate()?;
        detail(tx, id).await?;
        ensure_project_idle(tx, id, "").await?;
        let revision = sqlx::query_scalar::<_, i64>(
            "SELECT revision FROM instance_isolation WHERE instance_id=?",
        )
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .unwrap_or(0);
        if revision != request.revision {
            return Err(CoreError::conflict(
                "REVISION_CONFLICT",
                "Reload the instance isolation policy before saving",
            ));
        }
        let manager = std::fs::canonicalize(&self.inner.root)?;
        let mut roots = Vec::new();
        for grant in &request.policy.directories {
            let root = tsukimi_framework::ProjectRoot::open(Path::new(&grant.path))?;
            let canonical = std::fs::canonicalize(&grant.path)?;
            if canonical.starts_with(&manager)
                || manager.starts_with(&canonical)
                || roots.iter().any(|other: &std::path::PathBuf| {
                    canonical.starts_with(other) || other.starts_with(&canonical)
                })
            {
                return Err(CoreError::invalid(
                    "Directory grants overlap manager storage or another grant",
                ));
            }
            root.ensure_current()?;
            roots.push(canonical);
        }
        let next = revision.checked_add(1).ok_or_else(CoreError::internal)?;
        sqlx::query("INSERT INTO instance_isolation(instance_id,revision,policy,updated_at) VALUES(?,?,?,?) ON CONFLICT(instance_id) DO UPDATE SET revision=excluded.revision,policy=excluded.policy,updated_at=excluded.updated_at")
            .bind(id).bind(next).bind(serde_json::to_string(&request.policy)?).bind(now()).execute(&mut **tx).await?;
        record(
            tx,
            actor,
            "instance.isolationChanged",
            Some(id),
            None,
            json!({"revision":next,"mode":request.policy.mode}),
        )
        .await?;
        Ok(
            json!({"revision":next,"policy":request.policy,"status":if request.policy.mode==ExecutionMode::Normal {"normal"}else{"blocked"},"capabilities":capabilities()}),
        )
    }

    pub(crate) async fn require_instance_execution(&self, id: &str) -> Result<()> {
        let policy = sqlx::query_scalar::<_, String>(
            "SELECT policy FROM instance_isolation WHERE instance_id=?",
        )
        .bind(id)
        .fetch_optional(self.pool())
        .await?;
        let mode = policy
            .map(|value| serde_json::from_str::<IsolationPolicy>(&value))
            .transpose()?
            .unwrap_or_default()
            .mode;
        require_execution(mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_invalid_grants_are_explicit() {
        let policy = IsolationPolicy::default();
        assert_eq!(policy.mode, ExecutionMode::Normal);
        assert!(policy.network.internet);
        assert!(
            policy.network.lan.is_empty()
                && policy.network.host.is_empty()
                && policy.network.inbound.is_empty()
        );
        let grant: DirectoryGrant = serde_json::from_value(json!({"path":"/tmp/grant"})).unwrap();
        assert!(!grant.writable);
        let mut invalid = policy.clone();
        invalid.network.host.push(NetworkEndpoint {
            address: "127.0.0.1".parse().unwrap(),
            protocol: Protocol::Tcp,
            port: 0,
        });
        assert!(invalid.validate().is_err());
        assert_eq!(
            require_execution(ExecutionMode::Isolated).unwrap_err().code,
            "ISOLATION_UNAVAILABLE"
        );
        require_execution(ExecutionMode::Normal).unwrap();
    }

    #[tokio::test]
    async fn local_policy_is_persistent_revision_checked_and_fail_closed() {
        let temporary = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let engine = Engine::open(temporary.path()).await.unwrap();
        let id = crate::identifier();
        let root = tsukimi_framework::ProjectRoot::open(project.path()).unwrap();
        sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES(?,'isolation fixture','trss',?,'{}','stopped','stopped','unavailable',0)")
            .bind(&id).bind(project.path().to_str().unwrap()).execute(engine.pool()).await.unwrap();
        sqlx::query("INSERT INTO instance_details(instance_id,canonical_key,inspection,configuration,managed,updated_at) VALUES(?,?,'{}','{}',0,0)")
            .bind(&id).bind(root.identity()).execute(engine.pool()).await.unwrap();
        let path = format!("/api/v1/instances/{id}/isolation");
        let old = engine
            .call("GET", &path, "", Value::Null, "local", None)
            .await
            .unwrap();
        assert_eq!(old["policy"]["mode"], "normal");
        let policy = IsolationPolicy {
            mode: ExecutionMode::Isolated,
            ..IsolationPolicy::default()
        };
        let body = json!({"revision":0,"policy":policy,"confirmed":true});
        for actor in ["admin", "viewer"] {
            assert_eq!(
                engine
                    .call("PUT", &path, "", body.clone(), actor, Some("denied"))
                    .await
                    .unwrap_err()
                    .status,
                403
            );
        }
        let saved = engine
            .call("PUT", &path, "", body.clone(), "local", Some("policy"))
            .await
            .unwrap();
        assert_eq!(saved["status"], "blocked");
        assert_eq!(saved["revision"], 1);
        assert_eq!(
            engine
                .call("PUT", &path, "", body.clone(), "local", Some("stale"))
                .await
                .unwrap_err()
                .code,
            "REVISION_CONFLICT"
        );
        assert_eq!(
            engine
                .require_instance_execution(&id)
                .await
                .unwrap_err()
                .code,
            "ISOLATION_UNAVAILABLE"
        );
        engine.shutdown().await.unwrap();
        drop(engine);
        let engine = Engine::open(temporary.path()).await.unwrap();
        assert_eq!(
            engine
                .call("GET", &path, "", Value::Null, "local", None)
                .await
                .unwrap()["policy"]["mode"],
            "isolated"
        );
        let mut normal = json!({"revision":1,"policy":IsolationPolicy::default(),"confirmed":true});
        sqlx::query("UPDATE instances SET observed_state='running' WHERE id=?")
            .bind(&id)
            .execute(engine.pool())
            .await
            .unwrap();
        assert_eq!(
            engine
                .call("PUT", &path, "", normal.clone(), "local", Some("active"))
                .await
                .unwrap_err()
                .code,
            "INSTANCE_ACTIVE"
        );
        sqlx::query("UPDATE instances SET observed_state='stopped' WHERE id=?")
            .bind(&id)
            .execute(engine.pool())
            .await
            .unwrap();
        normal["policy"]["directories"] = json!([{"path":temporary.path().to_str().unwrap()}]);
        assert!(
            engine
                .call("PUT", &path, "", normal, "local", Some("manager-root"))
                .await
                .is_err()
        );
        engine.shutdown().await.unwrap();
    }
}
