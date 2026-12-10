use super::*;
use sha2::{Digest, Sha256};
use tsukimi_market::{Document, main_commit, parse};

fn err(code: &str) -> CoreError {
    CoreError::new(
        code,
        "The market source could not be verified or parsed; previous valid categories were retained",
        422,
    )
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn raw(repo: &str, pin: &str, file: &str) -> Result<String> {
    let url = json_endpoint(repo)?;
    let path = url.path().trim_matches('/').trim_end_matches(".git");
    match url.domain() {
        Some("github.com") => Ok(format!(
            "https://raw.githubusercontent.com/{path}/{pin}/{file}"
        )),
        Some("gitee.com") => Ok(format!("https://gitee.com/{path}/raw/{pin}/{file}")),
        _ if pin.is_empty() && url.path().ends_with('/') => url
            .join(file)
            .map(|url| url.to_string())
            .map_err(|_| invalid()),
        _ => Err(invalid()),
    }
}

impl Engine {
    pub(crate) async fn market_sync(
        &self,
        work: &Work,
        network: &NetworkSettings,
        cancel: CancellationToken,
        sender: tokio::sync::mpsc::Sender<Value>,
    ) -> Result<Value> {
        let id = work.spec["sourceId"].as_str().ok_or_else(invalid)?;
        let row = {
            let _guard = self.inner.writer.lock().await;
            sqlx::query("UPDATE market_sources SET attempted=? WHERE id=? AND enabled=1 RETURNING kind,location,branch,channel").bind(now()).bind(id).fetch_optional(self.pool()).await?.ok_or_else(invalid)?
        };
        let kind = row.get::<&str, _>("kind");
        let location = row.get::<&str, _>("location");
        let branch = row.get::<&str, _>("branch");
        let channel = row.get::<&str, _>("channel");
        let main_first = network
            .source_policies
            .get(&SourceCategory::Github)
            .unwrap_or(&network.source_policy)
            != &SourcePolicy::MirrorFirst;
        let origins = match (id, channel) {
            ("community", "auto") if main_first => vec![COMMUNITY, MIRROR],
            ("community", "auto") => vec![MIRROR, COMMUNITY],
            ("community", "gitee") => vec![MIRROR],
            _ => vec![location],
        };
        let mut pending: Vec<_> = if kind == "guoba" {
            Category::ALL.to_vec()
        } else {
            vec![Category {
                id: "registry",
                file: "registry.json",
                marker: "",
            }]
        };
        let mut errors = BTreeMap::new();
        let mut succeeded = 0;
        for attempt in 1..=3 {
            if cancel.is_cancelled() {
                return Err(err("MARKET_CANCELLED"));
            }
            let origin = origins[(attempt - 1) % origins.len()];
            let jobs = std::mem::take(&mut pending);
            let rev = if kind == "guoba" && tsukimi_market::repository(origin).is_some() {
                let refs = format!(
                    "{}.git/info/refs?service=git-upload-pack",
                    origin.trim_end_matches(".git")
                );
                tokio::select! {_=cancel.cancelled()=>return Err(err("MARKET_CANCELLED")),result=read_metadata_once(network,&refs,None,attempt,512*1024)=>result.map_err(CoreError::from).and_then(|reply|reply.bytes.as_deref().and_then(|bytes|main_commit(bytes,branch)).ok_or_else(||err("MARKET_REF_MISSING")))}
            } else {
                Ok(String::new())
            };
            for category in jobs {
                let _=sender.try_send(json!({"stage":format!("market.{}.attempt{}",category.id,attempt),"unit":"items","completed":succeeded,"total":if kind=="guoba"{5}else{1},"bytes":0,"totalBytes":null}));
                let result = if let Ok(pin) = &rev {
                    tokio::select! {_=cancel.cancelled()=>return Err(err("MARKET_CANCELLED")),result=self.sync_document(work,network,category,origin,pin,attempt,kind)=>result}
                } else {
                    let failure = rev.as_ref().unwrap_err();
                    Err(CoreError {
                        code: failure.code.clone(),
                        message: failure.message.clone(),
                        retryable: failure.retryable,
                        detail: failure.detail.clone(),
                        status: failure.status,
                    })
                };
                match result {
                    Ok(()) => {
                        succeeded += 1;
                        errors.remove(category.file);
                    }
                    Err(error) => {
                        let another = origins.len() > 1
                            && matches!(
                                error.code.as_str(),
                                "MARKET_COLUMNS_CHANGED"
                                    | "MARKET_REF_MISSING"
                                    | "MARKET_MARKER_MISSING"
                                    | "MARKET_NO_VALID_ROWS"
                            )
                            || origins.len() > 1 && error.detail["kind"] == "notFound";
                        if error.retryable || another {
                            pending.push(category)
                        }
                        errors.insert(category.file,serde_json::json!({"code":error.code,"detail":error.detail,"attempt":attempt}));
                    }
                }
            }
            if pending.is_empty() || attempt == 3 {
                break;
            }
            tokio::select! {_=cancel.cancelled()=>return Err(err("MARKET_CANCELLED")),_=tokio::time::sleep(Duration::from_secs(if attempt==1{2}else{5}))=>{}}
        }
        let problem = (!errors.is_empty())
            .then(|| serde_json::to_string(&errors))
            .transpose()?;
        {
            let _guard = self.inner.writer.lock().await;
            sqlx::query("UPDATE market_sources SET error=?,succeeded=CASE WHEN ? THEN ? ELSE succeeded END WHERE id=?").bind(&problem).bind(errors.is_empty()).bind(now()).bind(id).execute(self.pool()).await?;
        }
        if problem.is_some() {
            let mut error = err("MARKET_SYNC_INCOMPLETE");
            error.detail = json!({"updatedCategories":succeeded,"failures":errors});
            error.retryable = true;
            return Err(error);
        }
        Ok(json!({"sourceId":id,"updatedCategories":succeeded}))
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Each category transfer is bound to its source, immutable revision and parent task budget"
    )]
    async fn sync_document(
        &self,
        work: &Work,
        network: &NetworkSettings,
        category: Category,
        origin: &str,
        pin: &str,
        attempt: usize,
        kind: &str,
    ) -> Result<()> {
        let id = work.spec["sourceId"].as_str().ok_or_else(invalid)?;
        let url = if kind == "guoba" {
            raw(origin, pin, category.file)?
        } else {
            origin.into()
        };
        let prior = sqlx::query(
            "SELECT content,digest,validators FROM market_documents WHERE source=? AND file=?",
        )
        .bind(id)
        .bind(category.file)
        .fetch_optional(self.pool())
        .await?;
        let previous = prior
            .as_ref()
            .filter(|row| digest(row.get("content")) == row.get::<String, _>("digest"));
        let validators = previous
            .and_then(|row| serde_json::from_str::<MetadataValidators>(row.get("validators")).ok());
        let reply =
            read_metadata_once(network, &url, validators.as_ref(), attempt, 1024 * 1024).await?;
        let bytes = reply
            .bytes
            .or_else(|| previous.map(|row| row.get("content")))
            .ok_or_else(|| err("MARKET_CACHE_INVALID"))?;
        let hash = digest(&bytes);
        let mut verified = None;
        let (items, diagnostics) = if kind == "guoba" {
            let canonical = if id == "community" { COMMUNITY } else { origin };
            let page = if pin.is_empty() {
                json_endpoint(&raw(origin, pin, category.file)?)?
            } else {
                json_endpoint(&format!("{canonical}/blob/{pin}/{}", category.file))?
            };
            let Document { items, diagnostics } = parse(&bytes, category, &page).map_err(err)?;
            (items, json!(diagnostics))
        } else {
            let manifest = tsukimi_market::Registry::decode(&bytes).map_err(err)?;
            if kind == "maintainer" {
                let policy = self
                    .registry_policy()?
                    .ok_or_else(|| err("REGISTRY_NOT_CONFIGURED"))?;
                let signature =
                    read_metadata_once(network, &format!("{url}.sig"), None, attempt, 2048)
                        .await?
                        .bytes
                        .ok_or_else(invalid)?;
                let signature = std::str::from_utf8(&signature)
                    .map_err(|_| invalid())?
                    .trim()
                    .to_owned();
                policy
                    .verify(&manifest, &bytes, &signature, now() / 1000)
                    .map_err(err)?;
                verified = Some((manifest.clone(), signature))
            }
            let mut items = Vec::new();
            for entry in manifest.plugins.iter().filter(|entry| entry.listed) {
                let coord = entry.coordinate().ok_or_else(invalid)?;
                let mut rows = declared(
                    &entry.name,
                    &entry.description,
                    &entry.categories,
                    &coord,
                    &entry.url,
                )?;
                for row in &mut rows {
                    row.authors = entry.authors.clone();
                    row.metadata = Some(entry.metadata.clone());
                    if let Some(metadata) = &mut row.metadata {
                        metadata.install_notes = entry.install_notes.clone();
                        metadata.risks = entry.risks.clone();
                        metadata.mirrors = entry.mirrors.clone();
                        metadata.compatibility_notes = entry.compatibility.clone();
                        for environment in &mut metadata.environment {
                            environment.tested = kind == "maintainer"
                                && environment.tested
                                && entry
                                    .tests
                                    .iter()
                                    .chain(
                                        manifest
                                            .records
                                            .iter()
                                            .filter(|record| record.plugin == entry.id)
                                            .flat_map(|record| &record.tests),
                                    )
                                    .any(|report| {
                                        report.framework == environment.framework
                                            && environment.version.as_deref()
                                                == Some(&report.version)
                                            && environment.node.as_deref() == Some(&report.node)
                                            && environment.os.as_deref() == Some(&report.os)
                                            && environment.arch.as_deref() == Some(&report.arch)
                                            && ["install", "start", "load"].iter().all(|check| {
                                                report
                                                    .checks
                                                    .get(*check)
                                                    .is_some_and(|state| state == "pass")
                                            })
                                    });
                        }
                    }
                }
                items.extend(rows)
            }
            let count = items.len();
            (
                items,
                json!({"file":category.file,"parsed":count,"rows":manifest.plugins.len(),"malformed":0,"unresolved":0,"unknownColumns":[]}),
            )
        };
        let _protection = if verified.is_some() {
            Some(self.inner.protection_gate.write().await)
        } else {
            None
        };
        let _guard = self.inner.writer.lock().await;
        let mut tx = self.pool().begin().await?;
        crate::instances::ensure_work_active(&mut tx, &work.id).await?;
        let still_enabled: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM market_sources WHERE id=? AND enabled=1)",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if !still_enabled {
            return Err(invalid());
        }
        if let Some((manifest, signature)) = verified {
            self.accept_registry(&mut tx, &manifest, &bytes, &hash, &signature)
                .await?
        }
        sqlx::query("DELETE FROM market_rows WHERE source=? AND file=?")
            .bind(id)
            .bind(category.file)
            .execute(&mut *tx)
            .await?;
        for item in items {
            save_row(&mut tx, id, category.file, &item).await?
        }
        sqlx::query("INSERT INTO market_documents(source,file,revision,validators,digest,content,synced,diagnostics) VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(source,file) DO UPDATE SET previous=CASE WHEN digest!=excluded.digest THEN content ELSE previous END,revision=excluded.revision,validators=excluded.validators,digest=excluded.digest,content=excluded.content,synced=excluded.synced,diagnostics=excluded.diagnostics").bind(id).bind(category.file).bind(if pin.is_empty(){&hash}else{pin}).bind(serde_json::to_string(&reply.validators)?).bind(&hash).bind(bytes).bind(now()).bind(diagnostics.to_string()).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
}
