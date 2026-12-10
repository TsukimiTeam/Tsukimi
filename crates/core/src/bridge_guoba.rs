use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sqlx::{Row, Sqlite, SqliteConnection, Transaction};

use crate::{
    CoreError, Engine, Result,
    bridge::{GuobaMethod, guoba_offline},
    config_files::ensure_project_idle,
    instances::{
        blocking, detail, ensure_work_active, input, open_registered, require_confirmation,
        work_instance_id,
    },
    record,
    tasks::Work,
    writes::create_work,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GuobaGrant {
    plugin_id: String,
    sha256: String,
    allow_secrets: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GrantInput {
    plugin_id: String,
    sha256: String,
    confirmed: bool,
    allow_secrets: bool,
    confirmed_sensitive: bool,
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Selection {
    plugin_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Validation {
    plugin_id: String,
    changes: Map<String, Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Resolution {
    plugin_id: String,
    changes: Map<String, Value>,
    field: String,
    target: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct GuobaSave {
    plugin_id: String,
    changes: Map<String, Value>,
    revision: String,
    confirmed: bool,
    confirmed_sensitive: bool,
}

pub(crate) async fn grants(connection: &mut SqliteConnection, id: &str) -> Result<Vec<GuobaGrant>> {
    sqlx::query("SELECT plugin_id,sha256,allow_secrets FROM guoba_grants WHERE instance_id=? ORDER BY plugin_id LIMIT 16")
        .bind(id).fetch_all(connection).await?.into_iter().map(|row| Ok(GuobaGrant {
            plugin_id: row.try_get("plugin_id")?, sha256: row.try_get("sha256")?, allow_secrets: row.try_get("allow_secrets")?,
        })).collect()
}

impl Engine {
    pub(crate) async fn guoba_grants(&self, id: &str) -> Result<Value> {
        let mut connection = self.pool().acquire().await?;
        detail(&mut connection, id).await?;
        Ok(json!({"items":grants(&mut connection, id).await?}))
    }

    pub(crate) async fn configure_guoba_grant(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &str,
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        let request: GrantInput = input(body)?;
        require_confirmation(request.confirmed)?;
        validate_plugin(&request.plugin_id)?;
        validate_hex(&request.sha256)?;
        if request.allow_secrets && (!request.confirmed_sensitive || !request.enabled) {
            return Err(CoreError::new(
                "GUOBA_UNAUTHORIZED",
                "Sensitive writes require a separate exact-plugin grant",
                403,
            ));
        }
        ensure_project_idle(transaction, id, "").await?;
        let row = detail(transaction, id).await?;
        if request.enabled {
            let (plugin, expected) = (request.plugin_id.clone(), request.sha256.clone());
            blocking(move || {
                let project = open_registered(&row)?;
                let root = project.subdirectory(&format!("plugins/{plugin}"))?;
                let file = root.read("guoba.support.js", 256 * 1024)?;
                if file.sha256 != expected || file.content.is_empty() {
                    return Err(CoreError::conflict(
                        "GUOBA_SOURCE_CHANGED",
                        "The support module does not match the approved bytes",
                    ));
                }
                Ok(())
            })
            .await?;
            let existing = grants(transaction, id).await?;
            if existing.len() >= 16
                && !existing
                    .iter()
                    .any(|grant| grant.plugin_id.eq_ignore_ascii_case(&request.plugin_id))
            {
                return Err(CoreError::conflict(
                    "GUOBA_LIMIT",
                    "At most sixteen support modules can be authorized per instance",
                ));
            }
            sqlx::query("INSERT INTO guoba_grants(instance_id,plugin_id,sha256,allow_secrets) VALUES(?,?,?,?) ON CONFLICT(instance_id,plugin_id) DO UPDATE SET plugin_id=excluded.plugin_id,sha256=excluded.sha256,allow_secrets=excluded.allow_secrets")
                .bind(id).bind(&request.plugin_id).bind(&request.sha256).bind(request.allow_secrets).execute(&mut **transaction).await?;
        } else {
            let changed = sqlx::query(
                "DELETE FROM guoba_grants WHERE instance_id=? AND plugin_id=? AND sha256=?",
            )
            .bind(id)
            .bind(&request.plugin_id)
            .bind(&request.sha256)
            .execute(&mut **transaction)
            .await?
            .rows_affected();
            if changed == 0 {
                return Err(CoreError::conflict(
                    "GUOBA_SOURCE_CHANGED",
                    "Reload the exact grant before revoking it",
                ));
            }
        }
        let receipt = json!({"pluginId":request.plugin_id,"sha256":request.sha256,"enabled":request.enabled,"allowSecrets":request.allow_secrets});
        record(
            transaction,
            actor,
            "instance.guobaGrant",
            Some(id),
            None,
            receipt.clone(),
        )
        .await?;
        Ok(receipt)
    }

    pub(crate) async fn request_guoba(&self, id: &str, action: &str, body: Value) -> Result<Value> {
        let (method, plugin_id, params) = match action {
            "schema" | "read" => {
                let request: Selection = input(body)?;
                (
                    if action == "schema" {
                        GuobaMethod::Schema
                    } else {
                        GuobaMethod::Read
                    },
                    request.plugin_id,
                    json!({}),
                )
            }
            "validate" => {
                let request: Validation = input(body)?;
                validate_changes(&request.changes)?;
                (
                    GuobaMethod::Validate,
                    request.plugin_id,
                    json!({"changes":request.changes}),
                )
            }
            "resolve" => {
                let request: Resolution = input(body)?;
                validate_changes(&request.changes)?;
                if !field_id(&request.field)
                    || !matches!(
                        request.target.as_str(),
                        "options" | "visible" | "required" | "validator"
                    )
                {
                    return Err(CoreError::invalid(
                        "Specify a declared field and supported resolution target",
                    ));
                }
                (
                    GuobaMethod::Resolve,
                    request.plugin_id,
                    json!({"changes":request.changes,"field":request.field,"target":request.target}),
                )
            }
            _ => return Err(CoreError::not_found()),
        };
        let mut connection = self.pool().acquire().await?;
        let (session, grant) = selection(&mut connection, id, &plugin_id).await?;
        drop(connection);
        self.inner
            .bridge
            .as_ref()
            .ok_or_else(guoba_offline)?
            .guoba(id, &session, method, plugin_id, grant.sha256, params)
            .await
    }

    pub(crate) async fn queue_guoba_save(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &str,
        body: Value,
        actor: &str,
    ) -> Result<(String, GuobaSave)> {
        let save: GuobaSave = input(body)?;
        require_confirmation(save.confirmed)?;
        validate_hex(&save.revision)?;
        validate_changes(&save.changes)?;
        if save.changes.is_empty() {
            return Err(CoreError::invalid("Specify at least one changed field"));
        }
        let (session, grant) = selection(transaction, id, &save.plugin_id).await?;
        if save.confirmed_sensitive && !grant.allow_secrets {
            return Err(CoreError::new(
                "GUOBA_UNAUTHORIZED",
                "Sensitive writes require an exact-plugin grant",
                403,
            ));
        }
        let status = self
            .inner
            .bridge
            .as_ref()
            .and_then(|bridge| bridge.status(id))
            .filter(|status| status.session_id == session && status.fresh)
            .ok_or_else(guoba_offline)?;
        if !status
            .capabilities
            .iter()
            .any(|value| value == "guoba.config")
        {
            return Err(CoreError::new(
                "GUOBA_UNSUPPORTED",
                "The current Bridge artifact or session does not offer configuration callbacks",
                422,
            ));
        }
        let occupied: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM tasks WHERE resource=? AND state IN ('pending','running','cancel_requested','paused'))")
            .bind(format!("instance:{id}")).fetch_one(&mut **transaction).await?;
        if occupied {
            return Err(CoreError::conflict(
                "INSTANCE_BUSY",
                "Wait for the active instance action before saving",
            ));
        }
        let task = create_work(
            transaction,
            "instance.guobaSave",
            &format!("instance:{id}"),
            &json!({"instanceId":id,"sessionId":session,"sourceSha256":grant.sha256}),
            actor,
            1,
            None,
        )
        .await?;
        Ok((task, save))
    }

    pub(crate) async fn save_guoba(&self, work: &Work, input: GuobaSave) -> Result<Value> {
        self.instance_stage(work, "calling_plugin_config").await?;
        let id = work_instance_id(work)?;
        let (session, grant) = {
            let _guard = self.inner.writer.lock().await;
            self.ensure_accepting()?;
            let mut connection = self.pool().acquire().await?;
            ensure_work_active(&mut connection, &work.id).await?;
            let (session, grant) = selection(&mut connection, id, &input.plugin_id).await?;
            if work.spec["sessionId"] != session
                || work.spec["sourceSha256"] != grant.sha256
                || (input.confirmed_sensitive && !grant.allow_secrets)
            {
                return Err(guoba_offline());
            }
            (session, grant)
        };
        let params = json!({"changes":input.changes,"revision":input.revision,"allowSecrets":input.confirmed_sensitive});
        let result = self
            .inner
            .bridge
            .as_ref()
            .ok_or_else(guoba_offline)?
            .guoba(
                id,
                &session,
                GuobaMethod::Save,
                input.plugin_id.clone(),
                grant.sha256,
                params,
            )
            .await?;
        if result != json!({"status":"saved","restart":"unknown"}) {
            return Err(CoreError::conflict(
                "GUOBA_SAVE_UNCERTAIN",
                "The plugin did not return a recognized save receipt; reload before trying again",
            ));
        }
        let checkpoint = async {
            let _guard = self.inner.writer.lock().await;
            let mut transaction = self.pool().begin().await?;
            let receipt = sqlx::query("UPDATE tasks SET result=? WHERE id=?")
                .bind(result.to_string())
                .bind(&work.id)
                .execute(&mut *transaction)
                .await?;
            if receipt.rows_affected() != 1 {
                return Err(CoreError::internal());
            }
            record(
                &mut transaction,
                &work.actor,
                "instance.guobaSaved",
                Some(id),
                Some(&work.id),
                json!({"pluginId":input.plugin_id,"sessionId":session}),
            )
            .await?;
            transaction.commit().await?;
            Ok::<(), CoreError>(())
        };
        checkpoint.await.map_err(|_| {
            CoreError::conflict(
                "GUOBA_SAVE_UNCERTAIN",
                "The plugin responded but the owner could not confirm its save receipt; reload before trying again",
            )
        })?;
        Ok(result)
    }
}

async fn selection(
    connection: &mut SqliteConnection,
    id: &str,
    plugin: &str,
) -> Result<(String, GuobaGrant)> {
    validate_plugin(plugin)?;
    let row = detail(connection, id).await?;
    if row.try_get::<&str, _>("observed_state")? != "running"
        || row.try_get::<&str, _>("desired_state")? != "running"
    {
        return Err(guoba_offline());
    }
    let session: String = sqlx::query_scalar("SELECT session_id FROM instance_processes WHERE instance_id=? AND ended_at IS NULL ORDER BY generation DESC LIMIT 1")
        .bind(id).fetch_optional(&mut *connection).await?.ok_or_else(guoba_offline)?;
    let grant = grants(connection, id)
        .await?
        .into_iter()
        .find(|grant| grant.plugin_id == plugin)
        .ok_or_else(|| {
            CoreError::new(
                "GUOBA_UNAUTHORIZED",
                "Review and authorize this exact support module with the instance stopped",
                403,
            )
        })?;
    Ok((session, grant))
}

fn validate_plugin(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 64
        || !value.as_bytes()[0].is_ascii_alphanumeric()
        || value.ends_with('.')
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
    {
        return Err(CoreError::invalid(
            "A single plugin directory identifier is required",
        ));
    }
    crate::instance_types::validate_relative(value)
}

fn validate_hex(value: &str) -> Result<()> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(CoreError::invalid(
            "Expected a 64-character lowercase digest or revision",
        ));
    }
    Ok(())
}

fn field_id(value: &str) -> bool {
    value.len() <= 128
        && value.split('.').count() <= 8
        && value.split('.').all(|segment| {
            !segment.is_empty()
                && !matches!(segment, "__proto__" | "constructor" | "prototype")
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
        })
}

fn validate_changes(changes: &Map<String, Value>) -> Result<()> {
    if changes.len() > 64 || !changes.keys().all(|field| field_id(field)) {
        return Err(CoreError::invalid(
            "Configuration changes must name only bounded declared field IDs",
        ));
    }
    Ok(())
}
