use super::*;

const INTEGRITY: &str =
    "41Cifkg6e8TylSpdtTpeLVMqvSBEVzTttHvERD741+pnZ8ANv0004MRL43QKPDlK9cGvNp6NZWZUBlbGXYxxng==";

fn tools() -> DependencyTools {
    let root = if cfg!(windows) {
        "C:/fixture"
    } else {
        "/fixture"
    };
    DependencyTools {
        node: Path::new(root).join(if cfg!(windows) { "node.exe" } else { "node" }),
        node_version: "24.14.1".into(),
        pnpm_script: Path::new(root).join("pnpm.cjs"),
        pnpm_version: PNPM_VERSION.into(),
    }
}

fn archive_lock(importers: &str) -> String {
    format!(
        "lockfileVersion: '9.0'\nsettings:\n  autoInstallPeers: true\n  excludeLinksFromLockfile: false\nimporters:\n{importers}\npackages:\n  is-number@7.0.0:\n    resolution: {{integrity: sha512-{INTEGRITY}}}\nsnapshots:\n  is-number@7.0.0: {{}}\n"
    )
}

fn package(name: &str, dependencies: bool) -> Value {
    let mut value = json!({
        "name": name,
        "version": "1.0.0",
        "packageManager": PNPM_PIN,
        "engines": {"node": ">=24 <25"},
        "scripts": {"preinstall": "echo unauthorized > never-created.txt"},
    });
    if dependencies {
        value["dependencies"] = json!({"is-number": "7.0.0"});
    }
    value
}

fn importer(path: &str) -> String {
    format!(
        "  {path}:\n    dependencies:\n      is-number:\n        specifier: 7.0.0\n        version: 7.0.0"
    )
}

fn make_root(root: &ProjectRoot) {
    root.create_file(
        PACKAGE_FILE,
        package("example-project", true).to_string().as_bytes(),
    )
    .unwrap();
    root.create_file(LOCK_FILE, archive_lock(&importer(".")).as_bytes())
        .unwrap();
}

fn make_workspace(root: &ProjectRoot) {
    root.create_file(
        PACKAGE_FILE,
        package("example-workspace", true).to_string().as_bytes(),
    )
    .unwrap();
    root.create_file(WORKSPACE_FILE, b"packages:\n  - 'members/*'\n")
        .unwrap();
    root.create_directory("members")
        .unwrap()
        .create_directory("widget")
        .unwrap();
    root.create_file(
        "members/widget/package.json",
        package("example-workspace-widget", true)
            .to_string()
            .as_bytes(),
    )
    .unwrap();
    root.create_file(
        LOCK_FILE,
        archive_lock(&format!(
            "{}\n{}",
            importer("."),
            importer("members/widget")
        ))
        .as_bytes(),
    )
    .unwrap();
}

fn make_plugin(root: &ProjectRoot) {
    let plugin = root
        .create_directory("plugins")
        .unwrap()
        .create_directory("independent")
        .unwrap();
    make_root(&plugin);
}

fn fixture() -> (tempfile::TempDir, ProjectRoot, ProjectRoot) {
    let temporary = tempfile::tempdir().unwrap();
    let root = ProjectRoot::open(temporary.path()).unwrap();
    let project = root.create_directory("月见 依赖 project").unwrap();
    let state = root.create_directory("月见 依赖 state").unwrap();
    (temporary, project, state)
}

#[test]
fn reviews_root_workspace_and_independent_plugin() {
    let (_temporary, project, _state) = fixture();
    make_workspace(&project);
    make_plugin(&project);
    let workspace = inspect(&project, None, &tools(), DependencyMode::Offline).unwrap();
    assert_eq!(workspace.scope, DependencyScope::Workspace);
    assert_eq!(workspace.packages, [".", "members/widget"]);
    assert_eq!(workspace.registry_packages, 1);
    assert_eq!(
        workspace.lifecycle_scripts,
        [".:preinstall", "members/widget:preinstall"]
    );
    let plugin = inspect(
        &project,
        Some("plugins/independent"),
        &tools(),
        DependencyMode::OfficialRegistry,
    )
    .unwrap();
    assert_eq!(plugin.scope, DependencyScope::Plugin);
    assert_eq!(plugin.packages, ["plugins/independent"]);
    assert_ne!(workspace.revision, plugin.revision);
    let online = inspect(&project, None, &tools(), DependencyMode::OfficialRegistry).unwrap();
    assert_ne!(workspace.revision, online.revision);
    let (_temporary, project, _state) = fixture();
    make_root(&project);
    assert_eq!(
        inspect(&project, None, &tools(), DependencyMode::Offline)
            .unwrap()
            .scope,
        DependencyScope::Root
    );
}

#[test]
fn rejects_config_external_resolutions_and_lock_mismatch() {
    let (_temporary, project, _state) = fixture();
    make_root(&project);
    let lock = project.read(LOCK_FILE, MAX_LOCK_BYTES).unwrap();
    let foreign = lock.content.replace(
        "resolution: {integrity:",
        "resolution: {tarball: 'https://example.invalid/place.tgz', integrity:",
    );
    let modified = project
        .atomic_write(LOCK_FILE, &lock.sha256, foreign.as_bytes())
        .unwrap();
    assert_eq!(
        inspect(&project, None, &tools(), DependencyMode::Offline)
            .unwrap_err()
            .code,
        "DEPENDENCY_LOCK_UNSUPPORTED"
    );
    let mismatch = lock.content.replace("specifier: 7.0.0", "specifier: 6.0.0");
    let modified = project
        .atomic_write(LOCK_FILE, &modified.sha256, mismatch.as_bytes())
        .unwrap();
    assert_eq!(
        inspect(&project, None, &tools(), DependencyMode::Offline)
            .unwrap_err()
            .code,
        "DEPENDENCY_LOCK_OUTDATED"
    );
    project
        .atomic_write(LOCK_FILE, &modified.sha256, lock.content.as_bytes())
        .unwrap();
    project
        .create_file(".pnpmfile.cjs", b"throw new Error('must not load');")
        .unwrap();
    assert_eq!(
        inspect(&project, None, &tools(), DependencyMode::Offline)
            .unwrap_err()
            .code,
        "DEPENDENCY_CONFIG_UNSUPPORTED"
    );
    assert!(matches!(project.subdirectory(MODULES), Err(failure) if failure.code == "NOT_FOUND"));
}

#[test]
fn requires_exact_pin_and_rejects_ambiguous_yaml() {
    let (_temporary, project, _state) = fixture();
    make_root(&project);
    let original = project.read(PACKAGE_FILE, MAX_MANIFEST_BYTES).unwrap();
    let invalid = original.content.replace(PNPM_PIN, "pnpm@^10.32.1");
    project
        .atomic_write(PACKAGE_FILE, &original.sha256, invalid.as_bytes())
        .unwrap();
    assert_eq!(
        inspect(&project, None, &tools(), DependencyMode::Offline)
            .unwrap_err()
            .code,
        "DEPENDENCY_PIN_REQUIRED"
    );
    for yaml in [
        "one: &alias {}\ntwo: *alias\n",
        "one: {}\none: {}\n",
        "one: !custom {}\n",
        "---\n{}\n---\n{}\n",
    ] {
        assert!(strict_yaml(yaml.as_bytes()).is_err());
    }
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires an explicitly selected Node 24, pnpm 10.32.1 and the reviewed is-number npm archive"]
async fn real_windows_frozen_workspace_and_plugin() {
    let runtime_variable =
        |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let tools = DependencyTools {
        node: PathBuf::from(runtime_variable("TSUKIMI_PHASE05_NODE")),
        node_version: runtime_variable("TSUKIMI_PHASE05_NODE_VERSION"),
        pnpm_script: PathBuf::from(runtime_variable("TSUKIMI_PHASE05_PNPM")),
        pnpm_version: PNPM_VERSION.into(),
    };
    let (_temporary, project, state) = fixture();
    make_workspace(&project);
    make_plugin(&project);
    let offline = DependencyMode::Offline;
    let plan = inspect(&project, None, &tools, offline).unwrap();
    let cancellation = CancellationToken::new();
    assert_eq!(
        apply_frozen(
            &project,
            None,
            &tools,
            offline,
            &plan.revision,
            state.path(),
            cancellation.clone()
        )
        .await
        .unwrap_err()
        .code,
        "DEPENDENCY_OFFLINE_MISS"
    );
    assert!(matches!(project.subdirectory(MODULES), Err(failure) if failure.code == "NOT_FOUND"));
    let cache = state.subdirectory("archives").unwrap();
    let bytes = std::fs::read(runtime_variable("TSUKIMI_PHASE05_NPM_TARBALL")).unwrap();
    let expected_sha512 = STANDARD.decode(INTEGRITY).unwrap();
    assert_eq!(Sha512::digest(&bytes)[..], expected_sha512);
    let cached = format!("{}.tgz", hex::encode(expected_sha512));
    cache
        .create_file(&cached, b"not the reviewed archive")
        .unwrap();
    assert_eq!(
        apply_frozen(
            &project,
            None,
            &tools,
            offline,
            &plan.revision,
            state.path(),
            cancellation.clone()
        )
        .await
        .unwrap_err()
        .code,
        "DEPENDENCY_ARCHIVE_INTEGRITY"
    );
    assert_eq!(
        cache.read_bytes(&cached, MAX_ARCHIVE_BYTES).unwrap(),
        b"not the reviewed archive"
    );
    std::fs::remove_file(cache.path().join(&cached)).unwrap();
    cache.create_file(&cached, &bytes).unwrap();
    let manifest = project.read(PACKAGE_FILE, MAX_MANIFEST_BYTES).unwrap();
    let modified = project
        .atomic_write(
            PACKAGE_FILE,
            &manifest.sha256,
            format!("{}\n", manifest.content).as_bytes(),
        )
        .unwrap();
    assert_eq!(
        apply_frozen(
            &project,
            None,
            &tools,
            offline,
            &plan.revision,
            state.path(),
            cancellation.clone()
        )
        .await
        .unwrap_err()
        .code,
        "DEPENDENCY_PLAN_CHANGED"
    );
    project
        .atomic_write(PACKAGE_FILE, &modified.sha256, manifest.content.as_bytes())
        .unwrap();
    let active_cancellation = CancellationToken::new();
    let apply = apply_frozen(
        &project,
        None,
        &tools,
        offline,
        &plan.revision,
        state.path(),
        active_cancellation.clone(),
    );
    let signal = async {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if state.list("", 128).unwrap().iter().any(|child| {
                    child.name.starts_with("dep-")
                        && state
                            .path()
                            .join(&child.name)
                            .join("home/empty.npmrc")
                            .is_file()
                }) {
                    active_cancellation.cancel();
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("private staging was not reached");
    };
    let (aborted, ()) = tokio::join!(apply, signal);
    assert_eq!(aborted.unwrap_err().code, "CANCELLED");
    assert!(matches!(project.subdirectory(MODULES), Err(failure) if failure.code == "NOT_FOUND"));
    assert!(
        !state
            .list("", 128)
            .unwrap()
            .iter()
            .any(|entry| entry.name.starts_with("dep-"))
    );
    let mut result = apply_frozen(
        &project,
        None,
        &tools,
        offline,
        &plan.revision,
        state.path(),
        cancellation.clone(),
    )
    .await
    .unwrap();
    assert!(!result.reused && !result.scripts_executed);
    assert_eq!(result.installed_paths, [MODULES]);
    assert_eq!(
        project.read(LOCK_FILE, MAX_LOCK_BYTES).unwrap().sha256,
        plan.lockfile_sha256
    );
    let member = project.subdirectory("members/widget").unwrap();
    let mut command = tool_command(&tools.node, member.path());
    command.args(["-e", "const fn = require('is-number'); if (!fn('42') || fn('no')) process.exit(2); console.log(require('is-number/package.json').version);"]);
    let output = run_tool(
        command,
        "installed registry package smoke",
        Duration::from_secs(10),
        &cancellation,
    )
    .await
    .unwrap();
    assert_eq!(output.trim(), "7.0.0");
    assert!(!project.path().join("never-created.txt").exists());
    assert!(!member.path().join("never-created.txt").exists());
    result = apply_frozen(
        &project,
        None,
        &tools,
        offline,
        &plan.revision,
        state.path(),
        cancellation.clone(),
    )
    .await
    .unwrap();
    assert!(result.reused);

    let plugin_path = Some("plugins/independent");
    let plugin = inspect(&project, plugin_path, &tools, offline).unwrap();
    result = apply_frozen(
        &project,
        plugin_path,
        &tools,
        offline,
        &plugin.revision,
        state.path(),
        cancellation.clone(),
    )
    .await
    .unwrap();
    assert_eq!(result.installed_paths, ["plugins/independent/node_modules"]);
    assert_eq!(
        project
            .read("plugins/independent/pnpm-lock.yaml", MAX_LOCK_BYTES)
            .unwrap()
            .sha256,
        plugin.lockfile_sha256
    );
    let plugin = project.subdirectory("plugins/independent").unwrap();
    let mut command = tool_command(&tools.node, plugin.path());
    command.args([
        "-e",
        "console.log(require.resolve('is-number/package.json'))",
    ]);
    let output = run_tool(
        command,
        "independent package smoke",
        Duration::from_secs(10),
        &cancellation,
    )
    .await
    .unwrap();
    assert!(output.contains("independent\\node_modules\\is-number"));
    assert!(!plugin.path().join("never-created.txt").exists());
    let changed_path = "node_modules/is-number/package.json";
    let original = project.read(changed_path, MAX_MANIFEST_BYTES).unwrap();
    let changed = project
        .atomic_write(
            changed_path,
            &original.sha256,
            format!("{}\n", original.content).as_bytes(),
        )
        .unwrap();
    assert_eq!(
        apply_frozen(
            &project,
            None,
            &tools,
            offline,
            &plan.revision,
            state.path(),
            cancellation.clone()
        )
        .await
        .unwrap_err()
        .code,
        "DEPENDENCY_MODULES_EXIST"
    );
    assert_eq!(
        project
            .read(changed_path, MAX_MANIFEST_BYTES)
            .unwrap()
            .sha256,
        changed.sha256
    );
    assert!(
        !state
            .list("", 128)
            .unwrap()
            .iter()
            .any(|entry| entry.name.starts_with("dep-"))
    );
    println!(
        "offline_miss_and_tamper_rejected=true stale_plan_rejected=true staged_cancelled_without_publication=true workspace_installed=true workspace_member_loaded=7.0.0 plugin_independent=true locks_unchanged=true scripts_executed=false idempotent_replay=true modified_modules_preserved=true staging_cleaned=true"
    );
}

#[cfg(windows)]
#[tokio::test]
#[ignore = "requires explicitly selected tools and direct HTTPS access to the fixed official registry"]
async fn real_windows_official_registry_populates_private_cache() {
    let runtime_variable =
        |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let tools = DependencyTools {
        node: PathBuf::from(runtime_variable("TSUKIMI_PHASE05_NODE")),
        node_version: runtime_variable("TSUKIMI_PHASE05_NODE_VERSION"),
        pnpm_script: PathBuf::from(runtime_variable("TSUKIMI_PHASE05_PNPM")),
        pnpm_version: PNPM_VERSION.into(),
    };
    let (_temporary, project, state) = fixture();
    make_root(&project);
    let mode = DependencyMode::OfficialRegistry;
    let plan = inspect(&project, None, &tools, mode).unwrap();
    let result = apply_frozen(
        &project,
        None,
        &tools,
        mode,
        &plan.revision,
        state.path(),
        CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(result.installed_paths, [MODULES]);
    assert!(!result.reused);
    let cache = state.subdirectory("archives").unwrap();
    let sha512 = STANDARD.decode(INTEGRITY).unwrap();
    let observed = cache
        .read_bytes(&format!("{}.tgz", hex::encode(&sha512)), MAX_ARCHIVE_BYTES)
        .unwrap();
    assert_eq!(Sha512::digest(&observed)[..], sha512);
    assert_eq!(
        project.read(LOCK_FILE, MAX_LOCK_BYTES).unwrap().sha256,
        plan.lockfile_sha256
    );
    println!(
        "official_registry=https://registry.npmjs.org/is-number/-/is-number-7.0.0.tgz compressed_bytes={} frozen_lock_unchanged=true sha512_verified=true installed=true",
        observed.len()
    );
}
