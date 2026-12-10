use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};
use tokio_util::sync::CancellationToken;
use tsukimi_framework::{
    FrameworkProvider, GitExecutable, InstallRequest, ProjectRoot, create_install_plan,
    execute_clone, execute_dependencies, execute_frozen_dependencies, execution_profile,
    framework_info, inspect_project,
};

fn executable(name: &str) -> PathBuf {
    PathBuf::from(
        env::var_os(name)
            .unwrap_or_else(|| panic!("Set {name} to an approved absolute executable or entry")),
    )
}

fn native_fixture() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("tsukimi-phase03-月见 中文 -")
        .tempdir()
        .unwrap()
}

fn git_fixture(git: &Path, cwd: &Path, args: &[&str]) -> String {
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let result = Command::new(git)
        .current_dir(cwd)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_SYSTEM", null)
        .env("GIT_CONFIG_GLOBAL", null)
        .env("GIT_CONFIG_COUNT", "0")
        .args([
            "-c",
            "user.name=Tsukimi Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.fsmonitor=false",
            "-c",
        ])
        .arg(format!("core.hooksPath={null}"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "Git fixture command failed: {}",
        result.status
    );
    String::from_utf8(result.stdout).unwrap()
}

#[tokio::test]
#[ignore = "requires an approved real Git executable"]
async fn reads_real_git_without_running_filter_or_includes() {
    let git_binary = executable("TSUKIMI_FRAMEWORK_GIT");
    let directory = native_fixture();
    let cwd = directory.path();
    fs::write(
        cwd.join("package.json"),
        r#"{"name":"trss-yunzai","version":"3.1.3"}"#,
    )
    .unwrap();
    fs::write(
        cwd.join("app.js"),
        "throw new Error('inspection must not start app.js')\n",
    )
    .unwrap();
    fs::write(cwd.join("track.txt"), "old\n").unwrap();
    git_fixture(
        &git_binary,
        cwd,
        &[
            "init",
            "--quiet",
            "--template=",
            "--initial-branch=inspection",
        ],
    );
    git_fixture(
        &git_binary,
        cwd,
        &["add", "--", "package.json", "app.js", "track.txt"],
    );
    git_fixture(
        &git_binary,
        cwd,
        &["commit", "--quiet", "-m", "temporary inspection fixture"],
    );
    let commit = git_fixture(&git_binary, cwd, &["rev-parse", "HEAD"]);
    fs::write(cwd.join("track.txt"), "new longer text\n").unwrap();
    fs::write(
        cwd.join(".gitattributes"),
        "track.txt filter=review-required\n",
    )
    .unwrap();
    let config_path = cwd.join(".git/config");
    let before = fs::read_to_string(&config_path).unwrap()
        + "\n[include]\npath = unavailable-config\n[filter \"review-required\"]\nrequired = true\nclean = unavailable-executable\n";
    fs::write(&config_path, &before).unwrap();
    let index_before = fs::read(cwd.join(".git/index")).unwrap();
    let root = ProjectRoot::open(cwd).unwrap();
    let git = GitExecutable::new(git_binary).unwrap();
    let report = inspect_project(&root, &git, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(report.provider, Some(FrameworkProvider::Trss));
    let git = report.git.unwrap_or_else(|| panic!("{:?}", report.issues));
    assert_eq!(git.commit, commit.trim());
    assert_eq!(git.branch.as_deref(), Some("inspection"));
    assert!(git.dirty);
    assert!(
        git.status
            .iter()
            .any(|status| status.ends_with("track.txt"))
    );
    assert_eq!(fs::read_to_string(config_path).unwrap(), before);
    assert_eq!(fs::read(cwd.join(".git/index")).unwrap(), index_before);
    eprintln!(
        "nativeGit readOnly=true branch=inspection dirty=true originalConfigAndIndexPreserved=true localFiltersNotLoaded=true"
    );
}

#[tokio::test]
#[ignore = "fetches the two immutable upstream repositories and Miao's required plugin through real HTTPS Git"]
async fn source_checkout() {
    let directory = native_fixture();
    let git = GitExecutable::new(executable("TSUKIMI_FRAMEWORK_GIT")).unwrap();
    for (provider, alias) in [
        (FrameworkProvider::Trss, "TRSS 月见"),
        (FrameworkProvider::Miao, "Miao 月见"),
    ] {
        let settings = InstallRequest {
            provider,
            target: directory.path().join(alias),
            node: executable("TSUKIMI_FRAMEWORK_NODE"),
            pnpm_script: executable("TSUKIMI_FRAMEWORK_PNPM"),
            allow_dependency_resolution: false,
            allow_lifecycle_scripts: false,
        };
        assert!(!settings.target.exists());
        let plan = create_install_plan(&settings, &git, CancellationToken::new())
            .await
            .unwrap();
        assert!(!settings.target.exists());
        assert!(plan.available_bytes >= plan.required_bytes);
        assert!(!plan.dependencies_supported && !plan.lifecycle_scripts_authorized);
        let checkpoint = execute_clone(&plan, &git, CancellationToken::new())
            .await
            .unwrap();
        let framework = framework_info(provider);
        assert_eq!(checkpoint.commit, framework.commit);
        assert_eq!(
            checkpoint.plugin_commits,
            framework
                .required_plugins
                .into_iter()
                .map(|pinned| pinned.commit)
                .collect::<Vec<_>>()
        );
        assert_eq!(checkpoint.phase, "source_ready");
        assert!(!checkpoint.scripts_executed);
        let root = ProjectRoot::open(&settings.target).unwrap();
        let report = inspect_project(&root, &git, CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(report.provider, Some(provider));
        assert_eq!(
            report.git.as_ref().map(|state| &state.commit),
            Some(&checkpoint.commit),
            "{:?}",
            report.issues
        );
        assert!(report.lockfiles.is_empty());
        let profile = execution_profile(provider, &root, settings.node.clone()).unwrap();
        assert!(!profile.verified);
        assert_eq!(profile.arguments.first().unwrap(), "app.js");
        if provider == FrameworkProvider::Miao {
            assert!(report.plugins.contains(&"miao-plugin".into()));
        }
        let refused = create_install_plan(&settings, &git, CancellationToken::new())
            .await
            .unwrap_err();
        assert_eq!(refused.code, "TARGET_EXISTS");
        let blocked = execute_dependencies(&settings, &checkpoint, CancellationToken::new())
            .await
            .unwrap_err();
        assert_eq!(blocked.code, "DEPENDENCIES_BLOCKED");
        eprintln!(
            "provider={provider:?} sourceCommit={} pluginCommits={:?} git={} node={} pnpm={} inspectionHeadVerified=true existingTargetRejected=true unapprovedDependenciesRejected=true lockPresent=false phase=source_ready",
            checkpoint.commit,
            checkpoint.plugin_commits,
            plan.git_version,
            plan.node_version,
            plan.pnpm_version
        );
    }
}

#[tokio::test]
#[ignore = "real network dependency resolution, no lifecycle scripts; retains only newly created temporary trial directories"]
async fn candidate_lock_trial() {
    let directory = tempfile::Builder::new()
        .prefix("t3f-")
        .tempdir()
        .unwrap()
        .keep();
    let mut resolved = 0;
    eprintln!("candidate_lock_trial_root={}", directory.display());
    let git = GitExecutable::new(executable("TSUKIMI_FRAMEWORK_GIT")).unwrap();
    for (provider, alias) in [
        (FrameworkProvider::Trss, "TRSS 月见"),
        (FrameworkProvider::Miao, "Miao 月见"),
    ] {
        let settings = InstallRequest {
            provider,
            target: directory.join(alias),
            node: executable("TSUKIMI_FRAMEWORK_NODE"),
            pnpm_script: executable("TSUKIMI_FRAMEWORK_PNPM"),
            allow_dependency_resolution: true,
            allow_lifecycle_scripts: false,
        };
        let plan = create_install_plan(&settings, &git, CancellationToken::new())
            .await
            .unwrap();
        let checkpoint = execute_clone(&plan, &git, CancellationToken::new())
            .await
            .unwrap();
        let root = ProjectRoot::open(&settings.target).unwrap();
        let manifest_before = root.read("package.json", 1024 * 1024).unwrap();
        let pnpm_before = root.read("pnpm-workspace.yaml", 1024 * 1024).unwrap();
        let result = execute_dependencies(&settings, &checkpoint, CancellationToken::new()).await;
        assert_eq!(
            root.read("package.json", 1024 * 1024).unwrap().sha256,
            manifest_before.sha256
        );
        assert_eq!(
            root.read("pnpm-workspace.yaml", 1024 * 1024)
                .unwrap()
                .sha256,
            pnpm_before.sha256
        );
        assert!(!settings.target.join("node_modules").exists());
        match result {
            Ok(resolution) => {
                resolved += 1;
                assert_eq!(resolution.phase, "candidate_lock_review_required");
                assert!(!resolution.scripts_executed);
                eprintln!(
                    "provider={provider:?} candidateLockGenerated=true lockSha256={} lifecycleScripts=false dependenciesInstalled=false frameworkStartVerified=false target={}",
                    resolution.dependency_lock_sha256.unwrap(),
                    settings.target.display()
                );
            }
            Err(error) => {
                eprintln!(
                    "provider={provider:?} candidateLockGenerated=false errorCode={} error={} sourcePreserved=true manifestPreserved=true lifecycleScripts=false dependenciesInstalled=false frameworkStartVerified=false target={}",
                    error.code,
                    error.message,
                    settings.target.display()
                );
                assert!(!settings.target.join("pnpm-lock.yaml").exists());
            }
        }
    }
    assert_eq!(
        resolved, 2,
        "Both real candidate lock resolutions must succeed; see per-provider diagnostics"
    );
}

#[tokio::test]
#[ignore = "installs real dependencies only into a retained owned candidate trial; frozen lock and scripts disabled"]
async fn frozen_dependency_trial() {
    let directory = executable("TSUKIMI_FRAMEWORK_TRIAL_ROOT");
    let mut installed = 0;
    for (provider, alias) in [
        (FrameworkProvider::Trss, "TRSS 月见"),
        (FrameworkProvider::Miao, "Miao 月见"),
    ] {
        let settings = InstallRequest {
            provider,
            target: directory.join(alias),
            node: executable("TSUKIMI_FRAMEWORK_NODE"),
            pnpm_script: executable("TSUKIMI_FRAMEWORK_PNPM"),
            allow_dependency_resolution: true,
            allow_lifecycle_scripts: false,
        };
        let root = ProjectRoot::open(&settings.target).unwrap();
        let checkpoint = serde_json::from_slice(
            &root
                .read_bytes(".git/tsukimi-install-lock.json", 65536)
                .unwrap(),
        )
        .unwrap();
        let lock = root.read("pnpm-lock.yaml", 8 * 1024 * 1024).unwrap();
        let manifest = root.read("package.json", 1024 * 1024).unwrap();
        let outcome = execute_frozen_dependencies(
            &settings,
            &checkpoint,
            &lock.sha256,
            CancellationToken::new(),
        )
        .await;
        assert_eq!(
            root.read("pnpm-lock.yaml", 8 * 1024 * 1024).unwrap().sha256,
            lock.sha256
        );
        assert_eq!(
            root.read("package.json", 1024 * 1024).unwrap().sha256,
            manifest.sha256
        );
        match outcome {
            Ok(complete) => {
                installed += 1;
                assert_eq!(complete.phase, "dependencies_present_scripts_disabled");
                assert!(!complete.scripts_executed);
                eprintln!(
                    "provider={provider:?} frozenDependenciesPresent=true lockUnchanged=true lifecycleScripts=false nativeHealthNotVerified=true lockSha256={} target={}",
                    lock.sha256,
                    settings.target.display()
                );
            }
            Err(error) => eprintln!(
                "provider={provider:?} frozenDependenciesPresent=false errorCode={} error={} lockUnchanged=true sourcePreserved=true lifecycleScripts=false target={}",
                error.code,
                error.message,
                settings.target.display()
            ),
        }
    }
    assert_eq!(
        installed, 2,
        "Both frozen installations must succeed; see per-provider diagnostics"
    );
}

#[tokio::test]
#[ignore = "rechecks real immutable source and local changes in the owned completed framework trials"]
async fn post_lifecycle_source_integrity() {
    let trial = executable("TSUKIMI_FRAMEWORK_TRIAL_ROOT");
    assert!(
        trial
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("t3f-")
    );
    let git = GitExecutable::new(executable("TSUKIMI_FRAMEWORK_GIT")).unwrap();
    for (provider, alias, lock) in [
        (
            FrameworkProvider::Trss,
            "TRSS 月见",
            "1681495e8dbd6680163bc960c537cd4a27c80ccf69680f9e390ff87e53c767f3",
        ),
        (
            FrameworkProvider::Miao,
            "Miao 月见",
            "b1bada921dcca9e4a99c8db13aa8fe9eb94c7ebcb77f840fae935829aab6bb76",
        ),
    ] {
        let project = ProjectRoot::open(&trial.join(alias)).unwrap();
        let report = inspect_project(&project, &git, CancellationToken::new())
            .await
            .unwrap();
        let state = report.git.unwrap_or_else(|| panic!("{:?}", report.issues));
        assert_eq!(state.commit, framework_info(provider).commit);
        assert!(
            state.status.iter().all(|change| change.starts_with("?? ")),
            "Tracked source changed: {:?}",
            state.status
        );
        assert_eq!(
            project
                .read("pnpm-lock.yaml", 8 * 1024 * 1024)
                .unwrap()
                .sha256,
            lock
        );
        if provider == FrameworkProvider::Miao {
            let plugin = project.subdirectory("plugins/miao-plugin").unwrap();
            let plugin_report = inspect_project(&plugin, &git, CancellationToken::new())
                .await
                .unwrap();
            let plugin_state = plugin_report
                .git
                .unwrap_or_else(|| panic!("{:?}", plugin_report.issues));
            assert_eq!(
                plugin_state.commit,
                framework_info(provider).required_plugins[0].commit
            );
            assert!(
                plugin_state
                    .status
                    .iter()
                    .all(|change| change.starts_with("?? ")),
                "Plugin tracked source changed: {:?}",
                plugin_state.status
            );
        }
        eprintln!(
            "postLifecycleIntegrity provider={provider:?} commit={} trackedSourceUnchanged=true candidateLockUnchanged=true status={:?}",
            state.commit, state.status
        );
    }
}
