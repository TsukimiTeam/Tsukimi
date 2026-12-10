use std::collections::BTreeMap;

use serde::Deserialize;

use crate::{
    FrameworkError, FrameworkProvider, ProjectRoot, Result, framework_info, install::pinned_lock,
};

pub const MANAGED_BOOTSTRAP: &[u8] = include_bytes!("managed_bootstrap.mjs");
const PINS: &str = include_str!("../../../manifests/frameworks/launch-pins.json");

#[derive(Deserialize)]
struct Pin {
    commit: String,
    files: BTreeMap<String, String>,
}

pub fn verify_managed_launch(
    provider: FrameworkProvider,
    project: &ProjectRoot,
) -> Result<BTreeMap<String, String>> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err(FrameworkError::new(
            "FRAMEWORK_PLATFORM_UNVERIFIED",
            "Managed default launches are verified only on native Windows x64",
        ));
    }
    let pins: BTreeMap<String, Pin> = serde_json::from_str(PINS).map_err(|_| {
        FrameworkError::new("FRAMEWORK_PIN_INVALID", "Managed launch pins are invalid")
    })?;
    let key = match provider {
        FrameworkProvider::Trss => "trss",
        FrameworkProvider::Miao => "miao",
    };
    let pin = pins.get(key).ok_or_else(|| {
        FrameworkError::new(
            "FRAMEWORK_PIN_INVALID",
            "A managed framework pin is required",
        )
    })?;
    if pin.commit != framework_info(provider).commit {
        return Err(FrameworkError::new(
            "FRAMEWORK_PIN_INVALID",
            "The managed launch and framework source pins differ",
        ));
    }
    if crate::git::read_head(project)?.1 != pin.commit {
        return Err(FrameworkError::new(
            "FRAMEWORK_SOURCE_CHANGED",
            "The managed launch requires the reviewed Git revision",
        ));
    }
    for (relative, digest) in &pin.files {
        if project.read(relative, 1024 * 1024)?.sha256 != *digest {
            return Err(FrameworkError::new(
                "FRAMEWORK_SOURCE_CHANGED",
                format!(
                    "The managed launch requires the reviewed source of {relative}; inspect this version instead of silently changing it"
                ),
            ));
        }
    }
    let (_, digest) = pinned_lock(provider)?;
    if project.read("pnpm-lock.yaml", 8 * 1024 * 1024)?.sha256 != digest {
        return Err(FrameworkError::new(
            "LOCKFILE_CHANGED",
            "The managed launch requires the reviewed dependency lock",
        ));
    }
    project.subdirectory("node_modules")?;
    for relative in ["config", "config/default_config"] {
        project.subdirectory(relative)?;
    }
    match project.subdirectory("config/config") {
        Ok(_) => {}
        Err(error) if error.code == "NOT_FOUND" => {
            project.create_directory("config/config")?;
        }
        Err(error) => return Err(error),
    }
    if provider == FrameworkProvider::Miao {
        crate::native_addon::verify_miao_sqlite_binary(project)?;
    }
    project.ensure_current()?;
    Ok(pin.files.clone())
}
