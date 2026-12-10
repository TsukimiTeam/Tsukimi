use serde_json::{Value, json};
use sqlx::{Row, SqliteConnection, sqlite::SqliteRow};

use crate::{CoreError, Engine, Result, Settings, model::page_query, settings};

impl Engine {
    pub(crate) async fn read(&self, parts: &[&str], query: &str, actor: &str) -> Result<Value> {
        if parts.starts_with(&["plugins", "market"]) {
            return self.market_read(&parts[2..], query, actor).await;
        }
        if crate::runtimes::is_runtime_route(parts) {
            if actor == "viewer" {
                return Err(CoreError::forbidden());
            }
            let mut result = self.read_runtime(parts, query).await?;
            if actor != "local"
                && parts == ["network", "settings"]
                && let Some(manager) = result["manager"].as_object_mut()
            {
                manager.remove("githubInstallRelay");
            }
            return Ok(result);
        }
        if crate::instances::is_instance_route(parts) {
            return self.read_instance(parts, query).await;
        }
        if matches!(parts, ["plugins", "catalog"]) && query.is_empty() {
            return crate::project_operations::read_plugin_catalog();
        }
        let mut transaction = self.pool().begin().await?;
        let result = match parts {
            ["settings"] if query.is_empty() => {
                serde_json::to_value(settings(&mut transaction).await?)?
            }
            ["instances"] => {
                let (after, limit) = page_query(query)?;
                let global = settings(&mut transaction).await?;
                let mut rows = sqlx::query(
                    "SELECT *, EXISTS(SELECT 1 FROM instance_details WHERE instance_id=instances.id) AS private_project FROM instances WHERE position > ? AND NOT EXISTS (SELECT 1 FROM instance_details WHERE instance_id=instances.id AND forgotten=1) ORDER BY position LIMIT ?",
                )
                .bind(after)
                .bind(limit + 1)
                .fetch_all(&mut *transaction)
                .await?;
                let has_more = rows.len() > limit as usize;
                rows.truncate(limit as usize);
                let cursor = rows
                    .last()
                    .map(|row| row.get::<i64, _>("position"))
                    .unwrap_or(after);
                let items = rows
                    .iter()
                    .map(|row| instance_json(row, &global, actor))
                    .collect::<Result<Vec<_>>>()?;
                json!({"items": items, "cursor": cursor, "hasMore": has_more})
            }
            ["instances", id] if valid_id(id) && query.is_empty() => {
                let global = settings(&mut transaction).await?;
                let row = sqlx::query("SELECT *, EXISTS(SELECT 1 FROM instance_details WHERE instance_id=instances.id) AS private_project FROM instances WHERE id = ? AND NOT EXISTS (SELECT 1 FROM instance_details WHERE instance_id=instances.id AND forgotten=1)")
                    .bind(id)
                    .fetch_optional(&mut *transaction)
                    .await?
                    .ok_or_else(CoreError::not_found)?;
                instance_json(&row, &global, actor)?
            }
            ["tasks"] => {
                let (after, limit) = page_query(query)?;
                let mut rows =
                    sqlx::query("SELECT * FROM tasks WHERE position > ? AND (?='local' OR NOT (kind LIKE 'instance.%' OR kind='market.resolve' AND actor='local' OR kind='market.sync' AND resource!='market:community')) ORDER BY position LIMIT ?")
                        .bind(after)
                        .bind(actor)
                        .bind(limit + 1)
                        .fetch_all(&mut *transaction)
                        .await?;
                let has_more = rows.len() > limit as usize;
                rows.truncate(limit as usize);
                let cursor = rows
                    .last()
                    .map(|row| row.get::<i64, _>("position"))
                    .unwrap_or(after);
                let items = rows.iter().map(task_json).collect::<Result<Vec<_>>>()?;
                json!({"items": items, "cursor": cursor, "hasMore": has_more})
            }
            ["tasks", id] if valid_id(id) && query.is_empty() => {
                let task = task_by_id(&mut transaction, id).await?;
                authorize_task_read(&mut transaction, id, actor).await?;
                if task["kind"]
                    .as_str()
                    .is_some_and(|kind| kind.starts_with("instance."))
                {
                    crate::instances::authorize_local(actor)?;
                }
                task
            }
            ["events"] => {
                let (after, limit) = page_query(query)?;
                let latest: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(seq), 0) FROM events")
                    .fetch_one(&mut *transaction)
                    .await?;
                if after > latest {
                    return Err(CoreError::conflict(
                        "RESYNC_REQUIRED",
                        "The event cursor is ahead of this host",
                    ));
                }
                let mut rows =
                    sqlx::query("SELECT events.*, events.event_type='plugin.protectionChanged' OR EXISTS(SELECT 1 FROM tasks WHERE tasks.id=events.task_id AND (tasks.kind LIKE 'instance.%' OR tasks.kind='market.resolve' AND tasks.actor='local' OR tasks.kind='market.sync' AND tasks.resource!='market:community')) OR EXISTS(SELECT 1 FROM instance_details WHERE instance_details.instance_id=events.instance_id) AS local_only FROM events WHERE seq > ? ORDER BY seq LIMIT ?")
                        .bind(after)
                        .bind(limit + 1)
                        .fetch_all(&mut *transaction)
                        .await?;
                let has_more = rows.len() > limit as usize;
                rows.truncate(limit as usize);
                let cursor = rows
                    .last()
                    .map(|row| row.get::<i64, _>("seq"))
                    .unwrap_or(after);
                let mut items = Vec::with_capacity(rows.len());
                for row in rows {
                    if actor != "local" && row.try_get::<bool, _>("local_only")? {
                        continue;
                    }
                    let event_type: String = row.try_get("event_type")?;
                    if actor == "viewer"
                        && !event_type.starts_with("instance.")
                        && !event_type.starts_with("task.")
                    {
                        continue;
                    }
                    items.push(json!({
                        "seq": row.try_get::<i64, _>("seq")?,
                        "timestamp": row.try_get::<i64, _>("timestamp")?,
                        "type": event_type,
                        "hostId": "local",
                        "instanceId": row.try_get::<Option<String>, _>("instance_id")?,
                        "taskId": row.try_get::<Option<String>, _>("task_id")?,
                        "data": serde_json::from_str::<Value>(&row.try_get::<String, _>("data")?)?
                    }));
                }
                json!({"items": items, "cursor": cursor, "hasMore": has_more})
            }
            ["snapshot"] if query.is_empty() => {
                let cursor: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(seq), 0) FROM events")
                    .fetch_one(&mut *transaction)
                    .await?;
                let global = settings(&mut transaction).await?;
                let instances = sqlx::query("SELECT *, EXISTS(SELECT 1 FROM instance_details WHERE instance_id=instances.id) AS private_project FROM instances WHERE NOT EXISTS (SELECT 1 FROM instance_details WHERE instance_id=instances.id AND forgotten=1) ORDER BY position LIMIT 1001")
                    .fetch_all(&mut *transaction)
                    .await?;
                let tasks = sqlx::query("SELECT * FROM tasks WHERE ?='local' OR NOT (kind LIKE 'instance.%' OR kind='market.resolve' AND actor='local' OR kind='market.sync' AND resource!='market:community') ORDER BY position LIMIT 1001")
                    .bind(actor)
                    .fetch_all(&mut *transaction)
                    .await?;
                if instances.len() > 1000 || tasks.len() > 1000 {
                    return Err(CoreError::new(
                        "SNAPSHOT_LIMIT",
                        "The snapshot exceeds the initial implementation limit; use paginated resources",
                        409,
                    ));
                }
                let instances = instances
                    .iter()
                    .map(|row| instance_json(row, &global, actor))
                    .collect::<Result<Vec<_>>>()?;
                let tasks = tasks.iter().map(task_json).collect::<Result<Vec<_>>>()?;
                json!({
                    "cursor": cursor,
                    "settings": if actor == "viewer" {Value::Null} else {serde_json::to_value(global)?},
                    "instances": instances,
                    "tasks": tasks
                })
            }
            _ => return Err(CoreError::not_found()),
        };
        transaction.commit().await?;
        Ok(result)
    }
}

pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub(crate) fn instance_json(row: &SqliteRow, global: &Settings, actor: &str) -> Result<Value> {
    let overrides: Value = serde_json::from_str(&row.try_get::<String, _>("overrides")?)?;
    let effective = global.patched(&overrides, true)?;
    Ok(json!({
        "id": row.try_get::<String, _>("id")?,
        "index": row.try_get::<i64, _>("position")?,
        "name": row.try_get::<String, _>("name")?,
        "framework": row.try_get::<String, _>("framework")?,
        "projectPath": if actor != "local" && row.try_get::<bool, _>("private_project").unwrap_or(false) { String::new() } else { row.try_get::<String, _>("project_path")? },
        "overrides": if actor == "viewer" { json!({}) } else { overrides },
        "effectiveSettings": if actor == "viewer" { Value::Null } else { serde_json::to_value(effective)? },
        "desiredState": row.try_get::<String, _>("desired_state")?,
        "observedState": row.try_get::<String, _>("observed_state")?,
        "bridgeConnectivity": row.try_get::<String, _>("bridge_connectivity")?,
        "createdAt": row.try_get::<i64, _>("created_at")?
    }))
}

pub(crate) fn task_json(row: &SqliteRow) -> Result<Value> {
    let result = row.try_get::<Option<String>, _>("result")?;
    let error = row.try_get::<Option<String>, _>("error")?;
    let progress = row.try_get::<Option<String>, _>("progress")?;
    let progress = match progress {
        Some(encoded) => serde_json::from_str::<Value>(&encoded)?,
        None => json!({
            "completed": row.try_get::<i64, _>("completed")?,
            "total": row.try_get::<i64, _>("total")?,
            "unit": "blocks"
        }),
    };
    Ok(json!({
        "id": row.try_get::<String, _>("id")?,
        "index": row.try_get::<i64, _>("position")?,
        "kind": row.try_get::<String, _>("kind")?,
        "state": row.try_get::<String, _>("state")?,
        "attempt": row.try_get::<i64, _>("attempt")?,
        "retryOf": row.try_get::<Option<String>, _>("retry_of")?,
        "resource": row.try_get::<String, _>("resource")?,
        "progress": progress,
        "createdAt": row.try_get::<i64, _>("created_at")?,
        "updatedAt": row.try_get::<i64, _>("updated_at")?,
        "result": result.map(|encoded| serde_json::from_str::<Value>(&encoded)).transpose()?,
        "error": error.map(|encoded| serde_json::from_str::<Value>(&encoded)).transpose()?
    }))
}

pub(crate) async fn task_by_id(connection: &mut SqliteConnection, id: &str) -> Result<Value> {
    let row = sqlx::query("SELECT * FROM tasks WHERE id = ?")
        .bind(id)
        .fetch_optional(connection)
        .await?
        .ok_or_else(CoreError::not_found)?;
    task_json(&row)
}

pub(crate) async fn authorize_task_read(
    connection: &mut SqliteConnection,
    id: &str,
    actor: &str,
) -> Result<()> {
    if actor!="local" && sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM tasks WHERE id=? AND (kind LIKE 'instance.%' OR kind='market.resolve' AND actor='local' OR kind='market.sync' AND resource!='market:community'))").bind(id).fetch_one(connection).await? {return Err(CoreError::forbidden())}
    Ok(())
}
