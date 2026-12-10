use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{CoreError, Engine, Result, reads::valid_id, settings};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageLayout {
    pub active_data_root: PathBuf,
    pub state: PathBuf,
    pub runtimes: PathBuf,
    pub instances: PathBuf,
    pub databases: PathBuf,
    pub cache: PathBuf,
    pub logs: PathBuf,
    pub backups: PathBuf,
    pub preferred_data_root: PathBuf,
}

impl Engine {
    pub async fn layout(&self, instance_id: Option<&str>) -> Result<StorageLayout> {
        let mut transaction = self.pool().begin().await?;
        let mut effective = settings(&mut transaction).await?;
        if let Some(id) = instance_id {
            if !valid_id(id) {
                return Err(CoreError::invalid("Invalid instance identifier"));
            }
            let encoded: String =
                sqlx::query_scalar("SELECT overrides FROM instances WHERE id = ?")
                    .bind(id)
                    .fetch_optional(&mut *transaction)
                    .await?
                    .ok_or_else(CoreError::not_found)?;
            effective = effective.patched(&serde_json::from_str::<Value>(&encoded)?, true)?;
        }
        let root = &self.inner.root;
        let result = StorageLayout {
            active_data_root: root.clone(),
            state: root.join("state"),
            runtimes: resolve(root, effective.runtime_root.as_deref(), "runtimes")?,
            instances: resolve(root, effective.project_root.as_deref(), "instances")?,
            databases: root.join("databases"),
            cache: root.join("cache"),
            logs: root.join("logs"),
            backups: root.join("backups"),
            preferred_data_root: match effective.data_root {
                Some(preference) => resolve(root, Some(&preference), "")?,
                None => root.clone(),
            },
        };
        transaction.commit().await?;
        Ok(result)
    }
}

pub(crate) fn validate_preference(value: &str) -> Result<()> {
    normalized_preference(value).map(|_| ())
}

fn normalized_preference(value: &str) -> Result<PathBuf> {
    if value.is_empty() || value.len() > 4096 || value.chars().any(char::is_control) {
        return Err(CoreError::invalid("Invalid root preference"));
    }
    let normalized = value.replace('\\', "/");
    if normalized.starts_with("//") {
        return Err(CoreError::invalid(
            "UNC and device root preferences are not supported",
        ));
    }
    let drive_absolute = normalized.as_bytes().get(1) == Some(&b':')
        && normalized.as_bytes()[0].is_ascii_alphabetic();
    let components = if drive_absolute {
        if !cfg!(windows) || !normalized[2..].starts_with('/') {
            return Err(CoreError::invalid(
                "Drive-relative or foreign root preferences are not supported",
            ));
        }
        &normalized[3..]
    } else if let Some(unix_components) = normalized.strip_prefix('/') {
        if cfg!(windows) {
            return Err(CoreError::invalid(
                "Windows root preferences require an explicit drive",
            ));
        }
        unix_components
    } else {
        normalized.as_str()
    };
    let without_trailing_separator = components.strip_suffix('/').unwrap_or(components);
    if !without_trailing_separator.is_empty() {
        for component in without_trailing_separator.split('/') {
            if component.is_empty()
                || component == "."
                || component == ".."
                || component
                    .chars()
                    .any(|character| "<>:\"|?*".contains(character))
                || component.ends_with(['.', ' '])
            {
                return Err(CoreError::invalid(
                    "Root preferences must contain normal path components",
                ));
            }
            let stem = component
                .split('.')
                .next()
                .unwrap_or("")
                .to_ascii_uppercase();
            if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                || matches!(
                    stem.strip_prefix("COM"),
                    Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
                )
                || matches!(
                    stem.strip_prefix("LPT"),
                    Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
                )
            {
                return Err(CoreError::invalid(
                    "Reserved device path components are not permitted",
                ));
            }
        }
    } else if !drive_absolute && !normalized.starts_with('/') {
        return Err(CoreError::invalid(
            "An empty relative preference is not permitted",
        ));
    }
    Ok(PathBuf::from(normalized))
}

fn resolve(root: &Path, preference: Option<&str>, default: &str) -> Result<PathBuf> {
    let path = match preference {
        Some(value) => normalized_preference(value)?,
        None => PathBuf::from(default),
    };
    Ok(if path.is_absolute() {
        path
    } else {
        root.join(path)
    })
}

#[cfg(test)]
mod tests {
    use super::validate_preference;

    #[test]
    fn root_preferences_reject_escape_ambiguous_and_device_forms() {
        for preference in [
            "",
            ".",
            "..",
            "ok/../escape",
            r"ok\..\escape",
            "./relative",
            "path//child",
            "C:relative",
            r"\\host\share",
            r"\\?\C:\data",
            r"\\.\PIPE\manager",
            "//host/share",
            "\0path",
            "one\nsecond",
            "file:stream",
            "trailing.",
            "trailing ",
            "AUX",
            "COM1.txt",
        ] {
            assert!(
                validate_preference(preference).is_err(),
                "Accepted {preference:?}"
            );
        }
        for preference in ["runtimes", "运行 环境/node", r"managed\instances"] {
            assert!(
                validate_preference(preference).is_ok(),
                "Rejected {preference:?}"
            );
        }
        #[cfg(windows)]
        {
            assert!(validate_preference(r"C:\managed data\月见").is_ok());
            assert!(validate_preference("/ambiguous-drive").is_err());
        }
        #[cfg(unix)]
        {
            assert!(validate_preference("/var/tmp/managed data").is_ok());
            assert!(validate_preference(r"C:\foreign-path").is_err());
        }
    }
}
