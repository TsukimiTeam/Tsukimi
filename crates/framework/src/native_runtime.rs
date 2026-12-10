use crate::ProjectRoot;
use std::{path::PathBuf, sync::Arc};
use tsukimi_runtime::{CancellationToken, Provider, RuntimeManager, bundled_catalog};

#[tokio::test]
#[ignore = "installs reviewed runtime archives into a retained private Phase 03 trial, never system directories"]
async fn prepare_reviewed_trial_runtimes() {
    let trial = PathBuf::from(
        std::env::var_os("TSUKIMI_FRAMEWORK_TRIAL_ROOT")
            .expect("Explicit retained Phase 03 trial root is required"),
    );
    let archive = PathBuf::from(
        std::env::var_os("TSUKIMI_RUNTIME_ARCHIVES")
            .expect("Reviewed runtime archive cache is required"),
    );
    let trial = ProjectRoot::open(&trial).unwrap();
    let deep =
        std::env::var_os("TSUKIMI_FRAMEWORK_VERIFY_DEEP_RUNTIME").is_some_and(|value| value == "1");
    let runtime = if deep {
        trial.create_directory("runtimes-verified").unwrap()
    } else {
        let runtime_temp = tempfile::Builder::new()
            .prefix("t3r-")
            .tempdir()
            .unwrap()
            .keep();
        ProjectRoot::open(&runtime_temp)
            .unwrap()
            .create_directory("r")
            .unwrap()
    };
    let manager = RuntimeManager::open(runtime.path()).unwrap();
    let catalog = bundled_catalog().unwrap();
    let mut node = None;
    let mut paths = serde_json::Map::new();
    for (provider, role) in [
        (Provider::Node, "node"),
        (Provider::Pnpm, "pnpm"),
        (Provider::RedisWindows, "redis_server"),
    ] {
        let manifest = catalog
            .iter()
            .find(|manifest| {
                manifest.provider == provider
                    && manifest.target.os != "linux"
                    && manifest.target.os != "macos"
            })
            .expect("Reviewed Windows catalog provider");
        let bytes =
            std::fs::read(archive.join(manifest.source.rsplit('/').next().unwrap())).unwrap();
        let name = format!("inbox/{}.archive", manifest.integrity.sha256);
        runtime.create_file(&name, &bytes).unwrap();
        let installed = manager
            .install_archive(
                manifest,
                &runtime.path().join(&name),
                node.as_deref(),
                CancellationToken::new(),
                Arc::new(|_| {}),
            )
            .await
            .unwrap();
        assert!(installed.health.healthy);
        let executable = manager
            .resolve_entry(&installed, role, CancellationToken::new())
            .unwrap();
        let executable = std::fs::canonicalize(executable).unwrap();
        let executable = executable
            .to_str()
            .unwrap()
            .strip_prefix(r"\\?\")
            .unwrap_or(executable.to_str().unwrap())
            .to_owned();
        if provider == Provider::Node {
            node = Some(PathBuf::from(&executable));
        }
        eprintln!(
            "reviewedRuntime provider={provider:?} version={} healthy=true executable={executable}",
            manifest.version
        );
        paths.insert(role.into(), serde_json::Value::String(executable));
    }
    trial
        .create_file(
            if deep {
                "runtime-tools-deep.json"
            } else {
                "runtime-tools.json"
            },
            &serde_json::to_vec(&paths).unwrap(),
        )
        .unwrap();
}
