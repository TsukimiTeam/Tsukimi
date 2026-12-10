use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{CoreError, Result, reads::valid_id};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstanceConfiguration {
    pub revision: u64,
    pub notes: String,
    pub icon: Option<String>,
    pub inherit_environment: bool,
    pub environment: BTreeMap<String, String>,
    pub entrypoint: Option<String>,
    pub arguments: Vec<String>,
    pub cwd: String,
    pub database: InstanceDatabase,
    pub restart: RestartPolicy,
    pub logs: LogPolicy,
    pub terminal: TerminalSize,
    pub bridge_requested: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstanceDatabase {
    pub mode: String,
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RestartPolicy {
    pub enabled: bool,
    pub max_attempts: u32,
    pub window_seconds: u64,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
    pub stop_timeout_ms: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LogPolicy {
    pub max_bytes: u64,
    pub max_rows: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TerminalSize {
    pub columns: u16,
    pub rows: u16,
}

impl Default for InstanceConfiguration {
    fn default() -> Self {
        Self {
            revision: 0,
            notes: String::new(),
            icon: None,
            inherit_environment: false,
            environment: BTreeMap::new(),
            entrypoint: None,
            arguments: Vec::new(),
            cwd: ".".into(),
            database: InstanceDatabase {
                mode: "disabled".into(),
                host: "127.0.0.1".into(),
                port: 0,
            },
            restart: RestartPolicy {
                enabled: false,
                max_attempts: 3,
                window_seconds: 60,
                base_delay_ms: 2000,
                max_delay_ms: 30000,
                stop_timeout_ms: 5000,
            },
            logs: LogPolicy {
                max_bytes: 8 * 1024 * 1024,
                max_rows: 10000,
            },
            terminal: TerminalSize {
                columns: 120,
                rows: 30,
            },
            bridge_requested: false,
        }
    }
}

impl InstanceConfiguration {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.notes.len() > 2048
            || self.notes.contains('\0')
            || self
                .icon
                .as_ref()
                .is_some_and(|icon| icon.len() > 256 || icon.chars().any(char::is_control))
            || self.environment.len() > 32
            || self.arguments.len() > 32
            || self
                .arguments
                .iter()
                .any(|argument| argument.len() > 1024 || argument.contains('\0'))
            || self.restart.max_attempts > 10
            || !(10..=3600).contains(&self.restart.window_seconds)
            || !(100..=60000).contains(&self.restart.base_delay_ms)
            || self.restart.max_delay_ms < self.restart.base_delay_ms
            || self.restart.max_delay_ms > 300000
            || !(100..=30000).contains(&self.restart.stop_timeout_ms)
            || !(65536..=64 * 1024 * 1024).contains(&self.logs.max_bytes)
            || !(100..=100000).contains(&self.logs.max_rows)
            || !(20..=500).contains(&self.terminal.columns)
            || !(5..=200).contains(&self.terminal.rows)
        {
            return Err(CoreError::invalid(
                "Instance configuration exceeds supported bounds",
            ));
        }
        if self.bridge_requested {
            return Err(CoreError::new(
                "BRIDGE_NOT_AVAILABLE",
                "Install or enable the optional Bridge through the separately confirmed instance Bridge operation",
                422,
            ));
        }
        if !["disabled", "managed", "external"].contains(&self.database.mode.as_str())
            || self.database.host != "127.0.0.1"
            || (self.database.mode == "external" && self.database.port == 0)
        {
            return Err(CoreError::invalid(
                "Database mode or loopback endpoint is invalid",
            ));
        }
        for (name, value) in &self.environment {
            let upper = name.to_ascii_uppercase();
            if name.is_empty()
                || name.len() > 64
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                || name.as_bytes()[0].is_ascii_digit()
                || value.len() > 2048
                || value.contains('\0')
                || [
                    "PATH",
                    "PATHEXT",
                    "NODE_OPTIONS",
                    "NODE_PATH",
                    "COMSPEC",
                    "SYSTEMROOT",
                    "WINDIR",
                    "HOME",
                    "USERPROFILE",
                    "PM2_HOME",
                    "APP_TYPE",
                    "PUPPETEER_EXECUTABLE_PATH",
                    "PUPPETEER_SKIP_DOWNLOAD",
                ]
                .contains(&upper.as_str())
                || ["LD_", "DYLD_", "GIT_", "TSUKIMI_"]
                    .iter()
                    .any(|prefix| upper.starts_with(prefix))
                || ["PASSWORD", "TOKEN", "SECRET", "CREDENTIAL"]
                    .iter()
                    .any(|part| upper.contains(part))
            {
                return Err(CoreError::invalid(
                    "Environment overrides must be bounded ordinary settings, not executable search paths or credentials",
                ));
            }
        }
        for relative in self.entrypoint.iter().chain(std::iter::once(&self.cwd)) {
            if relative == "." && relative == &self.cwd {
                continue;
            }
            validate_relative(relative)?;
        }
        if self.entrypoint.as_ref().is_some_and(|entry| {
            ![".js", ".mjs", ".cjs"]
                .iter()
                .any(|suffix| entry.ends_with(suffix))
        }) {
            return Err(CoreError::invalid(
                "Custom entrypoints must be explicitly authorized project JavaScript files",
            ));
        }
        if self.entrypoint.is_none() && (self.cwd != "." || !self.arguments.is_empty()) {
            return Err(CoreError::invalid(
                "Custom arguments and cwd require an explicit entrypoint",
            ));
        }
        Ok(())
    }
}

pub(crate) fn validate_relative(relative: &str) -> Result<()> {
    if relative.is_empty()
        || relative.len() > 2048
        || relative.contains(['\\', ':', '\0'])
        || relative.chars().any(char::is_control)
        || relative.split('/').any(|part| {
            part.is_empty() || part == "." || part == ".." || part.ends_with(['.', ' '])
        })
    {
        return Err(CoreError::invalid(
            "A bounded relative project path is required",
        ));
    }
    Ok(())
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InspectInstanceInput {
    #[serde(default)]
    pub execution_mode: crate::isolation::ExecutionMode,
    pub project_path: String,
    pub git_runtime_id: String,
    pub confirmed: bool,
    pub name: Option<String>,
}

impl InspectInstanceInput {
    pub(crate) fn validate(&self, importing: bool) -> Result<()> {
        crate::isolation::require_execution(self.execution_mode)?;
        if !self.confirmed
            || !valid_id(&self.git_runtime_id)
            || !std::path::Path::new(&self.project_path).is_absolute()
            || self.project_path.len() > 4096
            || self.project_path.chars().any(char::is_control)
            || self.name.as_ref().is_some_and(|name| {
                name.trim().is_empty() || name.len() > 120 || name.chars().any(char::is_control)
            })
            || (importing && self.name.is_none())
        {
            return Err(CoreError::invalid(
                "Confirm an absolute project path, selected Git runtime and import name",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConfigurationInput {
    pub configuration: InstanceConfiguration,
    pub confirmed: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TerminalInput {
    pub session_id: String,
    pub input: String,
    pub confirmed: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResizeInput {
    pub session_id: String,
    pub columns: u16,
    pub rows: u16,
    pub confirmed: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileInput {
    pub path: String,
    pub confirmed: bool,
    pub content: Option<String>,
    pub expected_sha256: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ManagedLaunchInput {
    pub database_runtime_id: String,
    pub browser_runtime_id: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct InstancePlanInput {
    #[serde(default)]
    pub execution_mode: crate::isolation::ExecutionMode,
    pub name: String,
    pub framework: tsukimi_framework::FrameworkProvider,
    pub project_path: String,
    pub git_runtime_id: String,
    pub node_runtime_id: String,
    pub pnpm_runtime_id: String,
    pub bridge_requested: bool,
    #[serde(default)]
    pub prepare_dependencies: bool,
    #[serde(default)]
    pub prepare_native_addons: bool,
    #[serde(default)]
    pub install_bridge: bool,
    pub managed_launch: Option<ManagedLaunchInput>,
    pub confirmed: bool,
}

impl InstancePlanInput {
    pub(crate) fn validate(&self) -> Result<()> {
        InspectInstanceInput {
            execution_mode: self.execution_mode,
            name: Some(self.name.clone()),
            project_path: self.project_path.clone(),
            git_runtime_id: self.git_runtime_id.clone(),
            confirmed: self.confirmed,
        }
        .validate(true)?;
        if !valid_id(&self.node_runtime_id) || !valid_id(&self.pnpm_runtime_id) {
            return Err(CoreError::invalid(
                "Select explicit Node and pnpm runtime IDs",
            ));
        }
        if self.prepare_native_addons
            && (!self.prepare_dependencies
                || self.framework != tsukimi_framework::FrameworkProvider::Miao
                || !cfg!(all(windows, target_arch = "x86_64")))
        {
            return Err(CoreError::new(
                "NATIVE_ADDON_UNSUPPORTED",
                "Native addon preparation requires the reviewed Miao dependencies on Windows x64",
                422,
            ));
        }
        if self.install_bridge && !(self.bridge_requested && self.prepare_dependencies) {
            return Err(CoreError::invalid(
                "Bridge installation requires explicit Bridge consent and the frozen dependency stage",
            ));
        }
        if let Some(launch) = &self.managed_launch
            && (!cfg!(all(windows, target_arch = "x86_64"))
                || !self.prepare_dependencies
                || (self.framework == tsukimi_framework::FrameworkProvider::Miao
                    && !self.prepare_native_addons)
                || !valid_id(&launch.database_runtime_id)
                || !valid_id(&launch.browser_runtime_id))
        {
            return Err(CoreError::new(
                "FRAMEWORK_MANAGED_BINDINGS_REQUIRED",
                "Managed launch setup requires native Windows x64, reviewed dependencies and addon if applicable, and managed Redis and browser bindings",
                422,
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ApplyPlanInput {
    pub plan_id: String,
    pub confirmed: bool,
}
