use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Row, Sqlite, SqliteConnection, Transaction, sqlite::SqliteRow};
use tsukimi_network::{
    ArtifactRequest, DownloadProgress, DownloadSource, Downloader, NetworkSettings,
    ProxyCredentials, SourceCategory, SourceKind,
};
use tsukimi_runtime::{
    CancellationToken, Installed, Manifest, Provider, RuntimeManager, RuntimeProgress,
};

use crate::{
    CoreError, Engine, Result, identifier,
    model::page_query,
    now,
    reads::valid_id,
    record, settings,
    tasks::{TaskState, Work, change_state},
    writes::create_work,
};

pub(crate) fn is_runtime_route(parts: &[&str]) -> bool {
    matches!(
        parts,
        ["runtimes", ..] | ["runtime-bindings"] | ["network", ..] | ["instances", _, "bindings"]
    )
}

fn enum_stage_name<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|item| item.as_str().map(str::to_owned))
        .unwrap_or_else(|| "working".into())
}

fn artifact_progress_for(progress: DownloadProgress, stage: String) -> Value {
    json!({"completed":progress.downloaded_bytes,"total":progress.total_bytes,"unit":"bytes","stage":stage,"bytes":progress.downloaded_bytes,"totalBytes":progress.total_bytes,"speedBytesPerSecond":progress.bytes_per_second,"etaSeconds":progress.eta_seconds})
}

fn artifact_progress(progress: DownloadProgress) -> Value {
    let stage = enum_stage_name(&progress.phase);
    artifact_progress_for(progress, stage)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InstallInput {
    manifest_ids: Vec<String>,
    #[serde(default)]
    confirmed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ImportInput {
    manifest_id: String,
    file_name: String,
    confirmed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RegisterInput {
    provider: Provider,
    ownership: String,
    executable_path: String,
    confirmed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BindingInput {
    bindings: Vec<Binding>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Binding {
    provider: Provider,
    runtime_id: String,
}

#[derive(Deserialize, serde::Serialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NetworkConfiguration {
    manager: NetworkSettings,
    runtime: NetworkSettings,
}

impl From<tsukimi_runtime::RuntimeError> for CoreError {
    fn from(error: tsukimi_runtime::RuntimeError) -> Self {
        Self {
            code: error.code,
            message: error.message,
            status: 422,
            detail: error.detail,
            retryable: error.retryable,
        }
    }
}

impl From<tsukimi_network::NetworkError> for CoreError {
    fn from(error: tsukimi_network::NetworkError) -> Self {
        let detail = serde_json::to_value(&error).unwrap_or(Value::Null);
        let status = match error.kind {
            tsukimi_network::ErrorKind::InvalidRequest => 400,
            tsukimi_network::ErrorKind::Busy => 409,
            _ => 502,
        };
        Self {
            code: "NETWORK_ERROR".into(),
            message: error.message,
            status,
            detail,
            retryable: error.retryable,
        }
    }
}

fn catalog_manifest(id: &str) -> Result<Manifest> {
    tsukimi_runtime::bundled_catalog()?
        .into_iter()
        .find(|manifest| manifest.id == id)
        .ok_or_else(|| {
            CoreError::new(
                "MANIFEST_NOT_FOUND",
                "The manifest is not in the verified catalog",
                404,
            )
        })
}

fn confirmed(body: &Value) -> Result<()> {
    if body.as_object().is_none_or(|object| {
        object.len() != 1 || object.get("confirmed") != Some(&Value::Bool(true))
    }) {
        return Err(CoreError::invalid(
            "An explicit confirmed:true is required for this action and runtime",
        ));
    }
    Ok(())
}

async fn inventory_row(connection: &mut SqliteConnection, id: &str) -> Result<SqliteRow> {
    if !valid_id(id) {
        return Err(CoreError::invalid("Invalid runtime identifier"));
    }
    sqlx::query("SELECT *, (SELECT COUNT(*) FROM runtime_bindings WHERE runtime_id=runtime_inventory.id) + (SELECT COUNT(*) FROM runtime_leases WHERE runtime_id=runtime_inventory.id) + (SELECT COUNT(*) FROM project_runtime_leases WHERE runtime_id=runtime_inventory.id) AS refs FROM runtime_inventory WHERE id=?")
        .bind(id).fetch_optional(connection).await?.ok_or_else(CoreError::not_found)
}

fn runtime_json(row: &SqliteRow) -> Result<Value> {
    let health = row
        .try_get::<Option<String>, _>("health")?
        .map(|encoded| serde_json::from_str::<Value>(&encoded))
        .transpose()?;
    Ok(
        json!({"id":row.try_get::<String,_>("id")?,"index":row.try_get::<i64,_>("position")?,
        "manifestId":row.try_get::<Option<String>,_>("manifest_id")?,"provider":row.try_get::<String,_>("provider")?,
        "version":row.try_get::<String,_>("version")?,"target":row.try_get::<String,_>("target")?,
        "location":row.try_get::<String,_>("location")?,"ownership":row.try_get::<String,_>("ownership")?,
        "health":health,"references":row.try_get::<i64,_>("refs")?,"createdAt":row.try_get::<i64,_>("created_at")?}),
    )
}

async fn bindings(connection: &mut SqliteConnection, scope: &str) -> Result<Value> {
    let global = sqlx::query(
        "SELECT provider, runtime_id FROM runtime_bindings WHERE scope='' ORDER BY provider",
    )
    .fetch_all(&mut *connection)
    .await?;
    let mut effective = BTreeMap::new();
    for row in global {
        effective.insert(
            row.get::<String, _>("provider"),
            row.get::<String, _>("runtime_id"),
        );
    }
    let explicit = sqlx::query(
        "SELECT provider, runtime_id FROM runtime_bindings WHERE scope=? ORDER BY provider",
    )
    .bind(scope)
    .fetch_all(&mut *connection)
    .await?;
    let mut items = Vec::new();
    for row in explicit {
        let provider = row.get::<String, _>("provider");
        let runtime_id = row.get::<String, _>("runtime_id");
        effective.insert(provider.clone(), runtime_id.clone());
        items.push(json!({"provider":provider,"runtimeId":runtime_id}));
    }
    Ok(
        json!({"bindings":items,"effectiveBindings":effective.into_iter().map(|(provider,runtime_id)|json!({"provider":provider,"runtimeId":runtime_id})).collect::<Vec<_>>()}),
    )
}

async fn ensure_scope(connection: &mut SqliteConnection, scope: &str) -> Result<()> {
    if !scope.is_empty()
        && (!valid_id(scope)
            || sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM instances WHERE id=? AND NOT EXISTS (SELECT 1 FROM instance_details WHERE instance_id=instances.id AND forgotten=1)")
                .bind(scope)
                .fetch_one(connection)
                .await?
                != 1)
    {
        return Err(CoreError::not_found());
    }
    Ok(())
}

async fn network_configuration(connection: &mut SqliteConnection) -> Result<NetworkConfiguration> {
    let encoded: Option<String> =
        sqlx::query_scalar("SELECT value FROM network_settings WHERE singleton=1")
            .fetch_optional(connection)
            .await?;
    match encoded {
        Some(encoded) => Ok(serde_json::from_str(&encoded)?),
        None => Ok(NetworkConfiguration::default()),
    }
}

impl Engine {
    pub(crate) async fn manager_network(&self) -> Result<NetworkSettings> {
        let mut connection = self.pool().acquire().await?;
        Ok(network_configuration(&mut connection).await?.manager)
    }

    pub(crate) async fn recover_runtimes(&self) -> Result<()> {
        let previous = sqlx::query_scalar::<_, i64>(
            "SELECT catalog_sequence FROM runtime_trust WHERE singleton=1",
        )
        .fetch_optional(self.pool())
        .await?
        .unwrap_or(0);
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        if let Ok(catalog) = tsukimi_runtime::bundled_catalog_checked(previous as u64) {
            sqlx::query("INSERT INTO runtime_trust(singleton,catalog_sequence) VALUES (1,?) ON CONFLICT(singleton) DO UPDATE SET catalog_sequence=MAX(catalog_sequence,excluded.catalog_sequence)")
                .bind(catalog.sequence as i64).execute(&mut *transaction).await?;
        }
        if self.inner.root.join("runtimes").exists() {
            let manager = RuntimeManager::open(&self.inner.root)?;
            match manager.inventory() {
                Ok(installed) => {
                    for runtime in installed {
                        save_inventory(&mut transaction, &runtime).await?;
                    }
                }
                Err(error) => {
                    tracing::warn!(code=%error.code,"Runtime reconciliation is unavailable; existing inventory remains visible");
                    sqlx::query(
                        "UPDATE runtime_inventory SET health=NULL WHERE ownership='managed'",
                    )
                    .execute(&mut *transaction)
                    .await?;
                }
            }
            let rows =
                sqlx::query("SELECT id,location FROM runtime_inventory WHERE ownership='managed'")
                    .fetch_all(&mut *transaction)
                    .await?;
            for row in rows {
                if !self
                    .inner
                    .root
                    .join(
                        row.get::<String, _>("location")
                            .replace('/', std::path::MAIN_SEPARATOR_STR),
                    )
                    .exists()
                {
                    sqlx::query("UPDATE runtime_inventory SET health=NULL WHERE id=?")
                        .bind(row.get::<String, _>("id"))
                        .execute(&mut *transaction)
                        .await?;
                }
            }
        }
        transaction.commit().await?;
        Ok(())
    }

    pub(crate) async fn read_runtime(&self, parts: &[&str], query: &str) -> Result<Value> {
        if parts != ["runtimes"] && !query.is_empty() {
            return Err(CoreError::invalid("Unexpected query parameters"));
        }
        match parts {
            ["runtimes", "catalog"] => {
                let previous = sqlx::query_scalar::<_, i64>(
                    "SELECT catalog_sequence FROM runtime_trust WHERE singleton=1",
                )
                .fetch_optional(self.pool())
                .await?
                .unwrap_or(0);
                Ok(
                    json!({"items":tsukimi_runtime::bundled_catalog_checked(previous as u64)?.manifests}),
                )
            }
            ["runtimes", "platform"] => Ok(serde_json::to_value(
                tsukimi_runtime::detect(&self.inner.root).await?,
            )?),
            _ => {
                let mut transaction = self.pool().begin().await?;
                let result = match parts {
                    ["runtimes"] => {
                        let (after, limit) = page_query(query)?;
                        let mut rows = sqlx::query("SELECT *, (SELECT COUNT(*) FROM runtime_bindings WHERE runtime_id=runtime_inventory.id) + (SELECT COUNT(*) FROM runtime_leases WHERE runtime_id=runtime_inventory.id) + (SELECT COUNT(*) FROM project_runtime_leases WHERE runtime_id=runtime_inventory.id) AS refs FROM runtime_inventory WHERE position>? ORDER BY position LIMIT ?")
                            .bind(after).bind(limit+1).fetch_all(&mut *transaction).await?;
                        let has_more = rows.len() > limit as usize;
                        rows.truncate(limit as usize);
                        let cursor = rows
                            .last()
                            .map(|row| row.get::<i64, _>("position"))
                            .unwrap_or(after);
                        json!({"items":rows.iter().map(runtime_json).collect::<Result<Vec<_>>>()?,"cursor":cursor,"hasMore":has_more})
                    }
                    ["runtimes", id] => runtime_json(&inventory_row(&mut transaction, id).await?)?,
                    ["runtime-bindings"] => bindings(&mut transaction, "").await?,
                    ["instances", id, "bindings"] => {
                        ensure_scope(&mut transaction, id).await?;
                        bindings(&mut transaction, id).await?
                    }
                    ["network", "settings"] => {
                        serde_json::to_value(network_configuration(&mut transaction).await?)?
                    }
                    _ => return Err(CoreError::not_found()),
                };
                transaction.commit().await?;
                Ok(result)
            }
        }
    }

    pub(crate) async fn mutate_runtime(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        method: &str,
        parts: &[&str],
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        if matches!(
            (method, parts),
            (
                "POST",
                ["runtimes", "plan" | "install" | "import"] | ["runtimes", _, "repair" | "export"]
            )
        ) {
            let previous = sqlx::query_scalar::<_, i64>(
                "SELECT catalog_sequence FROM runtime_trust WHERE singleton=1",
            )
            .fetch_optional(&mut **transaction)
            .await?
            .unwrap_or(0);
            tsukimi_runtime::bundled_catalog_checked(previous as u64)?;
        }
        match (method, parts) {
            ("POST", ["runtimes", "plan" | "install"]) => {
                let input: InstallInput = serde_json::from_value(body.clone())
                    .map_err(|_| CoreError::invalid("Invalid installation request"))?;
                if input.manifest_ids.is_empty()
                    || input.manifest_ids.len() > 16
                    || input
                        .manifest_ids
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        != input.manifest_ids.len()
                {
                    return Err(CoreError::invalid("Select 1 to 16 unique catalog entries"));
                }
                let global = settings(transaction).await?;
                let root = self.managed_root(&global)?;
                let manager = RuntimeManager::open(&root)?;
                let mut download_bytes = 0_u64;
                let mut expanded_bytes = 0_u64;
                let mut required_bytes = 0_u64;
                let mut available_bytes = u64::MAX;
                let mut warnings = Vec::new();
                for id in &input.manifest_ids {
                    let manifest = catalog_manifest(id)?;
                    let plan = manager.plan(&manifest)?;
                    if !plan.supported {
                        return Err(CoreError::new(
                            "UNSUPPORTED_RUNTIME",
                            plan.reason
                                .as_deref()
                                .unwrap_or("Runtime is unavailable on this host"),
                            422,
                        ));
                    }
                    download_bytes = download_bytes
                        .checked_add(plan.archive_bytes)
                        .ok_or_else(CoreError::internal)?;
                    expanded_bytes = expanded_bytes
                        .checked_add(plan.expanded_bytes)
                        .ok_or_else(CoreError::internal)?;
                    required_bytes = required_bytes
                        .checked_add(plan.required_bytes)
                        .ok_or_else(CoreError::internal)?;
                    available_bytes = available_bytes.min(plan.available_bytes);
                    if !plan.redistribution_allowed {
                        warnings.push(format!(
                            "{}: redistribution has not been authorized",
                            manifest.id
                        ));
                    }
                }
                if global.install_strategy == "system" {
                    warnings.push("System strategy prefers detected registrations. This explicit request installs only managed files; it never installs system packages.".into());
                }
                if required_bytes > available_bytes {
                    return Err(CoreError::new(
                        "INSUFFICIENT_SPACE",
                        "The complete batch exceeds available space including staging, cache and health checks",
                        422,
                    ));
                }
                if parts[1] == "plan" {
                    return Ok(
                        json!({"manifestIds":input.manifest_ids,"downloadBytes":download_bytes,"expandedBytes":expanded_bytes,"requiredBytes":required_bytes,"availableBytes":available_bytes,"runtimeRoot":root.join("runtimes"),"installStrategy":global.install_strategy,"warnings":warnings}),
                    );
                }
                if !input.confirmed {
                    return Err(CoreError::invalid("Confirm the installation plan first"));
                }
                self.enqueue_runtime(transaction, "runtime.install", body, actor)
                    .await
            }
            ("POST", ["runtimes", "import"]) => {
                let input: ImportInput = serde_json::from_value(body.clone())
                    .map_err(|_| CoreError::invalid("Invalid offline import request"))?;
                let manifest = catalog_manifest(&input.manifest_id)?;
                if !input.confirmed
                    || input.file_name != format!("{}.archive", manifest.integrity.sha256)
                {
                    return Err(CoreError::invalid(
                        "Offline import must name the catalog digest archive in the private inbox and be confirmed",
                    ));
                }
                self.enqueue_runtime(transaction, "runtime.import", body, actor)
                    .await
            }
            ("POST", ["runtimes", "register"]) => {
                authorize_external_execution(actor)?;
                let input: RegisterInput = serde_json::from_value(body.clone())
                    .map_err(|_| CoreError::invalid("Invalid runtime registration"))?;
                if !input.confirmed
                    || !["system", "custom"].contains(&input.ownership.as_str())
                    || !Path::new(&input.executable_path).is_absolute()
                    || input.executable_path.len() > 4096
                    || input.executable_path.chars().any(char::is_control)
                {
                    return Err(CoreError::invalid(
                        "Registration requires an absolute executable path, system/custom ownership and action confirmation",
                    ));
                }
                self.enqueue_runtime(transaction, "runtime.register", body, actor)
                    .await
            }
            (
                "POST",
                [
                    "runtimes",
                    id,
                    action @ ("health" | "repair" | "uninstall" | "export"),
                ],
            ) => {
                confirmed(&body)?;
                let row = inventory_row(transaction, id).await?;
                if *action == "health" && row.get::<String, _>("ownership") != "managed" {
                    authorize_external_execution(actor)?;
                }
                if matches!(*action, "uninstall" | "repair") && row.get::<i64, _>("refs") > 0 {
                    return Err(CoreError::conflict(
                        "RUNTIME_IN_USE",
                        "A bound runtime cannot be removed or repaired in place; install a new version first",
                    ));
                }
                if matches!(*action, "repair" | "export")
                    && row.get::<String, _>("ownership") != "managed"
                {
                    return Err(CoreError::new(
                        "OWNERSHIP_RESTRICTED",
                        "Only managed runtimes can be repaired or exported",
                        422,
                    ));
                }
                self.enqueue_runtime(
                    transaction,
                    &format!("runtime.{action}"),
                    json!({"runtimeId":id,"confirmed":true}),
                    actor,
                )
                .await
            }
            ("PUT", ["runtime-bindings"] | ["instances", _, "bindings"]) => {
                let scope = if parts.len() == 1 { "" } else { parts[1] };
                ensure_scope(transaction, scope).await?;
                if sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM task_locks WHERE resource='runtime-store'",
                )
                .fetch_one(&mut **transaction)
                .await?
                    > 0
                {
                    return Err(CoreError::conflict(
                        "RUNTIME_BUSY",
                        "Wait for the active runtime operation before changing bindings",
                    ));
                }
                let input: BindingInput = serde_json::from_value(body)
                    .map_err(|_| CoreError::invalid("Invalid runtime bindings"))?;
                if input.bindings.len() > 8 {
                    return Err(CoreError::invalid("Too many runtime bindings"));
                }
                let mut providers = std::collections::BTreeSet::new();
                for binding in &input.bindings {
                    if !providers.insert(binding.provider.id()) {
                        return Err(CoreError::invalid(
                            "Each provider can be bound once per scope",
                        ));
                    }
                    let row = inventory_row(transaction, &binding.runtime_id).await?;
                    if row.get::<String, _>("provider") != binding.provider.id() {
                        return Err(CoreError::invalid(
                            "Runtime provider does not match the binding",
                        ));
                    }
                    let healthy = row
                        .get::<Option<String>, _>("health")
                        .and_then(|encoded| serde_json::from_str::<Value>(&encoded).ok())
                        .is_some_and(|health| health["healthy"] == true);
                    if !healthy {
                        return Err(CoreError::conflict(
                            "RUNTIME_UNHEALTHY",
                            "Run a successful health check before binding",
                        ));
                    }
                }
                sqlx::query("DELETE FROM runtime_bindings WHERE scope=?")
                    .bind(scope)
                    .execute(&mut **transaction)
                    .await?;
                for binding in input.bindings {
                    sqlx::query(
                        "INSERT INTO runtime_bindings(scope,provider,runtime_id) VALUES (?,?,?)",
                    )
                    .bind(scope)
                    .bind(binding.provider.id())
                    .bind(binding.runtime_id)
                    .execute(&mut **transaction)
                    .await?;
                }
                record(
                    transaction,
                    actor,
                    "runtime.bindings.updated",
                    if scope.is_empty() { None } else { Some(scope) },
                    None,
                    json!({"scope":scope}),
                )
                .await?;
                bindings(transaction, scope).await
            }
            ("PUT", ["network", "settings"]) => {
                let relay_supplied = body["manager"].get("githubInstallRelay").is_some();
                let mut configuration: NetworkConfiguration = serde_json::from_value(body)
                    .map_err(|_| CoreError::invalid("Invalid network configuration"))?;
                let prior = network_configuration(transaction)
                    .await?
                    .manager
                    .github_install_relay;
                if !relay_supplied {
                    configuration.manager.github_install_relay = prior.clone();
                }
                if actor != "local" && relay_supplied {
                    return Err(CoreError::forbidden());
                }
                if configuration.runtime.github_install_relay.is_some() {
                    return Err(CoreError::invalid(
                        "Install relay is a manager-only setting",
                    ));
                }
                configuration.manager.validate()?;
                configuration.runtime.validate()?;
                let value = serde_json::to_value(configuration)?;
                sqlx::query("INSERT INTO network_settings(singleton,value) VALUES (1,?) ON CONFLICT(singleton) DO UPDATE SET value=excluded.value").bind(value.to_string()).execute(&mut **transaction).await?;
                record(
                    transaction,
                    actor,
                    "network.settings.updated",
                    None,
                    None,
                    json!({}),
                )
                .await?;
                let mut value = value;
                if actor != "local"
                    && let Some(manager) = value["manager"].as_object_mut()
                {
                    manager.remove("githubInstallRelay");
                }
                Ok(value)
            }
            ("POST", ["network", "probe"]) => {
                if body.as_object().is_none_or(|object| object.len() != 1) {
                    return Err(CoreError::invalid(
                        "Network probe requires only a source category",
                    ));
                }
                let source = body
                    .get("source")
                    .and_then(Value::as_str)
                    .ok_or_else(|| CoreError::invalid("Missing source"))?;
                probe_target(source)?;
                self.enqueue_runtime(transaction, "network.probe", body, actor)
                    .await
            }
            _ => Err(CoreError::not_found()),
        }
    }

    async fn enqueue_runtime(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        kind: &str,
        spec: Value,
        actor: &str,
    ) -> Result<Value> {
        let resource = if kind == "network.probe" {
            "network-probe"
        } else {
            "runtime-store"
        };
        let id = create_work(transaction, kind, resource, &spec, actor, 1, None).await?;
        Ok(json!({"taskId":id}))
    }

    fn managed_root(&self, settings: &crate::Settings) -> Result<PathBuf> {
        if settings
            .runtime_root
            .as_deref()
            .is_some_and(|path| path != "runtimes")
        {
            return Err(CoreError::new(
                "CUSTOM_RUNTIME_ROOT_BLOCKED",
                "Managed installation currently requires the private data root/runtimes directory; set runtimeRoot to null or runtimes",
                422,
            ));
        }
        Ok(self.inner.root.clone())
    }

    pub(crate) async fn authorize_runtime_work(
        &self,
        connection: &mut SqliteConnection,
        kind: &str,
        spec: &Value,
        actor: &str,
    ) -> Result<()> {
        if kind == "market.sync" && spec["sourceId"] != "community" {
            crate::instances::authorize_local(actor)?;
        }
        if matches!(
            kind,
            "runtime.install" | "runtime.import" | "runtime.repair" | "runtime.export"
        ) {
            let previous = sqlx::query_scalar::<_, i64>(
                "SELECT catalog_sequence FROM runtime_trust WHERE singleton=1",
            )
            .fetch_optional(&mut *connection)
            .await?
            .unwrap_or(0);
            tsukimi_runtime::bundled_catalog_checked(previous as u64)?;
        }
        if kind == "runtime.register" {
            authorize_external_execution(actor)?;
        } else if kind == "runtime.health" {
            let id = spec["runtimeId"].as_str().ok_or_else(CoreError::internal)?;
            let row = inventory_row(connection, id).await?;
            if row.get::<String, _>("ownership") != "managed" {
                authorize_external_execution(actor)?;
            }
        }
        Ok(())
    }

    pub(crate) async fn execute_runtime(&self, work: &Work) -> Result<()> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancellation = CancellationToken::new();
        let engine = self.clone();
        let id = work.id.clone();
        let signal = cancelled.clone();
        let token = cancellation.clone();
        let monitor = tokio::spawn(async move {
            loop {
                let state = sqlx::query_scalar::<_, String>("SELECT state FROM tasks WHERE id=?")
                    .bind(&id)
                    .fetch_one(engine.pool())
                    .await;
                if engine.inner.stopping.load(Ordering::Acquire)
                    || !matches!(state.as_deref(), Ok("running"))
                {
                    signal.store(true, Ordering::Release);
                    token.cancel();
                    break;
                }
                tokio::time::sleep(Duration::from_millis(40)).await;
            }
        });
        let (sender, mut receiver) = tokio::sync::mpsc::channel::<Value>(8);
        let update_engine = self.clone();
        let update_id = work.id.clone();
        let update_actor = work.actor.clone();
        let progress_worker = tokio::spawn(async move {
            while let Some(progress) = receiver.recv().await {
                update_engine
                    .persist_runtime_progress(&update_id, &update_actor, progress)
                    .await?;
            }
            Ok::<(), CoreError>(())
        });
        let result = self
            .runtime_operation(work, cancelled, cancellation, sender.clone())
            .await;
        monitor.abort();
        let _ = monitor.await;
        drop(sender);
        progress_worker.await.map_err(|_| CoreError::internal())??;
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let state: String = sqlx::query_scalar("SELECT state FROM tasks WHERE id=?")
            .bind(&work.id)
            .fetch_one(&mut *transaction)
            .await?;
        if state == "cancel_requested" {
            change_state(
                &mut transaction,
                &work.id,
                &work.actor,
                TaskState::Cancelled,
                result.as_ref().ok().cloned(),
                None,
            )
            .await?;
        } else if self.inner.stopping.load(Ordering::Acquire) {
            change_state(&mut transaction,&work.id,&work.actor,TaskState::Interrupted,None,Some(json!({"code":"OWNER_INTERRUPTED","message":"Owner stopped; retry resumes verified cache"}))).await?;
        } else {
            let result = result?;
            let progress =
                sqlx::query_scalar::<_, Option<String>>("SELECT progress FROM tasks WHERE id=?")
                    .bind(&work.id)
                    .fetch_one(&mut *transaction)
                    .await?;
            if let Some(encoded) = progress {
                let mut progress: Value = serde_json::from_str(&encoded)?;
                progress["completed"] = progress["total"].clone();
                progress["stage"] = "complete".into();
                progress["speedBytesPerSecond"] = Value::Null;
                progress["etaSeconds"] = 0.into();
                sqlx::query("UPDATE tasks SET progress=? WHERE id=?")
                    .bind(progress.to_string())
                    .bind(&work.id)
                    .execute(&mut *transaction)
                    .await?;
            }
            change_state(
                &mut transaction,
                &work.id,
                &work.actor,
                TaskState::Succeeded,
                Some(result),
                None,
            )
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    async fn persist_runtime_progress(&self, id: &str, actor: &str, progress: Value) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        if sqlx::query("UPDATE tasks SET progress=?,updated_at=? WHERE id=? AND state='running'")
            .bind(progress.to_string())
            .bind(now())
            .bind(id)
            .execute(&mut *transaction)
            .await?
            .rows_affected()
            > 0
        {
            record(
                &mut transaction,
                actor,
                "task.progress",
                None,
                Some(id),
                progress,
            )
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    fn artifact_downloader(&self, network: NetworkSettings) -> Result<Downloader> {
        Ok(Downloader::new(
            self.inner.root.join("cache").join("downloads"),
            network,
            ProxyCredentials::default(),
        )?)
    }

    pub(crate) async fn download_instance_addon(
        &self,
        work: &Work,
        artifact: &tsukimi_framework::MiaoSqliteArtifact,
        cancellation: &CancellationToken,
    ) -> Result<tsukimi_network::DownloadReceipt> {
        let mut connection = self.pool().acquire().await?;
        let network = network_configuration(&mut connection).await?;
        drop(connection);
        let downloader = self.artifact_downloader(network.manager)?;
        let request = ArtifactRequest {
            expected_sha256: artifact.archive_sha256.into(),
            expected_size: artifact.archive_bytes,
            sources: vec![DownloadSource {
                url: artifact.source.into(),
                kind: SourceKind::Official,
            }],
            category: SourceCategory::Addon,
        };
        let cancelled = Arc::new(AtomicBool::new(cancellation.is_cancelled()));
        let (sender, mut receiver) = tokio::sync::mpsc::channel::<Value>(8);
        let transfer = async {
            let transfer =
                downloader.download_install_addon(&request, cancelled.clone(), move |progress| {
                    let _ = sender.try_send(artifact_progress(progress));
                });
            tokio::pin!(transfer);
            tokio::select! {
                biased;
                () = cancellation.cancelled() => {
                    cancelled.store(true, Ordering::Release);
                    transfer.await
                }
                result = &mut transfer => result,
            }
        };
        let progress = async {
            while let Some(progress) = receiver.recv().await {
                self.persist_runtime_progress(&work.id, &work.actor, progress)
                    .await?;
            }
            Ok::<(), CoreError>(())
        };
        let (receipt, progress_result) = tokio::join!(transfer, progress);
        progress_result?;
        Ok(receipt?)
    }

    async fn runtime_operation(
        &self,
        work: &Work,
        cancelled: Arc<AtomicBool>,
        cancellation: CancellationToken,
        sender: tokio::sync::mpsc::Sender<Value>,
    ) -> Result<Value> {
        let mut transaction = self.pool().begin().await?;
        self.authorize_runtime_work(&mut transaction, &work.kind, &work.spec, &work.actor)
            .await?;
        let global = settings(&mut transaction).await?;
        let network = network_configuration(&mut transaction).await?;
        transaction.commit().await?;
        if work.kind == "market.sync" {
            return self
                .market_sync(work, &network.manager, cancellation, sender)
                .await;
        }
        if work.kind == "market.resolve" {
            return self
                .resolve_market_work(work, &network.manager, cancellation)
                .await;
        }
        let downloader = self.artifact_downloader(network.manager)?;
        if work.kind == "network.probe" {
            let source = work.spec["source"]
                .as_str()
                .ok_or_else(CoreError::internal)?;
            let (target, category) = probe_target(source)?;
            return Ok(serde_json::to_value(
                downloader.probe(target, category, cancelled).await?,
            )?);
        }
        if work.kind == "runtime.register" {
            let input: RegisterInput = serde_json::from_value(work.spec.clone())?;
            let node = self
                .node_path(input.provider, &work.actor, cancellation.clone())
                .await?;
            let health = tsukimi_runtime::health_external(
                input.provider,
                Path::new(&input.executable_path),
                node.as_deref(),
                cancellation,
            )
            .await?;
            if !health.healthy {
                return Err(CoreError::new(
                    "RUNTIME_UNHEALTHY",
                    "The selected executable failed its fixed provider health check",
                    422,
                ));
            }
            let _guard = self.inner.writer.lock().await;
            let mut transaction = self.pool().begin().await?;
            let id = sqlx::query_scalar::<_, String>(
                "SELECT id FROM runtime_inventory WHERE location=?",
            )
            .bind(&input.executable_path)
            .fetch_optional(&mut *transaction)
            .await?
            .unwrap_or_else(identifier);
            sqlx::query("INSERT INTO runtime_inventory(id,provider,version,target,location,ownership,health,created_at) VALUES (?,?,?,?,?,?,?,?) ON CONFLICT(location) DO UPDATE SET health=excluded.health,version=excluded.version")
                .bind(&id).bind(input.provider.id()).bind(&health.observed_version).bind(format!("{}-{}",std::env::consts::OS,std::env::consts::ARCH)).bind(input.executable_path).bind(input.ownership).bind(serde_json::to_string(&health)?).bind(now()).execute(&mut *transaction).await?;
            record(
                &mut transaction,
                &work.actor,
                "runtime.updated",
                None,
                Some(&work.id),
                json!({"runtimeId":id}),
            )
            .await?;
            transaction.commit().await?;
            return Ok(json!({"runtimeId":id,"health":health}));
        }
        let root = if matches!(
            work.kind.as_str(),
            "runtime.install" | "runtime.import" | "runtime.repair"
        ) {
            self.managed_root(&global)?
        } else {
            self.inner.root.clone()
        };
        let manager = RuntimeManager::open(&root)?;
        if matches!(work.kind.as_str(), "runtime.install" | "runtime.import") {
            let manifest_ids: Vec<String> = if work.kind == "runtime.import" {
                vec![
                    work.spec["manifestId"]
                        .as_str()
                        .ok_or_else(CoreError::internal)?
                        .to_owned(),
                ]
            } else {
                serde_json::from_value(work.spec["manifestIds"].clone())?
            };
            let mut manifests = manifest_ids
                .iter()
                .map(|id| catalog_manifest(id))
                .collect::<Result<Vec<_>>>()?;
            manifests.sort_by_key(|manifest| match manifest.provider {
                Provider::Node => 0,
                Provider::Pnpm => 2,
                _ => 1,
            });
            let total_items = manifests.len();
            let mut installed_ids = Vec::new();
            for (index, manifest) in manifests.into_iter().enumerate() {
                if cancelled.load(Ordering::Acquire) {
                    break;
                }
                let item_prefix = format!("runtime:{}/{}:{}", index + 1, total_items, manifest.id);
                if let Some(existing)=sqlx::query_scalar::<_,String>("SELECT installed FROM runtime_inventory WHERE manifest_id=? AND ownership='managed' ORDER BY position DESC LIMIT 1").bind(&manifest.id).fetch_optional(self.pool()).await? {
                    let _ = sender.try_send(json!({"completed":index,"total":total_items,"unit":"items","stage":format!("{item_prefix}:health_check"),"bytes":0,"totalBytes":null,"speedBytesPerSecond":null,"etaSeconds":null}));
                    let existing:Installed=serde_json::from_str(&existing)?;
                    let node=self.node_path(manifest.provider, &work.actor, cancellation.clone()).await?;
                    let health = manager.health(&existing,node.as_deref(),cancellation.clone()).await;
                    self.persist_health(work, &existing.id, &health).await?;
                    health?;
                    self.save_installed(work, &existing).await?;
                    installed_ids.push(existing.id);
                    continue;
                }
                let cached = manager.cache_path(&manifest)?;
                let archive = if work.kind == "runtime.import" {
                    root.join("inbox")
                        .join(format!("{}.archive", manifest.integrity.sha256))
                } else if cached.exists() {
                    cached
                } else {
                    self.download_archive(
                        &downloader,
                        &manifest,
                        cancelled.clone(),
                        &sender,
                        Some(&item_prefix),
                    )
                    .await?
                };
                let node = self
                    .node_path(manifest.provider, &work.actor, cancellation.clone())
                    .await?;
                let output = sender.clone();
                let stage_prefix = item_prefix.clone();
                let progress = Arc::new(move |update: RuntimeProgress| {
                    let stage_name = enum_stage_name(&update.stage);
                    let _=output.try_send(json!({"completed":index,"total":total_items,"unit":"items","stage":format!("{stage_prefix}:{stage_name}"),"bytes":update.bytes,"totalBytes":update.total_bytes,"speedBytesPerSecond":null,"etaSeconds":null}));
                });
                let installed = manager
                    .install_archive(
                        &manifest,
                        &archive,
                        node.as_deref(),
                        cancellation.clone(),
                        progress,
                    )
                    .await?;
                if let Err(error) = self.save_installed(work, &installed).await {
                    manager.remove(&installed, 0, true)?;
                    return Err(error);
                }
                installed_ids.push(installed.id);
            }
            return Ok(json!({"runtimeIds":installed_ids}));
        }
        let id = work.spec["runtimeId"]
            .as_str()
            .ok_or_else(CoreError::internal)?;
        let mut transaction = self.pool().begin().await?;
        let row = inventory_row(&mut transaction, id).await?;
        transaction.commit().await?;
        let installed = row
            .get::<Option<String>, _>("installed")
            .map(|encoded| serde_json::from_str::<Installed>(&encoded))
            .transpose()?;
        if matches!(work.kind.as_str(), "runtime.uninstall" | "runtime.repair")
            && row.get::<i64, _>("refs") > 0
        {
            return Err(CoreError::conflict(
                "RUNTIME_IN_USE",
                "A runtime acquired references before execution",
            ));
        }
        match work.kind.as_str() {
            "runtime.health" => {
                let provider = serde_json::from_value(Value::String(row.get("provider")))?;
                let node = self
                    .node_path(provider, &work.actor, cancellation.clone())
                    .await?;
                let health = match installed {
                    Some(installed) => {
                        manager
                            .health(&installed, node.as_deref(), cancellation)
                            .await
                    }
                    None => {
                        tsukimi_runtime::health_external(
                            provider,
                            Path::new(&row.get::<String, _>("location")),
                            node.as_deref(),
                            cancellation,
                        )
                        .await
                    }
                };
                self.persist_health(work, id, &health).await?;
                let health = health?;
                Ok(json!({"runtimeId":id,"health":health}))
            }
            "runtime.uninstall" => {
                self.persist_health(
                    work,
                    id,
                    &Err(tsukimi_runtime::RuntimeError::new(
                        "REMOVAL_PENDING",
                        "Removal was authorized; health is unknown until completion",
                    )),
                )
                .await?;
                if let Some(installed) = installed {
                    manager.remove(&installed, 0, true)?;
                }
                let _guard = self.inner.writer.lock().await;
                let mut transaction = self.pool().begin().await?;
                sqlx::query("DELETE FROM runtime_inventory WHERE id=?")
                    .bind(id)
                    .execute(&mut *transaction)
                    .await?;
                record(
                    &mut transaction,
                    &work.actor,
                    "runtime.removed",
                    None,
                    Some(&work.id),
                    json!({"runtimeId":id}),
                )
                .await?;
                transaction.commit().await?;
                Ok(json!({"runtimeId":id,"removed":true}))
            }
            "runtime.export" => {
                let installed = installed
                    .ok_or_else(|| CoreError::invalid("Only managed archives can be exported"))?;
                Ok(serde_json::to_value(manager.export_cached(
                    &catalog_manifest(&installed.manifest_id)?,
                    true,
                )?)?)
            }
            "runtime.repair" => {
                let old = installed
                    .ok_or_else(|| CoreError::invalid("Only managed runtimes can be repaired"))?;
                let manifest = catalog_manifest(&old.manifest_id)?;
                let cached = manager.cache_path(&manifest)?;
                let repair_prefix = format!("runtime:1/1:{}", manifest.id);
                let archive = if cached.exists() {
                    cached
                } else {
                    self.download_archive(
                        &downloader,
                        &manifest,
                        cancelled,
                        &sender,
                        Some(&repair_prefix),
                    )
                    .await?
                };
                let node = self
                    .node_path(manifest.provider, &work.actor, cancellation.clone())
                    .await?;
                let progress = Arc::new(move |update: RuntimeProgress| {
                    let stage_name = enum_stage_name(&update.stage);
                    let _=sender.try_send(json!({"completed":0,"total":1,"unit":"items","stage":format!("{repair_prefix}:{stage_name}"),"bytes":update.bytes,"totalBytes":update.total_bytes,"speedBytesPerSecond":null,"etaSeconds":null}));
                });
                let installed = manager
                    .install_archive(&manifest, &archive, node.as_deref(), cancellation, progress)
                    .await?;
                if let Err(error) = self.save_installed(work, &installed).await {
                    manager.remove(&installed, 0, true)?;
                    return Err(error);
                }
                Ok(
                    json!({"runtimeId":installed.id,"previousRuntimeId":old.id,"previousRetained":true}),
                )
            }
            _ => Err(CoreError::invalid("Unknown fixed runtime task kind")),
        }
    }

    async fn download_archive(
        &self,
        downloader: &Downloader,
        manifest: &Manifest,
        cancelled: Arc<AtomicBool>,
        sender: &tokio::sync::mpsc::Sender<Value>,
        stage_prefix: Option<&str>,
    ) -> Result<PathBuf> {
        let mut sources = vec![DownloadSource {
            url: manifest.source.clone(),
            kind: SourceKind::Official,
        }];
        sources.extend(manifest.mirrors.iter().map(|url| DownloadSource {
            url: url.clone(),
            kind: SourceKind::Mirror,
        }));
        let category = match manifest.provider {
            Provider::Node => SourceCategory::Node,
            Provider::Pnpm => SourceCategory::Npm,
            Provider::RedisWindows => SourceCategory::Redis,
            Provider::Valkey => SourceCategory::Valkey,
            Provider::Browser => SourceCategory::Browser,
            _ => SourceCategory::Github,
        };
        let request = ArtifactRequest {
            expected_sha256: manifest.integrity.sha256.clone(),
            expected_size: manifest.archive_bytes,
            sources,
            category,
        };
        let output = sender.clone();
        let prefix = stage_prefix.map(str::to_owned);
        let receipt = downloader
            .download(&request, cancelled, move |progress| {
                let phase_name = enum_stage_name(&progress.phase);
                let stage = match &prefix {
                    Some(prefix) => format!("{prefix}:{phase_name}"),
                    None => phase_name,
                };
                let _ = output.try_send(artifact_progress_for(progress, stage));
            })
            .await?;
        Ok(receipt.path)
    }

    async fn node_path(
        &self,
        provider: Provider,
        actor: &str,
        cancellation: CancellationToken,
    ) -> Result<Option<PathBuf>> {
        if provider != Provider::Pnpm {
            return Ok(None);
        }
        let row=sqlx::query("SELECT location,installed FROM runtime_inventory WHERE provider='node' ORDER BY CASE WHEN id IN (SELECT runtime_id FROM runtime_bindings WHERE scope='' AND provider='node') THEN 0 ELSE 1 END, CASE WHEN ownership='managed' THEN 0 ELSE 1 END, position DESC LIMIT 1").fetch_optional(self.pool()).await?;
        let Some(row) = row else {
            return Ok(None);
        };
        match row.get::<Option<String>, _>("installed") {
            Some(encoded) => {
                let installed: Installed = serde_json::from_str(&encoded)?;
                let root = self.inner.root.clone();
                Ok(Some(
                    tokio::task::spawn_blocking(move || {
                        RuntimeManager::open(&root)?.resolve_entry(&installed, "node", cancellation)
                    })
                    .await
                    .map_err(|_| CoreError::internal())??,
                ))
            }
            None => {
                authorize_external_execution(actor)?;
                Ok(Some(PathBuf::from(row.get::<String, _>("location"))))
            }
        }
    }

    async fn persist_health(
        &self,
        work: &Work,
        id: &str,
        outcome: &tsukimi_runtime::Result<tsukimi_runtime::HealthReport>,
    ) -> Result<()> {
        if outcome
            .as_ref()
            .is_err_and(|error| error.code == "CANCELLED")
        {
            return Ok(());
        }
        let health = outcome.as_ref().ok();
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        sqlx::query("UPDATE runtime_inventory SET health=? WHERE id=?")
            .bind(health.map(serde_json::to_string).transpose()?)
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        record(
            &mut transaction,
            &work.actor,
            "runtime.updated",
            None,
            Some(&work.id),
            json!({"runtimeId":id,"healthy":health.map(|report| report.healthy)}),
        )
        .await?;
        transaction.commit().await?;
        Ok(())
    }

    async fn save_installed(&self, work: &Work, installed: &Installed) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        save_inventory(&mut transaction, installed).await?;
        if matches!(work.kind.as_str(), "runtime.install" | "runtime.import") {
            let previous =
                sqlx::query_scalar::<_, Option<String>>("SELECT result FROM tasks WHERE id=?")
                    .bind(&work.id)
                    .fetch_one(&mut *transaction)
                    .await?;
            let mut result = previous
                .map(|encoded| serde_json::from_str::<Value>(&encoded))
                .transpose()?
                .unwrap_or_else(|| json!({"runtimeIds":[]}));
            let ids = result["runtimeIds"]
                .as_array_mut()
                .ok_or_else(CoreError::internal)?;
            if !ids.iter().any(|id| id == &installed.id) {
                ids.push(Value::String(installed.id.clone()));
            }
            sqlx::query("UPDATE tasks SET result=? WHERE id=?")
                .bind(result.to_string())
                .bind(&work.id)
                .execute(&mut *transaction)
                .await?;
        } else if work.kind == "runtime.repair" {
            let result = json!({"runtimeId":installed.id,"previousRuntimeId":work.spec["runtimeId"],"previousRetained":true});
            sqlx::query("UPDATE tasks SET result=? WHERE id=?")
                .bind(result.to_string())
                .bind(&work.id)
                .execute(&mut *transaction)
                .await?;
        }
        record(
            &mut transaction,
            &work.actor,
            "runtime.updated",
            None,
            Some(&work.id),
            json!({"runtimeId":installed.id,"manifestId":installed.manifest_id}),
        )
        .await?;
        transaction.commit().await?;
        Ok(())
    }
}

fn authorize_external_execution(actor: &str) -> Result<()> {
    if actor != "local" {
        return Err(CoreError::new(
            "LOCAL_AUTHORIZATION_REQUIRED",
            "Executing a system or custom runtime requires authenticated current-user IPC authorization",
            403,
        ));
    }
    Ok(())
}

async fn save_inventory(connection: &mut SqliteConnection, installed: &Installed) -> Result<()> {
    sqlx::query("INSERT INTO runtime_inventory(id,manifest_id,provider,version,target,location,ownership,health,installed,created_at) VALUES (?,?,?,?,?,?,'managed',?,?,?) ON CONFLICT(id) DO NOTHING")
        .bind(&installed.id).bind(&installed.manifest_id).bind(installed.provider.id()).bind(&installed.version)
        .bind(format!("{}-{}-{}",installed.target.os,installed.target.arch,installed.target.abi)).bind(&installed.relative_path)
        .bind(serde_json::to_string(&installed.health)?).bind(serde_json::to_string(installed)?).bind(installed.installed_at).execute(connection).await?;
    Ok(())
}

fn probe_target(source: &str) -> Result<(&'static str, SourceCategory)> {
    match source {
        "node" => Ok(("https://nodejs.org/dist/index.json", SourceCategory::Node)),
        "npm" => Ok(("https://registry.npmjs.org/pnpm", SourceCategory::Npm)),
        "github" => Ok(("https://github.com/", SourceCategory::Github)),
        "git" => Ok(("https://github.com/", SourceCategory::Git)),
        "browser" => Ok((
            "https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions-with-downloads.json",
            SourceCategory::Browser,
        )),
        "valkey" => Ok(("https://valkey.io/download/", SourceCategory::Valkey)),
        "redis" => Ok((
            "https://github.com/redis-windows/redis-windows/releases",
            SourceCategory::Redis,
        )),
        "addon" => Ok((
            "https://nodejs.org/download/release/index.json",
            SourceCategory::Addon,
        )),
        "bridge" | "manager" => Err(CoreError::new(
            "SOURCE_NOT_CONFIGURED",
            "No published Tsukimi update source has been authorized",
            422,
        )),
        _ => Err(CoreError::invalid("Unknown source category")),
    }
}
