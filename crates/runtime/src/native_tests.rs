use std::{io::Write, path::PathBuf, sync::Arc};

use crate::{
    CancellationToken, Provider, RuntimeManager, bundled_catalog,
    storage::{SecureDir, join_relative},
};

#[tokio::test]
#[ignore = "Requires an explicitly selected installed Windows browser and authorized native child execution"]
async fn real_external_windows_browser_headless_health() {
    let executable = PathBuf::from(
        std::env::var_os("TSUKIMI_RUNTIME_BROWSER")
            .expect("Set TSUKIMI_RUNTIME_BROWSER to the selected browser executable"),
    );
    let report = crate::health_external(
        Provider::Browser,
        &executable,
        None,
        CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(report.healthy);
    assert_eq!(report.checks["chineseGlyphs"]["uniqueGlyphs"], 4);
    assert!(report.checks["screenshotBytes"].as_u64().unwrap() > 1000);
    assert_eq!(
        report.checks["screenshotSha256"].as_str().unwrap().len(),
        64
    );
    println!("{}", serde_json::json!({"externalBrowserHealth":report}));
}

#[tokio::test]
#[ignore = "Requires reviewed Phase 00 Windows archives and authorized native child execution"]
async fn real_managed_windows_browser_install_and_recheck() {
    let cache = PathBuf::from(
        std::env::var_os("TSUKIMI_RUNTIME_ARCHIVES")
            .expect("Set TSUKIMI_RUNTIME_ARCHIVES to the reviewed cache"),
    );
    let temporary = tempfile::Builder::new()
        .prefix("月见 phase02 ")
        .tempdir()
        .unwrap();
    let root = temporary
        .path()
        .canonicalize()
        .unwrap()
        .join("月见 Runtime 环境");
    let secure = SecureDir::open(&root, true).unwrap();
    let manager = RuntimeManager::open(&root).unwrap();
    let manifest = bundled_catalog()
        .unwrap()
        .into_iter()
        .find(|manifest| manifest.provider == Provider::Browser)
        .unwrap();
    let bytes = std::fs::read(cache.join(manifest.source.rsplit('/').next().unwrap())).unwrap();
    let name = format!("{}.archive", manifest.integrity.sha256);
    secure
        .child("inbox", false, false)
        .unwrap()
        .write_atomic(&name, &bytes)
        .unwrap();
    let installed = manager
        .install_archive(
            &manifest,
            &root.join("inbox").join(name),
            None,
            CancellationToken::new(),
            Arc::new(|_| {}),
        )
        .await
        .unwrap();
    println!(
        "{}",
        serde_json::json!({"managedBrowserInstalled":installed.health})
    );
    let screenshot = join_relative(
        &root,
        installed.health.checks["screenshotRelativePath"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    std::fs::copy(screenshot, screenshot_destination()).unwrap();
    let health = manager
        .health(&installed, None, CancellationToken::new())
        .await
        .unwrap();
    assert!(health.healthy);
    assert_eq!(manager.inventory().unwrap().len(), 1);
    manager.remove(&installed, 0, true).unwrap();
    drop(manager);
    drop(secure);
    temporary.close().unwrap();
}

#[tokio::test]
#[ignore = "Requires reviewed Phase 00 Windows archives and authorized native child execution"]
async fn real_windows_archives_install_health_offline_and_rollback() {
    let cache = PathBuf::from(
        std::env::var_os("TSUKIMI_RUNTIME_ARCHIVES")
            .expect("Set TSUKIMI_RUNTIME_ARCHIVES to the read-only reviewed cache"),
    );
    let temporary = tempfile::Builder::new()
        .prefix("月见 phase02 ")
        .tempdir()
        .unwrap();
    std::fs::write(
        temporary.path().join("package.json"),
        r#"{"name":"runtime-health-fixture","private":true,"packageManager":"pnpm@1.0.0"}"#,
    )
    .unwrap();
    std::fs::write(
        temporary.path().join(".npmrc"),
        "registry=http://127.0.0.1:1/\nfetch-retries=0\n",
    )
    .unwrap();
    let root = temporary
        .path()
        .canonicalize()
        .unwrap()
        .join("月见 Runtime 环境");
    let secure = SecureDir::open(&root, true).unwrap();
    let manager = RuntimeManager::open(&root).unwrap();
    let manifests = bundled_catalog().unwrap();
    let mut node = None;
    let mut installed = Vec::new();
    for manifest in manifests {
        let filename = manifest.source.rsplit('/').next().unwrap();
        let bytes = std::fs::read(cache.join(filename)).unwrap();
        assert_eq!(bytes.len() as u64, manifest.archive_bytes);
        let inbox = secure.child("inbox", false, false).unwrap();
        let name = format!("{}.archive", manifest.integrity.sha256);
        inbox.write_atomic(&name, &bytes).unwrap();
        let archive = root.join("inbox").join(name);
        let result = manager
            .install_archive(
                &manifest,
                &archive,
                node.as_deref(),
                CancellationToken::new(),
                Arc::new(|_| {}),
            )
            .await
            .unwrap_or_else(|error| panic!("{} installation failed: {error:?}", manifest.id));
        assert!(result.health.healthy);
        assert_eq!(result.health.observed_version, manifest.version);
        println!(
            "{}",
            serde_json::json!({"nativeInstalled":manifest.provider,"version":manifest.version,"health":result.health})
        );
        if manifest.provider == Provider::Browser {
            let relative = result.health.checks["screenshotRelativePath"]
                .as_str()
                .unwrap();
            let destination = screenshot_destination();
            std::fs::copy(join_relative(&root, relative).unwrap(), destination).unwrap();
        }
        manager
            .health(&result, node.as_deref(), CancellationToken::new())
            .await
            .unwrap();
        if manifest.provider == Provider::Node {
            node = Some(
                manager
                    .resolve_entry(&result, "node", CancellationToken::new())
                    .unwrap(),
            );
        }
        assert!(manager.remove(&result, 1, true).is_err());
        assert!(manager.remove(&result, 0, false).is_err());
        let exported = manager.export_cached(&manifest, true).unwrap();
        assert_eq!(
            std::fs::read(join_relative(&root, &exported.relative_path).unwrap()).unwrap(),
            bytes
        );
        let cancelled = CancellationToken::new();
        cancelled.cancel();
        assert_eq!(
            manager
                .install_archive(
                    &manifest,
                    &archive,
                    node.as_deref(),
                    cancelled,
                    Arc::new(|_| {})
                )
                .await
                .unwrap_err()
                .code,
            "CANCELLED"
        );
        let mut corrupt = bytes.clone();
        corrupt[100] ^= 1;
        inbox
            .write_atomic(archive.file_name().unwrap().to_str().unwrap(), &corrupt)
            .unwrap();
        assert_eq!(
            manager
                .install_archive(
                    &manifest,
                    &archive,
                    node.as_deref(),
                    CancellationToken::new(),
                    Arc::new(|_| {})
                )
                .await
                .unwrap_err()
                .code,
            "ARCHIVE_CHECKSUM_MISMATCH"
        );
        assert!(
            join_relative(&root, &result.relative_path)
                .unwrap()
                .is_dir()
        );
        inbox
            .write_atomic(archive.file_name().unwrap().to_str().unwrap(), &bytes)
            .unwrap();
        manager
            .import_cached(&manifest, CancellationToken::new())
            .unwrap();
        assert!(
            secure
                .directory("runtimes/.staging", false)
                .unwrap()
                .entries()
                .unwrap()
                .is_empty()
        );
        installed.push(result);
    }
    assert_eq!(manager.inventory().unwrap().len(), 5);
    let installed_node = installed
        .iter()
        .find(|runtime| runtime.provider == Provider::Node)
        .unwrap();
    let executable = manager
        .resolve_entry(installed_node, "node", CancellationToken::new())
        .unwrap();
    let mut modified = std::fs::OpenOptions::new()
        .write(true)
        .open(executable)
        .unwrap();
    modified.write_all(b"X").unwrap();
    modified.sync_all().unwrap();
    drop(modified);
    assert_eq!(
        manager
            .resolve_entry(installed_node, "node", CancellationToken::new())
            .unwrap_err()
            .code,
        "RUNTIME_TAMPERED"
    );
    assert_eq!(manager.inventory().unwrap_err().code, "RUNTIME_TAMPERED");
    for runtime in installed.iter().rev() {
        manager.remove(runtime, 0, true).unwrap();
        manager.remove(runtime, 0, true).unwrap();
    }
    assert!(manager.inventory().unwrap().is_empty());
    println!(
        "cancel_checksum_failure_preserved_old_generations=true; references_protected=true; offline_roundtrip=true; dependency_tamper_rejected=true; owned_generations_removed=true"
    );
    drop(manager);
    drop(secure);
    temporary.close().unwrap();
}

fn screenshot_destination() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("tests")
        .join("phase02")
        .join("runtime-browser.png")
}
