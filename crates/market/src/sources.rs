use crate::{
    Coordinate, RegistryPlugin, coordinate,
    registry::{Checked, positive_id, slug},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginSource {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub mirrors: Vec<String>,
    pub repository_id: Option<String>,
    pub owner_id: Option<String>,
}

impl RegistryPlugin {
    pub fn source(&self, id: Option<&str>) -> Option<PluginSource> {
        let id = id.unwrap_or("primary");
        if id == "primary" {
            return Some(PluginSource {
                id: id.into(),
                url: self.url.clone(),
                aliases: self.aliases.clone(),
                mirrors: self.mirrors.clone(),
                repository_id: None,
                owner_id: None,
            });
        }
        self.sources.iter().find(|source| source.id == id).cloned()
    }

    pub fn all_sources(&self) -> Vec<PluginSource> {
        let mut sources = vec![self.source(None).expect("primary source always exists")];
        sources.extend(self.sources.clone());
        sources
    }

    pub fn source_for(&self, target: &Coordinate) -> Option<PluginSource> {
        let candidates = self
            .all_sources()
            .into_iter()
            .filter(|source| source.matches(target, self.javascript))
            .collect::<Vec<_>>();
        if let Some(source) = candidates.iter().find(|source| {
            std::iter::once(&source.url)
                .chain(&source.aliases)
                .filter_map(|url| coordinate(url, self.javascript))
                .any(|origin| origin == *target)
        }) {
            return Some(source.clone());
        }
        if candidates.len() == 1 {
            candidates.into_iter().next()
        } else {
            None
        }
    }

    pub(crate) fn validate_sources(&self, version: u32) -> Checked<()> {
        if self.sources.len() > 15 || version < 3 && !self.sources.is_empty() {
            return Err("REGISTRY_SOURCE_VERSION");
        }
        let mut ids = BTreeSet::from(["primary"]);
        for source in &self.sources {
            if !slug(&source.id)
                || !ids.insert(&source.id)
                || source.aliases.len() > 8
                || source.mirrors.len() > 8
            {
                return Err("REGISTRY_SOURCE");
            }
            let coord = coordinate(&source.url, self.javascript).ok_or("REGISTRY_SOURCE")?;
            if ![
                "https://github.com/",
                "https://gitee.com/",
                "https://gitcode.com/",
            ]
            .iter()
            .any(|prefix| coord.repository.starts_with(prefix))
            {
                return Err("REGISTRY_SOURCE_PLATFORM");
            }
            match (&source.repository_id, &source.owner_id) {
                (None, None) => {}
                (Some(repo), Some(owner)) if positive_id(repo) && positive_id(owner) => {}
                _ => return Err("REGISTRY_SOURCE_IDENTITY"),
            }
            for url in source.aliases.iter().chain(&source.mirrors) {
                let alternative = coordinate(url, self.javascript).ok_or("REGISTRY_SOURCE")?;
                if alternative.path != coord.path {
                    return Err("REGISTRY_SOURCE_PATH");
                }
            }
        }
        Ok(())
    }
}

impl PluginSource {
    pub fn coordinate(&self, javascript: bool) -> Option<Coordinate> {
        coordinate(&self.url, javascript)
    }

    pub fn matches(&self, target: &Coordinate, javascript: bool) -> bool {
        std::iter::once(&self.url)
            .chain(&self.aliases)
            .filter_map(|url| coordinate(url, javascript))
            .any(|origin| origin.repository == target.repository && origin.path == target.path)
    }

    pub(crate) fn succeeds(&self, old: &Self, javascript: bool) -> bool {
        old.repository_id
            .as_ref()
            .is_none_or(|id| self.repository_id.as_ref() == Some(id))
            && old
                .owner_id
                .as_ref()
                .is_none_or(|id| self.owner_id.as_ref() == Some(id))
            && self
                .coordinate(javascript)
                .zip(old.coordinate(javascript))
                .is_some_and(|(current, prior)| current.same_host(&prior))
            && old.aliases.iter().all(|url| self.aliases.contains(url))
            && (self.coordinate(javascript) == old.coordinate(javascript)
                || self.aliases.contains(&old.url))
    }
}
