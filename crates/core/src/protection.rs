//! Maintainer-signed negative decisions are persisted independently of the market cache.
use crate::{
    CoreError, Engine, Result,
    instances::{detail, input, open_registered, work_instance_id},
    now,
    tasks::Work,
    writes::create_work,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{Row, Sqlite, SqlitePool, Transaction};
use tsukimi_framework::{
    GitExecutable, ProjectRoot,
    plugins::{
        self,
        quarantine::{self, Ticket},
    },
};
use tsukimi_market::{Advisory, Coordinate, Registry, RegistryPlugin, coordinate, stable_id};
use tsukimi_runtime::CancellationToken;

mod api;
mod scan;

#[derive(Clone)]
struct Rule {
    domain: String,
    advisory: Advisory,
    plugin: RegistryPlugin,
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Target {
    coordinate: Option<Coordinate>,
    commit: Option<String>,
    sha256: Option<String>,
}
impl Target {
    fn version(&self) -> &str {
        self.sha256
            .as_deref()
            .or(self.commit.as_deref())
            .unwrap_or("")
    }
}

pub(crate) async fn accept_rules(
    tx: &mut Transaction<'_, Sqlite>,
    manifest: &Registry,
) -> Result<()> {
    for a in manifest.advisories.iter().flatten() {
        let plugin = manifest
            .plugins
            .iter()
            .find(|p| p.id == a.plugin)
            .ok_or_else(CoreError::internal)?;
        sqlx::query("INSERT INTO plugin_security_rules(domain,advisory_id,advisory,plugin) VALUES(?,?,?,?) ON CONFLICT(domain,advisory_id) DO UPDATE SET plugin=excluded.plugin")
            .bind(&manifest.registry_id).bind(&a.id).bind(serde_json::to_string(a)?).bind(serde_json::to_string(plugin)?).execute(&mut **tx).await?;
    }
    for w in manifest.withdrawals.iter().flatten() {
        let changed=sqlx::query("UPDATE plugin_security_rules SET withdrawn=1 WHERE domain=? AND advisory_id=? AND withdrawn=0")
            .bind(&manifest.registry_id).bind(&w.advisory).execute(&mut **tx).await?.rows_affected();
        if changed > 0 {
            sqlx::query("UPDATE plugin_security_findings SET acknowledged=0,requested=0,updated_at=? WHERE domain=? AND advisory_id=?")
                .bind(now()).bind(&manifest.registry_id).bind(&w.advisory).execute(&mut **tx).await?;
            crate::record(
                tx,
                "local",
                "plugin.protectionChanged",
                None,
                None,
                json!({}),
            )
            .await?;
        }
    }
    if manifest.advisories.as_ref().is_some_and(|v| !v.is_empty()) {
        sqlx::query(QUEUE_ALL).execute(&mut **tx).await?;
    }
    Ok(())
}

const QUEUE_ALL: &str = "INSERT OR IGNORE INTO plugin_security_pending SELECT instance_id FROM instance_details WHERE forgotten=0 AND (EXISTS(SELECT 1 FROM plugin_security_rules WHERE withdrawn=0) OR EXISTS(SELECT 1 FROM plugin_security_findings WHERE state IN ('moving','restoring')))";
pub(crate) async fn queue_all(pool: &SqlitePool) -> Result<()> {
    sqlx::query(QUEUE_ALL).execute(pool).await?;
    Ok(())
}
pub(crate) async fn queue_one(tx: &mut Transaction<'_, Sqlite>, id: &str) -> Result<()> {
    sqlx::query("INSERT OR IGNORE INTO plugin_security_pending SELECT ? WHERE EXISTS(SELECT 1 FROM plugin_security_rules WHERE withdrawn=0) OR EXISTS(SELECT 1 FROM plugin_security_findings WHERE instance_id=? AND state IN ('moving','restoring'))")
        .bind(id).bind(id).execute(&mut **tx).await?;
    Ok(())
}
pub(crate) async fn schedule(tx: &mut Transaction<'_, Sqlite>) -> Result<()> {
    let pending:Vec<String>=sqlx::query_scalar("SELECT p.instance_id FROM plugin_security_pending p JOIN instance_details d ON p.instance_id=d.instance_id WHERE d.forgotten=0 AND NOT EXISTS(SELECT 1 FROM tasks WHERE resource='instance:'||p.instance_id AND state IN ('pending','running','paused','cancel_requested')) LIMIT 8").fetch_all(&mut **tx).await?;
    for id in pending {
        create_work(
            tx,
            "instance.protection",
            &format!("instance:{id}"),
            &json!({"instanceId":id}),
            "local",
            1,
            None,
        )
        .await?;
        sqlx::query("DELETE FROM plugin_security_pending WHERE instance_id=?")
            .bind(id)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

impl Engine {
    pub(crate) async fn source_risk(
        &self,
        coordinate: &Coordinate,
        target: &Value,
    ) -> Result<Value> {
        let pin = target["commit"].as_str();
        let hash = target["sha256"].as_str();
        let identity: Option<(String, String)> = match pin {
            Some(pin) => sqlx::query_as("SELECT repository_id,owner_id FROM plugin_security_identity WHERE repository=? AND pin=?")
                .bind(&coordinate.repository).bind(pin).fetch_optional(self.pool()).await?,
            None => None,
        };
        let pair = identity
            .as_ref()
            .map(|(repository, owner)| (repository.as_str(), owner.as_str()));
        let mut state = if pin.is_some() || hash.is_some() {
            "no_match"
        } else {
            "unresolved"
        };
        let mut advisories = Vec::new();
        for rule in self.security_rules().await? {
            let confirmed = rule
                .advisory
                .matches(&rule.plugin, Some(coordinate), pin, hash, pair);
            let identity_required = pair.is_none()
                && rule
                    .advisory
                    .known_identity_target(&rule.plugin, coordinate)
                && rule.advisory.requires_identity(&rule.plugin, coordinate);
            if confirmed || identity_required {
                if confirmed {
                    state = "blocked";
                } else if state != "blocked" {
                    state = "identity_required";
                }
                advisories.push(json!({"id":rule.advisory.id,"registryId":rule.domain,"reason":rule.advisory.reason,"evidence":rule.advisory.evidence}));
            }
        }
        if advisories.is_empty() && self.registry_policy()?.is_none() {
            state = "not_configured";
        }
        Ok(json!({"state":state,"advisories":advisories}))
    }

    async fn security_rules(&self) -> Result<Vec<Rule>> {
        sqlx::query("SELECT domain,advisory,plugin FROM plugin_security_rules WHERE withdrawn=0 ORDER BY domain,advisory_id").fetch_all(self.pool()).await?
            .into_iter().map(|r| Ok(Rule {domain:r.try_get("domain")?,advisory:serde_json::from_str(r.try_get("advisory")?)?,plugin:serde_json::from_str(r.try_get("plugin")?)?})).collect()
    }

    // Only the official provider can bind a commit to stable platform IDs. Successful
    // evidence for this exact origin/pin remains usable for offline containment.
    async fn github_member(
        &self,
        coord: &Coordinate,
        pin: &str,
        cancel: &CancellationToken,
    ) -> Result<Option<(String, String)>> {
        let Some(slug) = coord.repository.strip_prefix("https://github.com/") else {
            return Ok(None);
        };
        if !tsukimi_market::hex_id(pin, 40) {
            return Ok(None);
        }
        if let Some(row)=sqlx::query("SELECT repository_id,owner_id FROM plugin_security_identity WHERE repository=? AND pin=?").bind(&coord.repository).bind(pin).fetch_optional(self.pool()).await? {
            return Ok(Some((row.try_get("repository_id")?,row.try_get("owner_id")?)));
        }
        let network = self.manager_network().await?;
        let get = async |url: String| -> Result<Option<Value>> {
            let reply = tokio::select! {_=cancel.cancelled()=>return Err(CoreError::new("CANCELLED","Risk check cancelled",409)), r=tsukimi_network::read_metadata_once(&network,&url,None,1,1024*1024)=>r};
            Ok(reply
                .ok()
                .and_then(|r| r.bytes)
                .and_then(|b| serde_json::from_slice(&b).ok()))
        };
        let base = format!("https://api.github.com/repos/{slug}");
        let Some(repo) = get(base.clone()).await? else {
            return Ok(None);
        };
        if repo["html_url"]
            .as_str()
            .and_then(tsukimi_market::repository)
            .as_ref()
            != Some(&coord.repository)
        {
            return Ok(None);
        }
        let (Some(repo_id), Some(owner_id)) = (repo["id"].as_u64(), repo["owner"]["id"].as_u64())
        else {
            return Ok(None);
        };
        if get(format!("{base}/commits/{pin}"))
            .await?
            .is_none_or(|c| c["sha"].as_str() != Some(pin))
        {
            return Ok(None);
        }
        let pair = (repo_id.to_string(), owner_id.to_string());
        sqlx::query("INSERT OR IGNORE INTO plugin_security_identity VALUES(?,?,?,?)")
            .bind(&coord.repository)
            .bind(pin)
            .bind(&pair.0)
            .bind(&pair.1)
            .execute(self.pool())
            .await?;
        Ok(Some(pair))
    }

    async fn matching_rules<'a>(
        &self,
        rules: &'a [Rule],
        target: &Target,
        cancel: &CancellationToken,
    ) -> Result<Vec<(&'a Rule, bool)>> {
        let mut hits = Vec::new();
        let mut identity = None;
        for rule in rules {
            let coord = target.coordinate.as_ref();
            if rule.advisory.matches(
                &rule.plugin,
                coord,
                target.commit.as_deref(),
                target.sha256.as_deref(),
                None,
            ) {
                hits.push((rule, true));
                continue;
            }
            if coord.is_some_and(|c| rule.advisory.requires_identity(&rule.plugin, c)) {
                let Some(github) = coord else {
                    continue;
                };
                if identity.is_none() {
                    identity = Some(match target.commit.as_deref() {
                        Some(pin) if github.repository.starts_with("https://github.com/") => {
                            self.github_member(github, pin, cancel).await?
                        }
                        _ => None,
                    });
                }
                if identity == Some(None) {
                    if rule.advisory.known_identity_target(&rule.plugin, github) {
                        hits.push((rule, false));
                    }
                    continue;
                }
            }
            let pair = identity
                .as_ref()
                .and_then(Option::as_ref)
                .map(|(repo, owner)| (repo.as_str(), owner.as_str()));
            if rule.advisory.matches(
                &rule.plugin,
                coord,
                target.commit.as_deref(),
                target.sha256.as_deref(),
                pair,
            ) {
                hits.push((rule, true));
            }
        }
        hits.sort_by_key(|(_, confirmed)| !confirmed);
        Ok(hits)
    }

    async fn finding_key(
        &self,
        rule: &Rule,
        instance: Option<&str>,
        path: &str,
        target: &Target,
    ) -> Result<(String, bool)> {
        let last: Option<(String, String, bool)> = sqlx::query_as("SELECT id,state,requested FROM plugin_security_findings WHERE domain=? AND advisory_id=? AND instance_id IS ? AND path=? AND version=? ORDER BY rowid DESC LIMIT 1")
            .bind(&rule.domain).bind(&rule.advisory.id).bind(instance).bind(path).bind(target.version()).fetch_optional(self.pool()).await?;
        match last {
            Some((id, state, _)) if matches!(state.as_str(), "quarantined" | "restored") => {
                Ok((stable_id(&id), false))
            }
            Some((id, _, requested)) => Ok((id, requested)),
            None => Ok((
                stable_id(&serde_json::to_string(&(
                    &rule.domain,
                    &rule.advisory.id,
                    instance,
                    path,
                    target.version(),
                ))?),
                false,
            )),
        }
    }

    async fn finding(
        &self,
        id: &str,
        rule: &Rule,
        instance: Option<&str>,
        path: &str,
        target: &Target,
        state: &str,
    ) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let mut tx = self.pool().begin().await?;
        let changed=sqlx::query("INSERT INTO plugin_security_findings(id,domain,advisory_id,instance_id,path,version,target,state,updated_at) VALUES(?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET state=excluded.state,acknowledged=0,updated_at=excluded.updated_at WHERE (plugin_security_findings.state!=excluded.state OR excluded.state='blocked') AND plugin_security_findings.state NOT IN ('moving','restoring','quarantined')")
            .bind(id).bind(&rule.domain).bind(&rule.advisory.id).bind(instance).bind(path).bind(target.version()).bind(serde_json::to_string(target)?).bind(state).bind(now()).execute(&mut *tx).await?.rows_affected();
        if changed > 0 {
            crate::record(
                &mut tx,
                "local",
                "plugin.protectionChanged",
                instance,
                None,
                json!({}),
            )
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn guard_target(
        &self,
        instance: Option<&str>,
        target: Target,
        cancel: &CancellationToken,
    ) -> Result<()> {
        let rules = self.security_rules().await?;
        if let Some((rule, confirmed)) = self
            .matching_rules(&rules, &target, cancel)
            .await?
            .into_iter()
            .next()
        {
            let path = target
                .coordinate
                .as_ref()
                .map(|c| c.repository.as_str())
                .unwrap_or("");
            let state = if confirmed {
                "blocked"
            } else {
                "identity_required"
            };
            let (id, _) = self.finding_key(rule, instance, path, &target).await?;
            self.finding(&id, rule, instance, path, &target, state)
                .await?;
            let mut error = if confirmed {
                CoreError::new(
                    "PLUGIN_MALICIOUS_BLOCKED",
                    "A signed malicious-plugin advisory blocks this target",
                    409,
                )
            } else {
                CoreError::new(
                    "PLUGIN_IDENTITY_REQUIRED",
                    "Verify the repository identity before loading this target",
                    409,
                )
            };
            error.detail = json!({"findingId":id,"advisoryId":rule.advisory.id});
            return Err(error);
        }
        Ok(())
    }
    pub(crate) async fn guard_git_plan(
        &self,
        id: &str,
        plan: &plugins::PluginPlan,
        cancel: &CancellationToken,
    ) -> Result<()> {
        if let Some(pin) = plan.load_commit() {
            let source = plan
                .load_repository()
                .and_then(|url| coordinate(url, false))
                .ok_or_else(|| {
                    CoreError::conflict(
                        "PLUGIN_SOURCE_UNKNOWN",
                        "The version to load has no verifiable source receipt",
                    )
                })?;
            self.guard_target(
                Some(id),
                Target {
                    coordinate: Some(source),
                    commit: Some(pin.into()),
                    sha256: None,
                },
                cancel,
            )
            .await?;
        }
        Ok(())
    }
    pub(crate) async fn guard_market_plan(
        &self,
        id: &str,
        plan: &crate::market_install::MarketExecution,
        cancel: &CancellationToken,
    ) -> Result<()> {
        if let Some(git) = &plan.git_plan {
            return self.guard_git_plan(id, git, cancel).await;
        }
        if let Some(js) = &plan.script_plan
            && let Some(hash) = js.load_hash()
        {
            self.guard_target(
                Some(id),
                Target {
                    coordinate: Some(plan.coordinate.clone()),
                    commit: js.load_commit().map(str::to_owned),
                    sha256: Some(hash.into()),
                },
                cancel,
            )
            .await?;
        }
        Ok(())
    }
    pub(crate) async fn guard_resolved(
        &self,
        instance: Option<&str>,
        coord: &Coordinate,
        target: &Value,
        cancel: &CancellationToken,
    ) -> Result<()> {
        self.guard_target(
            instance,
            Target {
                coordinate: Some(coord.clone()),
                commit: target["commit"].as_str().map(str::to_owned),
                sha256: target["sha256"].as_str().map(str::to_owned),
            },
            cancel,
        )
        .await
    }
    pub(crate) async fn guard_companions(
        &self,
        framework: &tsukimi_framework::FrameworkInfo,
        cancel: &CancellationToken,
    ) -> Result<()> {
        for plugin in &framework.required_plugins {
            self.guard_target(
                None,
                Target {
                    coordinate: coordinate(&plugin.repository, false),
                    commit: Some(plugin.commit.clone()),
                    sha256: None,
                },
                cancel,
            )
            .await?;
        }
        Ok(())
    }
}
