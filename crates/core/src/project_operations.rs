use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{Row, Sqlite, SqliteConnection, Transaction, sqlite::SqliteRow};
use tsukimi_framework::{
    FrameworkProvider, GitExecutable,
    dependencies::{self, DependencyMode, DependencyTools},
    plugins::{self, PluginPlan, PluginRequest},
};
use tsukimi_runtime::{CancellationToken, Installed};

use crate::{
    CoreError, Engine, Result,
    config_files::ensure_project_idle,
    instance_types::validate_relative,
    instances::{
        blocking, detail, ensure_work_active, input, open_registered, require_confirmation,
        work_instance_id,
    },
    now,
    reads::valid_id,
    record,
    tasks::Work,
    writes::create_work,
};

const REVIEW_MS: i64 = 30 * 60 * 1000;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DependencyInput {
    package_path: Option<String>,
    mode: DependencyMode,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ApplyInput {
    plan_id: String,
    confirmed: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScanInput {
    confirmed: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExecutionPlan {
    runtime_ids: BTreeMap<String, String>,
    content: PlanContent,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum PlanContent {
    Market {
        plan: Box<crate::market_install::MarketExecution>,
    },
    Plugin {
        plan: Box<PluginPlan>,
    },
    Dependencies {
        request: DependencyInput,
        revision: String,
    },
}

pub(crate) fn read_plugin_catalog() -> Result<Value> {
    Ok(
        json!({"source":"bundled_reviewed","items":plugins::catalog()?,"customSourcesSupported":false,"thirdPartyIndexesSupported":false}),
    )
}

impl Engine {
    pub(crate) async fn queue_project_operation(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &str,
        resource: &str,
        action: &str,
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        let kind = match (resource, action) {
            ("plugins", "scan") => "instance.pluginScan",
            ("plugins", "plan") => "instance.pluginPlan",
            ("plugins", "apply") => "instance.pluginApply",
            ("dependencies", "plan") => "instance.dependencyPlan",
            ("dependencies", "apply") => "instance.dependencyApply",
            ("market-plugins", "plan") => "instance.marketPluginPlan",
            ("market-plugins", "apply") => "instance.marketPluginApply",
            _ => return Err(CoreError::not_found()),
        };
        detail(transaction, id).await?;
        if kind != "instance.pluginScan" {
            if !plugins::mutation_available() {
                return Err(CoreError::new(
                    "PROJECT_PLATFORM_UNVERIFIED",
                    "Project changes are enabled only on the verified Windows implementation",
                    422,
                ));
            }
            ensure_project_idle(transaction, id, "").await?;
        }
        if action == "apply" {
            let request: ApplyInput = input(body.clone())?;
            require_confirmation(request.confirmed)?;
            if !valid_id(&request.plan_id) {
                return Err(CoreError::invalid("Invalid reviewed plan identifier"));
            }
            load_plan(transaction, id, &request.plan_id, resource).await?;
        } else if action == "scan" {
            require_confirmation(input::<ScanInput>(body.clone())?.confirmed)?;
        } else if resource == "market-plugins" {
            input::<crate::market_install::MarketChangeInput>(body.clone())?.validate()?;
        } else if resource == "plugins" {
            input::<PluginRequest>(body.clone())?;
        } else {
            let request: DependencyInput = input(body.clone())?;
            if let Some(value) = &request.package_path {
                validate_relative(value)?;
            }
        }
        let task = create_work(
            transaction,
            kind,
            &format!("instance:{id}"),
            &json!({"instanceId":id,"request":body}),
            actor,
            1,
            None,
        )
        .await?;
        Ok(json!({"taskId":task}))
    }

    pub(crate) async fn execute_project_operation(
        &self,
        work: &Work,
        cancellation: CancellationToken,
    ) -> Result<Value> {
        let id = work_instance_id(work)?;
        let kind = work.kind.as_str();
        let request = work.spec["request"].clone();
        let mut execution = None;
        self.instance_stage(
            work,
            if kind.ends_with("Apply") {
                "reviewing_plan"
            } else {
                "inspecting_project"
            },
        )
        .await?;
        let (row, runtimes, scan_git) = {
            let _guard = self.inner.writer.lock().await;
            self.ensure_accepting()?;
            let mut transaction = self.pool().begin().await?;
            ensure_work_active(&mut transaction, &work.id).await?;
            let row = detail(&mut transaction, id).await?;
            if kind != "instance.pluginScan" {
                ensure_project_idle(&mut transaction, id, &work.id).await?;
            }
            let mut providers = vec![];
            if kind.ends_with("Apply") {
                let apply: ApplyInput = input(request.clone())?;
                require_confirmation(apply.confirmed)?;
                let resource = if kind == "instance.marketPluginApply" {
                    "market-plugins"
                } else if kind == "instance.pluginApply" {
                    "plugins"
                } else {
                    "dependencies"
                };
                execution = Some(load_plan(&mut transaction, id, &apply.plan_id, resource).await?);
                providers.extend(
                    execution
                        .as_ref()
                        .ok_or_else(CoreError::internal)?
                        .runtime_ids
                        .keys()
                        .map(String::as_str),
                );
            } else if kind == "instance.marketPluginPlan" {
                providers.extend(["git", "node", "pnpm"]);
            } else if kind == "instance.dependencyPlan" {
                providers.extend(["node", "pnpm"]);
            } else if kind != "instance.pluginScan"
                && input::<PluginRequest>(request.clone())?
                    .action
                    .requires_git()
            {
                providers.push("git");
            }
            // Read-only discovery uses the same verified Git as import. Project
            // mutations keep their managed tools and the plan/apply ID check.
            let scan_git = if kind == "instance.pluginScan" {
                crate::selected_runtime::bound_selected(&mut transaction, id, "git", false).await?
            } else {
                None
            };
            let mut runtimes = BTreeMap::new();
            for provider in providers {
                let runtime = project_runtime(&mut transaction, &row, id, provider, kind).await?;
                runtimes.insert(provider.to_owned(), runtime);
            }
            let mut observed = runtime_ids(&runtimes);
            if let Some(git) = &scan_git {
                observed.insert("git".into(), git.id.clone());
            }
            if execution
                .as_ref()
                .is_some_and(|plan| plan.runtime_ids != observed)
            {
                return Err(CoreError::conflict(
                    "PROJECT_PLAN_CHANGED",
                    "Selected runtime bindings changed; review a new plan",
                ));
            }
            if !observed.is_empty() {
                let busy: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM task_locks WHERE resource='runtime-store')",
                )
                .fetch_one(&mut *transaction)
                .await?;
                if busy {
                    return Err(CoreError::conflict(
                        "RUNTIME_BUSY",
                        "Wait for the current runtime action to finish",
                    ));
                }
                for runtime in observed.values() {
                    sqlx::query(
                        "INSERT INTO project_runtime_leases(task_id,runtime_id) VALUES(?,?)",
                    )
                    .bind(&work.id)
                    .bind(runtime)
                    .execute(&mut *transaction)
                    .await?;
                }
            }
            transaction.commit().await?;
            (row, runtimes, scan_git)
        };
        let provider = if matches!(kind, "instance.pluginPlan" | "instance.marketPluginPlan") {
            Some(framework(&row)?)
        } else {
            None
        };
        let project = blocking(move || open_registered(&row)).await?;
        let mut git = match (scan_git, runtimes.get("git")) {
            (Some(runtime), _) => {
                let resolved = self
                    .resolve_selected(runtime, "git", cancellation.clone())
                    .await?;
                Some(GitExecutable::new(resolved.path.clone())?)
            }
            (None, None) => None,
            (None, Some(runtime)) => Some(
                GitExecutable::new(
                    self.resolve_managed(runtime.clone(), "git", cancellation.clone())
                        .await?,
                )?
                .with_install_network(self.manager_network().await?)?,
            ),
        };
        let _protection =
            if kind.starts_with("instance.plugin") || kind.starts_with("instance.marketPlugin") {
                Some(self.inner.protection_gate.read().await)
            } else {
                None
            };
        if kind == "instance.pluginScan" {
            self.guard_scan(id, work, &cancellation).await?;
            let mut items = serde_json::to_value(
                plugins::discover_entries(
                    &project,
                    git.as_ref(),
                    cancellation,
                    self.installed_market_entries(id).await?,
                )
                .await?,
            )?;
            self.add_managed_script_inventory(id, &project, &mut items)
                .await?;
            let observation = self.read_bridge(id).await?;
            let fresh = observation["runtime"]["fresh"] == true;
            if fresh && let Some(items) = items.as_array_mut() {
                for item in items {
                    if item["state"] != "enabled" {
                        continue;
                    }
                    let name = item["path"]
                        .as_str()
                        .and_then(|path| path.strip_prefix("plugins/"));
                    if let Some(loaded) = observation["runtime"]["snapshot"]["plugins"]
                        .as_array()
                        .and_then(|loaded| {
                            loaded.iter().find(|plugin| {
                                plugin["name"].as_str() == name
                                    || item["kind"] == "script"
                                        && plugin["name"].as_str()
                                            == name.and_then(|name| name.strip_suffix(".js"))
                                    || item["kind"] != "script"
                                        && name.is_some_and(|name| {
                                            plugin["name"].as_str().is_some_and(|member| {
                                                member
                                                    .strip_prefix(name)
                                                    .is_some_and(|suffix| suffix.starts_with('/'))
                                            })
                                        })
                            })
                        })
                    {
                        item["runtimeState"] = loaded["status"].clone();
                    }
                }
            }
            let response = json!({"items":items,"bridgeFresh":fresh});
            if serde_json::to_vec(&response)?.len() > 128 * 1024 {
                return Err(CoreError::new(
                    "PLUGIN_INVENTORY_LIMIT",
                    "Discovered plugin metadata exceeds the supported response size",
                    422,
                ));
            }
            return Ok(response);
        }
        let ids = runtime_ids(&runtimes);
        match kind {
            "instance.marketPluginPlan" => {
                let request: crate::market_install::MarketChangeInput = input(request)?;
                let plan = self
                    .plan_market_change(
                        work,
                        &project,
                        provider.ok_or_else(CoreError::internal)?,
                        request,
                        git.as_mut(),
                        &runtimes,
                        cancellation,
                    )
                    .await?;
                let review = plan.review();
                self.publish_project_plan(
                    work,
                    "market-plugins",
                    PlanContent::Market {
                        plan: Box::new(plan),
                    },
                    ids,
                    review,
                )
                .await
            }
            "instance.marketPluginApply" => {
                let PlanContent::Market { plan } =
                    execution.ok_or_else(CoreError::internal)?.content
                else {
                    return Err(CoreError::internal());
                };
                let receipt = self
                    .apply_market_change(
                        work,
                        &project,
                        &plan,
                        git.as_mut(),
                        &runtimes,
                        cancellation,
                    )
                    .await?;
                self.checkpoint_project_change(work, "instance.pluginChanged", &receipt)
                    .await?;
                Ok(receipt)
            }
            "instance.pluginPlan" => {
                let request: PluginRequest = input(request)?;
                let plan = plugins::plan(
                    &project,
                    provider.ok_or_else(CoreError::internal)?,
                    &request,
                    git.as_ref(),
                    cancellation.clone(),
                )
                .await?;
                self.guard_git_plan(id, &plan, &cancellation).await?;
                let mut review = serde_json::to_value(&plan)?;
                let review = review.as_object_mut().ok_or_else(CoreError::internal)?;
                for private in ["projectIdentity", "pluginsIdentity", "previous", "restore"] {
                    review.remove(private);
                }
                self.publish_project_plan(
                    work,
                    "plugins",
                    PlanContent::Plugin {
                        plan: Box::new(plan),
                    },
                    ids,
                    json!(review),
                )
                .await
            }
            "instance.pluginApply" => {
                let PlanContent::Plugin { plan } =
                    execution.ok_or_else(CoreError::internal)?.content
                else {
                    return Err(CoreError::internal());
                };
                self.guard_git_plan(id, &plan, &cancellation).await?;
                self.instance_stage(work, "applying_pinned_plugin").await?;
                let result = serde_json::to_value(
                    plugins::apply(&project, &plan, git.as_ref(), cancellation).await?,
                )?;
                self.checkpoint_project_change(work, "instance.pluginChanged", &result)
                    .await?;
                Ok(result)
            }
            "instance.dependencyPlan" => {
                let request: DependencyInput = input(request)?;
                let tools = self.dependency_tools(&runtimes, cancellation).await?;
                let inspected = blocking({
                    let request = request.clone();
                    move || {
                        Ok(dependencies::inspect(
                            &project,
                            request.package_path.as_deref(),
                            &tools,
                            request.mode,
                        )?)
                    }
                })
                .await?;
                self.publish_project_plan(
                    work,
                    "dependencies",
                    PlanContent::Dependencies {
                        request,
                        revision: inspected.revision.clone(),
                    },
                    ids,
                    serde_json::to_value(inspected)?,
                )
                .await
            }
            "instance.dependencyApply" => {
                let PlanContent::Dependencies { request, revision } =
                    execution.ok_or_else(CoreError::internal)?.content
                else {
                    return Err(CoreError::internal());
                };
                let tools = self
                    .dependency_tools(&runtimes, cancellation.clone())
                    .await?;
                let root = self.inner.root.clone();
                let state = blocking(move || Ok(tsukimi_runtime::dependency_state(&root)?)).await?;
                self.instance_stage(work, "installing_frozen_dependencies")
                    .await?;
                let result = serde_json::to_value(
                    dependencies::apply_frozen(
                        &project,
                        request.package_path.as_deref(),
                        &tools,
                        request.mode,
                        &revision,
                        &state,
                        cancellation,
                    )
                    .await?,
                )?;
                self.checkpoint_project_change(work, "instance.dependenciesChanged", &result)
                    .await?;
                Ok(result)
            }
            _ => Err(CoreError::not_found()),
        }
    }

    pub(crate) async fn dependency_tools(
        &self,
        runtimes: &BTreeMap<String, Installed>,
        token: CancellationToken,
    ) -> Result<DependencyTools> {
        let node = runtimes.get("node").ok_or_else(CoreError::internal)?;
        let pnpm = runtimes.get("pnpm").ok_or_else(CoreError::internal)?;
        Ok(DependencyTools {
            node: self
                .resolve_managed(node.clone(), "node", token.clone())
                .await?,
            node_version: node.version.clone(),
            pnpm_script: self.resolve_managed(pnpm.clone(), "pnpm", token).await?,
            pnpm_version: pnpm.version.clone(),
        })
    }

    async fn publish_project_plan(
        &self,
        work: &Work,
        kind: &str,
        content: PlanContent,
        ids: BTreeMap<String, String>,
        review: Value,
    ) -> Result<Value> {
        let _guard = self.inner.writer.lock().await;
        self.ensure_accepting()?;
        let mut transaction = self.pool().begin().await?;
        ensure_work_active(&mut transaction, &work.id).await?;
        let expires = now() + REVIEW_MS;
        let plan = serde_json::to_string(&ExecutionPlan {
            content,
            runtime_ids: ids.clone(),
        })?;
        sqlx::query("DELETE FROM project_plans WHERE expires_at<=?")
            .bind(now())
            .execute(&mut *transaction)
            .await?;
        sqlx::query(
            "INSERT INTO project_plans(id,instance_id,kind,manifest,expires_at) VALUES(?,?,?,?,?)",
        )
        .bind(&work.id)
        .bind(work_instance_id(work)?)
        .bind(kind)
        .bind(plan)
        .bind(expires)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(json!({"planId":work.id,"expiresAt":expires,"runtimeIds":ids,"review":review}))
    }

    async fn checkpoint_project_change(
        &self,
        work: &Work,
        event: &str,
        result: &Value,
    ) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        sqlx::query("UPDATE tasks SET result=? WHERE id=?")
            .bind(result.to_string())
            .bind(&work.id)
            .execute(&mut *transaction)
            .await?;
        record(
            &mut transaction,
            &work.actor,
            event,
            Some(work_instance_id(work)?),
            Some(&work.id),
            result.clone(),
        )
        .await?;
        transaction.commit().await?;
        Ok(())
    }
}

async fn project_runtime(
    connection: &mut SqliteConnection,
    row: &SqliteRow,
    id: &str,
    provider: &str,
    kind: &str,
) -> Result<Installed> {
    let failure = match crate::lifecycle::bound(connection, id, provider, true).await {
        Ok(runtime) => return runtime.ok_or_else(CoreError::internal),
        Err(error) => error,
    };
    // Imported projects bind a launch Node and Git, often without a pnpm binding.
    // For a reviewed dependency job only, use a unique matching managed tool.
    // Do not change launch bindings, install tools, or override unhealthy bindings.
    if failure.code != "RUNTIME_BINDING_REQUIRED"
        || row.try_get::<bool, _>("managed")?
        || !matches!(kind, "instance.dependencyPlan" | "instance.dependencyApply")
    {
        return Err(failure);
    }
    let info = tsukimi_framework::framework_info(framework(row)?);
    let version = match provider {
        "node" => info.verified_node,
        "pnpm" => info.verified_pnpm,
        _ => return Err(failure),
    };
    let candidates = sqlx::query_scalar::<_, String>(
        "SELECT id FROM runtime_inventory WHERE provider=? AND version=? AND ownership='managed' AND installed IS NOT NULL AND json_extract(health,'$.healthy')=1 LIMIT 2",
    ).bind(provider).bind(version).fetch_all(&mut *connection).await?;
    let [candidate] = candidates.as_slice() else {
        return Err(failure);
    };
    crate::instances::managed_runtime(connection, candidate, provider).await
}

async fn load_plan(
    connection: &mut SqliteConnection,
    id: &str,
    plan_id: &str,
    kind: &str,
) -> Result<ExecutionPlan> {
    let data: String = sqlx::query_scalar("SELECT p.manifest FROM project_plans p JOIN tasks t ON t.id=p.id WHERE p.id=? AND p.instance_id=? AND p.kind=? AND p.expires_at>? AND t.state='succeeded'")
        .bind(plan_id).bind(id).bind(kind).bind(now()).fetch_optional(connection).await?
        .ok_or_else(|| CoreError::conflict("PROJECT_PLAN_UNAVAILABLE", "Create a fresh successful plan for this exact instance and action"))?;
    Ok(serde_json::from_str(&data)?)
}

fn runtime_ids(runtimes: &BTreeMap<String, Installed>) -> BTreeMap<String, String> {
    runtimes
        .iter()
        .map(|(provider, runtime)| (provider.clone(), runtime.id.clone()))
        .collect()
}

fn framework(row: &SqliteRow) -> Result<FrameworkProvider> {
    match row.try_get::<&str, _>("framework")? {
        "trss" => Ok(FrameworkProvider::Trss),
        "miao" => Ok(FrameworkProvider::Miao),
        _ => Err(CoreError::new(
            "PLUGIN_FRAMEWORK_UNSUPPORTED",
            "The project has no verified plugin loader adapter",
            422,
        )),
    }
}
