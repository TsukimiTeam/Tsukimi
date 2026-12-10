use super::*;
use sha2::Digest;
use tsukimi_market::{advertised_refs, git_ref, hex_id, trust::Proof};

#[derive(Clone, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TargetInput {
    pub id: String,
    #[serde(default)]
    pub source_id: Option<String>,
    pub version_kind: String,
    pub version: Option<String>,
    pub confirmed: bool,
}

impl TargetInput {
    pub(crate) fn cache_key(&self) -> String {
        cache_key(&self.id, self.source_id.as_deref())
    }
    pub(crate) fn validate(&self) -> Result<()> {
        require_confirmation(self.confirmed)?;
        if !valid_id(&self.id)
            || self
                .source_id
                .as_ref()
                .is_some_and(|id| !tsukimi_market::slug(id))
            || !matches!(
                self.version_kind.as_str(),
                "latest" | "branch" | "tag" | "commit"
            )
            || (self.version_kind == "latest") != self.version.is_none()
            || self.version.as_deref().is_some_and(|value| {
                if self.version_kind == "commit" {
                    !hex_id(value, 40)
                } else {
                    !git_ref(value)
                }
            })
        {
            return Err(invalid());
        }
        Ok(())
    }
}

fn target_error(code: &str) -> CoreError {
    CoreError::new(
        code,
        "The selected upstream target could not be confirmed",
        422,
    )
}

pub(super) fn cache_key(id: &str, source: Option<&str>) -> String {
    match source {
        None | Some("primary") => id.into(),
        Some(source) => tsukimi_market::stable_id(&format!("{id}:{source}")),
    }
}

async fn metadata(
    network: &NetworkSettings,
    url: &str,
    cancel: &CancellationToken,
) -> Result<(Vec<u8>, bool)> {
    for attempt in 1..=3 {
        let result = tokio::select! {_=cancel.cancelled()=>return Err(target_error("MARKET_CANCELLED")),result=tsukimi_network::read_install_once(network,url,attempt,1024*1024)=>result};
        match result {
            Ok((reply, relayed)) => {
                if relayed
                    && url.ends_with("/info/refs?service=git-upload-pack")
                    && reply.bytes.as_deref().and_then(advertised_refs).is_none()
                {
                    continue;
                }
                return reply
                    .bytes
                    .map(|bytes| (bytes, relayed))
                    .ok_or_else(|| target_error("MARKET_EMPTY_RESPONSE"));
            }
            Err(error) if error.retryable && attempt < 3 => {
                tokio::select! {_=cancel.cancelled()=>return Err(target_error("MARKET_CANCELLED")),_=tokio::time::sleep(Duration::from_secs(attempt as u64))=>{}}
            }
            Err(error) => return Err(error.into()),
        }
    }
    Err(target_error("MARKET_TARGET_UNAVAILABLE"))
}

impl Engine {
    pub(crate) async fn resolve_market_work(
        &self,
        work: &Work,
        network: &NetworkSettings,
        cancel: CancellationToken,
    ) -> Result<Value> {
        let request: TargetInput = input(work.spec.clone())?;
        request.validate()?;
        let item = self.market_item(&request.id, work.actor == "local").await?;
        let coord = Self::selected_plugin_coordinate(&item, request.source_id.as_deref())?;
        let mut network = network.clone();
        if work.actor != "local" {
            network.github_install_relay = None;
        }
        let target = self
            .resolve_market_target(&request, &coord, &network, &cancel)
            .await?;
        if work.actor == "local" {
            let _protection = self.inner.protection_gate.read().await;
            self.guard_resolved(None, &coord, &target, &cancel).await?;
        }
        Ok(target)
    }

    pub(crate) async fn resolve_market_target(
        &self,
        request: &TargetInput,
        coordinate: &Coordinate,
        network: &NetworkSettings,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        let result = self
            .resolve_target_once(request, coordinate, network, cancel)
            .await;
        if result.is_err() {
            let _guard = self.inner.writer.lock().await;
            sqlx::query("UPDATE market_targets SET resolved=0 WHERE id=?")
                .bind(request.cache_key())
                .execute(self.pool())
                .await?;
        }
        result
    }

    async fn resolve_target_once(
        &self,
        request: &TargetInput,
        coordinate: &Coordinate,
        network: &NetworkSettings,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        request.validate()?;
        let mut proof = Proof {
            fresh: true,
            path: coordinate.path.clone(),
            ..Proof::default()
        };
        let mut versions = Vec::new();
        let mut warnings = Vec::new();
        let hosted = tsukimi_market::repository(&coordinate.repository).is_some();
        if hosted {
            let (bytes, relayed_refs) = metadata(
                network,
                &format!(
                    "{}.git/info/refs?service=git-upload-pack",
                    coordinate.repository
                ),
                cancel,
            )
            .await?;
            let refs = advertised_refs(&bytes).ok_or_else(|| target_error("MARKET_REF_INVALID"))?;
            for (branch, pin) in refs.heads.iter().take(100) {
                versions.push(json!({"kind":"branch","name":branch,"commit":pin}));
            }
            for (tag, pin) in refs.tags.iter().take(100) {
                versions.push(json!({"kind":"tag","name":tag,"commit":pin}));
            }
            let (pin, branch, tag) = match request.version_kind.as_str() {
                "latest" => {
                    if let Some(reference) = coordinate
                        .reference
                        .as_ref()
                        .filter(|reference| hex_id(reference, 40))
                    {
                        (
                            reference.clone(),
                            refs.heads
                                .iter()
                                .find(|(_, head)| *head == reference)
                                .map(|(branch, _)| branch.clone()),
                            false,
                        )
                    } else {
                        let branch = coordinate
                            .reference
                            .as_ref()
                            .or(refs.default_branch.as_ref())
                            .ok_or_else(|| target_error("MARKET_DEFAULT_BRANCH_UNKNOWN"))?;
                        let pin = refs
                            .heads
                            .get(branch)
                            .ok_or_else(|| target_error("MARKET_REF_MISSING"))?;
                        (pin.clone(), Some(branch.clone()), false)
                    }
                }
                "branch" => {
                    let branch = request.version.as_ref().ok_or_else(invalid)?;
                    (
                        refs.heads
                            .get(branch)
                            .ok_or_else(|| target_error("MARKET_REF_MISSING"))?
                            .clone(),
                        Some(branch.clone()),
                        false,
                    )
                }
                "tag" => (
                    refs.tags
                        .get(request.version.as_ref().ok_or_else(invalid)?)
                        .ok_or_else(|| target_error("MARKET_REF_MISSING"))?
                        .clone(),
                    None,
                    true,
                ),
                "commit" => {
                    let pin = request.version.as_ref().ok_or_else(invalid)?;
                    (
                        pin.clone(),
                        refs.heads
                            .iter()
                            .find(|(_, head)| *head == pin)
                            .map(|(branch, _)| branch.clone()),
                        false,
                    )
                }
                _ => return Err(invalid()),
            };
            proof.remote_member = !relayed_refs && (branch.is_some() || tag);
            if relayed_refs {
                warnings.push("Git references came from the installation relay; branch membership is unconfirmed".into());
            }
            proof.pin = Some(pin);
            proof.branch = branch.filter(|_| !relayed_refs);
            proof.tag = tag && !relayed_refs;
            if coordinate.repository.starts_with("https://github.com/") {
                let slug = coordinate
                    .repository
                    .trim_start_matches("https://github.com/");
                match metadata(network,&format!("https://api.github.com/repos/{slug}"),cancel).await {
                    Ok((bytes, _))=>{
                        let repository:Value=serde_json::from_slice(&bytes).map_err(|_|target_error("MARKET_IDENTITY_INVALID"))?;
                        if tsukimi_market::repository(repository["html_url"].as_str().unwrap_or("")).as_ref()==Some(&coordinate.repository) && repository["fork"].is_boolean() {
                            proof.repository_id=repository["id"].as_u64().map(|id|id.to_string());
                            proof.owner_id=repository["owner"]["id"].as_u64().map(|id|id.to_string());
                        }
                    },
                    Err(_)=>warnings.push("Repository identity API unavailable; historical trust is not proof for this target".to_owned()),
                }
                if proof.repository_id.is_some()
                    && let Some(policy) = self.registry_policy()?
                    && let Some(row) = sqlx::query(
                        "SELECT manifest,signature FROM market_trust_state WHERE domain=?",
                    )
                    .bind(&policy.registry_id)
                    .fetch_optional(self.pool())
                    .await?
                {
                    let manifest = tsukimi_market::Registry::decode(row.get("manifest"))
                        .map_err(target_error)?;
                    if policy
                        .verify(
                            &manifest,
                            row.get("manifest"),
                            row.get("signature"),
                            now() / 1000,
                        )
                        .is_ok()
                    {
                        let anchors: BTreeSet<_> = manifest
                            .plugins
                            .iter()
                            .filter_map(|entry| {
                                entry.source_for(coordinate).map(|source| (entry, source))
                            })
                            .flat_map(|(entry, source)| {
                                manifest.records.iter().filter(move |record| {
                                    record.plugin == entry.id
                                        && record.source_id.as_deref().unwrap_or("primary")
                                            == source.id
                                })
                            })
                            .flat_map(|record| record.scope.anchors.values().cloned())
                            .take(8)
                            .collect();
                        for anchor in anchors {
                            if proof.pin.as_deref() == Some(&anchor) {
                                proof.proven_ancestors.push(anchor);
                                continue;
                            }
                            let url = format!(
                                "https://api.github.com/repos/{slug}/compare/{anchor}...{}?per_page=1",
                                proof.pin.as_deref().ok_or_else(invalid)?
                            );
                            if let Ok((bytes, _)) = metadata(network, &url, cancel).await
                                && let Ok(comparison) = serde_json::from_slice::<Value>(&bytes)
                            {
                                let merge_base = comparison["merge_base_commit"]["sha"].as_str();
                                let status = comparison["status"].as_str();
                                if merge_base == Some(&anchor)
                                    && matches!(status, Some("ahead" | "identical"))
                                {
                                    proof.proven_ancestors.push(anchor.clone());
                                }
                                if merge_base == proof.pin.as_deref()
                                    && matches!(status, Some("behind" | "identical"))
                                {
                                    proof.proven_descendants.push(anchor);
                                }
                            }
                        }
                    }
                }
            } else {
                warnings.push("Stable repository/owner identity is not yet available for this hosting provider; continuous trust remains unknown".to_owned())
            }
        } else if request.version_kind != "latest" {
            return Err(target_error("MARKET_DIRECT_FILE_HAS_NO_GIT_REF"));
        }
        let mut preview = None;
        let mut truncated = false;
        if coordinate.path.is_some() {
            let url = coordinate
                .file_url(proof.pin.as_deref())
                .ok_or_else(invalid)?;
            let (bytes, relayed) = metadata(network, &url, cancel).await?;
            proof.relayed_file = relayed;
            if relayed {
                warnings.push("File bytes received via the GitHub installation relay; only an independently signed file hash proves this content".into());
            }
            let text = tsukimi_framework::plugins::javascript::validate_javascript(&bytes)?;
            proof.sha256 = Some(format!("{:x}", sha2::Sha256::digest(&bytes)));
            let mut end = text.len().min(64 * 1024);
            while !text.is_char_boundary(end) {
                end -= 1
            }
            truncated = end < text.len();
            preview = Some(text[..end].to_owned());
        }
        let trust = self.trust_coordinate(coordinate, &proof).await?;
        let response = json!({"sourceId":request.source_id.as_deref().unwrap_or("primary"),"id":request.id,"coordinate":coordinate,"commit":proof.pin,"branch":proof.branch,"sha256":proof.sha256,"versions":versions,"preview":preview,"previewTruncated":truncated,"trust":trust,"resolvedAt":now(),"warnings":warnings,"repositoryId":proof.repository_id,"ownerId":proof.owner_id});
        let _guard = self.inner.writer.lock().await;
        let mut tx = self.pool().begin().await?;
        if proof.remote_member
            && let (Some(pin), Some(repository), Some(owner)) =
                (&proof.pin, &proof.repository_id, &proof.owner_id)
        {
            // Only official refs and platform identity can establish this offline binding.
            sqlx::query("INSERT INTO plugin_security_identity(repository,pin,repository_id,owner_id) VALUES(?,?,?,?) ON CONFLICT(repository,pin) DO UPDATE SET repository_id=excluded.repository_id,owner_id=excluded.owner_id")
                .bind(&coordinate.repository).bind(pin).bind(repository).bind(owner).execute(&mut *tx).await?;
        }
        sqlx::query("INSERT INTO market_targets(id,coordinate,proof,resolved,body) VALUES(?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET coordinate=excluded.coordinate,proof=excluded.proof,resolved=excluded.resolved,body=excluded.body")
            .bind(request.cache_key()).bind(serde_json::to_string(coordinate)?).bind(serde_json::to_string(&proof)?).bind(now()).bind(response.to_string()).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(response)
    }
}
