use std::{collections::BTreeMap, fmt, io, sync::Arc};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Node,
    Git,
    Pnpm,
    RedisWindows,
    Valkey,
    Browser,
    Fonts,
    Ffmpeg,
}

impl Provider {
    pub fn id(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::Git => "git",
            Self::Pnpm => "pnpm",
            Self::RedisWindows => "redis_windows",
            Self::Valkey => "valkey",
            Self::Browser => "browser",
            Self::Fonts => "fonts",
            Self::Ffmpeg => "ffmpeg",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Target {
    pub os: String,
    pub arch: String,
    pub abi: String,
    pub minimum_os: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveFormat {
    Zip,
    TarGz,
    TarXz,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Integrity {
    pub sha256: String,
    pub sha512_sri: Option<String>,
    pub provenance: String,
    pub evidence_url: String,
    pub publisher_signature: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeLicense {
    pub summary: String,
    pub notices: Vec<String>,
    pub review_status: String,
    pub redistribution_allowed: bool,
    pub personal_offline_backup_allowed: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub schema_version: u32,
    pub id: String,
    pub provider: Provider,
    pub version: String,
    pub target: Target,
    pub source: String,
    pub mirrors: Vec<String>,
    pub archive_format: ArchiveFormat,
    pub archive_bytes: u64,
    pub expanded_bytes: u64,
    pub max_files: u32,
    pub max_expanded_bytes: u64,
    pub strip_prefix: Option<String>,
    pub entrypoints: BTreeMap<String, String>,
    pub integrity: Integrity,
    pub license: RuntimeLicense,
    pub dependencies: Vec<String>,
    pub environment: Vec<String>,
    pub security_status: String,
    pub reviewed_at: i64,
    pub upstream_revision: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DetectedComponent {
    pub provider: Provider,
    pub path: Option<String>,
    pub version: Option<String>,
    pub status: String,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlatformReport {
    pub os: String,
    pub arch: String,
    pub process_arch: String,
    pub abi: String,
    pub kernel: String,
    pub libc_version: Option<String>,
    pub available_bytes: u64,
    pub writable: bool,
    pub native_execution: bool,
    pub desktop_dependencies: Vec<DetectedComponent>,
    pub system_candidates: Vec<DetectedComponent>,
    pub limitations: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstallPlan {
    pub manifest_id: String,
    pub provider: Provider,
    pub version: String,
    pub target: Target,
    pub archive_bytes: u64,
    pub expanded_bytes: u64,
    pub required_bytes: u64,
    pub available_bytes: u64,
    pub supported: bool,
    pub reason: Option<String>,
    pub stages: Vec<Stage>,
    pub redistribution_allowed: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Verify,
    Extract,
    Health,
    Commit,
    Cache,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeProgress {
    pub stage: Stage,
    pub bytes: u64,
    pub total_bytes: Option<u64>,
    pub files: u32,
    pub total_files: Option<u32>,
}

pub type ProgressCallback = Arc<dyn Fn(RuntimeProgress) + Send + Sync>;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthReport {
    pub healthy: bool,
    pub provider: Provider,
    pub observed_version: String,
    pub checks: BTreeMap<String, Value>,
    pub warnings: Vec<String>,
    pub checked_at: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Installed {
    pub id: String,
    pub manifest_id: String,
    pub provider: Provider,
    pub version: String,
    pub target: Target,
    pub relative_path: String,
    pub entrypoints: BTreeMap<String, String>,
    pub archive_sha256: String,
    pub health: HealthReport,
    pub installed_at: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineArtifact {
    pub manifest_id: String,
    pub relative_path: String,
    pub bytes: u64,
    pub sha256: String,
    pub redistribution_allowed: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeError {
    pub code: String,
    pub message: String,
    pub detail: Value,
    pub retryable: bool,
}

impl RuntimeError {
    pub fn new(code: &str, message: &str) -> Self {
        Self {
            code: code.to_owned(),
            message: message.to_owned(),
            detail: Value::Null,
            retryable: false,
        }
    }

    pub(crate) fn cancelled() -> Self {
        Self::new("CANCELLED", "Runtime operation was cancelled")
    }

    pub(crate) fn with_operation(mut self, operation: &str) -> Self {
        if !self.detail.is_object() {
            self.detail = serde_json::json!({});
        }
        self.detail
            .as_object_mut()
            .unwrap()
            .entry("operation")
            .or_insert_with(|| serde_json::json!(operation));
        self
    }
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for RuntimeError {}

impl From<io::Error> for RuntimeError {
    fn from(error: io::Error) -> Self {
        let mut result = Self::new(
            "RUNTIME_IO",
            "Runtime filesystem or process operation failed",
        );
        result.detail = serde_json::json!({"kind": format!("{:?}", error.kind()), "osCode": error.raw_os_error()});
        result
    }
}

pub type Result<T> = std::result::Result<T, RuntimeError>;
