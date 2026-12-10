#![cfg(windows)]

use sha2::{Digest, Sha256};
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;
use tsukimi_framework::{
    FrameworkProvider, GitExecutable, ProjectRoot,
    plugins::{self, PluginAction, PluginPlan, PluginReceipt, PluginRequest, PluginState},
};

#[tokio::test]
#[ignore = "requires TSUKIMI_FRAMEWORK_GIT pointing to a bound native Git executable"]
async fn quarantine_preserves_a_clean_manual_git_checkout_and_refuses_local_changes() {
    use plugins::quarantine;
    let git_path = required_path("TSUKIMI_FRAMEWORK_GIT");
    let git = GitExecutable::new(git_path.clone()).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let plugin = temp.path().join("plugins").join("manual");
    fs::create_dir_all(&plugin).unwrap();
    let git_cmd = |args: &[&str]| {
        let output = std::process::Command::new(&git_path)
            .current_dir(&plugin)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "NUL")
            .args(["-c", "core.autocrlf=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    git_cmd(&["init", "--quiet", "--template="]);
    git_cmd(&[
        "remote",
        "add",
        "origin",
        "git@github.com:fixture/quarantine.git",
    ]);
    let original = b"export const example = true;\n";
    fs::write(plugin.join("index.js"), original).unwrap();
    fs::write(plugin.join(".gitignore"), b"local-data\n").unwrap();
    git_cmd(&["add", "index.js", ".gitignore"]);
    git_cmd(&[
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=fixture@localhost",
        "commit",
        "--quiet",
        "--no-gpg-sign",
        "-m",
        "Inert test fixture",
    ]);
    let pin = git_cmd(&["rev-parse", "HEAD"]);
    let root = ProjectRoot::open(temp.path()).unwrap();
    let cancel = CancellationToken::new();
    let candidate = quarantine::candidates(&root, false, &cancel)
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(candidate.commit.as_deref(), Some(pin.as_str()));
    assert_eq!(
        candidate.repository.as_deref(),
        Some("https://github.com/fixture/quarantine.git")
    );
    let id = "a".repeat(64);
    fs::write(plugin.join("index.js"), b"local change").unwrap();
    assert!(
        quarantine::prepare(&root, &candidate, &id, Some(&git), &cancel)
            .await
            .unwrap()
            .is_none()
    );
    fs::write(plugin.join("index.js"), original).unwrap();
    fs::write(plugin.join("local-data"), b"private data").unwrap();
    assert!(
        quarantine::prepare(&root, &candidate, &id, Some(&git), &cancel)
            .await
            .unwrap()
            .is_none()
    );
    fs::remove_file(plugin.join("local-data")).unwrap();
    let ticket = quarantine::prepare(&root, &candidate, &id, Some(&git), &cancel)
        .await
        .unwrap()
        .unwrap();
    ticket.apply(&root, false, &cancel).unwrap();
    assert!(!plugin.exists());
    assert_eq!(
        fs::read(root.path().join(&ticket.retained).join("index.js")).unwrap(),
        original
    );
    fs::create_dir(&plugin).unwrap();
    assert!(ticket.apply(&root, true, &cancel).is_err());
    fs::remove_dir(&plugin).unwrap();
    ticket.apply(&root, true, &cancel).unwrap();
    assert_eq!(git_cmd(&["rev-parse", "HEAD"]), pin);
    assert_eq!(fs::read(plugin.join("index.js")).unwrap(), original);
}

#[test]
#[ignore = "requires an explicit retained private pinned framework directory; only writes to a new trial"]
fn market_javascript_replaces_and_rolls_back_exact_file_bytes() {
    use tsukimi_framework::plugins::javascript::{self, ScriptSource};
    let fixtures = trial_source();
    for (provider, name) in [
        (FrameworkProvider::Trss, "TRSS 月见"),
        (FrameworkProvider::Miao, "Miao 月见"),
    ] {
        let source = fixtures.subdirectory(name).unwrap();
        let temporary = tempfile::tempdir().unwrap();
        let project = prepare_project(&source, &temporary.path().join("script-check"), provider);
        let initial = b"export const scriptRevision = 1;\n";
        let changed = b"export const scriptRevision = 2;\n";
        let target = |bytes: &[u8]| ScriptSource {
            plugin_id: "b".repeat(64),
            filename: "fixture.js".into(),
            url: if bytes == initial {
                "https://github.com/fixture/first/blob/main/fixture.js"
            } else {
                "https://gitee.com/fixture/second/blob/main/fixture.js"
            }
            .into(),
            commit: None,
            sha256: hex::encode(Sha256::digest(bytes)),
        };
        let install = javascript::plan(
            &project,
            provider,
            target(initial),
            PluginAction::Install,
            None,
            Some(initial),
        )
        .unwrap();
        let install = javascript::apply(&project, &install, &CancellationToken::new()).unwrap();
        assert_eq!(bytes(&project, &install.path), initial);
        assert!(
            javascript::plan(
                &project,
                provider,
                target(initial),
                PluginAction::Update,
                None,
                Some(changed)
            )
            .is_err()
        );
        let update = javascript::plan(
            &project,
            provider,
            target(changed),
            PluginAction::Update,
            None,
            Some(changed),
        )
        .unwrap();
        assert_eq!(update.load_url(), Some(target(changed).url.as_str()));
        let update = javascript::apply(&project, &update, &CancellationToken::new()).unwrap();
        assert_eq!(bytes(&project, &update.path), changed);
        assert!(update.snapshot_id.is_some());
        let rollback = javascript::plan(
            &project,
            provider,
            target(changed),
            PluginAction::Rollback,
            update.snapshot_id,
            None,
        )
        .unwrap();
        assert_eq!(rollback.load_url(), Some(target(initial).url.as_str()));
        let rollback = javascript::apply(&project, &rollback, &CancellationToken::new()).unwrap();
        assert_eq!(bytes(&project, &rollback.path), initial);
        assert_eq!(rollback.sha256, target(initial).sha256);
    }
}

const PLUGIN: &str = "planet-plugin";
const ACTIVE: &str = "plugins/planet-plugin";
const OLD: &str = "cbc89caf859843489a5fe988c1fdec60cd809890";
const NEW: &str = "1889eaf3c96cb886fb91c064a2d663e6ac528135";
const CHANGED_FILE: &str = "data/codex/codes-local.json";
const LOCAL_FILE: &str = "local-retained.json";
const LOCAL_CONTENT: &[u8] = b"{\"data\":\"local only\"}\n";

fn required_path(key: &str) -> PathBuf {
    let path = PathBuf::from(env::var_os(key).unwrap_or_else(|| panic!("Set {key}")));
    assert!(path.is_absolute());
    path
}

fn trial_source() -> ProjectRoot {
    let temporary = ProjectRoot::open(&env::temp_dir()).unwrap();
    let source = ProjectRoot::open(&required_path("TSUKIMI_PHASE05_FRAMEWORK_ROOT")).unwrap();
    assert_eq!(source.path().parent(), Some(temporary.path()));
    assert!(
        source
            .path()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("t3f-")
    );
    source
}

fn copy(source: &ProjectRoot, target: &Path, relative: &str) {
    for entry in source.list(relative, 4096).unwrap() {
        let child = format!("{relative}/{}", entry.name);
        let destination = target.join(&child);
        match entry.kind.as_str() {
            "directory" => {
                fs::create_dir(&destination).unwrap();
                copy(source, target, &child);
            }
            "file"
                if child.starts_with("resources/")
                    && ![".js", ".json"]
                        .iter()
                        .any(|suffix| child.ends_with(suffix)) => {}
            "file" => fs::write(
                destination,
                source.read_bytes(&child, 8 * 1024 * 1024).unwrap(),
            )
            .unwrap(),
            _ => panic!("Unexpected file kind in reviewed temporary framework: {child}"),
        }
    }
}

fn prepare_project(
    source: &ProjectRoot,
    target: &Path,
    provider: FrameworkProvider,
) -> ProjectRoot {
    fs::create_dir(target).unwrap();
    fs::create_dir(target.join("plugins")).unwrap();
    fs::create_dir(target.join("renderers")).unwrap();
    fs::create_dir_all(target.join("config/config")).unwrap();
    for relative in ["app.js", "package.json"] {
        fs::write(
            target.join(relative),
            source.read_bytes(relative, 64 * 1024).unwrap(),
        )
        .unwrap();
    }
    for relative in ["lib", "config/default_config"] {
        fs::create_dir(target.join(relative)).unwrap();
        copy(source, target, relative);
    }
    if provider == FrameworkProvider::Miao {
        let companion = source.subdirectory("plugins/miao-plugin").unwrap();
        assert_eq!(
            head(source, "plugins/miao-plugin"),
            "7eb13927ec6cc9b3d55516a61adfcd5de353656f"
        );
        let target_companion = target.join("plugins/miao-plugin");
        for relative in ["components", "config/system", "models", "resources"] {
            fs::create_dir_all(target_companion.join(relative)).unwrap();
            copy(&companion, &target_companion, relative);
        }
        fs::create_dir(target_companion.join("tools")).unwrap();
        for relative in ["package.json", "CHANGELOG.md", "tools/path.js"] {
            fs::write(
                target_companion.join(relative),
                companion.read_bytes(relative, 64 * 1024).unwrap(),
            )
            .unwrap();
        }
        let genshin = "plugins/genshin/model";
        fs::create_dir_all(target.join(genshin)).unwrap();
        copy(source, target, genshin);
    }
    fs::write(target.join("plugins/未加载.js"), b"export {}\n").unwrap();
    fs::create_dir(target.join("plugins/测试脚本")).unwrap();
    fs::write(target.join("plugins/测试脚本/sample.js"), b"export {}\n").unwrap();
    ProjectRoot::open(target).unwrap()
}

fn request(action: PluginAction, commit: Option<&str>, snapshot: Option<&str>) -> PluginRequest {
    PluginRequest {
        plugin_id: PLUGIN.into(),
        action,
        commit: commit.map(str::to_owned),
        snapshot_id: snapshot.map(str::to_owned),
    }
}

async fn reviewed(
    project: &ProjectRoot,
    provider: FrameworkProvider,
    request: PluginRequest,
    git: Option<&GitExecutable>,
) -> PluginPlan {
    let plan = plugins::plan(project, provider, &request, git, CancellationToken::new())
        .await
        .unwrap();
    serde_json::from_value(serde_json::to_value(plan).unwrap()).unwrap()
}

async fn apply(
    project: &ProjectRoot,
    plan: &PluginPlan,
    git: Option<&GitExecutable>,
) -> PluginReceipt {
    let receipt = plugins::apply(project, plan, git, CancellationToken::new())
        .await
        .unwrap();
    assert!(receipt.data_retained && !receipt.scripts_executed);
    assert_eq!(receipt.plugin_id, PLUGIN);
    receipt
}

fn bytes(project: &ProjectRoot, relative: &str) -> Vec<u8> {
    project.read_bytes(relative, 1024 * 1024).unwrap()
}

fn head(project: &ProjectRoot, relative: &str) -> String {
    String::from_utf8(bytes(project, &format!("{relative}/.git/HEAD")))
        .unwrap()
        .trim()
        .into()
}

async fn loader(
    project: &ProjectRoot,
    source: &ProjectRoot,
    provider: FrameworkProvider,
    enabled: bool,
) {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/phase05/plugins-loader.mjs");
    let mut command = Command::new(required_path("TSUKIMI_PHASE05_NODE"));
    command
        .current_dir(project.path())
        .env_clear()
        .args([
            script.as_os_str(),
            source.path().as_os_str(),
            match provider {
                FrameworkProvider::Miao => "miao".as_ref(),
                FrameworkProvider::Trss => "trss".as_ref(),
            },
            if enabled { "enabled" } else { "inactive" }.as_ref(),
        ])
        .kill_on_drop(true);
    for key in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
        if let Some(value) = env::var_os(key) {
            command.env(key, value);
        }
    }
    let output = tokio::time::timeout(Duration::from_secs(30), command.output())
        .await
        .expect("upstream loader enumeration timed out")
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    eprint!("{}", String::from_utf8_lossy(&output.stdout));
}

#[tokio::test]
#[ignore = "uses verified isolated framework sources, a real Node/Git runtime, and fixed public HTTPS Git commits"]
async fn real_catalog_plugin_lifecycle_and_loader_exclusion() {
    let source = trial_source();
    let temporary = tempfile::Builder::new()
        .prefix("t5p-月见-")
        .tempdir()
        .unwrap();
    let git = GitExecutable::new(required_path("TSUKIMI_PHASE05_GIT")).unwrap();
    let catalog = plugins::catalog().unwrap();
    let entry = catalog.iter().find(|entry| entry.id == PLUGIN).unwrap();
    assert_eq!(entry.license.as_deref(), Some("MIT"));
    assert_eq!(
        entry
            .versions
            .iter()
            .map(|version| version.commit.as_str())
            .collect::<Vec<_>>(),
        [NEW, OLD]
    );
    assert!(!entry.redistribution_allowed);

    for (provider, alias) in [
        (FrameworkProvider::Miao, "Miao 月见"),
        (FrameworkProvider::Trss, "TRSS 月见"),
    ] {
        let origin = source.subdirectory(alias).unwrap();
        let path = temporary.path().join(alias);
        let project = prepare_project(&origin, &path, provider);
        let active = path.join(ACTIVE);
        fs::create_dir(&active).unwrap();
        fs::write(active.join(LOCAL_FILE), LOCAL_CONTENT).unwrap();
        let initial = request(PluginAction::Install, Some(OLD), None);
        let conflict = plugins::plan(
            &project,
            provider,
            &initial,
            Some(&git),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
        assert_eq!(conflict.code, "PLUGIN_NOT_MANAGED");
        assert_eq!(fs::read(active.join(LOCAL_FILE)).unwrap(), LOCAL_CONTENT);
        fs::remove_file(active.join(LOCAL_FILE)).unwrap();
        fs::remove_dir(&active).unwrap();
        let install = reviewed(&project, provider, initial, Some(&git)).await;
        assert!(!active.exists());
        let cancellation = CancellationToken::new();
        cancellation.cancel();
        let cancelled = plugins::apply(&project, &install, Some(&git), cancellation)
            .await
            .unwrap_err();
        assert_eq!(cancelled.code, "CANCELLED");
        assert!(!active.exists());

        let installed = apply(&project, &install, Some(&git)).await;
        assert_eq!(installed.commit, OLD);
        assert_eq!(head(&project, ACTIVE), OLD);
        assert_eq!(installed.state, PluginState::Enabled);
        let original = bytes(&project, &format!("{ACTIVE}/{CHANGED_FILE}"));
        let discovered = plugins::discover(&project, Some(&git), CancellationToken::new())
            .await
            .unwrap();
        let disk = discovered.iter().find(|item| item.id == PLUGIN).unwrap();
        assert_eq!(disk.commit.as_deref(), Some(OLD));
        assert_eq!(disk.version.as_deref(), Some("1.0.0"));
        assert_eq!(disk.dirty, Some(false));
        assert_eq!(disk.loader_candidate, Some(true));
        assert_eq!(disk.runtime_state, "not_observed");
        assert!(
            discovered.iter().any(
                |item| item.path == "plugins/未加载.js" && item.loader_candidate == Some(false)
            )
        );
        assert!(
            discovered
                .iter()
                .any(|item| item.path == "plugins/测试脚本/sample.js"
                    && item.loader_candidate == Some(true))
        );
        loader(&project, &origin, provider, true).await;

        fs::write(active.join(LOCAL_FILE), LOCAL_CONTENT).unwrap();
        let change = request(PluginAction::Update, Some(NEW), None);
        let blocked = plugins::plan(
            &project,
            provider,
            &change,
            Some(&git),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
        assert_eq!(blocked.code, "PLUGIN_DIRTY");
        assert_eq!(fs::read(active.join(LOCAL_FILE)).unwrap(), LOCAL_CONTENT);
        fs::remove_file(active.join(LOCAL_FILE)).unwrap();

        let update_plan = reviewed(&project, provider, change, Some(&git)).await;
        fs::write(active.join(LOCAL_FILE), LOCAL_CONTENT).unwrap();
        let blocked = plugins::apply(&project, &update_plan, Some(&git), CancellationToken::new())
            .await
            .unwrap_err();
        assert_eq!(blocked.code, "PLUGIN_CHANGED");
        assert_eq!(head(&project, ACTIVE), OLD);
        assert_eq!(fs::read(active.join(LOCAL_FILE)).unwrap(), LOCAL_CONTENT);
        fs::remove_file(active.join(LOCAL_FILE)).unwrap();

        let updated = apply(&project, &update_plan, Some(&git)).await;
        assert_eq!(head(&project, ACTIVE), NEW);
        assert_ne!(
            bytes(&project, &format!("{ACTIVE}/{CHANGED_FILE}")),
            original
        );
        let first_snapshot = updated.snapshot_id.as_deref().unwrap();
        let retained = format!(".tsukimi-plugins/operations/{first_snapshot}/retained");
        assert_eq!(head(&project, &retained), OLD);
        assert_eq!(
            bytes(&project, &format!("{retained}/{CHANGED_FILE}")),
            original
        );
        let receipt_relative = format!(
            ".tsukimi-plugins/operations/{}/receipt.json",
            update_plan.operation_id
        );
        fs::rename(
            path.join(receipt_relative),
            temporary.path().join(format!("{alias}-receipt.json")),
        )
        .unwrap();
        let reproduced = apply(&project, &update_plan, Some(&git)).await;
        assert_eq!(
            serde_json::to_value(reproduced).unwrap(),
            serde_json::to_value(&updated).unwrap()
        );

        let rollback = reviewed(
            &project,
            provider,
            request(PluginAction::Rollback, None, Some(first_snapshot)),
            None,
        )
        .await;
        let restored = apply(&project, &rollback, None).await;
        assert_eq!(restored.commit, OLD);
        assert_eq!(head(&project, ACTIVE), OLD);
        assert_eq!(
            bytes(&project, &format!("{ACTIVE}/{CHANGED_FILE}")),
            original
        );
        let second_snapshot = restored.snapshot_id.as_deref().unwrap();
        assert_eq!(
            head(
                &project,
                &format!(".tsukimi-plugins/operations/{second_snapshot}/retained")
            ),
            NEW
        );

        fs::write(active.join(LOCAL_FILE), LOCAL_CONTENT).unwrap();
        let disable = reviewed(
            &project,
            provider,
            request(PluginAction::Disable, None, None),
            None,
        )
        .await;
        let disabled = apply(&project, &disable, None).await;
        assert_eq!(disabled.state, PluginState::Disabled);
        assert!(!active.exists());
        assert_eq!(
            bytes(&project, &format!("{}/{LOCAL_FILE}", disabled.path)),
            LOCAL_CONTENT
        );
        let off_disk = plugins::discover(&project, None, CancellationToken::new())
            .await
            .unwrap();
        assert!(
            off_disk
                .iter()
                .any(|item| item.state == PluginState::Disabled
                    && item.loader_candidate == Some(false)
                    && item.dirty == Some(true))
        );
        loader(&project, &origin, provider, false).await;

        let enable = reviewed(
            &project,
            provider,
            request(PluginAction::Enable, None, None),
            None,
        )
        .await;
        fs::create_dir(&active).unwrap();
        fs::write(active.join("unmanaged.txt"), b"do not overwrite\n").unwrap();
        let blocked = plugins::apply(&project, &enable, None, CancellationToken::new())
            .await
            .unwrap_err();
        assert_eq!(blocked.code, "PLUGIN_NOT_MANAGED");
        assert_eq!(
            fs::read(active.join("unmanaged.txt")).unwrap(),
            b"do not overwrite\n"
        );
        fs::remove_file(active.join("unmanaged.txt")).unwrap();
        fs::remove_dir(&active).unwrap();
        assert_eq!(
            apply(&project, &enable, None).await.state,
            PluginState::Enabled
        );
        assert_eq!(fs::read(active.join(LOCAL_FILE)).unwrap(), LOCAL_CONTENT);
        loader(&project, &origin, provider, true).await;

        let uninstall = reviewed(
            &project,
            provider,
            request(PluginAction::Uninstall, None, None),
            None,
        )
        .await;
        let uninstalled = apply(&project, &uninstall, None).await;
        assert_eq!(uninstalled.state, PluginState::Uninstalled);
        assert_eq!(uninstalled.commit, OLD);
        assert!(!active.exists());
        assert_eq!(
            bytes(&project, &format!("{}/{LOCAL_FILE}", uninstalled.path)),
            LOCAL_CONTENT
        );
        let reopened = ProjectRoot::open(project.path()).unwrap();
        let inventory = plugins::discover(&reopened, None, CancellationToken::new())
            .await
            .unwrap();
        assert!(inventory.iter().any(|item| item.id == PLUGIN
            && item.state == PluginState::Retained
            && item.path == uninstalled.path
            && item.loader_candidate == Some(false)));
        loader(&reopened, &origin, provider, false).await;
        eprintln!(
            "catalogPlugin provider={provider:?} installed={OLD} updated={NEW} rollback={OLD} protectedUnmanaged=true dirtyRejectedBeforeAndAfterReview=true privateRetainedData=true receiptReconciled=true scriptsExecuted=false"
        );
    }
    temporary.close().unwrap();
}
