use crate::{
    Coordinate, Registry, RegistryPlugin,
    registry::{Checked, hex_id, label, positive_id, slug},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum AdvisoryScope {
    Sources {
        targets: Vec<AdvisoryTarget>,
    },
    Commit {
        commit: String,
    },
    File {
        sha256: String,
    },
    Repository {
        #[serde(rename = "repositoryId")]
        repository_id: String,
        #[serde(rename = "ownerId")]
        owner_id: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AdvisoryTarget {
    pub source_id: String,
    pub evidence: String,
    pub scope: AdvisoryScope,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Advisory {
    pub id: String,
    pub plugin: String,
    pub at: i64,
    pub by: String,
    pub reason: String,
    pub evidence: String,
    pub scope: AdvisoryScope,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Withdrawal {
    pub id: String,
    pub advisory: String,
    pub at: i64,
    pub by: String,
    pub reason: String,
}

impl Registry {
    pub(crate) fn validate_advisories<'a>(&'a self, ids: &mut BTreeSet<&'a String>) -> Checked<()> {
        let (Some(advisories), Some(withdrawals)) = (&self.advisories, &self.withdrawals) else {
            return if self.schema_version == 1
                && self.advisories.is_none()
                && self.withdrawals.is_none()
            {
                Ok(())
            } else {
                Err("REGISTRY_ADVISORY_SCHEMA")
            };
        };
        if !matches!(self.schema_version, 2 | 3)
            || advisories.len() > 4096
            || withdrawals.len() > 4096
        {
            return Err("REGISTRY_ADVISORY_SCHEMA");
        }
        let valid_record = |id: &str, at: i64, by: &str, reason: &str| {
            slug(id)
                && (1..=self.generated_at).contains(&at)
                && label(by, 160)
                && label(reason, 2048)
        };
        for item in advisories {
            let plugin = self
                .plugins
                .iter()
                .find(|plugin| plugin.id == item.plugin)
                .ok_or("REGISTRY_ADVISORY_PLUGIN")?;
            let valid_scope = match &item.scope {
                AdvisoryScope::Sources { targets } => {
                    self.schema_version == 3
                        && !targets.is_empty()
                        && targets.len() <= 64
                        && targets.iter().all(|target| {
                            label(&target.evidence, 2048)
                                && plugin.source(Some(&target.source_id)).is_some()
                                && match &target.scope {
                                    AdvisoryScope::Commit { commit } => hex_id(commit, 40),
                                    AdvisoryScope::File { sha256 } => {
                                        plugin.javascript && hex_id(sha256, 64)
                                    }
                                    AdvisoryScope::Repository {
                                        repository_id,
                                        owner_id,
                                    } => positive_id(repository_id) && positive_id(owner_id),
                                    AdvisoryScope::Sources { .. } => false,
                                }
                        })
                }
                AdvisoryScope::Commit { commit } => hex_id(commit, 40),
                AdvisoryScope::File { sha256 } => plugin.javascript && hex_id(sha256, 64),
                AdvisoryScope::Repository {
                    repository_id,
                    owner_id,
                } => {
                    positive_id(repository_id)
                        && positive_id(owner_id)
                        && plugin
                            .coordinate()
                            .is_some_and(|c| c.repository.starts_with("https://github.com/"))
                }
            };
            if !valid_record(&item.id, item.at, &item.by, &item.reason)
                || !ids.insert(&item.id)
                || !label(&item.evidence, 2048)
                || !valid_scope
            {
                return Err("REGISTRY_ADVISORY");
            }
        }
        let mut withdrawn = BTreeSet::new();
        for item in withdrawals {
            if !valid_record(&item.id, item.at, &item.by, &item.reason)
                || !ids.insert(&item.id)
                || !advisories
                    .iter()
                    .any(|a| a.id == item.advisory && a.at <= item.at)
                || !withdrawn.insert(&item.advisory)
            {
                return Err("REGISTRY_WITHDRAWAL");
            }
        }
        Ok(())
    }

    pub fn signing_domain(&self) -> &'static [u8] {
        match self.schema_version {
            3 => b"Tsukimi plugin registry v3\n",
            2 => b"Tsukimi plugin registry v2\n",
            _ => crate::registry_domain(),
        }
    }

    pub fn active_advisories(&self) -> impl Iterator<Item = (&Advisory, &RegistryPlugin)> {
        self.advisories.iter().flatten().filter_map(|item| {
            if self
                .withdrawals
                .iter()
                .flatten()
                .any(|w| w.advisory == item.id)
            {
                return None;
            }
            self.plugins
                .iter()
                .find(|p| p.id == item.plugin)
                .map(|p| (item, p))
        })
    }
}

impl Advisory {
    pub fn has_repository_targets(&self) -> bool {
        match &self.scope {
            AdvisoryScope::File { .. } => false,
            AdvisoryScope::Sources { targets } => targets
                .iter()
                .any(|target| !matches!(target.scope, AdvisoryScope::File { .. })),
            _ => true,
        }
    }

    pub fn has_file_targets(&self) -> bool {
        match &self.scope {
            AdvisoryScope::File { .. } => true,
            AdvisoryScope::Sources { targets } => targets
                .iter()
                .any(|target| matches!(target.scope, AdvisoryScope::File { .. })),
            _ => false,
        }
    }

    pub fn requires_identity(&self, plugin: &RegistryPlugin, coordinate: &Coordinate) -> bool {
        match &self.scope {
            AdvisoryScope::Repository { .. } => {
                coordinate.repository.starts_with("https://github.com/")
            }
            AdvisoryScope::Sources { targets } => targets.iter().any(|target| {
                matches!(target.scope, AdvisoryScope::Repository { .. })
                    && plugin
                        .source(Some(&target.source_id))
                        .and_then(|source| source.coordinate(plugin.javascript))
                        .is_some_and(|origin| origin.same_host(coordinate))
            }),
            _ => false,
        }
    }

    pub fn known_identity_target(&self, plugin: &RegistryPlugin, coordinate: &Coordinate) -> bool {
        match &self.scope {
            AdvisoryScope::Sources { targets } => targets.iter().any(|target| {
                matches!(target.scope, AdvisoryScope::Repository { .. })
                    && plugin
                        .source(Some(&target.source_id))
                        .is_some_and(|source| source.matches(coordinate, plugin.javascript))
            }),
            _ => plugin
                .source(None)
                .is_some_and(|source| source.matches(coordinate, plugin.javascript)),
        }
    }

    pub fn matches(
        &self,
        plugin: &RegistryPlugin,
        coordinate: Option<&Coordinate>,
        commit: Option<&str>,
        sha256: Option<&str>,
        identity: Option<(&str, &str)>,
    ) -> bool {
        match &self.scope {
            AdvisoryScope::Sources { targets } => targets.iter().any(|target| {
                let Some(source) = plugin.source(Some(&target.source_id)) else {
                    return false;
                };
                if let AdvisoryScope::File { sha256: hash } = &target.scope
                    && coordinate.is_none()
                {
                    return Some(hash.as_str()) == sha256;
                }
                if let AdvisoryScope::Repository {
                    repository_id,
                    owner_id,
                } = &target.scope
                {
                    return identity == Some((repository_id, owner_id))
                        && source
                            .coordinate(plugin.javascript)
                            .zip(coordinate)
                            .is_some_and(|(origin, current)| origin.same_host(current));
                }
                if !coordinate.is_some_and(|coord| source.matches(coord, plugin.javascript)) {
                    return false;
                }
                match &target.scope {
                    AdvisoryScope::Commit { commit: pin } => Some(pin.as_str()) == commit,
                    AdvisoryScope::File { sha256: hash } => Some(hash.as_str()) == sha256,
                    AdvisoryScope::Repository { .. } => false,
                    AdvisoryScope::Sources { .. } => false,
                }
            }),
            AdvisoryScope::File { sha256: hash } => Some(hash.as_str()) == sha256,
            AdvisoryScope::Commit { commit: pin } => {
                Some(pin.as_str()) == commit
                    && coordinate.is_some_and(|c| {
                        std::iter::once(&plugin.url)
                            .chain(&plugin.aliases)
                            .filter_map(|url| crate::coordinate(url, plugin.javascript))
                            .any(|origin| {
                                origin.repository == c.repository
                                    && (origin.path.is_none() || origin.path == c.path)
                            })
                    })
            }
            AdvisoryScope::Repository {
                repository_id,
                owner_id,
            } => {
                identity == Some((repository_id, owner_id))
                    && coordinate.is_some_and(|c| c.repository.starts_with("https://github.com/"))
            }
        }
    }
}
