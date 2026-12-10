use std::path::Path;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Row, Sqlite, Transaction};

use crate::{
    CoreError, Engine, Result, current_request_id, hex, identifier,
    model::{InstanceInput, ProbeSpec},
    now,
    reads::{instance_json, task_by_id, valid_id},
    record, settings,
};

impl Engine {
    pub(crate) async fn mutate(
        &self,
        method: &str,
        path: &str,
        parts: &[&str],
        body: Value,
        actor: &str,
        key: &str,
    ) -> Result<Value> {
        let scope = format!("{method} {path}");
        let fingerprint = hex(&Sha256::digest(serde_json::to_vec(&body)?));
        let _protection = if parts.starts_with(&["plugins", "market", "protection"]) {
            Some(self.inner.protection_gate.write().await)
        } else {
            None
        };
        let _guard = self.inner.writer.lock().await;
        self.ensure_accepting()?;
        let mut transaction = self.pool().begin().await?;
        if let Some(row) = sqlx::query("SELECT fingerprint, response FROM idempotency WHERE actor = ? AND scope = ? AND key = ?")
            .bind(actor).bind(&scope).bind(key).fetch_optional(&mut *transaction).await?
        {
            if row.try_get::<String, _>("fingerprint")? != fingerprint {
                return Err(CoreError::conflict("IDEMPOTENCY_CONFLICT", "The idempotency key was already used with different input"));
            }
            return Ok(serde_json::from_str(&row.try_get::<String, _>("response")?)?);
        }
        let mut file_compensation = None;
        let mut terminal_input = None;
        let mut config_change = None;
        let mut response = if let ("POST", ["instances", id, "terminal", "input"]) = (method, parts)
        {
            let (response, pending) = self
                .prepare_terminal_input(&mut transaction, id, body, actor)
                .await?;
            terminal_input = Some(pending);
            response
        } else if let ("POST", ["instances", id, "files", "write"]) = (method, parts) {
            let (response, compensation) =
                self.write_project_file(&mut transaction, id, body).await?;
            file_compensation = Some(compensation);
            response
        } else if let (
            "POST",
            [
                "instances",
                id,
                "config",
                "files",
                action @ ("write" | "restore"),
            ],
        ) = (method, parts)
        {
            let (response, task, change) = self
                .queue_config_change(&mut transaction, id, action, body, actor)
                .await?;
            config_change = Some((task, change));
            response
        } else if let ("POST", ["instances", id, "config", "guoba", "save"]) = (method, parts) {
            let (task, input) = self
                .queue_guoba_save(&mut transaction, id, body, actor)
                .await?;
            let response = json!({"taskId":task});
            config_change = Some((task, crate::config_files::ConfigChange::Guoba(input)));
            response
        } else if crate::instances::is_instance_route(parts) {
            self.mutate_instance(&mut transaction, method, parts, body, actor)
                .await?
        } else if parts.starts_with(&["plugins", "market"]) {
            self.market_write(&mut transaction, method, &parts[2..], body, actor)
                .await?
        } else if crate::runtimes::is_runtime_route(parts) {
            self.mutate_runtime(&mut transaction, method, parts, body, actor)
                .await?
        } else {
            match (method, parts) {
                ("POST", ["migrations", "import"]) => {
                    self.queue_migration_import(&mut transaction, body, actor)
                        .await?
                }
                ("PUT", ["settings"]) => {
                    let current = settings(&mut transaction).await?;
                    let next = current.patched(&body, false)?;
                    let encoded = serde_json::to_string(&next)?;
                    sqlx::query("UPDATE settings SET revision = ?, value = ? WHERE singleton = 1")
                        .bind(next.revision)
                        .bind(encoded)
                        .execute(&mut *transaction)
                        .await?;
                    record(
                        &mut transaction,
                        actor,
                        "settings.updated",
                        None,
                        None,
                        json!({"revision": next.revision}),
                    )
                    .await?;
                    serde_json::to_value(next)?
                }
                ("POST", ["instances"]) => {
                    let input: InstanceInput = serde_json::from_value(body)
                        .map_err(|_| CoreError::invalid("Invalid instance registration"))?;
                    crate::isolation::require_execution(input.execution_mode)?;
                    if input.name.trim().is_empty()
                        || input.name.len() > 120
                        || input.framework.is_empty()
                        || input.framework.len() > 64
                        || input.project_path.is_empty()
                        || input.project_path.len() > 4096
                        || [input.name.as_str(), &input.framework, &input.project_path]
                            .iter()
                            .any(|value| value.chars().any(char::is_control))
                        || !Path::new(&input.project_path).is_absolute()
                    {
                        return Err(CoreError::invalid(
                            "Invalid instance name, framework or absolute project path",
                        ));
                    }
                    let global = settings(&mut transaction).await?;
                    global.patched(&input.overrides, true)?;
                    let duplicate: i64 =
                        sqlx::query_scalar("SELECT COUNT(*) FROM instances WHERE project_path = ?")
                            .bind(&input.project_path)
                            .fetch_one(&mut *transaction)
                            .await?;
                    if duplicate != 0 {
                        return Err(CoreError::conflict(
                            "INSTANCE_EXISTS",
                            "This project path is already registered",
                        ));
                    }
                    let id = identifier();
                    sqlx::query("INSERT INTO instances(id, name, framework, project_path, overrides, desired_state, observed_state, bridge_connectivity, created_at) VALUES (?, ?, ?, ?, ?, 'stopped', 'unknown', 'unavailable', ?)")
                    .bind(&id).bind(input.name).bind(input.framework).bind(input.project_path)
                    .bind(serde_json::to_string(&input.overrides)?).bind(now())
                    .execute(&mut *transaction).await?;
                    record(
                        &mut transaction,
                        actor,
                        "instance.registered",
                        Some(&id),
                        None,
                        json!({"id": id}),
                    )
                    .await?;
                    let row = sqlx::query("SELECT * FROM instances WHERE id = ?")
                        .bind(&id)
                        .fetch_one(&mut *transaction)
                        .await?;
                    instance_json(&row, &global, actor)?
                }
                ("POST", ["tasks", "probe"]) => {
                    let spec: ProbeSpec = serde_json::from_value(body)
                        .map_err(|_| CoreError::invalid("Invalid probe task parameters"))?;
                    spec.validate()?;
                    let id = create_task(&mut transaction, &spec, actor, 1, None).await?;
                    json!({"taskId": id})
                }
                ("POST", ["tasks", id, "cancel"]) if valid_id(id) => {
                    empty_body(&body)?;
                    crate::reads::authorize_task_read(&mut transaction, id, actor).await?;
                    let task = task_by_id(&mut transaction, id).await?;
                    if task["kind"]
                        .as_str()
                        .is_some_and(|kind| kind.starts_with("instance."))
                    {
                        crate::instances::authorize_local(actor)?;
                    }
                    let state = task["state"].as_str().ok_or_else(CoreError::internal)?;
                    if task["kind"] == "instance.guobaSave" && state == "running" {
                        return Err(CoreError::conflict(
                            "GUOBA_CALLBACK_ACTIVE",
                            "A dispatched plugin callback cannot be recalled; wait for its receipt and reload",
                        ));
                    }
                    if matches!(state, "pending" | "running" | "paused") {
                        if matches!(
                            task["kind"].as_str(),
                            Some("instance.start" | "instance.autoStart" | "instance.restart")
                        ) {
                            let encoded: String =
                                sqlx::query_scalar("SELECT spec FROM tasks WHERE id=?")
                                    .bind(id)
                                    .fetch_one(&mut *transaction)
                                    .await?;
                            let spec: Value = serde_json::from_str(&encoded)?;
                            let instance = spec["instanceId"]
                                .as_str()
                                .ok_or_else(CoreError::internal)?;
                            let generation: i64 = sqlx::query_scalar("UPDATE instance_details SET restart_at=NULL,operation_generation=operation_generation+1 WHERE instance_id=? RETURNING operation_generation")
                                .bind(instance).fetch_one(&mut *transaction).await?;
                            sqlx::query("UPDATE instances SET desired_state='stopped' WHERE id=?")
                                .bind(instance)
                                .execute(&mut *transaction)
                                .await?;
                            create_work(
                                &mut transaction,
                                "instance.stop",
                                &format!("instance:{instance}"),
                                &json!({"instanceId":instance,"intentGeneration":generation}),
                                actor,
                                1,
                                None,
                            )
                            .await?;
                        }
                        sqlx::query(
                            "UPDATE tasks SET state='cancel_requested', updated_at=? WHERE id=?",
                        )
                        .bind(now())
                        .bind(id)
                        .execute(&mut *transaction)
                        .await?;
                        record(
                            &mut transaction,
                            actor,
                            "task.cancel_requested",
                            None,
                            Some(id),
                            json!({"state":"cancel_requested"}),
                        )
                        .await?;
                    }
                    task_by_id(&mut transaction, id).await?
                }
                ("POST", ["tasks", id, "retry"]) if valid_id(id) => {
                    empty_body(&body)?;
                    crate::reads::authorize_task_read(&mut transaction, id, actor).await?;
                    let row = sqlx::query(
                        "SELECT state, attempt, spec, kind, resource FROM tasks WHERE id = ?",
                    )
                    .bind(id)
                    .fetch_optional(&mut *transaction)
                    .await?
                    .ok_or_else(CoreError::not_found)?;
                    let state: String = row.try_get("state")?;
                    if !matches!(state.as_str(), "failed" | "interrupted" | "cancelled") {
                        return Err(CoreError::conflict(
                            "INVALID_TASK_STATE",
                            "Only failed, cancelled or interrupted tasks can be retried",
                        ));
                    }
                    let kind: String = row.try_get("kind")?;
                    let spec: Value = serde_json::from_str(&row.try_get::<String, _>("spec")?)?;
                    let attempt = row
                        .try_get::<i64, _>("attempt")?
                        .checked_add(1)
                        .ok_or_else(CoreError::internal)?;
                    let next = if kind == "probe.sha256" {
                        let probe: ProbeSpec = serde_json::from_value(spec)?;
                        probe.validate()?;
                        create_task(&mut transaction, &probe, actor, attempt, Some(id)).await?
                    } else {
                        if kind.starts_with("instance.") {
                            crate::instances::authorize_local(actor)?;
                            if matches!(kind.as_str(), "instance.configEdit" | "instance.guobaSave")
                            {
                                return Err(CoreError::conflict(
                                    "CONFIG_REVIEW_REQUIRED",
                                    "Submit a fresh confirmed edit with the current file revision",
                                ));
                            }
                            if kind == "instance.sqliteRestore" {
                                return Err(CoreError::conflict(
                                    "SQLITE_RESTORE_REVIEW_REQUIRED",
                                    "Inspect the target and review a fresh restore before submitting it again",
                                ));
                            }
                            if kind == "instance.snapshotRestore" {
                                return Err(CoreError::conflict(
                                    "INSTANCE_SNAPSHOT_REVIEW_REQUIRED",
                                    "Review the snapshot and any committed restore result before submitting a new restore",
                                ));
                            }
                            if matches!(
                                kind.as_str(),
                                crate::instance_backup::migration::EXPORT
                                    | crate::instance_backup::migration::IMPORT
                            ) {
                                return Err(CoreError::conflict(
                                    "INSTANCE_MIGRATION_REVIEW_REQUIRED",
                                    "Review the ticket and any committed outcome before requesting a new migration task",
                                ));
                            }
                            if matches!(
                                kind.as_str(),
                                "instance.autoStart"
                                    | "instance.start"
                                    | "instance.stop"
                                    | "instance.restart"
                                    | "instance.forget"
                                    | "instance.scheduledRestart"
                                    | "instance.scheduledSqliteBackup"
                            ) {
                                return Err(CoreError::conflict(
                                    "STALE_INSTANCE_ACTION",
                                    "Lifecycle task intents cannot be replayed; request a fresh action after reading current process state",
                                ));
                            }
                        } else {
                            self.authorize_runtime_work(&mut transaction, &kind, &spec, actor)
                                .await?;
                        }
                        create_work(
                            &mut transaction,
                            &kind,
                            &row.try_get::<String, _>("resource")?,
                            &spec,
                            actor,
                            attempt,
                            Some(id),
                        )
                        .await?
                    };
                    json!({"taskId": next})
                }
                _ => return Err(CoreError::not_found()),
            }
        };
        sqlx::query("INSERT INTO idempotency(actor, scope, key, fingerprint, response, created_at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(actor).bind(&scope).bind(key).bind(fingerprint).bind(serde_json::to_string(&response)?).bind(now())
            .execute(&mut *transaction).await?;
        transaction.commit().await?;
        if let Some((task, change)) = config_change {
            self.inner.config_queue.lock().await.insert(task, change);
        }
        if let ("PUT", ["instances", id, "bridge"]) = (method, parts)
            && response["enabled"] == false
            && let Some(bridge) = &self.inner.bridge
            && let Some(status) = bridge.status(id)
        {
            bridge.revoke(id, &status.session_id);
        }
        if let Some(compensation) = file_compensation.as_mut() {
            compensation.commit();
        }
        if let Some(pending) = terminal_input {
            match self
                .complete_terminal_input(pending, actor, &scope, key)
                .await
            {
                Ok(receipt) => response = receipt,
                Err(error) => tracing::error!(
                    code = error.code,
                    "Terminal input delivery receipt remains unknown; input will not be replayed"
                ),
            }
        }
        self.inner.wake.notify_one();
        Ok(response)
    }
}

fn empty_body(body: &Value) -> Result<()> {
    if body.as_object().is_none_or(|object| !object.is_empty()) {
        return Err(CoreError::invalid(
            "This operation requires an empty object",
        ));
    }
    Ok(())
}

async fn create_task(
    transaction: &mut Transaction<'_, Sqlite>,
    spec: &ProbeSpec,
    actor: &str,
    attempt: i64,
    retry_of: Option<&str>,
) -> Result<String> {
    create_work(
        transaction,
        "probe.sha256",
        &spec.resource,
        &serde_json::to_value(spec)?,
        actor,
        attempt,
        retry_of,
    )
    .await
}

pub(crate) async fn create_work(
    transaction: &mut Transaction<'_, Sqlite>,
    kind: &str,
    resource: &str,
    spec: &Value,
    actor: &str,
    attempt: i64,
    retry_of: Option<&str>,
) -> Result<String> {
    let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tasks WHERE state IN ('pending', 'running', 'paused', 'cancel_requested')")
        .fetch_one(&mut **transaction).await?;
    if queued >= 128 {
        return Err(CoreError::new(
            "TASK_QUEUE_FULL",
            "The task queue is full",
            429,
        ));
    }
    let id = identifier();
    let timestamp = now();
    sqlx::query("INSERT INTO tasks(id, kind, state, attempt, retry_of, resource, actor, spec, completed, total, created_at, updated_at, origin_request_id, progress) VALUES (?, ?, 'pending', ?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?)")
        .bind(&id).bind(kind).bind(attempt).bind(retry_of).bind(resource).bind(actor)
        .bind(serde_json::to_string(spec)?).bind(spec.get("blocks").and_then(Value::as_i64).unwrap_or(1)).bind(timestamp).bind(timestamp)
        .bind(current_request_id())
        .bind((kind != "probe.sha256").then(|| json!({"completed":0,"total":1,"unit":"items","stage":"pending","bytes":0,"totalBytes":null,"speedBytesPerSecond":null,"etaSeconds":null}).to_string()))
        .execute(&mut **transaction).await?;
    record(
        transaction,
        actor,
        "task.pending",
        None,
        Some(&id),
        json!({"state":"pending", "attempt":attempt}),
    )
    .await?;
    Ok(id)
}
