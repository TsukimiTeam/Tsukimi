use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use crate::{
    HealthReport, InstallPlan, Installed, Manifest, OfflineArtifact, ProgressCallback, Result,
    RuntimeError, RuntimeProgress, Stage, archive, catalog, platform, provider,
    storage::{SecureDir, join_relative, random_id, valid_relative},
};

#[derive(Clone)]
pub struct RuntimeManager {
    root: SecureDir,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Owned {
    schema_version: u32,
    installed: Installed,
    files: Vec<FileHash>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FileHash {
    path: String,
    bytes: u64,
    sha256: String,
}

struct StageGuard {
    parent: SecureDir,
    name: String,
    active: bool,
    generated: bool,
}
impl Drop for StageGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = if self.generated {
                self.parent.remove_generated_child(&self.name)
            } else {
                self.parent.remove_child(&self.name)
            };
        }
    }
}

impl RuntimeManager {
    pub fn open(root: &Path) -> Result<Self> {
        let root = SecureDir::open(root, false)?;
        for name in ["runtimes", "cache", "inbox", "exports"] {
            root.child(name, true, false)?;
        }
        root.directory("cache/runtimes", true)?;
        root.directory("cache/runtime-health", true)?;
        root.directory("runtimes/.staging", true)?;
        root.directory("runtimes/.locks", true)?;
        Ok(Self { root })
    }

    pub fn plan(&self, manifest: &Manifest) -> Result<InstallPlan> {
        catalog::trusted(manifest)?;
        let platform = platform::detect_sync(&self.root.path)?;
        let required = manifest
            .archive_bytes
            .checked_mul(2)
            .and_then(|value| value.checked_add(manifest.max_expanded_bytes))
            .and_then(|value| value.checked_add(64 * 1024 * 1024))
            .ok_or_else(|| {
                RuntimeError::new("SPACE_OVERFLOW", "Runtime space estimate overflowed")
            })?;
        let reason = if !platform.writable {
            Some("Data root is not writable")
        } else if (manifest.target.os != "any" && manifest.target.os != platform.os)
            || (manifest.target.arch != "any" && manifest.target.arch != platform.arch)
            || (!platform.native_execution && manifest.target.arch != "any")
        {
            Some("The catalog asset does not match this native host")
        } else if manifest
            .target
            .minimum_os
            .as_ref()
            .is_some_and(|minimum| version_parts(&platform.kernel) < version_parts(minimum))
        {
            Some("The operating system is older than the reviewed runtime minimum")
        } else if platform.available_bytes < required {
            Some("Insufficient free space for archive, staging and health checks")
        } else {
            None
        };
        Ok(InstallPlan {
            manifest_id: manifest.id.clone(),
            provider: manifest.provider,
            version: manifest.version.clone(),
            target: manifest.target.clone(),
            archive_bytes: manifest.archive_bytes,
            expanded_bytes: manifest.expanded_bytes,
            required_bytes: required,
            available_bytes: platform.available_bytes,
            supported: reason.is_none(),
            reason: reason.map(str::to_owned),
            stages: vec![
                Stage::Verify,
                Stage::Extract,
                Stage::Health,
                Stage::Commit,
                Stage::Cache,
            ],
            redistribution_allowed: manifest.license.redistribution_allowed,
        })
    }

    fn lock(&self, id: &str) -> Result<File> {
        let locks = self.root.directory("runtimes/.locks", false)?;
        let name = format!("{id}.lock");
        match locks.create_file(&name) {
            Ok(file) => drop(file),
            Err(_) => {
                locks.read_file(&name)?;
            }
        }
        let file = locks.read_file(&name)?;
        fs2::FileExt::try_lock_exclusive(&file).map_err(|_| {
            RuntimeError::new(
                "RUNTIME_BUSY",
                "Another operation holds this runtime resource lock",
            )
        })?;
        Ok(file)
    }

    fn archive_file(&self, path: &Path) -> Result<File> {
        let relative = path.strip_prefix(&self.root.path).map_err(|_| {
            RuntimeError::new(
                "ARCHIVE_OUTSIDE_CACHE",
                "Archive must be inside this data root's cache or inbox",
            )
        })?;
        let normalized = relative
            .to_str()
            .ok_or_else(|| RuntimeError::new("UNSAFE_PATH", "Archive path is not UTF-8"))?
            .replace('\\', "/");
        if !normalized.starts_with("cache/") && !normalized.starts_with("inbox/") {
            return Err(RuntimeError::new(
                "ARCHIVE_OUTSIDE_CACHE",
                "Archive must be inside cache or inbox",
            ));
        }
        self.root.read_file(&normalized)
    }

    pub async fn install_archive(
        &self,
        manifest: &Manifest,
        archive_path: &Path,
        node_dependency: Option<&Path>,
        cancellation: CancellationToken,
        progress: ProgressCallback,
    ) -> Result<Installed> {
        let plan = self.plan(manifest)?;
        if !plan.supported {
            return Err(RuntimeError::new(
                "UNSUPPORTED_RUNTIME",
                plan.reason
                    .as_deref()
                    .unwrap_or("Runtime target unavailable"),
            ));
        }
        let _lock = self.lock(&manifest.id)?;
        if cancellation.is_cancelled() {
            return Err(RuntimeError::cancelled());
        }
        let file = self
            .archive_file(archive_path)
            .map_err(|error| error.with_operation("open_archive"))?;
        let manifest_copy = manifest.clone();
        let worker_cancel = cancellation.clone();
        let worker_progress = progress.clone();
        let bytes = tokio::task::spawn_blocking(move || {
            archive::snapshot(file, &manifest_copy, &worker_cancel, &worker_progress)
        })
        .await
        .map_err(|_| {
            RuntimeError::new("VERIFY_INTERRUPTED", "Runtime verification worker stopped")
        })??;
        let bytes = Arc::new(bytes);
        let staging = self.root.directory("runtimes/.staging", false)?;
        let id = random_id()?;
        let mut cleanup = StageGuard {
            parent: staging.clone(),
            name: id.clone(),
            active: true,
            generated: false,
        };
        let stage = staging.child(&id, true, true)?;
        let worker_stage = stage.clone();
        let worker_manifest = manifest.clone();
        let worker_cancel = cancellation.clone();
        let worker_progress = progress.clone();
        let worker_bytes = bytes.clone();
        tokio::task::spawn_blocking(move || {
            archive::extract(
                &worker_bytes,
                &worker_stage,
                &worker_manifest,
                &worker_cancel,
                &worker_progress,
            )
        })
        .await
        .map_err(|_| {
            RuntimeError::new(
                "EXTRACTION_INTERRUPTED",
                "Runtime extraction worker stopped",
            )
        })??;
        progress(RuntimeProgress {
            stage: Stage::Health,
            bytes: 0,
            total_bytes: None,
            files: 0,
            total_files: None,
        });
        let health = self
            .health_path(manifest, &stage, node_dependency, cancellation.clone())
            .await
            .map_err(|error| error.with_operation("provider_health"))?;
        if cancellation.is_cancelled() {
            return Err(RuntimeError::cancelled());
        }
        if !health.healthy {
            return Err(RuntimeError::new(
                "RUNTIME_UNHEALTHY",
                "Runtime provider health failed before commit",
            ));
        }
        let target = format!(
            "{}-{}-{}",
            manifest.target.os, manifest.target.arch, manifest.target.abi
        );
        valid_relative(&target)?;
        let parent_relative = format!(
            "runtimes/{}/{}/{target}",
            manifest.provider.id(),
            manifest.version
        );
        let parent = self.root.directory(&parent_relative, true)?;
        let installed = Installed {
            id: id.clone(),
            manifest_id: manifest.id.clone(),
            provider: manifest.provider,
            version: manifest.version.clone(),
            target: manifest.target.clone(),
            relative_path: format!("{parent_relative}/{id}"),
            entrypoints: manifest.entrypoints.clone(),
            archive_sha256: manifest.integrity.sha256.clone(),
            health,
            installed_at: catalog::now(),
        };
        let files = hash_tree(&stage, "", &cancellation)
            .map_err(|error| error.with_operation("hash_installed_files"))?;
        let record = serde_json::to_vec(&Owned {
            schema_version: 1,
            installed: installed.clone(),
            files,
        })
        .map_err(|_| {
            RuntimeError::new(
                "SERIALIZATION_FAILED",
                "Runtime ownership record could not be encoded",
            )
        })?;
        stage
            .write_atomic(".tsukimi-owned.json", &record)
            .map_err(|error| error.with_operation("write_ownership_record"))?;
        let cache = self.root.directory("cache/runtimes", false)?;
        cache
            .write_atomic(&format!("{}.archive", manifest.integrity.sha256), &bytes)
            .map_err(|error| error.with_operation("cache_verified_archive"))?;
        if cancellation.is_cancelled() {
            return Err(RuntimeError::cancelled());
        }
        progress(RuntimeProgress {
            stage: Stage::Commit,
            bytes: manifest.expanded_bytes,
            total_bytes: Some(manifest.expanded_bytes),
            files: 0,
            total_files: None,
        });
        publish_runtime(&cancellation, || stage.rename_to(&parent, &id))
            .await
            .map_err(|error| error.with_operation("publish_runtime"))?;
        cleanup.active = false;
        Ok(installed)
    }

    async fn health_path(
        &self,
        manifest: &Manifest,
        directory: &SecureDir,
        node: Option<&Path>,
        cancel: CancellationToken,
    ) -> Result<HealthReport> {
        let parent = self.root.directory("cache/runtime-health", false)?;
        let name = random_id()?;
        let scratch = parent.child(&name, true, false)?;
        let mut cleanup = StageGuard {
            parent,
            name,
            active: true,
            generated: true,
        };
        let mut report =
            provider::managed_health(manifest, directory, &scratch, node, cancel).await;
        if let Ok(health) = &mut report
            && manifest.provider == crate::Provider::Browser
        {
            let image = scratch.read_small("font.png", 16 * 1024 * 1024)?;
            let name = format!("{}.png", manifest.id);
            self.root
                .directory("cache/runtime-health-evidence", true)?
                .write_atomic(&name, &image)
                .map_err(|error| error.with_operation("persist_browser_screenshot"))?;
            health.checks.insert(
                "screenshotRelativePath".into(),
                serde_json::json!(format!("cache/runtime-health-evidence/{name}")),
            );
        }
        drop(scratch);
        let removed = provider::retry_scratch_cleanup(|| {
            cleanup.parent.remove_generated_child(&cleanup.name)
        })
        .await;
        cleanup.active = false;
        drop(cleanup);
        report.and_then(|health| {
            removed.map_err(|error| error.with_operation("cleanup_provider_scratch"))?;
            Ok(health)
        })
    }

    fn expected_generation(&self, installed: &Installed) -> Result<String> {
        if installed.id.len() != 32 || !installed.id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(RuntimeError::new(
                "INVALID_RUNTIME_ID",
                "Runtime generation identifier is invalid",
            ));
        }
        let manifest = catalog::bundled_catalog()?
            .into_iter()
            .find(|manifest| manifest.id == installed.manifest_id)
            .ok_or_else(|| {
                RuntimeError::new(
                    "MANIFEST_NOT_FOUND",
                    "Runtime manifest is no longer trusted",
                )
            })?;
        let expected = format!(
            "runtimes/{}/{}/{}-{}-{}/{}",
            manifest.provider.id(),
            manifest.version,
            manifest.target.os,
            manifest.target.arch,
            manifest.target.abi,
            installed.id
        );
        if expected != installed.relative_path
            || manifest.entrypoints != installed.entrypoints
            || manifest.integrity.sha256 != installed.archive_sha256
        {
            return Err(RuntimeError::new(
                "OWNERSHIP_MISMATCH",
                "Runtime record is outside its owned generation",
            ));
        }
        Ok(expected)
    }

    fn owned(&self, installed: &Installed) -> Result<(SecureDir, Owned)> {
        let expected = self.expected_generation(installed)?;
        let directory = self.root.directory(&expected, false)?;
        let owned: Owned =
            serde_json::from_slice(&directory.read_small(".tsukimi-owned.json", 8 * 1024 * 1024)?)
                .map_err(|_| {
                    RuntimeError::new("OWNERSHIP_MISMATCH", "Runtime ownership record is invalid")
                })?;
        if owned.schema_version != 1 || owned.installed != *installed {
            return Err(RuntimeError::new(
                "OWNERSHIP_MISMATCH",
                "Runtime ownership record does not match the requested generation",
            ));
        }
        Ok((directory, owned))
    }

    fn validate_owned(
        &self,
        installed: &Installed,
        cancellation: &CancellationToken,
    ) -> Result<SecureDir> {
        let (directory, owned) = self.owned(installed)?;
        for expected in owned.files {
            if cancellation.is_cancelled() {
                return Err(RuntimeError::cancelled());
            }
            let observed = hash_file(&directory, &expected.path).map_err(|error| {
                let mut error = error.with_operation("validate_installed_file");
                error.detail["relativePath"] = serde_json::json!(expected.path);
                error
            })?;
            if observed.bytes != expected.bytes || observed.sha256 != expected.sha256 {
                return Err(RuntimeError::new(
                    "RUNTIME_TAMPERED",
                    "Installed file differs from its verified generation",
                ));
            }
        }
        Ok(directory)
    }

    pub fn resolve_entry(
        &self,
        installed: &Installed,
        entry: &str,
        cancellation: CancellationToken,
    ) -> Result<PathBuf> {
        let _lock = self.lock(&installed.manifest_id)?;
        let directory = self.validate_owned(installed, &cancellation)?;
        let relative = installed.entrypoints.get(entry).ok_or_else(|| {
            RuntimeError::new(
                "ENTRYPOINT_MISSING",
                "Requested provider entrypoint is absent",
            )
        })?;
        join_relative(&directory.path, relative)
    }

    pub async fn health(
        &self,
        installed: &Installed,
        node_dependency: Option<&Path>,
        cancellation: CancellationToken,
    ) -> Result<HealthReport> {
        let _lock = self.lock(&installed.manifest_id)?;
        let directory = self.validate_owned(installed, &cancellation)?;
        let manifest = catalog::bundled_catalog()?
            .into_iter()
            .find(|manifest| manifest.id == installed.manifest_id)
            .ok_or_else(|| RuntimeError::new("MANIFEST_NOT_FOUND", "Runtime manifest not found"))?;
        self.health_path(&manifest, &directory, node_dependency, cancellation)
            .await
            .map_err(|error| error.with_operation("recheck_provider_health"))
    }

    pub fn remove(
        &self,
        installed: &Installed,
        reference_count: u64,
        confirmed: bool,
    ) -> Result<()> {
        if !confirmed {
            return Err(RuntimeError::new(
                "CONFIRMATION_REQUIRED",
                "Explicit runtime generation removal confirmation is required",
            ));
        }
        if reference_count != 0 {
            return Err(RuntimeError::new(
                "RUNTIME_IN_USE",
                "Referenced runtime generations cannot be removed",
            ));
        }
        let _lock = self.lock(&installed.manifest_id)?;
        let expected = self.expected_generation(installed)?;
        match self.root.directory(&expected, false) {
            Ok(directory) => drop(directory),
            Err(error) if error.code == "RUNTIME_IO" && error.detail["kind"] == "NotFound" => {
                return Ok(());
            }
            Err(error) => return Err(error),
        }
        let (directory, _) = self.owned(installed)?;
        drop(directory);
        let (parent, name) = installed
            .relative_path
            .rsplit_once('/')
            .ok_or_else(|| RuntimeError::new("OWNERSHIP_MISMATCH", "Invalid generation path"))?;
        self.root.directory(parent, false)?.remove_child(name)
    }

    pub fn inventory(&self) -> Result<Vec<Installed>> {
        let mut results = Vec::new();
        for manifest in catalog::bundled_catalog()? {
            let relative = format!(
                "runtimes/{}/{}/{}-{}-{}",
                manifest.provider.id(),
                manifest.version,
                manifest.target.os,
                manifest.target.arch,
                manifest.target.abi
            );
            let parent = match self.root.directory(&relative, false) {
                Ok(parent) => parent,
                Err(error) if error.detail["kind"] == "NotFound" => continue,
                Err(error) => return Err(error),
            };
            for name in parent.entries()? {
                let directory = parent.child(&name, false, false)?;
                let owned: Owned = serde_json::from_slice(
                    &directory.read_small(".tsukimi-owned.json", 8 * 1024 * 1024)?,
                )
                .map_err(|_| {
                    RuntimeError::new(
                        "OWNERSHIP_MISMATCH",
                        "Runtime ownership metadata is invalid",
                    )
                })?;
                self.validate_owned(&owned.installed, &CancellationToken::new())?;
                results.push(owned.installed);
            }
        }
        Ok(results)
    }

    pub fn export_cached(&self, manifest: &Manifest, confirmed: bool) -> Result<OfflineArtifact> {
        catalog::trusted(manifest)?;
        if !confirmed || !manifest.license.personal_offline_backup_allowed {
            return Err(RuntimeError::new(
                "OFFLINE_EXPORT_NOT_AUTHORIZED",
                "Confirm personal offline backup; redistribution is not authorized",
            ));
        }
        let _lock = self.lock(&manifest.id)?;
        let name = format!("{}.archive", manifest.integrity.sha256);
        let cache = self.root.directory("cache/runtimes", false)?;
        let progress: ProgressCallback = Arc::new(|_| {});
        let bytes = archive::snapshot(
            cache.read_file(&name)?,
            manifest,
            &CancellationToken::new(),
            &progress,
        )?;
        self.root
            .child("exports", false, false)?
            .write_atomic(&name, &bytes)?;
        Ok(OfflineArtifact {
            manifest_id: manifest.id.clone(),
            relative_path: format!("exports/{name}"),
            bytes: manifest.archive_bytes,
            sha256: manifest.integrity.sha256.clone(),
            redistribution_allowed: false,
        })
    }

    pub fn import_cached(
        &self,
        manifest: &Manifest,
        cancellation: CancellationToken,
    ) -> Result<OfflineArtifact> {
        catalog::trusted(manifest)?;
        let _lock = self.lock(&manifest.id)?;
        let name = format!("{}.archive", manifest.integrity.sha256);
        let progress: ProgressCallback = Arc::new(|_| {});
        let bytes = archive::snapshot(
            self.root.child("inbox", false, false)?.read_file(&name)?,
            manifest,
            &cancellation,
            &progress,
        )?;
        self.root
            .directory("cache/runtimes", false)?
            .write_atomic(&name, &bytes)?;
        Ok(OfflineArtifact {
            manifest_id: manifest.id.clone(),
            relative_path: format!("cache/runtimes/{name}"),
            bytes: manifest.archive_bytes,
            sha256: manifest.integrity.sha256.clone(),
            redistribution_allowed: false,
        })
    }

    pub fn cache_path(&self, manifest: &Manifest) -> Result<PathBuf> {
        catalog::trusted(manifest)?;
        join_relative(
            &self.root.path,
            &format!("cache/runtimes/{}.archive", manifest.integrity.sha256),
        )
    }
}

// On Windows a just-checked executable can still be open when its directory
// is published. Retry only the same non-replacing rename on the pinned handles.
async fn publish_runtime(
    cancel: &CancellationToken,
    mut rename: impl FnMut() -> Result<()>,
) -> Result<()> {
    let mut delays = [60, 180, 400, 800, 1600].into_iter();
    loop {
        if cancel.is_cancelled() {
            return Err(RuntimeError::cancelled());
        }
        match rename() {
            Err(error)
                if cfg!(windows)
                    && error.code == "RUNTIME_IO"
                    && matches!(error.detail["osCode"].as_i64(), Some(5 | 32 | 33)) =>
            {
                let Some(delay) = delays.next() else {
                    return Err(error);
                };
                tokio::select! {
                    _ = cancel.cancelled() => return Err(RuntimeError::cancelled()),
                    _ = tokio::time::sleep(std::time::Duration::from_millis(delay)) => {}
                }
            }
            result => return result,
        }
    }
}

fn version_parts(version: &str) -> Vec<u64> {
    version
        .split('.')
        .filter_map(|part| part.parse().ok())
        .collect()
}
fn hash_file(directory: &SecureDir, path: &str) -> Result<FileHash> {
    let mut file = directory.read_file(path)?;
    let bytes = file.metadata()?.len();
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(FileHash {
        path: path.into(),
        bytes,
        sha256: hex::encode(hash.finalize()),
    })
}
fn hash_tree(
    directory: &SecureDir,
    prefix: &str,
    cancel: &CancellationToken,
) -> Result<Vec<FileHash>> {
    let mut results = Vec::new();
    for name in directory.entries()? {
        if cancel.is_cancelled() {
            return Err(RuntimeError::cancelled());
        }
        valid_relative(&name)?;
        match directory.child(&name, false, false) {
            Ok(child) => results.extend(hash_tree(&child, &format!("{prefix}{name}/"), cancel)?),
            Err(_) => {
                let mut file = hash_file(directory, &name)?;
                file.path = format!("{prefix}{name}");
                results.push(file);
            }
        }
    }
    Ok(results)
}

#[cfg(all(test, windows))]
#[tokio::test]
async fn publish_retries_transient_windows_locks_only_and_observes_cancellation() {
    let cancel = CancellationToken::new();
    let mut calls = 0;
    publish_runtime(&cancel, || {
        calls += 1;
        if calls == 1 {
            return Err(std::io::Error::from_raw_os_error(5).into());
        }
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(calls, 2);
    let error = publish_runtime(&cancel, || {
        calls += 1;
        Err(std::io::Error::from_raw_os_error(183).into())
    })
    .await
    .unwrap_err();
    assert_eq!(error.detail["osCode"], 183);
    assert_eq!(calls, 3);
    let error = publish_runtime(&cancel, || {
        calls += 1;
        cancel.cancel();
        Err(std::io::Error::from_raw_os_error(32).into())
    })
    .await
    .unwrap_err();
    assert_eq!(error.code, "CANCELLED");
    assert_eq!(calls, 4);
}
