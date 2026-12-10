use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    automatic: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    id: String,
    action: String,
    confirmed: bool,
}

impl Engine {
    pub(crate) async fn protection_status(&self, query: &str) -> Result<Value> {
        let (after, limit) = crate::model::page_query(query)?;
        let mut tx = self.pool().begin().await?;
        let (automatic,configured):(bool,bool)=sqlx::query_as("SELECT automatic,EXISTS(SELECT 1 FROM market_sources WHERE id='maintainer' AND enabled=1) FROM plugin_protection_settings").fetch_one(&mut *tx).await?;
        let rows=sqlx::query("SELECT f.rowid AS pos,f.*,r.advisory,r.plugin,r.withdrawn,i.name AS instance_name FROM plugin_security_findings f JOIN plugin_security_rules r USING(domain,advisory_id) LEFT JOIN instances i ON i.id=f.instance_id WHERE f.rowid>? ORDER BY f.rowid LIMIT ?")
            .bind(after).bind(limit+1).fetch_all(&mut *tx).await?;
        let mut items = Vec::new();
        let mut cursor = after;
        let has_more = rows.len() > limit as usize;
        for row in rows.into_iter().take(limit as usize) {
            let advisory: Advisory = serde_json::from_str(row.get("advisory"))?;
            let plugin: RegistryPlugin = serde_json::from_str(row.get("plugin"))?;
            cursor = row.get("pos");
            items.push(json!({"id":row.get::<String,_>("id"),"advisoryId":advisory.id,"registryId":row.get::<String,_>("domain"),"pluginName":plugin.name,
                "instanceId":row.get::<Option<String>,_>("instance_id"),"instanceName":row.get::<Option<String>,_>("instance_name"),
                "path":row.get::<String,_>("path"),"version":row.get::<String,_>("version"),"state":row.get::<String,_>("state"),"reason":advisory.reason,
                "evidence":advisory.evidence,"acknowledged":row.get::<bool,_>("acknowledged"),"withdrawn":row.get::<bool,_>("withdrawn"),"updatedAt":row.get::<i64,_>("updated_at")}));
        }
        tx.commit().await?;
        Ok(
            json!({"automatic":automatic,"registryConfigured":configured,"items":items,"cursor":cursor,"hasMore":has_more}),
        )
    }

    pub(crate) async fn protection_write(
        &self,
        tx: &mut Transaction<'_, Sqlite>,
        method: &str,
        parts: &[&str],
        body: Value,
    ) -> Result<Value> {
        if method == "PUT" && parts.is_empty() {
            let settings: Settings = input(body)?;
            sqlx::query("UPDATE plugin_protection_settings SET automatic=?")
                .bind(settings.automatic)
                .execute(&mut **tx)
                .await?;
            if settings.automatic {
                sqlx::query(QUEUE_ALL).execute(&mut **tx).await?;
            }
            crate::record(
                tx,
                "local",
                "plugin.protectionChanged",
                None,
                None,
                json!({}),
            )
            .await?;
            return Ok(json!({"automatic":settings.automatic}));
        }
        if method != "POST" || parts != ["action"] {
            return Err(CoreError::not_found());
        }
        let action: Action = input(body)?;
        crate::instances::require_confirmation(action.confirmed)?;
        let row=sqlx::query("SELECT f.instance_id,f.state,f.path,r.withdrawn FROM plugin_security_findings f JOIN plugin_security_rules r USING(domain,advisory_id) WHERE f.id=?")
            .bind(&action.id).fetch_optional(&mut **tx).await?.ok_or_else(CoreError::not_found)?;
        let instance: Option<String> = row.get("instance_id");
        let state: &str = row.get("state");
        let mut task = None;
        if action.action == "acknowledge" {
            sqlx::query("UPDATE plugin_security_findings SET acknowledged=1 WHERE id=?")
                .bind(&action.id)
                .execute(&mut **tx)
                .await?;
        } else {
            let invalid = || {
                CoreError::conflict(
                    "PROTECTION_ACTION_UNAVAILABLE",
                    "Refresh the finding and review the available action",
                )
            };
            let id = instance.as_deref().ok_or_else(invalid)?;
            if !row.get::<&str, _>("path").starts_with("plugins/") {
                return Err(invalid());
            }
            match action.action.as_str() {
                "restore" if state == "quarantined" && row.get::<bool, _>("withdrawn") => {
                    crate::config_files::ensure_project_idle(tx, id, "").await?;
                    task = Some(
                        create_work(
                            tx,
                            "instance.protection",
                            &format!("instance:{id}"),
                            &json!({"instanceId":id,"restore":action.id}),
                            "local",
                            1,
                            None,
                        )
                        .await?,
                    );
                }
                "quarantine" | "stop_and_quarantine"
                    if !row.get::<bool, _>("withdrawn")
                        && matches!(state, "detected" | "waiting_for_stop" | "manual_review") =>
                {
                    if action.action == "stop_and_quarantine" {
                        if state != "waiting_for_stop" {
                            return Err(invalid());
                        }
                        let stopped = self
                            .mutate_instance(
                                tx,
                                "POST",
                                &["instances", id, "stop"],
                                json!({"confirmed":true}),
                                "local",
                            )
                            .await?;
                        task = stopped["taskId"].as_str().map(str::to_owned);
                    } else {
                        crate::config_files::ensure_project_idle(tx, id, "").await?;
                        task = Some(
                            create_work(
                                tx,
                                "instance.protection",
                                &format!("instance:{id}"),
                                &json!({"instanceId":id}),
                                "local",
                                1,
                                None,
                            )
                            .await?,
                        );
                    }
                    sqlx::query("UPDATE plugin_security_findings SET requested=1 WHERE id=?")
                        .bind(&action.id)
                        .execute(&mut **tx)
                        .await?;
                    queue_one(tx, id).await?;
                }
                _ => return Err(invalid()),
            }
            sqlx::query("UPDATE plugin_security_findings SET acknowledged=1 WHERE id=?")
                .bind(&action.id)
                .execute(&mut **tx)
                .await?;
        }
        crate::record(
            tx,
            "local",
            "plugin.protectionChanged",
            instance.as_deref(),
            task.as_deref(),
            json!({}),
        )
        .await?;
        Ok(json!({"id":action.id,"taskId":task}))
    }
}
