use super::*;
use sha2::Digest;
use std::path::PathBuf;
use tsukimi_market::{
    Policy, Registry,
    trust::{Proof, evaluate},
};

const OFFICIAL_REGISTRY_POLICY: &str =
    include_str!("../../../../manifests/plugins/registry.policy.json");

impl Engine {
    pub(crate) async fn reviewed_market_mirror(
        &self,
        coordinate: &Coordinate,
        url: &str,
    ) -> Result<String> {
        let policy = self
            .registry_policy()?
            .ok_or_else(|| trust_error("PLUGIN_MIRROR_UNVERIFIED"))?;
        let row = sqlx::query("SELECT manifest,signature FROM market_trust_state WHERE domain=?")
            .bind(&policy.registry_id)
            .fetch_optional(self.pool())
            .await?
            .ok_or_else(|| trust_error("PLUGIN_MIRROR_UNVERIFIED"))?;
        let bytes: &[u8] = row.get("manifest");
        let manifest = Registry::decode(bytes).map_err(trust_error)?;
        policy
            .verify(&manifest, bytes, row.get("signature"), now() / 1000)
            .map_err(trust_error)?;
        if coordinate.path.is_some() {
            return Err(trust_error("PLUGIN_MIRROR_UNVERIFIED"));
        }
        let mirror = tsukimi_market::repository(url).ok_or_else(invalid)?;
        if manifest.plugins.iter().any(|entry| {
            entry.source_for(coordinate).is_some_and(|source| {
                source
                    .mirrors
                    .iter()
                    .any(|listed| tsukimi_market::repository(listed).as_ref() == Some(&mirror))
            })
        }) {
            return Ok(format!("{mirror}.git"));
        }
        Err(trust_error("PLUGIN_MIRROR_UNVERIFIED"))
    }
    pub(crate) fn registry_policy(&self) -> Result<Option<Policy>> {
        #[cfg(test)]
        if let Some(policy) = self
            .inner
            .market_test_policy
            .lock()
            .map_err(|_| CoreError::internal())?
            .clone()
        {
            return Ok(Some(policy));
        }
        let Some(value) = std::env::var_os("TSUKIMI_PLUGIN_REGISTRY_POLICY") else {
            let policy: Policy =
                serde_json::from_str(OFFICIAL_REGISTRY_POLICY).map_err(|_| invalid())?;
            json_endpoint(&policy.url)?;
            return Ok(Some(policy));
        };
        if let Some(raw) = value.to_str() {
            let trimmed = raw.trim();
            if trimmed.is_empty()
                || trimmed.eq_ignore_ascii_case("none")
                || trimmed.eq_ignore_ascii_case("disabled")
                || trimmed.eq_ignore_ascii_case("off")
            {
                return Ok(None);
            }
        }
        let path = PathBuf::from(value);
        let parent = path.parent().ok_or_else(invalid)?;
        let root = tsukimi_framework::ProjectRoot::open(parent)?;
        let bytes = root.read_bytes(
            path.file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(invalid)?,
            16384,
        )?;
        let policy: Policy = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        json_endpoint(&policy.url)?;
        Ok(Some(policy))
    }
    pub(crate) async fn configure_market_registry(&self) -> Result<()> {
        if let Some(policy) = self.registry_policy()? {
            sqlx::query("INSERT INTO market_sources(id,kind,location,branch) VALUES('maintainer','maintainer',?,'') ON CONFLICT(id) DO UPDATE SET location=excluded.location,enabled=1").bind(policy.url).execute(self.pool()).await?;
        } else {
            sqlx::query("UPDATE market_sources SET enabled=0 WHERE id='maintainer'")
                .execute(self.pool())
                .await?;
        }
        Ok(())
    }
    pub(super) async fn accept_registry(
        &self,
        tx: &mut Transaction<'_, Sqlite>,
        manifest: &Registry,
        bytes: &[u8],
        hash: &str,
        signature: &str,
    ) -> Result<()> {
        let policy = self
            .registry_policy()?
            .ok_or_else(|| trust_error("REGISTRY_NOT_CONFIGURED"))?;
        policy
            .verify(manifest, bytes, signature, now() / 1000)
            .map_err(trust_error)?;
        if format!("{:x}", sha2::Sha256::digest(bytes)) != hash {
            return Err(trust_error("REGISTRY_CONTENT_MISMATCH"));
        }
        if let Some(row) = sqlx::query("SELECT * FROM market_trust_state WHERE domain=?")
            .bind(&manifest.registry_id)
            .fetch_optional(&mut **tx)
            .await?
        {
            if row.get::<i64, _>("sequence") == manifest.sequence
                && row.get::<&str, _>("digest") == hash
            {
                return Ok(());
            }
            let prior = Registry::decode(row.get("manifest")).map_err(trust_error)?;
            manifest.successor(&prior).map_err(trust_error)?;
        }
        crate::protection::accept_rules(tx, manifest).await?;
        for plugin in &manifest.plugins {
            let coordinate = plugin.coordinate().ok_or_else(invalid)?;
            let primary = stable_id(&coordinate.identity());
            let mut identities = vec![primary.clone()];
            identities.extend(
                plugin
                    .aliases
                    .iter()
                    .chain(&plugin.mirrors)
                    .filter_map(|url| tsukimi_market::coordinate(url, plugin.javascript))
                    .map(|coordinate| stable_id(&coordinate.identity())),
            );
            for source in &plugin.sources {
                identities.extend(
                    std::iter::once(&source.url)
                        .chain(&source.aliases)
                        .filter_map(|url| tsukimi_market::coordinate(url, plugin.javascript))
                        .map(|coordinate| stable_id(&coordinate.identity())),
                );
            }
            let mut canonical = None;
            let historical = std::iter::once(primary.clone()).chain(
                plugin
                    .aliases
                    .iter()
                    .filter_map(|url| tsukimi_market::coordinate(url, plugin.javascript))
                    .map(|coordinate| stable_id(&coordinate.identity())),
            );
            for alias in historical {
                canonical = sqlx::query_scalar::<_, String>(
                    "SELECT canonical_id FROM market_aliases WHERE alias=? AND domain=?",
                )
                .bind(alias)
                .bind(&manifest.registry_id)
                .fetch_optional(&mut **tx)
                .await?;
                if canonical.is_some() {
                    break;
                }
            }
            let canonical = canonical.unwrap_or(primary);
            for alias in identities {
                let assigned = sqlx::query("INSERT INTO market_aliases VALUES(?,?,?) ON CONFLICT(alias) DO UPDATE SET canonical_id=excluded.canonical_id WHERE market_aliases.domain=excluded.domain")
                    .bind(&alias)
                    .bind(&canonical)
                    .bind(&manifest.registry_id)
                    .execute(&mut **tx)
                    .await?.rows_affected();
                if assigned == 0 {
                    return Err(trust_error("REGISTRY_IDENTITY_CONFLICT"));
                }
                sqlx::query("UPDATE OR IGNORE market_rows SET id=? WHERE id=?")
                    .bind(&canonical)
                    .bind(&alias)
                    .execute(&mut **tx)
                    .await?;
                if alias != canonical {
                    sqlx::query("DELETE FROM market_rows WHERE id=?")
                        .bind(alias)
                        .execute(&mut **tx)
                        .await?;
                }
            }
        }
        sqlx::query("INSERT INTO market_trust_state VALUES(?,?,?,?,?) ON CONFLICT(domain) DO UPDATE SET sequence=excluded.sequence,digest=excluded.digest,manifest=excluded.manifest,signature=excluded.signature").bind(&manifest.registry_id).bind(manifest.sequence).bind(hash).bind(bytes).bind(signature).execute(&mut **tx).await?;
        Ok(())
    }
    pub(super) async fn market_trust(&self, id: &str) -> Result<Value> {
        if let Some(row) =
            sqlx::query("SELECT coordinate,proof,resolved FROM market_targets WHERE id=?")
                .bind(id)
                .fetch_optional(self.pool())
                .await?
        {
            let coordinate: Coordinate = serde_json::from_str(row.get("coordinate"))?;
            let mut proof: Proof = serde_json::from_str(row.get("proof"))?;
            proof.fresh = row.get::<i64, _>("resolved") + 15 * 60 * 1000 > now();
            return self.trust_coordinate(&coordinate, &proof).await;
        }
        self.trust_for(id, &Proof::default()).await
    }
    pub(crate) async fn trust_coordinate(
        &self,
        coord: &Coordinate,
        proof: &Proof,
    ) -> Result<Value> {
        let none = |state: &str| json!({"state":state,"mode":null,"recordId":null,"records":[],"revocations":[]});
        let Some(policy) = self.registry_policy()? else {
            return Ok(none("unverified"));
        };
        let Some(row) = sqlx::query("SELECT * FROM market_trust_state WHERE domain=?")
            .bind(&policy.registry_id)
            .fetch_optional(self.pool())
            .await?
        else {
            return Ok(none("unknown"));
        };
        let bytes: &[u8] = row.get("manifest");
        let manifest = Registry::decode(bytes).map_err(trust_error)?;
        let current = policy.verify(&manifest, bytes, row.get("signature"), now() / 1000);
        if current.is_err()
            && policy
                .verify(
                    &manifest,
                    bytes,
                    row.get("signature"),
                    manifest.generated_at,
                )
                .is_err()
        {
            return Ok(none(if manifest.expires_at <= now() / 1000 {
                "expired"
            } else {
                "unknown"
            }));
        }
        let Some(entry) = tsukimi_market::trust::entry_for(&manifest, coord, proof) else {
            return Ok(none("unverified"));
        };
        let mut value = serde_json::to_value(evaluate(&manifest, coord, proof, now() / 1000))?;
        if let Err(code) = current {
            value["state"] = json!(if matches!(
                code,
                "REGISTRY_EXPIRED_OR_WRONG_DOMAIN" | "REGISTRY_KEY_EXPIRED"
            ) {
                "expired"
            } else {
                "unknown"
            });
            value["mode"] = Value::Null;
            value["recordId"] = Value::Null;
        }
        value["records"] = json!(
            manifest
                .records
                .iter()
                .filter(|record| record.plugin == entry.id
                    && entry.source_for(coord).is_some_and(|source| record
                        .source_id
                        .as_deref()
                        .unwrap_or("primary")
                        == source.id))
                .collect::<Vec<_>>()
        );
        value["revocations"] = json!(
            manifest
                .revocations
                .iter()
                .filter(|record| record.plugin == entry.id
                    && entry.source_for(coord).is_some_and(|source| record
                        .source_id
                        .as_deref()
                        .unwrap_or("primary")
                        == source.id))
                .collect::<Vec<_>>()
        );
        Ok(value)
    }
    pub(super) async fn trust_for(&self, id: &str, proof: &Proof) -> Result<Value> {
        if let Some(body)=sqlx::query_scalar::<_,String>("SELECT body FROM market_rows WHERE id=? ORDER BY CASE source WHEN 'maintainer' THEN 0 WHEN 'community' THEN 1 ELSE 2 END LIMIT 1").bind(id).fetch_optional(self.pool()).await? {
            let item:Item=serde_json::from_str(&body)?;
            if let Some(coordinate)=item.coordinate {return self.trust_coordinate(&coordinate,proof).await;}
        }
        let none = |state: &str| json!({"state":state,"mode":null,"recordId":null,"records":[],"revocations":[]});
        let Some(policy) = self.registry_policy()? else {
            return Ok(none("unverified"));
        };
        let Some(row) = sqlx::query("SELECT * FROM market_trust_state WHERE domain=?")
            .bind(&policy.registry_id)
            .fetch_optional(self.pool())
            .await?
        else {
            return Ok(none("unknown"));
        };
        let bytes: &[u8] = row.get("manifest");
        let manifest = Registry::decode(bytes).map_err(trust_error)?;
        let timestamp = now() / 1000;
        if policy
            .verify(&manifest, bytes, row.get("signature"), timestamp)
            .is_err()
        {
            return Ok(none(if manifest.expires_at <= timestamp {
                "expired"
            } else {
                "unknown"
            }));
        }
        let Some((entry, coord)) = manifest
            .plugins
            .iter()
            .filter_map(|entry| Some((entry, entry.coordinate()?)))
            .find(|(_, coord)| stable_id(&coord.identity()) == id)
        else {
            return Ok(none("unverified"));
        };
        let mut value = serde_json::to_value(evaluate(&manifest, &coord, proof, timestamp))?;
        value["records"] = json!(
            manifest
                .records
                .iter()
                .filter(|record| record.plugin == entry.id)
                .collect::<Vec<_>>()
        );
        value["revocations"] = json!(
            manifest
                .revocations
                .iter()
                .filter(|record| record.plugin == entry.id)
                .collect::<Vec<_>>()
        );
        Ok(value)
    }
}
fn trust_error(code: &str) -> CoreError {
    CoreError::new(code, "Plugin registry trust checks failed", 422)
}
