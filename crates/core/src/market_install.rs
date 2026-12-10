use crate::{
    CoreError, Engine, Result,
    instances::{require_confirmation, work_instance_id},
    market::TargetInput,
    now,
    tasks::Work,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::Row;
use std::collections::BTreeMap;
use tsukimi_framework::{
    FrameworkProvider, GitExecutable, ProjectRoot,
    plugins::{
        self, CatalogEntry, PluginAction, PluginPlan, PluginRequest,
        javascript::{self, ScriptPlan, ScriptSource},
    },
};
use tsukimi_market::{Coordinate, trust::Proof};
use tsukimi_runtime::{CancellationToken, Installed};

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct MarketChangeInput {
    pub market_id: String,
    #[serde(default)]
    pub source_id: Option<String>,
    pub action: PluginAction,
    pub version_kind: Option<String>,
    pub version: Option<String>,
    pub snapshot_id: Option<String>,
    pub directory: Option<String>,
    pub mirror: Option<String>,
    pub install_dependencies: bool,
    pub trusted_only: bool,
    pub confirmed: bool,
    pub confirmed_unknown_compatibility: bool,
}

impl MarketChangeInput {
    pub(crate) fn validate(&self) -> Result<()> {
        require_confirmation(self.confirmed)?;
        if !tsukimi_market::hex_id(&self.market_id, 64)
            || self
                .snapshot_id
                .as_deref()
                .is_some_and(|id| !tsukimi_market::hex_id(id, 32))
            || (self.action == PluginAction::Rollback) != self.snapshot_id.is_some()
            || self.directory.as_deref().is_some_and(|value| {
                value.is_empty()
                    || value.len() > 100
                    || !value
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
                    || value.starts_with('-')
            })
        {
            return Err(CoreError::invalid("Invalid market plugin change"));
        }
        if self.action.requires_git() {
            let target = TargetInput {
                id: self.market_id.clone(),
                source_id: self.source_id.clone(),
                version_kind: self.version_kind.clone().unwrap_or_else(|| "latest".into()),
                version: self.version.clone(),
                confirmed: true,
            };
            target.validate()?;
        } else if self.version.is_some() || self.version_kind.is_some() || self.source_id.is_some()
        {
            return Err(CoreError::invalid(
                "Lifecycle actions do not select a new upstream version",
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct MarketExecution {
    pub id: String,
    #[serde(default)]
    pub source_id: Option<String>,
    pub coordinate: Coordinate,
    pub git_plan: Option<PluginPlan>,
    pub entry: Option<CatalogEntry>,
    pub script_plan: Option<ScriptPlan>,
    pub target: Option<Value>,
    pub selection: Option<TargetInput>,
    pub mirror: Option<String>,
    pub install_dependencies: bool,
    pub trusted_only: bool,
    #[serde(default, alias = "scriptSourceRoute")]
    pub actual_source: Option<String>,
}

impl MarketExecution {
    pub(crate) fn review(&self) -> Value {
        let mut change = if let Some(plan) = &self.git_plan {
            serde_json::to_value(plan).unwrap_or(Value::Null)
        } else {
            serde_json::to_value(&self.script_plan).unwrap_or(Value::Null)
        };
        for name in [
            "projectIdentity",
            "pluginsIdentity",
            "previous",
            "restore",
            "staged",
        ] {
            if let Some(change) = change.as_object_mut() {
                change.remove(name);
            }
        }
        if self.git_plan.is_some() {
            change["repository"] = json!(format!("{}.git", self.coordinate.repository));
        }
        if let Some(source) = &self.actual_source {
            change["actualSource"] = json!(source);
        }
        json!({"sourceId":self.source_id,"marketId":self.id,"coordinate":self.coordinate,"type":if self.script_plan.is_some(){"javascript"}else{"git"},"change":change,"target":self.target,"mirror":self.mirror,"installDependencies":self.install_dependencies,"trustedOnly":self.trusted_only,"compatibility":"unknown","dependencyTrustInherited":false})
    }
}

fn failure(code: &str, message: &str) -> CoreError {
    CoreError::new(code, message, 422)
}

impl Engine {
    pub(crate) async fn add_managed_script_inventory(
        &self,
        instance: &str,
        project: &ProjectRoot,
        items: &mut Value,
    ) -> Result<()> {
        let rows = sqlx::query(
            "SELECT id,script,receipt FROM market_installations WHERE instance_id=? AND script IS NOT NULL",
        )
        .bind(instance)
        .fetch_all(self.pool())
        .await?;
        let items = items.as_array_mut().ok_or_else(CoreError::internal)?;
        for row in rows {
            let source: ScriptSource = serde_json::from_str(row.get("script"))?;
            let current = javascript::inspect(project, &source)?;
            let receipt: Value = serde_json::from_str(row.get("receipt"))?;
            if current["state"] == "uninstalled" {
                continue;
            }
            let path = current["path"].as_str().ok_or_else(CoreError::internal)?;
            items.retain(|item| item["path"] != path);
            items.push(json!({"id":source.plugin_id,"path":path,"kind":"script","state":current["state"],"managed":true,"loaderCandidate":current["state"]=="enabled","runtimeState":"not_observed","packageName":null,"version":null,"repository":source.url,"branch":null,"commit":receipt["commit"],"sha256":current["sha256"],"dirty":current["dirty"],"dependencies":[],"lifecycleScripts":[],"guobaSupportFile":null,"guobaSupportSha256":null,"snapshotId":receipt["snapshotId"],"issues":[]}));
        }
        Ok(())
    }
    pub(crate) async fn installed_market_entries(
        &self,
        instance: &str,
    ) -> Result<Vec<CatalogEntry>> {
        let rows = sqlx::query_scalar::<_, String>(
            "SELECT entry FROM market_installations WHERE instance_id=? AND entry IS NOT NULL",
        )
        .bind(instance)
        .fetch_all(self.pool())
        .await?;
        rows.iter()
            .map(|row| serde_json::from_str(row).map_err(Into::into))
            .collect()
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "A reviewed market plan binds its task, safe project, framework, request, tools and cancellation together"
    )]
    pub(crate) async fn plan_market_change(
        &self,
        work: &Work,
        project: &ProjectRoot,
        framework: FrameworkProvider,
        mut request: MarketChangeInput,
        mut git: Option<&mut GitExecutable>,
        runtimes: &BTreeMap<String, Installed>,
        cancel: CancellationToken,
    ) -> Result<MarketExecution> {
        request.validate()?;
        let instance = work_instance_id(work)?;
        let snapshot = request.snapshot_id.clone();
        let mut installations = sqlx::query("SELECT * FROM market_installations WHERE instance_id=? AND (id=? OR id IN (SELECT alias FROM market_aliases WHERE canonical_id=?))")
            .bind(instance).bind(&request.market_id).bind(&request.market_id).fetch_all(self.pool()).await?;
        // Old installations remain independently addressable after Registry identity merging.
        if installations
            .iter()
            .any(|row| row.get::<String, _>("id") == request.market_id)
        {
            installations.retain(|row| row.get::<String, _>("id") == request.market_id);
        }
        if installations.len() > 1 {
            return Err(CoreError::conflict(
                "PLUGIN_MULTIPLE_INSTALLATIONS",
                "Manage each existing installation by its original market ID before switching sources",
            ));
        }
        let installed = installations.pop();
        let installation_id = installed
            .as_ref()
            .map(|row| row.get::<String, _>("id"))
            .unwrap_or_else(|| request.market_id.clone());
        let item = if request.action.requires_git() {
            Some(
                self.market_read(&["items", &request.market_id], "", "local")
                    .await?,
            )
        } else {
            None
        };
        let coordinate: Coordinate = if request.source_id.is_some() && request.action.requires_git()
        {
            Self::selected_plugin_coordinate(
                item.as_ref().ok_or_else(CoreError::not_found)?,
                request.source_id.as_deref(),
            )?
        } else if let Some(row) = installed.as_ref() {
            serde_json::from_str(row.get("coordinate"))?
        } else {
            Self::selected_plugin_coordinate(item.as_ref().ok_or_else(CoreError::not_found)?, None)?
        };
        if request.source_id.is_none() {
            request.source_id = item
                .as_ref()
                .and_then(|item| item["pluginSources"].as_array())
                .and_then(|sources| {
                    sources.iter().find(|source| {
                        serde_json::from_value::<Coordinate>(source["coordinate"].clone())
                            .ok()
                            .as_ref()
                            == Some(&coordinate)
                    })
                })
                .and_then(|source| source["id"].as_str())
                .map(str::to_owned)
                .or_else(|| {
                    installed
                        .as_ref()
                        .and_then(|row| serde_json::from_str::<Value>(row.get("receipt")).ok())
                        .and_then(|receipt| receipt["sourceId"].as_str().map(str::to_owned))
                });
        }
        let mirror = if let Some(url) = request.mirror.as_ref() {
            if !request.action.requires_git() {
                return Err(CoreError::invalid(
                    "Mirrors are used only for Git installation or update",
                ));
            }
            let verified = self.reviewed_market_mirror(&coordinate, url).await?;
            git.as_deref_mut()
                .ok_or_else(CoreError::internal)?
                .select_reviewed_plugin_mirror(
                    format!("{}.git", coordinate.repository),
                    verified.clone(),
                )?;
            Some(verified)
        } else {
            None
        };
        if request.action.requires_git() && !request.confirmed_unknown_compatibility {
            return Err(failure(
                "PLUGIN_COMPATIBILITY_UNKNOWN",
                "Confirm the unknown framework/platform compatibility before a trial",
            ));
        }
        let mut target = None;
        if request.action.requires_git() {
            self.instance_stage(work, "resolving_market_target").await?;
            let resolved = self
                .resolve_market_target(
                    &TargetInput {
                        id: request.market_id.clone(),
                        source_id: request.source_id.clone(),
                        version_kind: request
                            .version_kind
                            .clone()
                            .unwrap_or_else(|| "latest".into()),
                        version: request.version.clone(),
                        confirmed: true,
                    },
                    &coordinate,
                    &self.manager_network().await?,
                    &cancel,
                )
                .await?;
            self.guard_resolved(Some(instance), &coordinate, &resolved, &cancel)
                .await?;
            if request.trusted_only && resolved["trust"]["state"] != "verified" {
                return Err(failure(
                    "PLUGIN_TARGET_NOT_TRUSTED",
                    "The exact selected target is not currently verified by a trusted maintainer Registry",
                ));
            }
            target = Some(resolved);
        }
        let name = item
            .as_ref()
            .and_then(|item| item["name"].as_str())
            .unwrap_or("Managed plugin");
        let mut plan = MarketExecution {
            id: installation_id.clone(),
            source_id: request.source_id.clone(),
            coordinate: coordinate.clone(),
            git_plan: None,
            entry: None,
            script_plan: None,
            actual_source: None,
            target: target.clone(),
            mirror,
            selection: target.as_ref().map(|_| TargetInput {
                id: request.market_id.clone(),
                source_id: request.source_id.clone(),
                version_kind: request
                    .version_kind
                    .clone()
                    .unwrap_or_else(|| "latest".into()),
                version: request.version.clone(),
                confirmed: true,
            }),
            install_dependencies: request.install_dependencies,
            trusted_only: request.trusted_only,
        };
        if coordinate.path.is_some() {
            let mut source: ScriptSource = match installed
                .as_ref()
                .and_then(|row| row.get::<Option<String>, _>("script"))
            {
                Some(record) => serde_json::from_str(&record)?,
                None => ScriptSource {
                    plugin_id: installation_id.clone(),
                    filename: coordinate
                        .path
                        .as_deref()
                        .and_then(|path| path.rsplit('/').next())
                        .ok_or_else(CoreError::not_found)?
                        .into(),
                    url: String::new(),
                    commit: None,
                    sha256: String::new(),
                },
            };
            let mut bytes = None;
            if let Some(target) = &target {
                source.commit = target["commit"].as_str().map(str::to_owned);
                source.url = coordinate
                    .file_url(source.commit.as_deref())
                    .ok_or_else(CoreError::not_found)?;
                source.sha256 = target["sha256"]
                    .as_str()
                    .ok_or_else(CoreError::internal)?
                    .into();
                let network = self.manager_network().await?;
                for attempt in 1..=3 {
                    let reply = tokio::select! {_=cancel.cancelled()=>return Err(failure("MARKET_CANCELLED","Download cancelled")),reply=tsukimi_network::read_install_once(&network,&source.url,attempt,javascript::MAX_JAVASCRIPT_BYTES)=>reply};
                    match reply {
                        Ok((reply, _)) => {
                            plan.actual_source = Some(reply.validators.url);
                            bytes = reply.bytes;
                            break;
                        }
                        Err(error) if error.retryable && attempt < 3 => continue,
                        Err(error) => return Err(error.into()),
                    }
                }
            }
            if cancel.is_cancelled() {
                return Err(failure("MARKET_CANCELLED", "Download cancelled"));
            }
            self.instance_stage(work, "preparing_javascript_checkpoint")
                .await?;
            let script_plan = javascript::plan(
                project,
                framework,
                source,
                request.action,
                request.snapshot_id,
                bytes.as_deref(),
            )?;
            if script_plan.action.requires_git() {
                let node = self
                    .resolve_managed(
                        runtimes
                            .get("node")
                            .ok_or_else(CoreError::internal)?
                            .clone(),
                        "node",
                        cancel.clone(),
                    )
                    .await?;
                javascript::check_staged_syntax(project, &script_plan, &node, &cancel).await?;
            }
            plan.script_plan = Some(script_plan);
        } else {
            let mut entry = installed
                .as_ref()
                .and_then(|row| row.get::<Option<String>, _>("entry"))
                .map(|encoded| serde_json::from_str::<CatalogEntry>(&encoded))
                .transpose()?
                .unwrap_or_else(|| CatalogEntry {
                    id: installation_id.clone(),
                    name: name.into(),
                    directory: request.directory.clone().unwrap_or_else(|| {
                        coordinate
                            .repository
                            .rsplit('/')
                            .next()
                            .unwrap_or("plugin")
                            .trim_end_matches(".git")
                            .to_owned()
                    }),
                    repository: format!("{}.git", coordinate.repository),
                    frameworks: vec![framework],
                    license: None,
                    versions: Vec::new(),
                    category: "market".into(),
                    checkout_available: true,
                    reason: Some("compatibility_unknown;no_redistribution_grant".into()),
                    reviewed_on: "user_confirmed_source".into(),
                    redistribution_allowed: false,
                });
            if target.is_some() {
                entry.repository = format!("{}.git", coordinate.repository);
            }
            if let Some(target) = &target {
                self.instance_stage(work, "fetching_exact_market_commit")
                    .await?;
                let pin = target["commit"].as_str().ok_or_else(CoreError::internal)?;
                let version = plugins::inspect_source(
                    project,
                    git.as_deref().ok_or_else(CoreError::internal)?,
                    &entry.repository,
                    pin,
                    &cancel,
                )
                .await?;
                if request.install_dependencies
                    && !version.dependencies.is_empty()
                    && version.lockfile_sha256.is_none()
                {
                    return Err(failure(
                        "DEPENDENCY_LOCK_REQUIRED",
                        "Plugin has dependencies but no frozen upstream pnpm lock; source-only installation or explicit dependency management is required",
                    ));
                }
                if !entry
                    .versions
                    .iter()
                    .any(|old| old.commit == version.commit)
                {
                    entry.versions.push(version)
                }
            }
            let plugin_request = PluginRequest {
                plugin_id: entry.id.clone(),
                action: request.action,
                commit: target
                    .as_ref()
                    .and_then(|target| target["commit"].as_str())
                    .map(str::to_owned),
                snapshot_id: request.snapshot_id,
            };
            plan.git_plan = Some(
                plugins::plan_entry(
                    project,
                    framework,
                    &plugin_request,
                    git.as_deref(),
                    cancel.clone(),
                    entry.clone(),
                )
                .await?,
            );
            plan.entry = Some(entry);
            plan.actual_source = git
                .as_deref()
                .and_then(|tool| tool.transfers().last().cloned());
        }
        if matches!(
            request.action,
            PluginAction::Enable | PluginAction::Rollback
        ) {
            let url = plan
                .git_plan
                .as_ref()
                .and_then(PluginPlan::load_repository)
                .or_else(|| plan.script_plan.as_ref().and_then(ScriptPlan::load_url))
                .ok_or_else(|| {
                    failure(
                        "PLUGIN_SOURCE_UNKNOWN",
                        "The retained version has no verifiable source receipt",
                    )
                })?;
            let restored =
                tsukimi_market::coordinate(url, plan.script_plan.is_some()).ok_or_else(|| {
                    failure(
                        "PLUGIN_SOURCE_UNKNOWN",
                        "The retained source is not a supported coordinate",
                    )
                })?;
            let retained: Option<String> = if let Some(snapshot) = &snapshot {
                sqlx::query_scalar("SELECT receipt FROM market_plugin_snapshots WHERE instance_id=? AND plugin_id=? AND snapshot_id=?")
                    .bind(instance).bind(&plan.id).bind(snapshot).fetch_optional(self.pool()).await?
            } else {
                None
            };
            if let Some(retained) = retained {
                let retained: Value = serde_json::from_str(&retained)?;
                let original: Coordinate = serde_json::from_value(retained["coordinate"].clone())?;
                let commit = plan
                    .git_plan
                    .as_ref()
                    .and_then(PluginPlan::load_commit)
                    .or_else(|| plan.script_plan.as_ref().and_then(ScriptPlan::load_commit));
                let hash = plan.script_plan.as_ref().and_then(ScriptPlan::load_hash);
                if original.repository != restored.repository
                    || original.path != restored.path
                    || retained["commit"].as_str() != commit
                    || retained["sha256"].as_str() != hash
                {
                    return Err(CoreError::conflict(
                        "PLUGIN_SOURCE_CHANGED",
                        "The retained version differs from its recorded source",
                    ));
                }
                plan.source_id = retained["sourceId"].as_str().map(str::to_owned);
                plan.coordinate = original;
            } else {
                let sources = self.plugin_sources(&plan.id, Some(&restored)).await?;
                let candidates = sources
                    .iter()
                    .filter(|source| {
                        serde_json::from_value::<Coordinate>(source["coordinate"].clone())
                            .ok()
                            .is_some_and(|coord| {
                                coord.repository == restored.repository
                                    && coord.path == restored.path
                            })
                    })
                    .collect::<Vec<_>>();
                plan.source_id = None;
                plan.coordinate = restored;
                if candidates.len() == 1 {
                    plan.source_id = candidates[0]["id"].as_str().map(str::to_owned);
                    plan.coordinate = serde_json::from_value(candidates[0]["coordinate"].clone())?;
                }
            }
        }
        if request.install_dependencies {
            self.dependency_tools(runtimes, CancellationToken::new())
                .await?;
        }
        self.guard_market_plan(instance, &plan, &cancel).await?;
        Ok(plan)
    }

    pub(crate) async fn apply_market_change(
        &self,
        work: &Work,
        project: &ProjectRoot,
        plan: &MarketExecution,
        mut git: Option<&mut GitExecutable>,
        runtimes: &BTreeMap<String, Installed>,
        cancel: CancellationToken,
    ) -> Result<Value> {
        let instance = work_instance_id(work)?;
        if let Some(mirror) = &plan.mirror {
            let verified = self
                .reviewed_market_mirror(&plan.coordinate, mirror)
                .await?;
            git.as_deref_mut()
                .ok_or_else(CoreError::internal)?
                .select_reviewed_plugin_mirror(
                    format!("{}.git", plan.coordinate.repository),
                    verified,
                )?;
        }
        let mut current_trust =
            json!({"state":"unknown","mode":null,"recordId":null,"records":[],"revocations":[]});
        if let (Some(selection), Some(source_id)) = (&plan.selection, &plan.source_id) {
            let item = self
                .market_read(&["items", &selection.id], "", "local")
                .await?;
            if Self::selected_plugin_coordinate(&item, Some(source_id))? != plan.coordinate {
                return Err(CoreError::conflict(
                    "PLUGIN_SOURCE_CHANGED",
                    "Review the source declaration again before applying this plan",
                ));
            }
        }
        if let Some(target) = &plan.target {
            let current = self
                .resolve_market_target(
                    plan.selection.as_ref().ok_or_else(CoreError::internal)?,
                    &plan.coordinate,
                    &self.manager_network().await?,
                    &cancel,
                )
                .await?;
            if current["commit"] != target["commit"] || current["sha256"] != target["sha256"] {
                return Err(failure(
                    "PLUGIN_REFERENCE_MOVED",
                    "The upstream reference or file changed after target resolution; review a fresh immutable plan",
                ));
            }
            let row = sqlx::query("SELECT proof,resolved FROM market_targets WHERE id=?")
                .bind(
                    plan.selection
                        .as_ref()
                        .ok_or_else(CoreError::internal)?
                        .cache_key(),
                )
                .fetch_optional(self.pool())
                .await?
                .ok_or_else(CoreError::not_found)?;
            let mut proof: Proof = serde_json::from_str(row.get("proof"))?;
            proof.fresh = row.get::<i64, _>("resolved") + 15 * 60 * 1000 > now();
            if proof.pin.as_deref() != target["commit"].as_str()
                || proof.sha256.as_deref() != target["sha256"].as_str()
            {
                return Err(failure(
                    "PLUGIN_TARGET_CHANGED",
                    "Review a new plan for the newly selected target",
                ));
            }
            let trust = self.trust_coordinate(&plan.coordinate, &proof).await?;
            if plan.trusted_only && trust["state"] != "verified" {
                return Err(failure(
                    "PLUGIN_TRUST_CHANGED",
                    "The selected target's maintainer trust has expired or changed",
                ));
            }
            current_trust = trust;
        }
        self.guard_market_plan(instance, plan, &cancel).await?;
        self.instance_stage(work, "applying_market_plugin_checkpoint")
            .await?;
        let mut result = if let (Some(change), Some(entry)) = (&plan.git_plan, &plan.entry) {
            let tools = if plan.install_dependencies {
                Some(self.dependency_tools(runtimes, cancel.clone()).await?)
            } else {
                None
            };
            let state = if tools.is_some() {
                Some(tsukimi_runtime::dependency_state(&self.inner.root)?)
            } else {
                None
            };
            let dependencies = tools.as_ref().zip(state.as_ref()).map(|(tools, path)| {
                plugins::FrozenPluginDependencies {
                    tools,
                    private_state: path,
                }
            });
            serde_json::to_value(
                plugins::apply_entry_with_dependencies(
                    project,
                    change,
                    git.as_deref(),
                    cancel,
                    entry.clone(),
                    dependencies,
                )
                .await?,
            )?
        } else if let Some(change) = &plan.script_plan {
            serde_json::to_value(javascript::apply(project, change, &cancel)?)?
        } else {
            return Err(CoreError::internal());
        };
        result["marketId"] = json!(plan.id);
        result["sourceId"] = json!(plan.source_id);
        result["coordinate"] = json!(plan.coordinate);
        if let Some(source) = git
            .as_ref()
            .and_then(|tool| tool.transfers().last().cloned())
        {
            result["actualSource"] = json!(source);
        } else if let Some(source) = &plan.actual_source {
            result["actualSource"] = json!(source);
        }
        result["runtimeState"] = json!("not_observed");
        result["requiresRestart"] = json!(true);
        result["trust"] = current_trust;
        result["dependencyStatus"] = json!(if !plan.install_dependencies {
            "not_requested"
        } else if plan.script_plan.is_some() {
            "manual_required"
        } else if plan
            .entry
            .as_ref()
            .and_then(|entry| entry
                .versions
                .iter()
                .find(|version| result["commit"].as_str() == Some(&version.commit)))
            .is_some_and(|version| !version.dependencies.is_empty())
        {
            "installed_frozen"
        } else {
            "not_required"
        });
        let _guard = self.inner.writer.lock().await;
        let mut tx = self.pool().begin().await?;
        if let Some(snapshot) = result["snapshotId"].as_str()
            && let Some(previous) = sqlx::query(
                "SELECT coordinate,receipt FROM market_installations WHERE instance_id=? AND id=?",
            )
            .bind(instance)
            .bind(&plan.id)
            .fetch_optional(&mut *tx)
            .await?
        {
            let mut receipt: Value = serde_json::from_str(previous.get("receipt"))?;
            receipt["coordinate"] = serde_json::from_str(previous.get("coordinate"))?;
            sqlx::query("INSERT OR IGNORE INTO market_plugin_snapshots(instance_id,plugin_id,snapshot_id,receipt) VALUES(?,?,?,?)")
                .bind(instance).bind(&plan.id).bind(snapshot).bind(receipt.to_string()).execute(&mut *tx).await?;
        }
        let mut installed_entry = plan.entry.clone();
        if let Some(entry) = installed_entry.as_mut() {
            entry.repository = format!("{}.git", plan.coordinate.repository);
        }
        sqlx::query("INSERT INTO market_installations(instance_id,id,coordinate,entry,script,receipt,installed) VALUES(?,?,?,?,?,?,?) ON CONFLICT(instance_id,id) DO UPDATE SET coordinate=excluded.coordinate,entry=excluded.entry,script=excluded.script,receipt=excluded.receipt,installed=excluded.installed")
            .bind(instance).bind(&plan.id).bind(serde_json::to_string(&plan.coordinate)?).bind(installed_entry.as_ref().map(serde_json::to_string).transpose()?).bind(plan.script_plan.as_ref().map(|plan| {
                let mut source=plan.source.clone();
                if let Some(url) = plan.load_url() { source.url = url.to_owned(); }
                source.commit=result["commit"].as_str().map(str::to_owned);source.sha256=result["sha256"].as_str().unwrap_or(&source.sha256).to_owned();
                serde_json::to_string(&source)
            }).transpose()?).bind(result.to_string()).bind(now()).execute(&mut *tx).await?;
        let listing = tsukimi_market::Item {
            id: plan.id.clone(),
            name: plan
                .entry
                .as_ref()
                .map(|entry| entry.name.clone())
                .or_else(|| {
                    plan.script_plan
                        .as_ref()
                        .map(|plan| plan.source.filename.clone())
                })
                .unwrap_or_default(),
            description: "Installed source receipt; see retained source metadata and trust history"
                .into(),
            authors: Vec::new(),
            homepage: Some(plan.coordinate.repository.clone()),
            targets: Vec::new(),
            coordinate: Some(plan.coordinate.clone()),
            category: "installed".into(),
            javascript: plan.script_plan.is_some(),
            discontinued: false,
            metadata: None,
        };
        crate::market::save_row(&mut tx, "installed", "receipt", &listing).await?;
        sqlx::query("UPDATE tasks SET result=? WHERE id=?")
            .bind(result.to_string())
            .bind(&work.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(result)
    }
}
