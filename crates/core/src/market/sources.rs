use super::*;
use tsukimi_market::{PluginSource, Registry, trust::Proof};

impl Engine {
    pub(crate) async fn plugin_sources(
        &self,
        id: &str,
        coordinate: Option<&Coordinate>,
    ) -> Result<Vec<Value>> {
        let Some(coordinate) = coordinate else {
            return Ok(Vec::new());
        };
        let mut sources = vec![PluginSource {
            id: "primary".into(),
            url: coordinate
                .file_url(None)
                .unwrap_or_else(|| coordinate.repository.clone()),
            aliases: Vec::new(),
            mirrors: Vec::new(),
            repository_id: None,
            owner_id: None,
        }];
        let javascript = coordinate.path.is_some();
        let mut from_registry = false;
        if let Some(policy) = self.registry_policy()?
            && let Some(row) =
                sqlx::query("SELECT manifest,signature FROM market_trust_state WHERE domain=?")
                    .bind(&policy.registry_id)
                    .fetch_optional(self.pool())
                    .await?
        {
            let bytes: &[u8] = row.get("manifest");
            let manifest = Registry::decode(bytes).map_err(|_| invalid())?;
            if policy
                .verify(
                    &manifest,
                    bytes,
                    row.get("signature"),
                    manifest.generated_at,
                )
                .is_ok()
                && let Some(plugin) = manifest
                    .plugins
                    .iter()
                    .find(|plugin| plugin.source_for(coordinate).is_some())
            {
                sources = plugin.all_sources();
                from_registry = true;
            }
        }
        let mut result = Vec::new();
        for source in sources {
            let coord = if !from_registry {
                coordinate.clone()
            } else {
                source.coordinate(javascript).ok_or_else(invalid)?
            };
            let key = targets::cache_key(id, Some(&source.id));
            let row =
                sqlx::query("SELECT coordinate,proof,resolved,body FROM market_targets WHERE id=?")
                    .bind(key)
                    .fetch_optional(self.pool())
                    .await?;
            let mut proof = Proof::default();
            let mut target = Value::Null;
            if let Some(row) = row
                && serde_json::from_str::<Coordinate>(row.get("coordinate"))? == coord
            {
                proof = serde_json::from_str(row.get("proof"))?;
                proof.fresh = row.get::<i64, _>("resolved") + 15 * 60 * 1000 > now();
                target = serde_json::from_str(row.get("body"))?;
            }
            result.push(json!({"installable":coord.path.is_none() || coord.file_url(None).is_some(),"id":source.id,"url":source.url,"coordinate":coord,"mirrors":source.mirrors,
                "repositoryId":source.repository_id,"ownerId":source.owner_id,"trust":self.trust_coordinate(&coord,&proof).await?,"risk":self.source_risk(&coord,&target).await?,"target":target}));
        }
        Ok(result)
    }

    pub(crate) fn selected_plugin_coordinate(
        item: &Value,
        source_id: Option<&str>,
    ) -> Result<Coordinate> {
        let id = source_id.unwrap_or("primary");
        let source = item["pluginSources"]
            .as_array()
            .and_then(|sources| sources.iter().find(|source| source["id"] == id))
            .ok_or_else(|| {
                CoreError::conflict(
                    "MARKET_SOURCE_CHANGED",
                    "Refresh and select an available plugin source",
                )
            })?;
        input(source["coordinate"].clone())
    }
}
