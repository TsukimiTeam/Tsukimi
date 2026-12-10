use crate::{Coordinate, Link, coordinate};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type Checked<T> = Result<T, &'static str>;
pub const DOMAIN: &[u8] = b"Tsukimi plugin registry v1\n";
pub fn hex_id(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
pub(crate) fn label(value: &str, limit: usize) -> bool {
    !value.trim().is_empty() && value.len() <= limit && !value.chars().any(char::is_control)
}
pub fn slug(value: &str) -> bool {
    label(value, 96)
        && !value.starts_with('-')
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_".contains(&byte))
}
pub(crate) fn positive_id(value: &str) -> bool {
    value.len() <= 32
        && !value.is_empty()
        && !value.starts_with('0')
        && value.bytes().all(|byte| byte.is_ascii_digit())
}
pub fn git_ref(value: &str) -> bool {
    label(value, 200)
        && !value.starts_with('-')
        && value != "@"
        && !value.contains(['~', '^', ':', '?', '*', '[', '\\', ' '])
        && !value.contains("@{")
        && !value.contains("..")
        && value.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with('.')
                && !part.ends_with(".lock")
        })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Repository,
    Branch,
    Commit,
    FileHash,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Compatibility {
    pub framework: String,
    pub version: Option<String>,
    pub node: Option<String>,
    pub os: Option<String>,
    pub arch: Option<String>,
    pub source: String,
    pub tested: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Metadata {
    pub environment: Vec<Compatibility>,
    pub install_notes: String,
    pub risks: Vec<String>,
    pub mirrors: Vec<String>,
    pub compatibility_notes: Vec<String>,
    pub icon: Option<String>,
    pub default_branch: Option<String>,
    pub tag: Option<String>,
    pub commit: Option<String>,
    pub sha256: Option<String>,
    pub dependencies: Option<BTreeMap<String, String>>,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Scope {
    pub repository_id: String,
    pub owner_id: String,
    pub future: bool,
    pub existing: bool,
    pub all_branches: bool,
    pub tags: bool,
    pub branches: Vec<String>,
    pub commits: Vec<String>,
    pub anchors: BTreeMap<String, String>,
    pub path: Option<String>,
    pub sha256: Option<String>,
    pub excluded_branches: Vec<String>,
    pub excluded_commits: Vec<String>,
    pub excluded_files: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Report {
    pub date: i64,
    pub reviewer: String,
    pub framework: String,
    pub version: String,
    pub os: String,
    pub arch: String,
    pub node: String,
    pub checks: BTreeMap<String, String>,
    pub notes: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Record {
    pub id: String,
    pub plugin: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    pub mode: Mode,
    pub scope: Scope,
    pub granted_at: i64,
    pub granted_by: String,
    pub expires_at: Option<i64>,
    pub reason: String,
    #[serde(default)]
    pub restores: Vec<String>,
    #[serde(default)]
    pub supersedes: Vec<String>,
    #[serde(default)]
    pub tests: Vec<Report>,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Revocation {
    pub id: String,
    pub plugin: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    pub at: i64,
    pub by: String,
    pub reason: String,
    pub branch: Option<String>,
    pub commit: Option<String>,
    pub path: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RegistryPlugin {
    pub id: String,
    pub name: String,
    pub url: String,
    pub javascript: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<crate::PluginSource>,
    #[serde(default)]
    pub authors: Vec<Link>,
    pub description: String,
    pub categories: Vec<String>,
    #[serde(default)]
    pub mirrors: Vec<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default = "listed")]
    pub listed: bool,
    #[serde(default)]
    pub compatibility: Vec<String>,
    #[serde(default)]
    pub risks: Vec<String>,
    #[serde(default)]
    pub install_notes: String,
    #[serde(default)]
    pub metadata: Metadata,
    #[serde(default)]
    pub tests: Vec<Report>,
}
fn listed() -> bool {
    true
}
impl RegistryPlugin {
    pub fn coordinate(&self) -> Option<Coordinate> {
        coordinate(&self.url, self.javascript)
    }
    pub fn matches(&self, target: &Coordinate) -> bool {
        self.coordinate()
            .as_ref()
            .is_some_and(|entry| same_target(entry, target))
            || self.aliases.iter().any(|alias| {
                coordinate(alias, self.javascript)
                    .as_ref()
                    .is_some_and(|entry| same_target(entry, target))
            })
    }
}
fn same_target(entry: &Coordinate, target: &Coordinate) -> bool {
    entry.repository == target.repository
        && entry.path == target.path
        && (entry.reference.is_none() || entry.reference == target.reference)
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Registry {
    pub schema_version: u32,
    pub registry_id: String,
    pub sequence: i64,
    pub generated_at: i64,
    pub expires_at: i64,
    pub key_id: String,
    pub plugins: Vec<RegistryPlugin>,
    pub records: Vec<Record>,
    pub revocations: Vec<Revocation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advisories: Option<Vec<crate::Advisory>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdrawals: Option<Vec<crate::Withdrawal>>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Key {
    pub id: String,
    pub public_key: String,
    pub not_before: i64,
    pub not_after: i64,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Policy {
    pub registry_id: String,
    pub url: String,
    pub keys: Vec<Key>,
}
impl Registry {
    pub fn decode(bytes: &[u8]) -> Checked<Self> {
        if bytes.len() > 1024 * 1024 {
            return Err("REGISTRY_TOO_LARGE");
        }
        let manifest: Self = serde_json::from_slice(bytes).map_err(|_| "REGISTRY_SCHEMA")?;
        manifest.validate()?;
        Ok(manifest)
    }
    pub fn validate(&self) -> Checked<()> {
        if !matches!(self.schema_version, 1..=3)
            || !slug(&self.registry_id)
            || !slug(&self.key_id)
            || self.sequence <= 0
            || self.generated_at <= 0
            || self.expires_at <= self.generated_at
            || self.expires_at - self.generated_at > 31 * 86400
            || self.plugins.len() > 2048
            || self.records.len() > 4096
            || self.revocations.len() > 4096
        {
            return Err("REGISTRY_HEADER");
        }
        let mut identities = BTreeSet::new();
        let mut plugins = BTreeMap::new();
        let mut mirrors = BTreeSet::new();
        for plugin in &self.plugins {
            plugin.validate_sources(self.schema_version)?;
            if plugin.tests.len() > 64
                || plugin
                    .tests
                    .iter()
                    .any(|report| !valid_report(report, self.generated_at))
            {
                return Err("REGISTRY_TEST_RECORD");
            }
            if plugin.metadata.environment.len() > 32
                || plugin.metadata.environment.iter().any(|scope| {
                    !matches!(scope.framework.as_str(), "miao" | "trss")
                        || !label(&scope.source, 256)
                        || scope
                            .version
                            .iter()
                            .chain(&scope.node)
                            .chain(&scope.os)
                            .chain(&scope.arch)
                            .any(|value| !label(value, 100))
                })
                || plugin
                    .metadata
                    .icon
                    .as_deref()
                    .is_some_and(|url| !valid_link(url))
                || plugin
                    .metadata
                    .default_branch
                    .as_deref()
                    .is_some_and(|branch| !git_ref(branch))
                || plugin
                    .metadata
                    .commit
                    .as_deref()
                    .is_some_and(|commit| !hex_id(commit, 40))
                || plugin
                    .metadata
                    .sha256
                    .as_deref()
                    .is_some_and(|hash| !hex_id(hash, 64))
                || plugin
                    .metadata
                    .tag
                    .as_deref()
                    .is_some_and(|tag| !git_ref(tag))
                || plugin.metadata.install_notes.len() > 4096
                || plugin.metadata.dependencies.as_ref().is_some_and(|deps| {
                    deps.len() > 256
                        || deps
                            .iter()
                            .any(|(name, version)| !label(name, 256) || !label(version, 256))
                })
            {
                return Err("REGISTRY_METADATA");
            }
            let coord = plugin.coordinate().ok_or("REGISTRY_COORDINATE")?;
            if !slug(&plugin.id)
                || !label(&plugin.name, 256)
                || plugin.description.len() > 4096
                || plugin.install_notes.len() > 4096
                || plugin.categories.len() > 12
                || plugin.categories.iter().any(|value| !label(value, 48))
                || plugin.authors.len() > 24
                || plugin.authors.iter().any(|author| {
                    !label(&author.text, 160) || !author.url.is_empty() && !valid_link(&author.url)
                })
                || plugin
                    .risks
                    .iter()
                    .chain(&plugin.compatibility)
                    .any(|value| !label(value, 1024))
                || plugin.mirrors.len() > 8
                || !identities.insert(coord.identity())
                || plugins.insert(&plugin.id, coord).is_some()
            {
                return Err("REGISTRY_PLUGIN");
            }
            for mirror in plugin.mirrors.iter().chain(&plugin.aliases) {
                let target = coordinate(mirror, plugin.javascript).ok_or("REGISTRY_MIRROR")?;
                if target.path != plugin.coordinate().and_then(|entry| entry.path)
                    || !mirrors.insert(target.identity())
                {
                    return Err("REGISTRY_MIRROR");
                }
            }
        }
        if !identities.is_disjoint(&mirrors) {
            return Err("REGISTRY_MIRROR");
        }
        let mut source_identities = identities.union(&mirrors).cloned().collect::<BTreeSet<_>>();
        for plugin in &self.plugins {
            for source in &plugin.sources {
                for url in std::iter::once(&source.url)
                    .chain(&source.aliases)
                    .chain(&source.mirrors)
                {
                    let coord = coordinate(url, plugin.javascript).ok_or("REGISTRY_SOURCE")?;
                    if !source_identities.insert(coord.identity()) {
                        return Err("REGISTRY_SOURCE_COLLISION");
                    }
                }
            }
        }
        let mut ids = BTreeSet::new();
        for record in &self.records {
            let plugin = self
                .plugins
                .iter()
                .find(|p| p.id == record.plugin)
                .ok_or("REGISTRY_RECORD_PLUGIN")?;
            let source = plugin
                .source(record.source_id.as_deref())
                .ok_or("REGISTRY_RECORD_SOURCE")?;
            let coord = source
                .coordinate(plugin.javascript)
                .ok_or("REGISTRY_RECORD_SOURCE")?;
            if self.schema_version < 3 && record.source_id.is_some() {
                return Err("REGISTRY_SOURCE_VERSION");
            }
            let scope = &record.scope;
            if !slug(&record.id)
                || !ids.insert(&record.id)
                || !label(&record.granted_by, 160)
                || !label(&record.reason, 2048)
                || record.granted_at <= 0
                || record.granted_at > self.generated_at
                || record
                    .expires_at
                    .is_some_and(|end| end <= record.granted_at)
                || scope.path.as_ref() != coord.path.as_ref()
                || scope
                    .commits
                    .iter()
                    .chain(&scope.excluded_commits)
                    .chain(scope.anchors.values())
                    .any(|pin| !hex_id(pin, 40))
                || scope
                    .branches
                    .iter()
                    .chain(&scope.excluded_branches)
                    .chain(scope.anchors.keys())
                    .any(|branch| !git_ref(branch))
                || scope.excluded_files.iter().any(|path| !safe_path(path))
                || scope.branches.len() > 64
                || scope.commits.len() > 512
                || scope.excluded_commits.len() > 512
                || scope.excluded_branches.len() > 64
                || scope.anchors.len() > 64
                || record.restores.len() > 128
                || record.tests.len() > 64
            {
                return Err("REGISTRY_RECORD");
            }
            if record.mode != Mode::FileHash
                && (!positive_id(&scope.repository_id) || !positive_id(&scope.owner_id))
            {
                return Err("REGISTRY_IDENTITY_REQUIRED");
            }
            let valid = match record.mode {
                Mode::Repository => {
                    scope.sha256.is_none()
                        && (scope.all_branches || !scope.branches.is_empty() || scope.tags)
                        && (scope.existing || scope.future || !scope.commits.is_empty())
                }
                Mode::Branch => {
                    scope.sha256.is_none()
                        && !scope.all_branches
                        && !scope.tags
                        && !scope.branches.is_empty()
                        && scope
                            .branches
                            .iter()
                            .all(|branch| scope.anchors.contains_key(branch))
                        && (scope.existing || scope.future || !scope.commits.is_empty())
                }
                Mode::Commit => {
                    !scope.commits.is_empty()
                        && !scope.future
                        && !scope.existing
                        && !scope.all_branches
                        && !scope.tags
                        && scope.branches.is_empty()
                        && scope.anchors.is_empty()
                        && scope.sha256.is_none()
                }
                Mode::FileHash => {
                    scope.path.is_some()
                        && scope
                            .sha256
                            .as_deref()
                            .is_some_and(|value| hex_id(value, 64))
                        && !scope.future
                        && !scope.existing
                        && !scope.all_branches
                        && !scope.tags
                        && scope.branches.is_empty()
                        && scope.commits.is_empty()
                        && scope.anchors.is_empty()
                }
            };
            if !valid {
                return Err("REGISTRY_SCOPE");
            }
            for report in &record.tests {
                if report.date <= 0
                    || report.date > self.generated_at
                    || !label(&report.reviewer, 160)
                    || report.checks.is_empty()
                    || report.checks.iter().any(|(check, state)| {
                        !matches!(
                            check.as_str(),
                            "source" | "install" | "dependencies" | "start" | "load" | "guoba"
                        ) || !matches!(
                            state.as_str(),
                            "pass" | "fail" | "partial" | "not_run" | "not_applicable"
                        )
                    })
                {
                    return Err("REGISTRY_TEST_RECORD");
                }
            }
        }
        for revoke in &self.revocations {
            if self.schema_version < 3 && revoke.source_id.is_some()
                || !self.plugins.iter().any(|plugin| {
                    plugin.id == revoke.plugin
                        && plugin.source(revoke.source_id.as_deref()).is_some()
                })
            {
                return Err("REGISTRY_RECORD_SOURCE");
            }
            if !slug(&revoke.id)
                || !ids.insert(&revoke.id)
                || !plugins.contains_key(&revoke.plugin)
                || !label(&revoke.by, 160)
                || !label(&revoke.reason, 2048)
                || revoke.at <= 0
                || revoke.at > self.generated_at
                || revoke
                    .branch
                    .as_deref()
                    .is_some_and(|branch| !git_ref(branch))
                || revoke.commit.as_deref().is_some_and(|pin| !hex_id(pin, 40))
                || revoke.path.as_deref().is_some_and(|path| !safe_path(path))
            {
                return Err("REGISTRY_REVOCATION");
            }
        }
        for record in &self.records {
            if record.restores.iter().any(|id| {
                !self.revocations.iter().any(|rev| {
                    rev.id == *id
                        && rev.plugin == record.plugin
                        && rev.source_id.as_deref().unwrap_or("primary")
                            == record.source_id.as_deref().unwrap_or("primary")
                        && rev.at < record.granted_at
                })
            }) || record.supersedes.len() > 128
                || record.supersedes.iter().any(|id| {
                    !self.records.iter().any(|old| {
                        old.id == *id
                            && old.plugin == record.plugin
                            && old.source_id.as_deref().unwrap_or("primary")
                                == record.source_id.as_deref().unwrap_or("primary")
                            && old.granted_at < record.granted_at
                    })
                })
            {
                return Err("REGISTRY_RESTORE");
            }
        }
        self.validate_advisories(&mut ids)
    }
    pub fn successor(&self, prior: &Self) -> Checked<()> {
        if self.registry_id != prior.registry_id
            || self.sequence <= prior.sequence
            || self.generated_at < prior.generated_at
        {
            return Err("REGISTRY_REPLAY");
        }
        if self.schema_version < prior.schema_version
            || prior
                .advisories
                .iter()
                .flatten()
                .any(|a| !self.advisories.iter().flatten().any(|n| n == a))
            || prior
                .withdrawals
                .iter()
                .flatten()
                .any(|w| !self.withdrawals.iter().flatten().any(|n| n == w))
        {
            return Err("REGISTRY_ADVISORY_HISTORY_LOST");
        }
        for old in &prior.revocations {
            if !self.revocations.contains(old) {
                return Err("REGISTRY_REVOCATION_LOST");
            }
        }
        for old in &prior.records {
            if !self.records.contains(old) {
                return Err("REGISTRY_HISTORY_LOST");
            }
        }
        for old in &prior.plugins {
            let Some(plugin) = self.plugins.iter().find(|plugin| plugin.id == old.id) else {
                return Err("REGISTRY_IDENTITY_HISTORY_LOST");
            };
            for source in &old.sources {
                if !plugin
                    .sources
                    .iter()
                    .any(|next| next.id == source.id && next.succeeds(source, plugin.javascript))
                {
                    return Err("REGISTRY_SOURCE_HISTORY_LOST");
                }
            }
            if old
                .coordinate()
                .zip(plugin.coordinate())
                .is_none_or(|(old, current)| !old.same_host(&current))
            {
                return Err("REGISTRY_IDENTITY_CHANGED");
            }
            if old.coordinate() != plugin.coordinate() && !plugin.aliases.contains(&old.url) {
                return Err("REGISTRY_IDENTITY_CHANGED");
            }
            if old
                .aliases
                .iter()
                .any(|alias| !plugin.aliases.contains(alias))
            {
                return Err("REGISTRY_IDENTITY_HISTORY_LOST");
            }
        }
        Ok(())
    }
}
fn valid_link(value: &str) -> bool {
    url::Url::parse(value).is_ok_and(|url| {
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
    })
}

fn valid_report(report: &Report, generated_at: i64) -> bool {
    report.date > 0
        && report.date <= generated_at
        && label(&report.reviewer, 160)
        && report.notes.len() <= 4096
        && [
            report.framework.as_str(),
            report.version.as_str(),
            report.os.as_str(),
            report.arch.as_str(),
            report.node.as_str(),
        ]
        .iter()
        .all(|value| label(value, 128))
        && !report.checks.is_empty()
        && report.checks.iter().all(|(check, state)| {
            matches!(
                check.as_str(),
                "source" | "install" | "dependencies" | "start" | "load" | "guoba"
            ) && matches!(
                state.as_str(),
                "pass" | "fail" | "partial" | "not_run" | "not_applicable"
            )
        })
}
fn safe_path(value: &str) -> bool {
    coordinate(
        &format!("https://github.com/path/check/blob/main/{value}"),
        true,
    )
    .is_some_and(|entry| entry.path.as_deref() == Some(value))
}
impl Policy {
    pub fn verify(
        &self,
        manifest: &Registry,
        bytes: &[u8],
        signature: &str,
        now: i64,
    ) -> Checked<()> {
        if Registry::decode(bytes)?.ne(manifest) {
            return Err("REGISTRY_CONTENT_MISMATCH");
        }
        if !valid_link(&self.url)
            || self.keys.len() > 8
            || self.registry_id != manifest.registry_id
            || manifest.generated_at > now
            || manifest.expires_at <= now
        {
            return Err("REGISTRY_EXPIRED_OR_WRONG_DOMAIN");
        }
        let mut matching = self.keys.iter().filter(|key| key.id == manifest.key_id);
        let key = matching.next().ok_or("REGISTRY_UNKNOWN_KEY")?;
        if matching.next().is_some()
            || key.not_before > manifest.generated_at
            || key.not_after <= now
        {
            return Err("REGISTRY_KEY_EXPIRED");
        }
        let public: [u8; 32] = hex::decode(&key.public_key)
            .ok()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or("REGISTRY_KEY_INVALID")?;
        let verifying = VerifyingKey::from_bytes(&public).map_err(|_| "REGISTRY_KEY_INVALID")?;
        let signature = Signature::from_slice(
            &hex::decode(signature).map_err(|_| "REGISTRY_SIGNATURE_INVALID")?,
        )
        .map_err(|_| "REGISTRY_SIGNATURE_INVALID")?;
        let domain = manifest.signing_domain();
        verifying
            .verify_strict(&[domain, bytes].concat(), &signature)
            .map_err(|_| "REGISTRY_SIGNATURE_INVALID")
    }
}
