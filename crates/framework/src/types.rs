use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameworkProvider {
    Trss,
    Miao,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameworkInfo {
    pub provider: FrameworkProvider,
    pub name: String,
    pub repository: String,
    pub branch: String,
    pub commit: String,
    pub package_version: String,
    pub license: String,
    pub minimum_node: String,
    pub verified_node: String,
    pub verified_pnpm: String,
    pub required_plugins: Vec<PluginPin>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginPin {
    pub directory: String,
    pub repository: String,
    pub commit: String,
    pub license: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitState {
    pub branch: Option<String>,
    pub commit: String,
    pub dirty: bool,
    pub status: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectReport {
    pub project_path: PathBuf,
    pub identity: String,
    pub provider: Option<FrameworkProvider>,
    pub package_name: Option<String>,
    pub package_version: Option<String>,
    pub engines: serde_json::Value,
    pub git: Option<GitState>,
    pub lockfiles: Vec<String>,
    pub plugins: Vec<String>,
    pub configuration_files: Vec<String>,
    pub data_directories: Vec<String>,
    pub database: serde_json::Value,
    pub browser: serde_json::Value,
    pub bridge: serde_json::Value,
    pub external_processes: serde_json::Value,
    pub issues: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallRequest {
    pub provider: FrameworkProvider,
    pub target: PathBuf,
    pub node: PathBuf,
    pub pnpm_script: PathBuf,
    pub allow_dependency_resolution: bool,
    pub allow_lifecycle_scripts: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallPlan {
    pub framework: FrameworkInfo,
    pub target: PathBuf,
    pub target_parent_identity: String,
    pub git_version: String,
    pub node_version: String,
    pub pnpm_version: String,
    pub required_bytes: u64,
    pub available_bytes: u64,
    pub steps: Vec<String>,
    pub warnings: Vec<String>,
    pub dependencies_supported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dependency_lock_sha256: Option<String>,
    pub lifecycle_scripts_authorized: bool,
    pub bridge_status: String,
    pub start_status: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallCheckpoint {
    pub provider: FrameworkProvider,
    pub target: PathBuf,
    pub phase: String,
    pub identity: String,
    pub commit: String,
    pub plugin_commits: Vec<String>,
    pub dependency_lock_sha256: Option<String>,
    pub scripts_executed: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionProfile {
    pub executable: PathBuf,
    pub arguments: Vec<String>,
    pub cwd: PathBuf,
    pub remove_environment: Vec<String>,
    pub environment: std::collections::BTreeMap<String, String>,
    pub database_requirement: String,
    pub internal_restart: String,
    pub readiness: String,
    pub verified: bool,
    pub source_pins: std::collections::BTreeMap<String, String>,
}

pub fn framework_info(provider: FrameworkProvider) -> FrameworkInfo {
    match provider {
        FrameworkProvider::Trss => FrameworkInfo {
            provider,
            name: "TRSS-Yunzai".into(),
            repository: "https://github.com/TimeRainStarSky/Yunzai.git".into(),
            branch: "main".into(),
            commit: "d94cb7f884b13206649b48701b1a9a5d47a2e2f4".into(),
            package_version: "3.1.3".into(),
            license: "GPL-3.0".into(),
            minimum_node: "unspecified_upstream".into(),
            verified_node: "24.14.1".into(),
            verified_pnpm: "10.32.1".into(),
            required_plugins: Vec::new(),
        },
        FrameworkProvider::Miao => FrameworkInfo {
            provider,
            name: "Miao-Yunzai".into(),
            repository: "https://github.com/yoimiya-kokomi/Miao-Yunzai.git".into(),
            branch: "master".into(),
            commit: "de0971381cc168038e740559be28cf354acf6985".into(),
            package_version: "3.1.3".into(),
            license: "GPL-3.0".into(),
            minimum_node: "unspecified_upstream".into(),
            verified_node: "24.14.1".into(),
            verified_pnpm: "10.32.1".into(),
            required_plugins: vec![PluginPin {
                directory: "plugins/miao-plugin".into(),
                repository: "https://github.com/yoimiya-kokomi/miao-plugin.git".into(),
                commit: "7eb13927ec6cc9b3d55516a61adfcd5de353656f".into(),
                license: "MIT".into(),
            }],
        },
    }
}

pub fn execution_profile(
    provider: FrameworkProvider,
    project: &super::ProjectRoot,
    node: PathBuf,
) -> super::Result<ExecutionProfile> {
    if !node.is_absolute() || !node.is_file() {
        return Err(super::FrameworkError::new(
            "INVALID_EXECUTABLE",
            "An approved absolute Node executable is required",
        ));
    }
    Ok(ExecutionProfile {
        executable: node,
        arguments: match provider {
            FrameworkProvider::Trss => vec!["app.js".into(), "start".into()],
            FrameworkProvider::Miao => vec!["app.js".into()],
        },
        cwd: project.path().to_owned(),
        remove_environment: vec![
            "app_type".into(),
            "NODE_OPTIONS".into(),
            "NODE_PATH".into(),
            "PM2_HOME".into(),
        ],
        environment: Default::default(),
        database_requirement:
            "private_database_must_be_ready_before_start;upstream_autostart_forbidden".into(),
        internal_restart: "authenticated_session_intent;daemon_owned_restart;no_pm2_or_cmd_handoff"
            .into(),
        readiness: "process_alive_is_not_bot_online;bridge_or_protocol_probe_required".into(),
        verified: false,
        source_pins: Default::default(),
    })
}

pub fn verified_execution_profile(
    provider: FrameworkProvider,
    project: &super::ProjectRoot,
    node: PathBuf,
) -> super::Result<ExecutionProfile> {
    let mut profile = execution_profile(provider, project, node)?;
    profile.source_pins = super::verify_managed_launch(provider, project)?;
    profile.verified = true;
    Ok(profile)
}
