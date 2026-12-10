use super::*;
use std::collections::BTreeMap;
use tsukimi_framework::plugins::javascript::ScriptSource;

struct Scan {
    project: ProjectRoot,
    stopped: bool,
    managed: bool,
    automatic: bool,
    rules: Vec<Rule>,
    scripts: BTreeMap<String, (Coordinate, ScriptSource)>,
    git: Option<GitExecutable>,
}

impl Engine {
    async fn protection_context(&self, id: &str, cancel: &CancellationToken) -> Result<Scan> {
        let rules = self.security_rules().await?;
        let mut db = self.pool().acquire().await?;
        let row = detail(&mut db, id).await?;
        let project = open_registered(&row)?;
        let state: &str = row.try_get("observed_state")?;
        let (managed, automatic, leased): (bool, bool, bool) = sqlx::query_as(
            "SELECT managed OR EXISTS(SELECT 1 FROM instance_processes p WHERE p.instance_id=instance_details.instance_id AND p.ended_at IS NOT NULL AND p.reason NOT IN ('owner_interrupted','tree_cleanup_unconfirmed')),automatic,EXISTS(SELECT 1 FROM instance_processes WHERE instance_id=? AND ended_at IS NULL)
              OR EXISTS(SELECT 1 FROM runtime_leases WHERE instance_id=?) FROM instance_details,plugin_protection_settings WHERE instance_id=?")
            .bind(id).bind(id).bind(id).fetch_one(&mut *db).await?;
        let stopped = matches!(state, "stopped" | "failed" | "backoff")
            && !leased
            && crate::lifecycle::verify_previous_owner(&mut db, id)
                .await
                .is_ok();
        let rows = sqlx::query("SELECT id,coordinate,script FROM market_installations WHERE instance_id=? AND script IS NOT NULL")
            .bind(id).fetch_all(&mut *db).await?;
        let mut scripts = BTreeMap::new();
        for row in rows {
            let entry_id: &str = row.get("id");
            if !tsukimi_market::hex_id(entry_id, 64) {
                return Err(CoreError::internal());
            }
            let script: ScriptSource = serde_json::from_str(row.get("script"))?;
            let coord: Coordinate = serde_json::from_str(row.get("coordinate"))?;
            scripts.insert(
                format!("plugins/tsukimi-js-{}/{}", &entry_id[..12], script.filename),
                (coord, script),
            );
        }
        let runtime = if stopped && rules.iter().any(|r| r.advisory.has_repository_targets()) {
            crate::selected_runtime::bound_selected(&mut db, id, "git", false)
                .await
                .ok()
                .flatten()
        } else {
            None
        };
        drop(db);
        let git = if let Some(runtime) = runtime {
            self.resolve_selected(runtime, "git", cancel.clone())
                .await
                .ok()
                .and_then(|resolved| GitExecutable::new(resolved.path.clone()).ok())
        } else {
            None
        };
        Ok(Scan {
            project,
            stopped,
            managed,
            automatic,
            rules,
            scripts,
            git,
        })
    }

    async fn save_disposition(
        &self,
        id: &str,
        instance: &str,
        state: &str,
        ticket: Option<&Ticket>,
    ) -> Result<()> {
        let _writer = self.inner.writer.lock().await;
        let mut tx = self.pool().begin().await?;
        let stored = ticket.map(serde_json::to_string).transpose()?;
        let changed=sqlx::query("UPDATE plugin_security_findings SET state=?,ticket=COALESCE(?,ticket),acknowledged=0,updated_at=?,requested=CASE WHEN ? IN ('quarantined','restored') THEN 0 ELSE requested END WHERE id=? AND state<>?")
            .bind(state).bind(stored).bind(now()).bind(state).bind(id).bind(state).execute(&mut *tx).await?.rows_affected();
        if changed != 0 {
            crate::record(
                &mut tx,
                "local",
                "plugin.protectionChanged",
                Some(instance),
                None,
                json!({}),
            )
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn may_restore(
        &self,
        scan: &Scan,
        ticket: &Ticket,
        original: &Target,
        cancel: &CancellationToken,
    ) -> Result<bool> {
        if !self
            .matching_rules(&scan.rules, original, cancel)
            .await?
            .is_empty()
        {
            return Ok(false);
        }
        for hash in ticket.retained_hashes(&scan.project, cancel)? {
            if scan.rules.iter().any(|rule| {
                rule.advisory
                    .matches(&rule.plugin, None, None, Some(&hash), None)
            }) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    async fn finish_moves(
        &self,
        id: &str,
        scan: &Scan,
        restore_id: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<()> {
        let rows=sqlx::query("SELECT f.id,f.state,f.target,f.ticket,f.requested,r.withdrawn FROM plugin_security_findings f JOIN plugin_security_rules r USING(domain,advisory_id) WHERE f.instance_id=? AND (f.state IN ('moving','restoring') OR (f.id=? AND f.state='quarantined'))")
            .bind(id).bind(restore_id).fetch_all(self.pool()).await?;
        for row in rows {
            let fid: &str = row.get("id");
            let state: &str = row.get("state");
            let ticket: Ticket = serde_json::from_str(row.get("ticket"))?;
            let restore = state != "moving";
            if !scan.stopped {
                return Err(CoreError::conflict(
                    "INSTANCE_ACTIVE",
                    "Stop the instance before completing its pending plugin move",
                ));
            }
            if state != "quarantined" && ticket.landed(&scan.project, restore, cancel)? {
                self.save_disposition(
                    fid,
                    id,
                    if restore { "restored" } else { "quarantined" },
                    None,
                )
                .await?;
                continue;
            }
            let withdrawn: bool = row.get("withdrawn");
            if restore {
                let original: Target = serde_json::from_str(row.get("target"))?;
                if !withdrawn || !self.may_restore(scan, &ticket, &original, cancel).await? {
                    self.save_disposition(fid, id, "quarantined", None).await?;
                    return Err(CoreError::conflict(
                        "PLUGIN_RESTORE_BLOCKED",
                        "An active advisory still covers the retained plugin",
                    ));
                }
                self.save_disposition(fid, id, "restoring", Some(&ticket))
                    .await?;
            } else if withdrawn || !scan.automatic && !row.get::<bool, _>("requested") {
                self.save_disposition(fid, id, "detected", None).await?;
                continue;
            }
            match ticket.apply(&scan.project, restore, cancel) {
                Ok(()) => {
                    self.save_disposition(
                        fid,
                        id,
                        if restore { "restored" } else { "quarantined" },
                        None,
                    )
                    .await?
                }
                Err(err) => {
                    // The source is retained when an occupied or changed destination prevents a rename.
                    if !ticket
                        .landed(&scan.project, restore, cancel)
                        .unwrap_or(false)
                    {
                        self.save_disposition(
                            fid,
                            id,
                            if restore {
                                "quarantined"
                            } else {
                                "manual_review"
                            },
                            None,
                        )
                        .await?;
                    }
                    return Err(err.into());
                }
            }
        }
        Ok(())
    }

    async fn check_loaded_plugins(
        &self,
        id: &str,
        work: &Work,
        cancel: &CancellationToken,
    ) -> Result<bool> {
        let needed:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM plugin_security_rules WHERE withdrawn=0) OR EXISTS(SELECT 1 FROM plugin_security_findings WHERE instance_id=? AND (state IN ('moving','restoring') OR id=?))")
            .bind(id).bind(work.spec["restore"].as_str()).fetch_one(self.pool()).await?;
        if !needed {
            return Ok(false);
        }
        let scan = self.protection_context(id, cancel).await?;
        self.finish_moves(id, &scan, work.spec["restore"].as_str(), cancel)
            .await?;
        let files =
            !scan.scripts.is_empty() || scan.rules.iter().any(|r| r.advisory.has_file_targets());
        let mut remaining = false;
        let mut moved = Vec::<String>::new();
        for item in quarantine::candidates(&scan.project, files, cancel)? {
            if moved.iter().any(|p| {
                p == &item.path
                    || item
                        .path
                        .strip_prefix(p)
                        .is_some_and(|s| s.starts_with('/'))
            }) {
                continue;
            }
            let mut target = Target {
                coordinate: item
                    .repository
                    .as_deref()
                    .and_then(|s| coordinate(s, false)),
                commit: item.commit.clone(),
                sha256: item.sha256.clone(),
            };
            let mut locally_modified = false;
            if let Some((coord, script)) = scan.scripts.get(&item.path) {
                locally_modified = item.sha256.as_ref() != Some(&script.sha256);
                target.coordinate = Some(coord.clone());
                target.commit = script.commit.clone();
            }
            let hits = self.matching_rules(&scan.rules, &target, cancel).await?;
            let Some(&(rule, confirmed)) = hits.first() else {
                continue;
            };
            let (fid, explicit) = self
                .finding_key(rule, Some(id), &item.path, &target)
                .await?;
            let mut state = if !confirmed {
                "identity_required"
            } else if !scan.stopped {
                "waiting_for_stop"
            } else if locally_modified || !scan.managed && !explicit {
                "manual_review"
            } else {
                "detected"
            };
            let ticket = if state == "detected" && (scan.automatic || explicit) {
                let prepared =
                    quarantine::prepare(&scan.project, &item, &fid, scan.git.as_ref(), cancel)
                        .await;
                if cancel.is_cancelled() {
                    return Err(crate::instances::cancelled());
                }
                match prepared {
                    Ok(Some(ticket)) => Some(ticket),
                    _ => {
                        state = "manual_review";
                        None
                    }
                }
            } else {
                None
            };
            self.finding(&fid, rule, Some(id), &item.path, &target, state)
                .await?;
            if let Some(ticket) = ticket {
                self.save_disposition(&fid, id, "moving", Some(&ticket))
                    .await?;
                if let Err(error) = ticket.apply(&scan.project, false, cancel) {
                    if !ticket.landed(&scan.project, false, cancel).unwrap_or(false) {
                        self.save_disposition(&fid, id, "manual_review", None)
                            .await?;
                    }
                    return Err(error.into());
                }
                moved.push(ticket.original.clone());
                self.save_disposition(&fid, id, "quarantined", None).await?;
            } else {
                remaining = true;
            }
        }
        Ok(remaining)
    }

    pub(crate) async fn guard_scan(
        &self,
        id: &str,
        work: &Work,
        cancel: &CancellationToken,
    ) -> Result<()> {
        self.check_loaded_plugins(id, work, cancel).await?;
        Ok(())
    }

    pub(crate) async fn guard_launch(
        &self,
        id: &str,
        work: &Work,
        cancel: &CancellationToken,
    ) -> Result<()> {
        if self.check_loaded_plugins(id, work, cancel).await? {
            return Err(CoreError::conflict(
                "PLUGIN_START_BLOCKED",
                "Review the plugin risk finding before starting this instance",
            ));
        }
        Ok(())
    }

    pub(crate) async fn run_protection_task(
        &self,
        work: &Work,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        let _protection = self.inner.protection_gate.read().await;
        let id = work_instance_id(work)?;
        let remaining = self.check_loaded_plugins(id, work, cancel).await?;
        Ok(json!({"instanceId":id,"activeFindings":remaining}))
    }
}
