use std::path::{Path, PathBuf};

use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sqlx::{Row, Sqlite, SqliteConnection, Transaction, sqlite::SqliteRow};
use tsukimi_framework::{FrameworkError, InspectReport, ProjectRoot};
use tsukimi_runtime::{CancellationToken, Installed, RuntimeManager};

use crate::{
    CoreError, Engine, Result,
    bridge_manager::{bridge_configuration, bridge_install_review},
    identifier,
    instance_types::{
        ApplyPlanInput, ConfigurationInput, FileInput, InspectInstanceInput, InstanceConfiguration,
        InstancePlanInput, ResizeInput, TerminalInput, validate_relative,
    },
    now,
    reads::valid_id,
    record,
    tasks::{TaskState, Work, change_state},
    writes::create_work,
};

const FILE_BYTES: u64 = 8192;
const INSTALL_PLAN_TTL_MS: i64 = 30 * 60 * 1000;

fn uses_default_project_parent(root: &Path, target: &Path) -> bool {
    // The owner canonicalizes its root. The Windows picker returns ordinary
    // drive paths, without the verbatim prefix used by canonicalize().
    fn ordinary(path: &Path) -> &Path {
        #[cfg(windows)]
        if let Some(value) = path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
            return Path::new(value);
        }
        path
    }
    target
        .parent()
        .is_some_and(|parent| ordinary(parent) == ordinary(root).join("instances"))
}

pub(crate) struct FileCompensation {
    root: ProjectRoot,
    path: String,
    original: Vec<u8>,
    updated: String,
    committed: bool,
}

pub(crate) struct PendingTerminalInput {
    pub(crate) instance_id: String,
    pub(crate) request: TerminalInput,
}

impl FileCompensation {
    pub(crate) fn new(root: ProjectRoot, path: String, original: Vec<u8>, updated: String) -> Self {
        Self {
            root,
            path,
            original,
            updated,
            committed: false,
        }
    }

    pub(crate) fn commit(&mut self) {
        self.committed = true;
    }
}

impl Drop for FileCompensation {
    fn drop(&mut self) {
        if !self.committed
            && self
                .root
                .atomic_write(&self.path, &self.updated, &self.original)
                .is_err()
        {
            tracing::error!(
                "File edit compensation could not restore the previous revision; do not overwrite concurrent changes"
            );
        }
    }
}

pub(crate) fn is_instance_route(parts: &[&str]) -> bool {
    matches!(
        parts,
        ["instances", "inspect" | "import" | "plan" | "install"]
            | [
                "instances",
                _,
                "configuration"
                    | "isolation"
                    | "process"
                    | "logs"
                    | "metrics"
                    | "start"
                    | "stop"
                    | "restart"
                    | "forget"
                    | "bridge"
            ]
            | ["instances", _, "bridge", "history"]
            | ["instances", _, "terminal" | "files", _]
            | ["instances", _, "config", "profile"]
            | ["instances", _, "config", "files", _]
            | ["instances", _, "config", "guoba", _]
            | ["instances", _, "plugins" | "dependencies", _]
            | ["instances", _, "market-plugins", _]
            | ["instances", _, "migration", _]
            | ["instances", _, "diagnostics"]
            | ["instances", _, "diagnostics", "export" | "repair"]
            | ["instances", _, "database", "leveldb", "inspect"]
            | ["instances", _, "database", "sqlite", _]
            | ["instances", _, "database", "redis", _]
            | ["instances", _, "backups", "sqlite" | "instance", _]
            | [
                "instances",
                _,
                "resource-history" | "run-history" | "schedules"
            ]
            | ["instances", _, "schedules", _]
            | ["instances", _, "schedules", _, "runs"]
    )
}

pub(crate) fn authorize_local(actor: &str) -> Result<()> {
    match actor {
        "local" => Ok(()),
        "viewer" => Err(CoreError::forbidden()),
        _ => Err(CoreError::new(
            "LOCAL_AUTHORIZATION_REQUIRED",
            "This action requires authenticated current-user IPC",
            403,
        )),
    }
}

impl From<FrameworkError> for CoreError {
    fn from(error: FrameworkError) -> Self {
        let status = match error.code {
            "FILE_CONFLICT" | "TARGET_EXISTS" | "ALREADY_EXISTS" => 409,
            "UNSAFE_PATH" | "INVALID_PATH" => 400,
            _ => 422,
        };
        let mut result = Self::new(error.code, &error.message, status);
        result.retryable = tsukimi_framework::transient_fetch_failure(error.code);
        result
    }
}

pub(crate) fn input<Output: DeserializeOwned>(body: Value) -> Result<Output> {
    serde_json::from_value(body)
        .map_err(|_| CoreError::invalid("Invalid instance request parameters"))
}

pub(crate) fn require_confirmation(confirmed: bool) -> Result<()> {
    if !confirmed {
        return Err(CoreError::invalid(
            "Explicit confirmed:true is required for this action",
        ));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirmation {
    confirmed: bool,
}

pub(crate) async fn detail(connection: &mut SqliteConnection, id: &str) -> Result<SqliteRow> {
    if !valid_id(id) {
        return Err(CoreError::not_found());
    }
    sqlx::query("SELECT i.*, d.canonical_key, d.inspection, d.configuration, d.revision, d.managed, d.operation_generation, d.restart_at, d.logs_pruned_through FROM instances i JOIN instance_details d ON d.instance_id=i.id WHERE i.id=? AND d.forgotten=0")
        .bind(id).fetch_optional(connection).await?.ok_or_else(CoreError::not_found)
}

pub(crate) fn configuration(row: &SqliteRow) -> Result<InstanceConfiguration> {
    Ok(serde_json::from_str(
        &row.try_get::<String, _>("configuration")?,
    )?)
}

pub(crate) fn open_registered(row: &SqliteRow) -> Result<ProjectRoot> {
    let root = ProjectRoot::open(Path::new(&row.try_get::<String, _>("project_path")?))?;
    if root.identity() != row.try_get::<String, _>("canonical_key")? {
        return Err(CoreError::conflict(
            "PROJECT_IDENTITY_CHANGED",
            "The project directory was replaced; inspect and authorize it again",
        ));
    }
    Ok(root)
}

pub(crate) async fn managed_runtime(
    connection: &mut SqliteConnection,
    id: &str,
    provider: &str,
) -> Result<Installed> {
    let row = sqlx::query("SELECT installed, health FROM runtime_inventory WHERE id=? AND provider=? AND ownership='managed'")
        .bind(id).bind(provider).fetch_optional(connection).await?;
    let Some(row) = row else {
        return Err(CoreError::new(
            "RUNTIME_BINDING_REQUIRED",
            "Select a verified managed runtime of the requested provider",
            422,
        ));
    };
    let healthy = row
        .try_get::<Option<String>, _>("health")?
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .is_some_and(|value| value["healthy"] == true);
    if !healthy {
        return Err(CoreError::new(
            "RUNTIME_NOT_HEALTHY",
            "Validate the selected runtime before using it",
            422,
        ));
    }
    let encoded = row
        .try_get::<Option<String>, _>("installed")?
        .ok_or_else(CoreError::internal)?;
    Ok(serde_json::from_str(&encoded)?)
}

pub(crate) async fn blocking<Output: Send + 'static>(
    operation: impl FnOnce() -> Result<Output> + Send + 'static,
) -> Result<Output> {
    tokio::task::spawn_blocking(operation)
        .await
        .map_err(|_| CoreError::internal())?
}

impl Engine {
    pub(crate) async fn resolve_managed(
        &self,
        installed: Installed,
        entry: &'static str,
        cancellation: CancellationToken,
    ) -> Result<PathBuf> {
        let root = self.inner.root.clone();
        blocking(move || {
            Ok(RuntimeManager::open(&root)?.resolve_entry(&installed, entry, cancellation)?)
        })
        .await
    }

    pub(crate) async fn read_instance(&self, parts: &[&str], query: &str) -> Result<Value> {
        match parts {
            ["instances", id, "isolation"] if query.is_empty() => self.read_isolation(id).await,
            ["instances", id, "bridge"] if query.is_empty() => self.read_bridge(id).await,
            ["instances", id, "bridge", "history"] => self.read_bridge_history(id, query).await,
            ["instances", id, "config", "profile"] if query.is_empty() => {
                self.config_profile(id).await
            }
            ["instances", id, "config", "guoba", "grants"] if query.is_empty() => {
                self.guoba_grants(id).await
            }
            ["instances", id, "configuration"] if query.is_empty() => {
                let mut connection = self.pool().acquire().await?;
                Ok(serde_json::to_value(configuration(
                    &detail(&mut connection, id).await?,
                )?)?)
            }
            ["instances", id, "process"] if query.is_empty() => self.read_process(id).await,
            ["instances", id, "metrics"] if query.is_empty() => {
                self.read_instance_metrics(id).await
            }
            ["instances", id, "logs"] => self.read_instance_logs(id, query).await,
            ["instances", id, "diagnostics"] if query.is_empty() => {
                self.instance_diagnostics(id, false).await
            }
            ["instances", id, "diagnostics", "export"] if query.is_empty() => {
                self.instance_diagnostics(id, true).await
            }
            ["instances", id, "resource-history"] => self.read_resource_history(id, query).await,
            ["instances", id, "run-history"] => self.read_run_history(id, query).await,
            ["instances", id, "database", "redis", "status"] if query.is_empty() => {
                self.read_instance_redis(id, "status", Value::Null).await
            }
            ["instances", id, "schedules"] => self.read_schedules(id, query).await,
            ["instances", id, "schedules", schedule, "runs"] => {
                self.read_schedule_runs(id, schedule, query).await
            }
            _ => Err(CoreError::not_found()),
        }
    }

    pub(crate) async fn mutate_instance(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        method: &str,
        parts: &[&str],
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        authorize_local(actor)?;
        if let ("POST", ["instances", id, "diagnostics", "repair"]) = (method, parts) {
            return self.repair_diagnostic(transaction, id, body, actor).await;
        }
        match (method, parts) {
            ("POST", ["instances", id, "schedules"]) => {
                return self
                    .mutate_schedule(transaction, id, None, body, actor)
                    .await;
            }
            ("PUT", ["instances", id, "schedules", schedule]) => {
                return self
                    .mutate_schedule(transaction, id, Some(schedule), body, actor)
                    .await;
            }
            _ => {}
        }
        if let (
            "POST",
            [
                "instances",
                id,
                "backups",
                "sqlite",
                action @ ("create" | "restore"),
            ],
        ) = (method, parts)
        {
            return self
                .queue_sqlite_backup(transaction, id, action, body, actor)
                .await;
        }
        if let ("PUT", ["instances", id, "bridge"]) = (method, parts) {
            return self.configure_bridge(transaction, id, body, actor).await;
        }
        if let (
            "POST",
            [
                "instances",
                id,
                "backups",
                "instance",
                action @ ("create" | "restore"),
            ],
        ) = (method, parts)
        {
            return self
                .queue_instance_snapshot(transaction, id, action, body, actor)
                .await;
        }
        if let ("PUT", ["instances", id, "config", "guoba", "grants"]) = (method, parts) {
            return self
                .configure_guoba_grant(transaction, id, body, actor)
                .await;
        }
        if let (
            "POST",
            [
                "instances",
                id,
                resource @ ("plugins" | "dependencies" | "market-plugins"),
                action,
            ],
        ) = (method, parts)
        {
            return self
                .queue_project_operation(transaction, id, resource, action, body, actor)
                .await;
        }
        let task_id = match (method, parts) {
            ("POST", ["instances", action @ ("inspect" | "import")]) => {
                input::<InspectInstanceInput>(body.clone())?.validate(*action == "import")?;
                create_work(
                    transaction,
                    &format!("instance.{action}"),
                    "runtime-store",
                    &body,
                    actor,
                    1,
                    None,
                )
                .await?
            }
            ("POST", ["instances", "plan"]) => {
                input::<InstancePlanInput>(body.clone())?.validate()?;
                create_work(
                    transaction,
                    "instance.plan",
                    "runtime-store",
                    &body,
                    actor,
                    1,
                    None,
                )
                .await?
            }
            ("POST", ["instances", "install"]) => {
                let request: ApplyPlanInput = input(body.clone())?;
                require_confirmation(request.confirmed)?;
                if !valid_id(&request.plan_id) {
                    return Err(CoreError::invalid("Invalid reviewed plan identifier"));
                }
                create_work(
                    transaction,
                    "instance.install",
                    "runtime-store",
                    &body,
                    actor,
                    1,
                    None,
                )
                .await?
            }
            ("POST", ["instances", id, "migration", "export"]) => {
                return self
                    .queue_migration_export(transaction, id, body, actor)
                    .await;
            }
            ("POST", ["instances", id, "migration", "activate"]) => {
                return self.activate_migration(transaction, id, body, actor).await;
            }
            (
                "POST",
                [
                    "instances",
                    id,
                    action @ ("start" | "stop" | "restart" | "forget"),
                ],
            ) => {
                require_confirmation(input::<Confirmation>(body)?.confirmed)?;
                let state = detail(transaction, id).await?;
                if *action != "stop" {
                    crate::instance_backup::migration::require_start_allowed(transaction, id)
                        .await?;
                }
                let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tasks WHERE resource=? AND state IN ('pending','running','paused','cancel_requested')")
                    .bind(format!("instance:{id}")).fetch_one(&mut **transaction).await?;
                if queued > 0 && matches!(*action, "start" | "restart" | "forget") {
                    return Err(CoreError::conflict(
                        "INSTANCE_BUSY",
                        "Wait for the active instance action before requesting another action",
                    ));
                }
                if *action == "start"
                    && matches!(
                        state.try_get::<&str, _>("observed_state")?,
                        "running" | "starting" | "backoff" | "stopping"
                    )
                {
                    return Err(CoreError::conflict(
                        "INSTANCE_ACTIVE",
                        "This instance already owns or is awaiting a process session",
                    ));
                }
                let mut spec = json!({"instanceId":id});
                if matches!(*action, "stop" | "restart") {
                    let generation: i64 = sqlx::query_scalar("UPDATE instance_details SET restart_at=NULL,operation_generation=operation_generation+1 WHERE instance_id=? RETURNING operation_generation")
                        .bind(id).fetch_one(&mut **transaction).await?;
                    sqlx::query("UPDATE instances SET desired_state='stopped' WHERE id=?")
                        .bind(id)
                        .execute(&mut **transaction)
                        .await?;
                    spec["intentGeneration"] = generation.into();
                } else {
                    spec["intentGeneration"] =
                        state.try_get::<i64, _>("operation_generation")?.into();
                }
                create_work(
                    transaction,
                    &format!("instance.{action}"),
                    &format!("instance:{id}"),
                    &spec,
                    actor,
                    1,
                    None,
                )
                .await?
            }
            ("PUT", ["instances", id, "configuration"]) => {
                let request: ConfigurationInput = input(body)?;
                require_confirmation(request.confirmed)?;
                return Ok(serde_json::to_value(
                    self.save_instance_configuration(transaction, id, actor, request.configuration)
                        .await?,
                )?);
            }
            ("PUT", ["instances", id, "isolation"]) => {
                return self.save_isolation(transaction, id, body, actor).await;
            }
            ("POST", ["instances", id, "terminal", "resize"]) => {
                let request: ResizeInput = input(body)?;
                require_confirmation(request.confirmed)?;
                if !(20..=500).contains(&request.columns) || !(5..=200).contains(&request.rows) {
                    return Err(CoreError::invalid(
                        "Terminal dimensions exceed supported bounds",
                    ));
                }
                self.terminal_resize(id, &request.session_id, request.columns, request.rows)?;
                return Ok(json!({"sessionId":request.session_id}));
            }
            _ => return Err(CoreError::not_found()),
        };
        Ok(json!({"taskId":task_id}))
    }

    pub(crate) async fn save_instance_configuration(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &str,
        actor: &str,
        mut next: InstanceConfiguration,
    ) -> Result<InstanceConfiguration> {
        let row = detail(transaction, id).await?;
        next.validate()?;
        crate::config_files::ensure_project_idle(transaction, id, "").await?;
        if i64::try_from(next.revision).ok() != Some(row.try_get::<i64, _>("revision")?) {
            return Err(CoreError::conflict(
                "REVISION_CONFLICT",
                "Reload the current instance configuration before saving",
            ));
        }
        next.revision = next
            .revision
            .checked_add(1)
            .filter(|revision| i64::try_from(*revision).is_ok())
            .ok_or_else(CoreError::internal)?;
        sqlx::query("UPDATE instance_details SET revision=?,configuration=?,updated_at=? WHERE instance_id=?")
            .bind(next.revision as i64).bind(serde_json::to_string(&next)?).bind(now()).bind(id).execute(&mut **transaction).await?;
        record(
            transaction,
            actor,
            "instance.configuration",
            Some(id),
            None,
            json!({"revision":next.revision}),
        )
        .await?;
        Ok(next)
    }

    pub(crate) async fn prepare_terminal_input(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &str,
        body: Value,
        actor: &str,
    ) -> Result<(Value, PendingTerminalInput)> {
        authorize_local(actor)?;
        let request: TerminalInput = input(body)?;
        require_confirmation(request.confirmed)?;
        if !valid_id(&request.session_id)
            || request.input.is_empty()
            || request.input.len() > 4096
            || request.input.contains('\0')
        {
            return Err(CoreError::invalid(
                "A bounded terminal input string is required",
            ));
        }
        let row = detail(transaction, id).await?;
        if row.try_get::<&str, _>("desired_state")? != "running" {
            return Err(CoreError::conflict(
                "SESSION_NOT_ACTIVE",
                "The instance no longer intends to run",
            ));
        }
        let response =
            json!({"sessionId":request.session_id,"deliveryState":"unknown","errorCode":null});
        record(
            transaction,
            actor,
            "instance.terminalInput",
            Some(id),
            None,
            response.clone(),
        )
        .await?;
        Ok((
            response,
            PendingTerminalInput {
                instance_id: id.into(),
                request,
            },
        ))
    }

    pub(crate) async fn complete_terminal_input(
        &self,
        pending: PendingTerminalInput,
        actor: &str,
        scope: &str,
        key: &str,
    ) -> Result<Value> {
        let outcome = self.terminal_input(
            &pending.instance_id,
            &pending.request.session_id,
            pending.request.input.as_bytes(),
        );
        let (state, error_code) = match outcome {
            Ok(()) => ("queued", None),
            Err(error) => ("not_sent", Some(error.code)),
        };
        let response = json!({"sessionId":pending.request.session_id,"deliveryState":state,"errorCode":error_code});
        let mut transaction = self.pool().begin().await?;
        sqlx::query("UPDATE idempotency SET response=? WHERE actor=? AND scope=? AND key=?")
            .bind(response.to_string())
            .bind(actor)
            .bind(scope)
            .bind(key)
            .execute(&mut *transaction)
            .await?;
        record(
            &mut transaction,
            actor,
            "instance.terminalInput",
            Some(&pending.instance_id),
            None,
            response.clone(),
        )
        .await?;
        transaction.commit().await?;
        Ok(response)
    }

    pub(crate) async fn write_project_file(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &str,
        body: Value,
    ) -> Result<(Value, FileCompensation)> {
        let request: FileInput = input(body)?;
        validate_file_request(&request, "write")?;
        let row = detail(transaction, id).await?;
        crate::config_files::ensure_project_idle(transaction, id, "").await?;
        let (result, compensation) = blocking(move || {
            let root = open_registered(&row)?;
            let expected = request
                .expected_sha256
                .as_deref()
                .ok_or_else(CoreError::internal)?;
            let content = request.content.as_deref().ok_or_else(CoreError::internal)?;
            let original = root.read_bytes(&request.path, FILE_BYTES)?;
            let edited = root.atomic_write(&request.path, expected, content.as_bytes())?;
            let result = json!({"sha256":edited.sha256});
            Ok((
                result,
                FileCompensation::new(root, request.path, original, edited.sha256),
            ))
        })
        .await?;
        record(
            transaction,
            "local",
            "instance.fileEdited",
            Some(id),
            None,
            json!({"sha256":result["sha256"]}),
        )
        .await?;
        Ok((result, compensation))
    }

    /// Lists safe project-relative entries; transport must authorize the exact instance and scope.
    pub async fn remote_project_directory(&self, id: &str, path: String) -> Result<Value> {
        self.read_project_file(id, "list", json!({"path":path,"confirmed":true}))
            .await
    }

    pub(crate) async fn read_project_file(
        &self,
        id: &str,
        action: &str,
        body: Value,
    ) -> Result<Value> {
        let request: FileInput = input(body)?;
        validate_file_request(&request, action)?;
        let mut connection = self.pool().acquire().await?;
        let row = detail(&mut connection, id).await?;
        drop(connection);
        let list = action == "list";
        blocking(move || {
            let root = open_registered(&row)?;
            if list {
                let relative = if request.path == "." {
                    ""
                } else {
                    &request.path
                };
                let entries: Vec<_> = root
                    .list(relative, 128)?
                    .into_iter()
                    .filter(|entry| {
                        !restricted_component(&entry.name)
                            && matches!(entry.kind.as_str(), "file" | "directory")
                    })
                    .map(|entry| json!({"name":entry.name,"kind":entry.kind}))
                    .collect();
                Ok(json!({"entries":entries}))
            } else {
                let file = root.read(&request.path, FILE_BYTES)?;
                Ok(json!({"content":file.content,"sha256":file.sha256}))
            }
        })
        .await
    }

    pub(crate) async fn execute_instance(&self, work: &Work) -> Result<()> {
        authorize_local(&work.actor)?;
        if self.should_stop(work).await? {
            return Ok(());
        }
        if !matches!(
            work.kind.as_str(),
            "instance.stop" | "instance.forget" | "instance.protection"
        ) && let Some(instance) = work.spec["instanceId"].as_str()
        {
            self.require_instance_execution(instance).await?;
        }
        self.instance_stage(work, "validating").await?;
        let cancellation = CancellationToken::new();
        let monitor = {
            let engine = self.clone();
            let id = work.id.clone();
            let token = cancellation.clone();
            tokio::spawn(async move {
                loop {
                    if engine
                        .inner
                        .stopping
                        .load(std::sync::atomic::Ordering::Acquire)
                        || !matches!(
                            sqlx::query_scalar::<_, String>("SELECT state FROM tasks WHERE id=?")
                                .bind(&id)
                                .fetch_one(engine.pool())
                                .await
                                .as_deref(),
                            Ok("running")
                        )
                    {
                        token.cancel();
                        return;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                }
            })
        };
        let result = match work.kind.as_str() {
            "instance.inspect" | "instance.import" => {
                self.inspect_or_import(work, cancellation).await
            }
            "instance.plan" => self.plan_project(work, cancellation).await,
            "instance.install" => self.install_project(work, cancellation).await,
            "instance.forget" => self.forget_instance(work).await,
            "instance.configEdit" | "instance.guobaSave" => self.execute_config_change(work).await,
            "instance.sqliteBackup" | "instance.sqliteRestore" => {
                self.execute_sqlite_backup(work, cancellation).await
            }
            "instance.snapshotCreate" | "instance.snapshotRestore" => {
                self.execute_instance_snapshot(work, cancellation).await
            }
            crate::instance_backup::migration::EXPORT
            | crate::instance_backup::migration::IMPORT => {
                self.execute_migration(work, cancellation).await
            }
            "instance.scheduledRestart" => self.execute_scheduled_restart(work, cancellation).await,
            "instance.scheduledSqliteBackup" => {
                self.execute_scheduled_backup(work, cancellation).await
            }
            "instance.protection" => self.run_protection_task(work, &cancellation).await,
            "instance.pluginScan"
            | "instance.pluginPlan"
            | "instance.pluginApply"
            | "instance.marketPluginPlan"
            | "instance.marketPluginApply"
            | "instance.dependencyPlan"
            | "instance.dependencyApply" => {
                self.execute_project_operation(work, cancellation).await
            }
            _ => self.execute_lifecycle(work, cancellation).await,
        };
        monitor.abort();
        let _ = monitor.await;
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
                result.ok(),
                None,
            )
            .await?;
        } else if self
            .inner
            .stopping
            .load(std::sync::atomic::Ordering::Acquire)
        {
            change_state(&mut transaction, &work.id, &work.actor, TaskState::Interrupted, result.ok(), Some(json!({"code":"OWNER_INTERRUPTED","message":"The owner stopped; review any saved action result before retrying"}))).await?;
        } else {
            let result = result?;
            sqlx::query("UPDATE tasks SET progress=json_set(progress,'$.stage','complete','$.completed',1) WHERE id=?")
                .bind(&work.id).execute(&mut *transaction).await?;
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

    pub(crate) async fn instance_stage(&self, work: &Work, stage: &str) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let progress = json!({"completed":0,"total":1,"unit":"items","stage":stage,"bytes":0,"totalBytes":null,"speedBytesPerSecond":null,"etaSeconds":null});
        let changed =
            sqlx::query("UPDATE tasks SET progress=?,updated_at=? WHERE id=? AND state='running'")
                .bind(progress.to_string())
                .bind(now())
                .bind(&work.id)
                .execute(&mut *transaction)
                .await?
                .rows_affected();
        if changed != 0 {
            record(
                &mut transaction,
                "local",
                "task.progress",
                None,
                Some(&work.id),
                progress,
            )
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    async fn inspect_or_import(
        &self,
        work: &Work,
        cancellation: CancellationToken,
    ) -> Result<Value> {
        let request: InspectInstanceInput = input(work.spec.clone())?;
        let importing = work.kind == "instance.import";
        request.validate(importing)?;
        let git = self
            .project_git(&request.git_runtime_id, cancellation.clone())
            .await?;
        let root =
            blocking(move || Ok(ProjectRoot::open(Path::new(&request.project_path))?)).await?;
        self.instance_stage(work, "inspecting_project").await?;
        let report = tsukimi_framework::inspect_project(&root, &git, cancellation.clone()).await?;
        check_inspection_size(&report)?;
        if !importing {
            return Ok(json!({"inspection":report}));
        }
        if cancellation.is_cancelled() {
            return Err(cancelled());
        }
        self.register_inspected(
            &report,
            request.name.as_deref().ok_or_else(CoreError::internal)?,
            &work.id,
            None,
            json!({}),
        )
        .await
    }

    async fn project_git(
        &self,
        id: &str,
        cancellation: CancellationToken,
    ) -> Result<tsukimi_framework::GitExecutable> {
        let mut connection = self.pool().acquire().await?;
        let installed =
            crate::selected_runtime::selected_runtime(&mut connection, id, "git").await?;
        drop(connection);
        let binary = self
            .resolve_selected(installed, "git", cancellation)
            .await?;
        // GitExecutable holds its own approved file before the validation guard is released.
        Ok(tsukimi_framework::GitExecutable::new(binary.path.clone())?)
    }

    async fn install_context(
        &self,
        request: &InstancePlanInput,
        cancellation: CancellationToken,
    ) -> Result<tsukimi_framework::InstallRequest> {
        let mut connection = self.pool().acquire().await?;
        let node = crate::selected_runtime::selected_runtime(
            &mut connection,
            &request.node_runtime_id,
            "node",
        )
        .await?;
        let pnpm = crate::selected_runtime::selected_runtime(
            &mut connection,
            &request.pnpm_runtime_id,
            "pnpm",
        )
        .await?;
        drop(connection);
        let node = self
            .resolve_selected(node, "node", cancellation.clone())
            .await?;
        let pnpm_script = self
            .resolve_selected_with_node(pnpm, "pnpm", Some(node.path.as_path()), cancellation)
            .await?;
        Ok(tsukimi_framework::InstallRequest {
            provider: request.framework,
            target: PathBuf::from(&request.project_path),
            node: node.path,
            pnpm_script: pnpm_script.path,
            allow_dependency_resolution: request.prepare_dependencies,
            allow_lifecycle_scripts: false,
        })
    }

    async fn plan_project(&self, work: &Work, cancellation: CancellationToken) -> Result<Value> {
        let request: InstancePlanInput = input(work.spec.clone())?;
        request.validate()?;
        let git = self
            .project_git(&request.git_runtime_id, cancellation.clone())
            .await?
            .with_install_network(self.manager_network().await?)?;
        let context = self.install_context(&request, cancellation.clone()).await?;
        // The directory picker supplies an existing parent. A fresh portable profile
        // has no default parent yet. Only provision the manager-owned directory.
        if uses_default_project_parent(&self.inner.root, &context.target) {
            tsukimi_runtime::InstanceStage::prepare_project_parent(&self.inner.root)?;
        }
        let mut review =
            tsukimi_framework::create_install_plan(&context, &git, cancellation.clone()).await?;
        self.guard_companions(&review.framework, &cancellation)
            .await?;
        if request.prepare_dependencies {
            tsukimi_framework::review_pinned_dependencies(&mut review)?;
        }
        git.review_routes(&mut review)?;
        let native_addon = request
            .prepare_native_addons
            .then(|| tsukimi_framework::review_miao_sqlite(&mut review))
            .transpose()?;
        let id = identifier();
        let created = now();
        let expires = created + INSTALL_PLAN_TTL_MS;
        let bridge_artifact = self.review_install_bridge(&request, &mut review)?;
        let launch = self.review_managed_launch(&request, &mut review).await?;
        let bridge_status = review.bridge_status.clone();
        let mut review = json!({"details":review,"bridgeRequested":request.bridge_requested,"bridgeStatus":bridge_status,"selectedRuntimeIds":[request.git_runtime_id,request.node_runtime_id,request.pnpm_runtime_id]});
        if let Some(artifact) = native_addon {
            review["nativeAddon"] = json!(artifact);
        }
        if let Some(artifact) = bridge_artifact {
            review["bridgeArtifact"] = artifact;
        }
        if let Some(launch) = launch {
            review["managedLaunch"] = launch;
        }
        let _guard = self.inner.writer.lock().await;
        let result = json!({"planId":id,"expiresAt":expires,"review":review});
        let mut transaction = self.pool().begin().await?;
        ensure_work_active(&mut transaction, &work.id).await?;
        sqlx::query("INSERT INTO instance_plans(id, actor, created_at, expires_at, spec, review) VALUES (?, 'local', ?, ?, ?, ?)")
            .bind(&id).bind(created).bind(expires).bind(work.spec.to_string()).bind(review.to_string()).execute(&mut *transaction).await?;
        sqlx::query("UPDATE tasks SET result=? WHERE id=?")
            .bind(result.to_string())
            .bind(&work.id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(result)
    }

    async fn review_managed_launch(
        &self,
        request: &InstancePlanInput,
        review: &mut tsukimi_framework::InstallPlan,
    ) -> Result<Option<Value>> {
        let Some(launch) = &request.managed_launch else {
            return Ok(None);
        };
        let mut connection = self.pool().acquire().await?;
        let database = managed_runtime(
            &mut connection,
            &launch.database_runtime_id,
            "redis_windows",
        )
        .await?;
        let browser = crate::selected_runtime::selected_runtime(
            &mut connection,
            &launch.browser_runtime_id,
            "browser",
        )
        .await?;
        review.steps.retain(|step| {
            step != "blocked_configure_private_database_and_ports"
                && step != "blocked_health_and_optional_start"
        });
        review
            .steps
            .push("bind_private_database_and_browser_for_explicit_start".into());
        review.start_status = "configured_for_manual_start".into();
        review.warnings.push("Installation configures the selected private database and browser bindings. No framework is started by this task; verify initialization and login separately.".into());
        Ok(Some(
            json!({"databaseRuntimeId":database.id,"databaseVersion":database.version,"browserRuntimeId":browser.id,"browserVersion":browser.version}),
        ))
    }

    fn review_install_bridge(
        &self,
        request: &InstancePlanInput,
        plan: &mut tsukimi_framework::InstallPlan,
    ) -> Result<Option<Value>> {
        plan.bridge_status = "not_requested".into();
        if !request.install_bridge {
            if request.bridge_requested {
                plan.bridge_status = "separate_setup_required".into();
            }
            return Ok(None);
        }
        if !plan.dependencies_supported || !self.bridge_listener_available() {
            return Err(CoreError::new(
                "BRIDGE_NOT_AVAILABLE",
                "Bridge setup requires the pinned dependencies and an available local listener",
                422,
            ));
        }
        plan.bridge_status = "reviewed_bundle_on_apply".into();
        plan.steps
            .push("register_and_configure_optional_bridge".into());
        plan.warnings.push("Bridge setup only registers the pinned local preload; it does not run the framework, connect a session or authorize account operations".into());
        Ok(Some(bridge_install_review()))
    }

    async fn install_project(&self, work: &Work, cancellation: CancellationToken) -> Result<Value> {
        let action: ApplyPlanInput = input(work.spec.clone())?;
        require_confirmation(action.confirmed)?;
        let row = sqlx::query("SELECT spec, review, expires_at, instance_id FROM instance_plans WHERE id=? AND actor='local'")
            .bind(&action.plan_id).fetch_optional(self.pool()).await?.ok_or_else(CoreError::not_found)?;
        if let Some(id) = row.try_get::<Option<String>, _>("instance_id")? {
            return Ok(json!({"instanceId":id,"alreadyApplied":true}));
        }
        if row.try_get::<i64, _>("expires_at")? < now() {
            return Err(CoreError::conflict(
                "PLAN_EXPIRED",
                "Review a fresh installation plan",
            ));
        }
        let request: InstancePlanInput = serde_json::from_str(&row.try_get::<String, _>("spec")?)?;
        request.validate()?;
        if request.bridge_requested && !request.install_bridge {
            return Err(CoreError::new(
                "BRIDGE_NOT_AVAILABLE",
                "Install Bridge separately from the registered instance's Bridge configuration",
                422,
            ));
        }
        let git = self
            .project_git(&request.git_runtime_id, cancellation.clone())
            .await?
            .with_install_network(self.manager_network().await?)?;
        let context = self.install_context(&request, cancellation.clone()).await?;
        let persisted: Value = serde_json::from_str(&row.try_get::<String, _>("review")?)?;
        let review: tsukimi_framework::InstallPlan =
            serde_json::from_value(persisted["details"].clone())?;
        let _protection = self.inner.protection_gate.read().await;
        self.guard_companions(&review.framework, &cancellation)
            .await?;
        let mut current =
            tsukimi_framework::create_install_plan(&context, &git, cancellation.clone()).await?;
        if request.prepare_dependencies {
            tsukimi_framework::review_pinned_dependencies(&mut current)?;
        }
        git.review_routes(&mut current)?;
        let reviewed_addon = request
            .prepare_native_addons
            .then(|| tsukimi_framework::review_miao_sqlite(&mut current))
            .transpose()?;
        let bridge_artifact = self.review_install_bridge(&request, &mut current)?;
        let launch = self.review_managed_launch(&request, &mut current).await?;
        if current.target_parent_identity != review.target_parent_identity
            || current.node_version != review.node_version
            || current.pnpm_version != review.pnpm_version
            || current.git_version != review.git_version
            || current.framework.commit != review.framework.commit
            || current.dependency_lock_sha256 != review.dependency_lock_sha256
            || current.warnings != review.warnings
            || persisted["nativeAddon"] != json!(reviewed_addon)
            || persisted["bridgeArtifact"] != json!(bridge_artifact)
            || persisted["managedLaunch"] != json!(launch)
        {
            return Err(CoreError::conflict(
                "PLAN_CHANGED",
                "The destination or tool versions changed; review a new installation plan",
            ));
        }
        let addon_archive = if let Some(artifact) = reviewed_addon {
            self.instance_stage(work, "downloading_reviewed_sqlite_prebuild")
                .await?;
            Some(
                self.download_instance_addon(work, &artifact, &cancellation)
                    .await?,
            )
        } else {
            None
        };
        self.instance_stage(work, "checking_out_pinned_sources")
            .await?;
        let target = tsukimi_framework::InstallTarget::create(&review)?;
        let installation = async {
        let mut checkout = target.checkout(&review, &git, cancellation.clone()).await?;
        let dependencies_status = if request.prepare_dependencies {
            self.instance_stage(work, "installing_reviewed_frozen_dependencies")
                .await?;
            checkout = tsukimi_framework::execute_pinned_dependencies(
                &context,
                &review,
                &checkout,
                cancellation.clone(),
            )
            .await?;
            "installed_scripts_disabled"
        } else {
            "not_installed"
        };
        let native_receipt = if let Some(archive) = addon_archive {
            self.instance_stage(work, "checking_sqlite_abi").await?;
            let receipt = tsukimi_framework::install_miao_sqlite(
                    &context,
                    &checkout,
                    &archive.path,
                    cancellation.clone(),
                )
                .await?;
            let mut receipt = json!(receipt);
            receipt["actualSource"] = json!(archive.source_url.as_deref().unwrap_or("cache"));
            Some(receipt)
        } else {
            None
        };
        self.instance_stage(work, "inspecting_checkout").await?;
        let root = ProjectRoot::open(&context.target)?;
        let report = tsukimi_framework::inspect_project(&root, &git, cancellation).await?;
        check_inspection_size(&report)?;
        if report.provider != Some(request.framework) {
            return Err(CoreError::conflict(
                "FRAMEWORK_CHANGED",
                "The checked out source no longer matches the reviewed framework",
            ));
        }
        let mut result = json!({"checkpoint":checkout,"gitSources":git.transfers(),"complete":false,"dependenciesStatus":dependencies_status,"startStatus":if request.managed_launch.is_some() { "configured_for_manual_start" } else { "requires_review" }});
        if let Some(receipt) = native_receipt {
            result["nativeAddon"] = receipt;
        }
        self.register_inspected(
            &report,
            &request.name,
            &work.id,
            Some((&action.plan_id, &request)),
            result,
        )
        .await
        }.await;
        match installation {
            Err(mut error) => {
                let unapplied = sqlx::query_scalar::<_, bool>(
                    "SELECT instance_id IS NULL FROM instance_plans WHERE id=?",
                )
                .bind(&action.plan_id)
                .fetch_one(self.pool())
                .await;
                if matches!(unapplied, Ok(true)) {
                    error.message.push_str(&target.retain_failed());
                }
                Err(error)
            }
            receipt => receipt,
        }
    }

    async fn register_inspected(
        &self,
        report: &InspectReport,
        name: &str,
        task_id: &str,
        plan: Option<(&str, &InstancePlanInput)>,
        mut result: Value,
    ) -> Result<Value> {
        let provider = report.provider.ok_or_else(|| {
            CoreError::new(
                "FRAMEWORK_UNRECOGNIZED",
                "This directory is not a recognized framework project",
                422,
            )
        })?;
        let framework = serde_json::to_value(provider)?;
        let framework = framework.as_str().ok_or_else(CoreError::internal)?;
        let path = report
            .project_path
            .to_str()
            .ok_or_else(|| CoreError::invalid("Project path must be Unicode"))?;
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        ensure_work_active(&mut transaction, task_id).await?;
        let current = sqlx::query(
            "SELECT instance_id, forgotten FROM instance_details WHERE canonical_key=?",
        )
        .bind(&report.identity)
        .fetch_optional(&mut *transaction)
        .await?;
        let mut config = InstanceConfiguration::default();
        if plan.is_some_and(|(_, request)| request.managed_launch.is_some()) {
            config.database.mode = "managed".into();
        }
        let config = serde_json::to_string(&config)?;
        let inspection = serde_json::to_string(report)?;
        let id = if let Some(row) = current {
            if row.try_get::<i64, _>("forgotten")? == 0 {
                return Err(instance_exists());
            }
            let id: String = row.try_get("instance_id")?;
            sqlx::query("UPDATE instances SET name=?, framework=?, project_path=?, desired_state='stopped',observed_state='stopped' WHERE id=?")
                .bind(name).bind(framework).bind(path).bind(&id).execute(&mut *transaction).await?;
            sqlx::query("UPDATE instance_details SET inspection=?, configuration=?, forgotten=0,revision=0,restart_at=NULL,updated_at=? WHERE instance_id=?")
                .bind(&inspection).bind(&config).bind(now()).bind(&id).execute(&mut *transaction).await?;
            id
        } else {
            let registered: Option<String> = sqlx::query_scalar("SELECT id FROM instances WHERE project_path=? OR (? AND project_path=? COLLATE NOCASE)")
                .bind(path).bind(cfg!(windows)).bind(path).fetch_optional(&mut *transaction).await?;
            if registered.is_some() {
                return Err(instance_exists());
            }
            let id = identifier();
            sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES (?,?,?,?,'{}','stopped','stopped','unavailable',?)")
                .bind(&id).bind(name).bind(framework).bind(path).bind(now()).execute(&mut *transaction).await?;
            sqlx::query("INSERT INTO instance_details(instance_id,canonical_key,inspection,configuration,managed,updated_at) VALUES (?,?,?,?,?,?)")
                .bind(&id).bind(&report.identity).bind(&inspection).bind(&config).bind(plan.is_some()).bind(now()).execute(&mut *transaction).await?;
            id
        };
        if let Some((plan_id, request)) = plan {
            let bindings = [
                ("git", &request.git_runtime_id),
                ("node", &request.node_runtime_id),
                ("pnpm", &request.pnpm_runtime_id),
            ];
            let extra = request.managed_launch.iter().flat_map(|launch| {
                [
                    ("redis_windows", &launch.database_runtime_id),
                    ("browser", &launch.browser_runtime_id),
                ]
            });
            for (provider, runtime_id) in bindings.into_iter().chain(extra) {
                sqlx::query(
                    "INSERT INTO runtime_bindings(scope,provider,runtime_id) VALUES (?,?,?)",
                )
                .bind(&id)
                .bind(provider)
                .bind(runtime_id)
                .execute(&mut *transaction)
                .await?;
            }
            sqlx::query("UPDATE instance_plans SET instance_id=? WHERE id=?")
                .bind(&id)
                .bind(plan_id)
                .execute(&mut *transaction)
                .await?;
        }
        record(
            &mut transaction,
            "local",
            "instance.imported",
            Some(&id),
            Some(task_id),
            json!({"framework":framework}),
        )
        .await?;
        if plan.is_some_and(|(_, request)| request.install_bridge) {
            let revision = bridge_configuration(&mut transaction, &id).await?.revision;
            let configuration = self.configure_bridge(
                &mut transaction,
                &id,
                json!({"revision":revision,"action":"install","confirmed":true,"advancedMonitoring":false}),
                "local",
            ).await?;
            result["bridgeConfiguration"] = configuration;
        }
        crate::protection::queue_one(&mut transaction, &id).await?;
        result["instanceId"] = json!(id);
        result["inspection"] = json!(report);
        sqlx::query("UPDATE tasks SET result=? WHERE id=?")
            .bind(result.to_string())
            .bind(task_id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(result)
    }

    async fn forget_instance(&self, work: &Work) -> Result<Value> {
        let id = work_instance_id(work)?;
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let row = detail(&mut transaction, id).await?;
        crate::instance_backup::migration::require_start_allowed(&mut transaction, id).await?;
        if matches!(
            row.try_get::<&str, _>("observed_state")?,
            "running" | "starting" | "stopping" | "backoff"
        ) {
            return Err(CoreError::conflict(
                "INSTANCE_ACTIVE",
                "Stop the instance before forgetting its registration",
            ));
        }
        ensure_no_runtime_lease(&mut transaction, id).await?;
        ensure_work_active(&mut transaction, &work.id).await?;
        sqlx::query("UPDATE instance_details SET forgotten=1,restart_at=NULL,updated_at=? WHERE instance_id=?").bind(now()).bind(id).execute(&mut *transaction).await?;
        sqlx::query("DELETE FROM runtime_bindings WHERE scope=?")
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        record(
            &mut transaction,
            &work.actor,
            "instance.forgotten",
            Some(id),
            Some(&work.id),
            json!({"filesRemoved":false}),
        )
        .await?;
        sqlx::query("UPDATE tasks SET result=? WHERE id=?")
            .bind(json!({"instanceId":id,"filesRemoved":false}).to_string())
            .bind(&work.id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(json!({"instanceId":id,"filesRemoved":false}))
    }
}

pub(crate) async fn ensure_no_runtime_lease(
    connection: &mut SqliteConnection,
    id: &str,
) -> Result<()> {
    let leased: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM runtime_leases WHERE instance_id=?)")
            .bind(id)
            .fetch_one(connection)
            .await?;
    if leased {
        return Err(CoreError::conflict(
            "OWNER_RECONCILIATION_REQUIRED",
            "Confirm the previous process tree has stopped before changing this instance",
        ));
    }
    Ok(())
}

pub(crate) async fn ensure_work_active(connection: &mut SqliteConnection, id: &str) -> Result<()> {
    let state: String = sqlx::query_scalar("SELECT state FROM tasks WHERE id=?")
        .bind(id)
        .fetch_one(connection)
        .await?;
    if state != "running" {
        return Err(cancelled());
    }
    Ok(())
}

pub(crate) fn work_instance_id(work: &Work) -> Result<&str> {
    work.spec["instanceId"]
        .as_str()
        .filter(|id| valid_id(id))
        .ok_or_else(CoreError::internal)
}

pub(crate) fn cancelled() -> CoreError {
    CoreError::conflict(
        "INSTANCE_TASK_CANCELLED",
        "This instance action no longer owns its task",
    )
}

fn instance_exists() -> CoreError {
    CoreError::conflict(
        "INSTANCE_EXISTS",
        "This project directory is already registered",
    )
}

fn check_inspection_size(report: &InspectReport) -> Result<()> {
    if serde_json::to_vec(report)?.len() > 131072 {
        return Err(CoreError::new(
            "INSPECTION_SIZE_LIMIT",
            "Project inspection exceeds the supported bounded response; reduce metadata scope before importing",
            422,
        ));
    }
    Ok(())
}

fn restricted_component(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let stem = name.split('.').next().unwrap_or_default();
    name.starts_with('.')
        || matches!(
            name.as_str(),
            "node_modules"
                | "data"
                | "config"
                | "logs"
                | "state"
                | "runtimes"
                | "databases"
                | "backups"
                | "cache"
        )
        || [".pem", ".pfx", ".p12", ".key"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
        || [
            "password",
            "token",
            "secret",
            "credential",
            "cookie",
            "account",
        ]
        .iter()
        .any(|word| stem.contains(word))
}

fn validate_file_request(request: &FileInput, action: &str) -> Result<()> {
    require_confirmation(request.confirmed)?;
    if !(action == "list" && request.path == ".") {
        validate_relative(&request.path)?;
        if request.path.split('/').any(restricted_component) {
            return Err(CoreError::new(
                "PROJECT_FILE_RESTRICTED",
                "Metadata, dependencies, credentials and data are excluded from project file access",
                403,
            ));
        }
    }
    if action == "write" {
        let content = request
            .content
            .as_ref()
            .ok_or_else(|| CoreError::invalid("File content is required"))?;
        let sha = request
            .expected_sha256
            .as_deref()
            .ok_or_else(|| CoreError::invalid("The previous file SHA-256 is required"))?;
        if content.len() as u64 > FILE_BYTES
            || content.contains('\0')
            || sha.len() != 64
            || !sha
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(CoreError::invalid(
                "Use bounded UTF-8 text and a lowercase SHA-256",
            ));
        }
    } else if request.content.is_some() || request.expected_sha256.is_some() {
        return Err(CoreError::invalid(
            "The selected file operation is read-only",
        ));
    }
    Ok(())
}

#[cfg(all(test, windows))]
#[test]
fn picker_paths_match_only_the_default_portable_parent() {
    let root = Path::new(r"\\?\C:\月见 portable\data");
    assert!(uses_default_project_parent(
        root,
        Path::new(r"C:\月见 portable\data\instances\bot")
    ));
    assert!(!uses_default_project_parent(
        root,
        Path::new(r"C:\月见 portable\data\other\bot")
    ));
    assert!(!uses_default_project_parent(
        root,
        Path::new(r"C:\月见 portable\data\instances\sub\bot")
    ));
}
