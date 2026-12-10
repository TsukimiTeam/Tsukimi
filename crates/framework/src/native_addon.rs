use std::{io::Read, path::Path, time::Duration};

use flate2::read::GzDecoder;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use crate::{
    FrameworkError, FrameworkProvider, InstallCheckpoint, InstallPlan, InstallRequest, ProjectRoot,
    Result,
    git::{ApprovedFile, cancelled, run_tool, tool_command},
    install::{pinned_lock, verify_checkpoint},
};

const BINARY: &str = "node_sqlite3.node";
const BINARY_ENTRY: &str = "build/Release/node_sqlite3.node";
const PACKAGE_PATH: &str = "node_modules/.pnpm/sqlite3@6.0.1/node_modules/sqlite3";
const MAX_TAR_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MiaoSqliteArtifact {
    pub package: &'static str,
    pub platform: &'static str,
    pub source: &'static str,
    pub archive_bytes: u64,
    pub archive_sha256: &'static str,
    pub binary_bytes: u64,
    pub binary_sha256: &'static str,
    pub license: &'static str,
}

const SQLITE: MiaoSqliteArtifact = MiaoSqliteArtifact {
    package: "sqlite3@6.0.1",
    platform: "windows-x64-napi-v6",
    source: "https://github.com/TryGhost/node-sqlite3/releases/download/v6.0.1/sqlite3-v6.0.1-napi-v6-win32-x64.tar.gz",
    archive_bytes: 1_049_180,
    archive_sha256: "e0bbbb6e43b45378e6d6e2c5cc096e61e4c8932dbc2d2c9c08b8e3aaa80c9adf",
    binary_bytes: 1_980_416,
    binary_sha256: "5e1d1275e126c3fc584bcf5752fbf747bff89454bfcf8bc76c982b24e7815057",
    license: "BSD-3-Clause",
};

pub(crate) fn verify_miao_sqlite_binary(project: &ProjectRoot) -> Result<()> {
    let package = project.subdirectory(PACKAGE_PATH)?;
    package.hold_digest(BINARY_ENTRY, SQLITE.binary_sha256).map_err(|_| FrameworkError::new(
        "FRAMEWORK_SQLITE_REQUIRED", "The reviewed Miao SQLite addon is missing or changed; prepare the pinned addon first",
    ))?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MiaoSqliteReceipt {
    pub artifact: MiaoSqliteArtifact,
    pub sqlite_version: String,
}

pub fn review_miao_sqlite(plan: &mut InstallPlan) -> Result<MiaoSqliteArtifact> {
    if !cfg!(all(windows, target_arch = "x86_64"))
        || plan.framework.provider != FrameworkProvider::Miao
        || !plan.dependencies_supported
    {
        return Err(FrameworkError::new(
            "NATIVE_ADDON_UNSUPPORTED",
            "The reviewed SQLite addon requires the frozen Miao dependencies on Windows x64",
        ));
    }
    plan.steps
        .insert(0, "download_and_verify_pinned_sqlite_prebuild".into());
    let position = plan
        .steps
        .iter()
        .position(|step| step == "blocked_configure_private_database_and_ports")
        .ok_or_else(|| {
            FrameworkError::new("PLAN_CHANGED", "Expected a fresh frozen dependency plan")
        })?;
    plan.steps
        .insert(position, "verify_sqlite_abi_and_install_prebuild".into());
    plan.warnings
        .retain(|warning| !warning.starts_with("Native addon provisioning"));
    plan.warnings.extend([
        "Loads the pinned official Windows x64 SQLite binary in a separate Node process to verify an in-memory query; no lifecycle scripts or source compilation run".into(),
        "Only sqlite3 is prepared. Database, browser, Bridge, launch and framework health still require separate setup".into(),
    ]);
    Ok(SQLITE)
}

pub async fn install_miao_sqlite(
    request: &InstallRequest,
    checkpoint: &InstallCheckpoint,
    archive: &Path,
    cancellation: CancellationToken,
) -> Result<MiaoSqliteReceipt> {
    if cancellation.is_cancelled() {
        return Err(cancelled());
    }
    let (_, lock_digest) = pinned_lock(FrameworkProvider::Miao)?;
    if !cfg!(all(windows, target_arch = "x86_64"))
        || request.provider != FrameworkProvider::Miao
        || checkpoint.provider != request.provider
        || checkpoint.phase != "dependencies_present_scripts_disabled"
        || checkpoint.scripts_executed
        || checkpoint.dependency_lock_sha256.as_deref() != Some(lock_digest)
    {
        return Err(FrameworkError::new(
            "NATIVE_ADDON_UNSUPPORTED",
            "A completed pinned Miao dependency stage is required",
        ));
    }
    let project = ProjectRoot::open(&request.target)?;
    verify_checkpoint(&project, checkpoint)?;
    let _lock = project.hold_digest("pnpm-lock.yaml", lock_digest)?;
    let package = project.subdirectory(PACKAGE_PATH)?;
    let metadata: serde_json::Value =
        serde_json::from_slice(&package.read_bytes("package.json", 64 * 1024)?).map_err(|_| {
            FrameworkError::new(
                "NATIVE_ADDON_PACKAGE_CHANGED",
                "Invalid sqlite3 package metadata",
            )
        })?;
    if metadata["name"] != "sqlite3"
        || metadata["version"] != "6.0.1"
        || metadata["repository"]["url"] != "https://github.com/TryGhost/node-sqlite3.git"
    {
        return Err(FrameworkError::new(
            "NATIVE_ADDON_PACKAGE_CHANGED",
            "The frozen sqlite3 package does not match its reviewed metadata",
        ));
    }
    let archive_root =
        ProjectRoot::open(archive.parent().ok_or_else(crate::project::unsafe_path)?)?;
    let archive_name = archive
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .ok_or_else(crate::project::unsafe_path)?;
    let bytes = archive_root.read_bytes(archive_name, SQLITE.archive_bytes)?;
    if !matches_artifact(&bytes, SQLITE.archive_bytes, SQLITE.archive_sha256) {
        return Err(invalid_archive());
    }
    let binary = unpack(&bytes, SQLITE.binary_bytes)?;
    if !matches_artifact(&binary, SQLITE.binary_bytes, SQLITE.binary_sha256) {
        return Err(invalid_archive());
    }
    let node = ApprovedFile::open(request.node.clone())?;
    let temporary = tempfile::Builder::new()
        .prefix("tsukimi-native-check-")
        .tempdir()?;
    let scratch = ProjectRoot::open(temporary.path())?;
    scratch.create_file(BINARY, &binary)?;
    scratch.create_file("probe.cjs", include_bytes!("sqlite_probe.cjs"))?;
    let _probe = scratch.hold_file("probe.cjs")?;
    let _binary = scratch.hold_digest(BINARY, SQLITE.binary_sha256)?;
    let mut command = tool_command(&node.path, scratch.path());
    command.arg("probe.cjs");
    let version = run_tool(
        command,
        "SQLite binary health check",
        Duration::from_secs(15),
        &cancellation,
    )
    .await?;
    let version = version.trim();
    if semver::Version::parse(version).is_err() {
        return Err(FrameworkError::new(
            "NATIVE_ADDON_UNHEALTHY",
            "SQLite did not return a valid version from its in-memory query",
        ));
    }
    if cancellation.is_cancelled() {
        return Err(cancelled());
    }
    project.ensure_current()?;
    package.ensure_current()?;
    let build = package.create_directory("build")?;
    let release = build.create_directory("Release")?;
    release.create_file(BINARY, &binary)?;
    Ok(MiaoSqliteReceipt {
        artifact: SQLITE,
        sqlite_version: version.into(),
    })
}

fn matches_artifact(bytes: &[u8], size: u64, digest: &str) -> bool {
    bytes.len() as u64 == size && hex::encode(Sha256::digest(bytes)) == digest
}

fn unpack(bytes: &[u8], binary_size: u64) -> Result<Vec<u8>> {
    let mut payload = Vec::new();
    GzDecoder::new(bytes)
        .take(MAX_TAR_BYTES + 1)
        .read_to_end(&mut payload)?;
    if payload.len() as u64 > MAX_TAR_BYTES {
        return Err(invalid_archive());
    }
    let mut tar = tar::Archive::new(payload.as_slice());
    let mut binary = None;
    let mut directories = std::collections::BTreeSet::new();
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path_bytes();
        let kind = entry.header().entry_type();
        let name = std::str::from_utf8(&path)
            .map_err(|_| invalid_archive())?
            .trim_end_matches('/');
        if kind.is_dir() && matches!(name, "build" | "build/Release") && entry.size() == 0 {
            if !directories.insert(name.to_owned()) {
                return Err(invalid_archive());
            }
        } else if kind.is_file()
            && path.as_ref() == BINARY_ENTRY.as_bytes()
            && entry.size() == binary_size
            && binary.is_none()
        {
            let mut content = Vec::new();
            entry.read_to_end(&mut content)?;
            binary = Some(content);
        } else {
            return Err(invalid_archive());
        }
    }
    binary.ok_or_else(invalid_archive)
}

fn invalid_archive() -> FrameworkError {
    FrameworkError::new(
        "NATIVE_ADDON_INTEGRITY",
        "The SQLite prebuild does not match its reviewed archive or binary",
    )
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let mut tar = tar::Builder::new(encoder);
        for (name, content) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(0o600);
            header.set_cksum();
            tar.append_data(&mut header, name, *content).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn only_single_exact_native_binary_is_accepted() {
        let bytes = archive(&[(BINARY_ENTRY, b"addon")]);
        assert_eq!(unpack(&bytes, 5).unwrap(), b"addon");
        assert!(unpack(&bytes, 1).is_err());
        assert!(
            unpack(
                &archive(&[(BINARY_ENTRY, b"addon"), (BINARY_ENTRY, b"addon")]),
                5
            )
            .is_err()
        );
        assert!(
            unpack(
                &archive(&[(BINARY_ENTRY, b"addon"), ("unexpected.js", b"extra")]),
                5
            )
            .is_err()
        );
        assert!(!matches_artifact(
            b"wrong",
            SQLITE.binary_bytes,
            SQLITE.binary_sha256
        ));
    }

    #[test]
    fn gzip_output_is_bounded_before_reading_tar() {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder
            .write_all(&vec![0; MAX_TAR_BYTES as usize + 1])
            .unwrap();
        assert!(unpack(&encoder.finish().unwrap(), SQLITE.binary_bytes).is_err());
    }
}
