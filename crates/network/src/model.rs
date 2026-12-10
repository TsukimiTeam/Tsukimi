use std::{collections::BTreeMap, fmt, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceCategory {
    Node,
    Npm,
    Github,
    Git,
    Browser,
    Valkey,
    Redis,
    Addon,
    Bridge,
    Manager,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourcePolicy {
    #[default]
    OfficialFirst,
    MirrorFirst,
    Auto,
    Custom,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProxyMode {
    #[default]
    Auto,
    System,
    Manual,
    Direct,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProxyEndpoint {
    pub url: String,
    pub credential_id: Option<String>,
}

impl fmt::Debug for ProxyEndpoint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProxyEndpoint")
            .field("url", &"[redacted]")
            .field("credential_id", &self.credential_id.is_some())
            .finish()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProxySettings {
    pub mode: ProxyMode,
    pub endpoint: Option<ProxyEndpoint>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_install_relay: Option<crate::InstallRelay>,
    pub proxy: ProxySettings,
    pub source_policy: SourcePolicy,
    #[serde(default)]
    pub source_proxies: BTreeMap<SourceCategory, ProxySettings>,
    #[serde(default)]
    pub source_policies: BTreeMap<SourceCategory, SourcePolicy>,
    #[serde(default)]
    pub source_overrides: BTreeMap<SourceCategory, Vec<DownloadSource>>,
}

#[derive(Clone, Default)]
pub struct ProxyCredentials(BTreeMap<String, (String, String)>);

impl ProxyCredentials {
    pub fn insert(&mut self, id: String, username: String, password: String) {
        self.0.insert(id, (username, password));
    }

    pub(crate) fn get(&self, id: &str) -> Option<&(String, String)> {
        self.0.get(id)
    }
}

impl fmt::Debug for ProxyCredentials {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ProxyCredentials([redacted])")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind {
    Official,
    Mirror,
    Custom,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DownloadSource {
    pub url: String,
    pub kind: SourceKind,
}

impl fmt::Debug for DownloadSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DownloadSource")
            .field("url", &"[redacted]")
            .field("kind", &self.kind)
            .finish()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArtifactRequest {
    pub expected_sha256: String,
    pub expected_size: u64,
    pub sources: Vec<DownloadSource>,
    pub category: SourceCategory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadPhase {
    Downloading,
    WaitingRetry,
    Verifying,
    Complete,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub phase: DownloadPhase,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub bytes_per_second: Option<f64>,
    pub eta_seconds: Option<u64>,
    pub attempt: u8,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadReceipt {
    pub path: PathBuf,
    #[serde(skip)]
    pub source_url: Option<String>,
    pub sha256: String,
    pub size: u64,
    pub attempts: u8,
    pub from_cache: bool,
    pub resumed_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkProbe {
    pub source: SourceCategory,
    pub target: String,
    pub route: String,
    pub status: u16,
    pub latency_ms: u64,
    pub attempts: u8,
}
