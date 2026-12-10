use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{CoreError, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub schema_version: u32,
    pub revision: i64,
    pub locale: String,
    pub theme: String,
    pub onboarding_complete: bool,
    pub install_strategy: String,
    pub runtime_mode: String,
    pub runtime_root: Option<String>,
    pub project_root: Option<String>,
    pub data_root: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            revision: 0,
            locale: "zh-CN".into(),
            theme: "system".into(),
            onboarding_complete: false,
            install_strategy: "hybrid".into(),
            runtime_mode: "managed".into(),
            runtime_root: None,
            project_root: None,
            data_root: None,
        }
    }
}

impl Settings {
    pub(crate) fn patched(&self, patch: &Value, instance: bool) -> Result<Self> {
        let object = patch
            .as_object()
            .ok_or_else(|| CoreError::invalid("Settings must be an object"))?;
        let mut value = serde_json::to_value(self)?;
        for (key, entry) in object {
            if key == "revision" {
                if instance || entry.as_i64() != Some(self.revision) {
                    return Err(CoreError::conflict(
                        "SETTINGS_CONFLICT",
                        "The settings revision is stale",
                    ));
                }
                continue;
            }
            if instance && matches!(key.as_str(), "schemaVersion" | "onboardingComplete") {
                return Err(CoreError::invalid(
                    "This setting cannot be overridden per instance",
                ));
            }
            if value.get(key).is_none() {
                return Err(CoreError::invalid("Unknown setting"));
            }
            value[key] = entry.clone();
        }
        let mut settings: Self = serde_json::from_value(value)
            .map_err(|_| CoreError::invalid("Invalid settings type"))?;
        settings.validate()?;
        if !instance {
            settings.revision = self
                .revision
                .checked_add(1)
                .ok_or_else(CoreError::internal)?;
        }
        Ok(settings)
    }

    fn validate(&self) -> Result<()> {
        if self.schema_version != 1
            || !["zh-CN", "en"].contains(&self.locale.as_str())
            || !["system", "light", "dark"].contains(&self.theme.as_str())
            || !["hybrid", "portable", "system"].contains(&self.install_strategy.as_str())
            || !["managed", "system", "custom"].contains(&self.runtime_mode.as_str())
        {
            return Err(CoreError::invalid("Unsupported settings value"));
        }
        for root in [&self.runtime_root, &self.project_root, &self.data_root]
            .into_iter()
            .flatten()
        {
            crate::layout::validate_preference(root)?;
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct InstanceInput {
    #[serde(default)]
    pub execution_mode: crate::isolation::ExecutionMode,
    pub name: String,
    pub framework: String,
    pub project_path: String,
    #[serde(default = "empty_object")]
    pub overrides: Value,
}

fn empty_object() -> Value {
    json!({})
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ProbeSpec {
    #[serde(default = "default_blocks")]
    pub blocks: u32,
    #[serde(default = "default_delay")]
    pub delay_ms: u64,
    #[serde(default = "default_resource")]
    pub resource: String,
}

fn default_blocks() -> u32 {
    64
}
fn default_delay() -> u64 {
    5
}
fn default_resource() -> String {
    "probe".into()
}

impl ProbeSpec {
    pub fn validate(&self) -> Result<()> {
        if self.blocks == 0
            || self.blocks > 4096
            || self.delay_ms > 100
            || self.resource.is_empty()
            || self.resource.len() > 64
            || !self
                .resource
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._:-".contains(&byte))
        {
            return Err(CoreError::invalid("Probe parameters exceed allowed bounds"));
        }
        Ok(())
    }
}

pub(crate) fn page_query(query: &str) -> Result<(i64, i64)> {
    let mut after = None;
    let mut limit = None;
    for component in query.split('&').filter(|component| !component.is_empty()) {
        let (key, value) = component
            .split_once('=')
            .ok_or_else(|| CoreError::invalid("Malformed query"))?;
        let parsed = value
            .parse::<i64>()
            .map_err(|_| CoreError::invalid("Pagination values must be integers"))?;
        match key {
            "after" if after.is_none() => after = Some(parsed),
            "limit" if limit.is_none() => limit = Some(parsed),
            _ => return Err(CoreError::invalid("Unknown or duplicate query parameter")),
        }
    }
    let after = after.unwrap_or(0);
    let limit = limit.unwrap_or(50);
    if after < 0 || !(1..=100).contains(&limit) {
        return Err(CoreError::invalid(
            "Pagination values exceed allowed bounds",
        ));
    }
    Ok((after, limit))
}
