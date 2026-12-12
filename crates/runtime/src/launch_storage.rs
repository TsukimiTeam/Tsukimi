use std::{collections::BTreeMap, fs::File, path::Path};

use crate::{
    Result, RuntimeError,
    storage::{SecureDir, random_id},
};

pub struct ManagedLaunchStorage {
    directory: SecureDir,
    _source: File,
    module_url: String,
    token: String,
    environment: BTreeMap<String, String>,
}

impl ManagedLaunchStorage {
    pub fn prepare(root: &Path, instance: &str, session: &str, source: &[u8]) -> Result<Self> {
        if [instance, session].into_iter().any(|value| {
            value.len() != 32
                || !value
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        }) || source.is_empty()
            || source.len() > 64 * 1024
        {
            return Err(RuntimeError::new(
                "INVALID_LAUNCH",
                "A bounded managed launch and valid identities are required",
            ));
        }
        let root = SecureDir::open(root, false)?
            .child("launches", true, false)?
            .child(instance, true, false)?;
        let home = root.child("home", true, false)?;
        let directory = root.child(session, true, false)?;
        let temporary = directory.child("temp", true, false)?;
        let browser = directory.child("browser", true, false)?;
        let cache = home.child("cache", true, false)?;
        directory.write_atomic("bootstrap.mjs", source)?;
        let held = directory.read_file("bootstrap.mjs")?;
        if directory.read_small("bootstrap.mjs", 64 * 1024)? != source {
            return Err(RuntimeError::new(
                "LAUNCH_SOURCE_CHANGED",
                "The managed bootstrap changed before use",
            ));
        }
        let file = directory.path.join("bootstrap.mjs");
        let module_url = url::Url::from_file_path(native(&file)?)
            .map_err(|()| {
                RuntimeError::new("UNSAFE_PATH", "A valid managed launch file URL is required")
            })?
            .to_string();
        let token = format!("{}{}", random_id()?, random_id()?);
        let mut environment = BTreeMap::new();
        for name in ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "PM2_HOME"] {
            environment.insert(name.into(), native(&home.path)?.into());
        }
        for name in ["TEMP", "TMP", "TMPDIR"] {
            environment.insert(name.into(), native(&temporary.path)?.into());
        }
        for name in ["XDG_CACHE_HOME", "npm_config_cache", "PUPPETEER_CACHE_DIR"] {
            environment.insert(name.into(), native(&cache.path)?.into());
        }
        for (name, value) in [
            ("TSUKIMI_LAUNCH_INSTANCE", instance),
            ("TSUKIMI_LAUNCH_SESSION", session),
            ("TSUKIMI_LAUNCH_TOKEN", token.as_str()),
            ("TSUKIMI_LAUNCH_DIRECTORY", native(&directory.path)?),
            ("TSUKIMI_BROWSER_PROFILE", native(&browser.path)?),
            ("PUPPETEER_SKIP_DOWNLOAD", "true"),
            ("npm_config_manage_package_manager_versions", "false"),
            ("FORCE_TTY", "1"),
        ] {
            environment.insert(name.into(), value.into());
        }
        Ok(Self {
            directory,
            _source: held,
            module_url,
            token,
            environment,
        })
    }

    pub fn module_url(&self) -> &str {
        &self.module_url
    }

    /// Expose the verified JS entry to Windows tools in this launch only. The
    /// paths are quoted environment values, never interpolated into batch code.
    pub fn prepare_pnpm_command(
        &self,
        node: &Path,
        script: &Path,
        environment: &mut BTreeMap<String, String>,
    ) -> Result<std::path::PathBuf> {
        let bin = self.directory.child("bin", true, false)?;
        bin.write_atomic("pnpm.cmd", b"@echo off\r\n@setlocal DisableDelayedExpansion\r\n@\"%TSUKIMI_TOOL_NODE%\" \"%TSUKIMI_TOOL_PNPM%\" %*\r\n")?;
        environment.insert("TSUKIMI_TOOL_NODE".into(), native(node)?.into());
        environment.insert("TSUKIMI_TOOL_PNPM".into(), native(script)?.into());
        Ok(bin.path)
    }
    pub fn token(&self) -> &str {
        &self.token
    }
    pub fn environment(&self) -> &BTreeMap<String, String> {
        &self.environment
    }

    pub fn notice(&self, intent: bool) -> Result<Option<Vec<u8>>> {
        match self
            .directory
            .read_small(if intent { "intent.json" } else { "status.json" }, 2048)
        {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.code == "RUNTIME_IO" && error.detail["kind"] == "NotFound" => {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }
}

fn native(path: &Path) -> Result<&str> {
    let value = path
        .to_str()
        .ok_or_else(|| RuntimeError::new("UNSAFE_PATH", "A Unicode launch path is required"))?;
    Ok(value.strip_prefix(r"\\?\").unwrap_or(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_home_and_notices_are_separate_and_bounded() {
        let temporary = tempfile::tempdir().unwrap();
        let root = SecureDir::open(&temporary.path().join("私有 月见"), true).unwrap();
        let launch = ManagedLaunchStorage::prepare(
            &root.path,
            &"1".repeat(32),
            &"2".repeat(32),
            b"export {};",
        )
        .unwrap();
        assert_eq!(launch.notice(false).unwrap(), None);
        assert_ne!(launch.environment()["HOME"], launch.environment()["TEMP"]);
        assert_eq!(launch.token().len(), 64);
        launch.directory.write_atomic("status.json", b"{}").unwrap();
        assert_eq!(launch.notice(false).unwrap(), Some(b"{}".to_vec()));
        launch
            .directory
            .write_atomic("intent.json", &vec![0; 2049])
            .unwrap();
        assert!(launch.notice(true).is_err());
        assert!(
            ManagedLaunchStorage::prepare(&root.path, "../other", &"2".repeat(32), b"export {};")
                .is_err()
        );
    }
}
