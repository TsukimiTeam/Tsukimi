use crate::{
    FrameworkError, FrameworkProvider, GitExecutable, InstallCheckpoint, InstallPlan,
    InstallRequest, ProjectRoot, Result, framework_info,
    git::{ApprovedFile, cancelled, read_head, run_tool, tool_command},
    project::validate_absolute,
};
use sha2::{Digest, Sha256};
use std::{path::Path, time::Duration};
use tokio_util::sync::CancellationToken;

const MINIMUM_SOURCE_SPACE: u64 = 128 * 1024 * 1024;
const MINIMUM_DEPENDENCY_SPACE: u64 = 2 * 1024 * 1024 * 1024;
const MAX_LOCK_BYTES: u64 = 8 * 1024 * 1024;
const TOOL_VERSION_TIMEOUT: Duration = Duration::from_secs(20);
const PNPM_TIMEOUT: Duration = Duration::from_secs(240);

pub async fn create_install_plan(
    request: &InstallRequest,
    git: &GitExecutable,
    cancellation: CancellationToken,
) -> Result<InstallPlan> {
    if cancellation.is_cancelled() {
        return Err(cancelled());
    }
    let (parent, name) = target_parent(&request.target)?;
    ensure_absent(&parent, &name)?;
    let available_bytes = fs2::available_space(parent.path())?;
    if available_bytes < MINIMUM_SOURCE_SPACE {
        return Err(FrameworkError::new(
            "INSUFFICIENT_SPACE",
            format!(
                "Source checkout requires at least {MINIMUM_SOURCE_SPACE} free bytes; {available_bytes} available"
            ),
        ));
    }
    let framework = framework_info(request.provider);
    let (node, pnpm) = bound_tools(request)?;
    let scratch = tempfile::Builder::new()
        .prefix("tsukimi-framework-plan-")
        .tempdir()?;
    let git_version = git.version(scratch.path(), &cancellation).await?;
    let mut node_command = tool_command(&node.path, scratch.path());
    node_command.arg("--version");
    let node_output = run_tool(node_command, "Node", TOOL_VERSION_TIMEOUT, &cancellation).await?;
    let node_version = version(node_output.trim_start_matches('v').trim(), "Node")?;
    if !node_version.starts_with("24.") {
        return Err(FrameworkError::new(
            "NODE_VERSION_UNVERIFIED",
            "Select the explicit Node 24 release recorded for this Phase 03 trial",
        ));
    }
    let mut pnpm_command = tool_command(&node.path, scratch.path());
    pnpm_command
        .arg(&pnpm.path)
        .arg("--version")
        .env("npm_config_manage_package_manager_versions", "false");
    let pnpm_version = version(
        run_tool(pnpm_command, "pnpm", TOOL_VERSION_TIMEOUT, &cancellation)
            .await?
            .trim(),
        "pnpm",
    )?;
    if !matches!(pnpm_version.as_str(), "10.32.1" | "11.25.0") {
        return Err(FrameworkError::new(
            "PNPM_VERSION_UNVERIFIED",
            "Select the exact Phase 02 pnpm 10.32.1 or development pnpm 11.25.0 binding",
        ));
    }
    let mut steps = vec![
        "validate_bound_runtimes_and_absent_target".into(),
        "fetch_exact_framework_commit".into(),
    ];
    if !framework.required_plugins.is_empty() {
        steps.push("fetch_exact_required_plugin_commits".into());
    }
    steps.push("inspect_checkout_without_loading_project_code".into());
    if request.allow_dependency_resolution {
        steps.push("optional_generate_candidate_lock_without_scripts".into());
    }
    steps.extend([
        "blocked_review_and_install_frozen_dependencies".into(),
        "blocked_configure_private_database_and_ports".into(),
        "blocked_health_and_optional_start".into(),
    ]);
    let mut warnings = vec![
        "The pinned sources have no upstream pnpm lock or packageManager pin; checkout does not imply a runnable install".into(),
        "Space check is a conservative source-checkout lower bound; dependencies and browser are not budgeted".into(),
        "Git uses pinned HTTPS sources, without redirects or interactive credentials".into(),
        "Private Redis, loopback runtime ports, restart ownership and Bridge require separate review".into(),
        "Reviewed runtime versions identify the tools only, not resolved framework compatibility".into(),
    ];
    if request.allow_lifecycle_scripts {
        warnings.push("Lifecycle scripts are blocked even when requested: dependencies and build scripts are not reviewed".into());
    }
    Ok(InstallPlan {
        framework,
        target: parent.path().join(name),
        target_parent_identity: parent.identity().into(),
        git_version,
        node_version,
        pnpm_version,
        required_bytes: MINIMUM_SOURCE_SPACE,
        available_bytes,
        steps,
        warnings,
        dependencies_supported: false,
        dependency_lock_sha256: None,
        lifecycle_scripts_authorized: false,
        bridge_status: "blocked_phase_04".into(),
        start_status: "blocked_verification_required".into(),
    })
}

pub fn review_pinned_dependencies(plan: &mut InstallPlan) -> Result<()> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err(FrameworkError::new(
            "DEPENDENCIES_BLOCKED",
            "The pinned dependency stage is reviewed only for native Windows x64",
        ));
    }
    if plan.node_version != plan.framework.verified_node
        || plan.pnpm_version != plan.framework.verified_pnpm
        || plan.framework.commit != framework_info(plan.framework.provider).commit
    {
        return Err(FrameworkError::new(
            "DEPENDENCIES_BLOCKED",
            "Pinned dependencies require the exact reviewed framework pin, Node 24.14.1 and pnpm 10.32.1",
        ));
    }
    let (parent, _) = target_parent(&plan.target)?;
    check_dependency_space(&parent)?;
    let (_, digest) = pinned_lock(plan.framework.provider)?;
    plan.required_bytes = MINIMUM_DEPENDENCY_SPACE;
    plan.available_bytes = fs2::available_space(parent.path())?;
    plan.dependency_lock_sha256 = Some(digest.into());
    plan.dependencies_supported = true;
    plan.steps.retain(|step| {
        !matches!(
            step.as_str(),
            "blocked_review_and_install_frozen_dependencies"
                | "optional_generate_candidate_lock_without_scripts"
        )
    });
    let position = plan
        .steps
        .iter()
        .position(|step| step == "blocked_configure_private_database_and_ports")
        .ok_or_else(|| {
            FrameworkError::new("PLAN_CHANGED", "Expected a fresh source install plan")
        })?;
    plan.steps.insert(
        position,
        "install_reviewed_frozen_dependencies_without_scripts".into(),
    );
    plan.warnings = vec![
        "Installs the pinned third-party packages from the official npm registry with integrity checks; network is direct and no dependency lifecycle scripts run".into(),
        "The disk floor is conservative, not a full dependency or browser size estimate; failed new installations are retained separately for inspection".into(),
        "Native addon provisioning is not included. Database, browser, Bridge, launch and health require separate setup; this is not a runnable install".into(),
    ];
    Ok(())
}

fn check_dependency_space(parent: &ProjectRoot) -> Result<()> {
    if fs2::available_space(parent.path())? < MINIMUM_DEPENDENCY_SPACE {
        return Err(FrameworkError::new(
            "INSUFFICIENT_SPACE",
            format!(
                "Pinned dependency preparation requires at least {MINIMUM_DEPENDENCY_SPACE} free bytes"
            ),
        ));
    }
    Ok(())
}

pub(crate) fn pinned_lock(provider: FrameworkProvider) -> Result<(&'static [u8], &'static str)> {
    let (bytes, digest): (&[u8], &str) = match provider {
        FrameworkProvider::Trss => (
            include_bytes!("../../../manifests/frameworks/candidates/trss-pnpm10-lock.yaml"),
            "1681495e8dbd6680163bc960c537cd4a27c80ccf69680f9e390ff87e53c767f3",
        ),
        FrameworkProvider::Miao => (
            include_bytes!("../../../manifests/frameworks/candidates/miao-pnpm10-lock.yaml"),
            "b1bada921dcca9e4a99c8db13aa8fe9eb94c7ebcb77f840fae935829aab6bb76",
        ),
    };
    if hex::encode(Sha256::digest(bytes)) != digest {
        return Err(FrameworkError::new(
            "LOCKFILE_CHANGED",
            "Bundled reviewed dependency lock does not match its pinned digest",
        ));
    }
    Ok((bytes, digest))
}

pub async fn execute_clone(
    plan: &InstallPlan,
    git: &GitExecutable,
    cancellation: CancellationToken,
) -> Result<InstallCheckpoint> {
    let target = InstallTarget::create(plan)?;
    match target.checkout(plan, git, cancellation).await {
        Ok(checkpoint) => Ok(checkpoint),
        Err(mut error) => {
            error.message.push_str(&target.retain_failed());
            Err(error)
        }
    }
}

pub struct InstallTarget {
    parent: ProjectRoot,
    name: String,
    project: ProjectRoot,
}

impl InstallTarget {
    pub fn create(plan: &InstallPlan) -> Result<Self> {
        let (parent, name) = target_parent(&plan.target)?;
        if parent.identity() != plan.target_parent_identity {
            return Err(FrameworkError::new(
                "PLAN_CHANGED",
                "Destination parent identity changed",
            ));
        }
        ensure_absent(&parent, &name)?;
        let project = parent.create_directory(&name)?;
        Ok(Self {
            parent,
            name,
            project,
        })
    }

    pub fn retain_failed(self) -> String {
        let Self {
            parent,
            name,
            project,
        } = self;
        let identity = project.identity().to_owned();
        drop(project);
        let retained = crate::project::nonce().map(|nonce| format!(".ts-failed-{nonce}"));
        if let Ok(retained) = retained
            && parent
                .publish_directory(&name, &identity, &parent, &retained)
                .is_ok()
        {
            format!(
                "; incomplete installation retained beside the destination as {retained}; retry uses a new checkout"
            )
        } else {
            "; incomplete destination could not be moved exclusively; inspect it and review a new unused target".into()
        }
    }

    pub async fn checkout(
        &self,
        plan: &InstallPlan,
        git: &GitExecutable,
        cancellation: CancellationToken,
    ) -> Result<InstallCheckpoint> {
        if cancellation.is_cancelled() {
            return Err(cancelled());
        }
        let framework = framework_info(plan.framework.provider);
        let project = &self.project;
        project.ensure_current()?;
        if plan.framework.commit != framework.commit || project.path() != plan.target {
            return Err(FrameworkError::new(
                "PLAN_CHANGED",
                "Project destination or source pin changed after review",
            ));
        }
        if fs2::available_space(project.path())? < MINIMUM_SOURCE_SPACE {
            return Err(FrameworkError::new(
                "INSUFFICIENT_SPACE",
                "Free space fell below the source-checkout floor",
            ));
        }
        let mut checkpoint = InstallCheckpoint {
            provider: framework.provider,
            target: project.path().into(),
            phase: "framework_checkout".into(),
            identity: project.identity().into(),
            commit: framework.commit.clone(),
            plugin_commits: Vec::new(),
            dependency_lock_sha256: None,
            scripts_executed: false,
        };
        fetch_pin(
            project,
            git,
            &framework.repository,
            &framework.commit,
            &cancellation,
        )
        .await?;
        project.create_file(
            ".git/tsukimi-install-created.json",
            &checkpoint_json(&checkpoint)?,
        )?;
        checkpoint.phase = "framework_checked_out".into();
        project.create_file(
            ".git/tsukimi-install-framework.json",
            &checkpoint_json(&checkpoint)?,
        )?;
        for plugin in &framework.required_plugins {
            let plugin_root = project.create_directory(&plugin.directory)?;
            fetch_pin(
                &plugin_root,
                git,
                &plugin.repository,
                &plugin.commit,
                &cancellation,
            )
            .await
            .map_err(|mut error| {
                error.message =
                    format!("Required companion {}: {}", plugin.directory, error.message);
                error
            })?;
            checkpoint.plugin_commits.push(plugin.commit.clone());
        }
        checkpoint.phase = "source_ready".into();
        verify_checkpoint(project, &checkpoint)?;
        project.create_file(
            ".git/tsukimi-install-source.json",
            &checkpoint_json(&checkpoint)?,
        )?;
        Ok(checkpoint)
    }
}

pub async fn execute_dependencies(
    request: &InstallRequest,
    checkpoint: &InstallCheckpoint,
    cancellation: CancellationToken,
) -> Result<InstallCheckpoint> {
    if cancellation.is_cancelled() {
        return Err(cancelled());
    }
    if !request.allow_dependency_resolution || request.allow_lifecycle_scripts {
        return Err(FrameworkError::new(
            "DEPENDENCIES_BLOCKED",
            "Generating a candidate pnpm lock requires specific authorization and never runs lifecycle scripts",
        ));
    }
    let project = ProjectRoot::open(&request.target)?;
    if checkpoint.provider != request.provider || checkpoint.phase != "source_ready" {
        return Err(FrameworkError::new(
            "CHECKPOINT_REVIEW_REQUIRED",
            "A completed, reviewed fixed source checkout is required",
        ));
    }
    verify_checkpoint(&project, checkpoint)?;
    let recorded: InstallCheckpoint =
        serde_json::from_slice(&project.read_bytes(".git/tsukimi-install-source.json", 64 * 1024)?)
            .map_err(|_| {
                FrameworkError::new(
                    "CHECKPOINT_REVIEW_REQUIRED",
                    "Source checkpoint could not be read",
                )
            })?;
    verify_checkpoint(&project, &recorded)?;
    match project.hold_file("pnpm-lock.yaml") {
        Err(error) if error.code == "NOT_FOUND" => {}
        _ => {
            return Err(FrameworkError::new(
                "LOCKFILE_EXISTS",
                "Existing pnpm lock will not be replaced; review it separately",
            ));
        }
    }
    let (node, pnpm) = bound_tools(request)?;
    let home = project.create_directory(".git/tsukimi-dependency-home")?;
    let mut command = dependency_command(&node, &pnpm, &project, &home);
    command
        .args([
            "install",
            "--lockfile-only",
            "--no-frozen-lockfile",
            "--ignore-scripts",
            "--ignore-pnpmfile",
            "--store-dir",
        ])
        .arg(home.path().join("store"));
    run_tool(command, "pnpm candidate lock", PNPM_TIMEOUT, &cancellation).await?;
    let lock = project.read("pnpm-lock.yaml", MAX_LOCK_BYTES)?;
    let mut checkpoint = checkpoint.clone();
    checkpoint.phase = "candidate_lock_review_required".into();
    checkpoint.dependency_lock_sha256 = Some(lock.sha256);
    project.create_file(
        ".git/tsukimi-install-lock.json",
        &checkpoint_json(&checkpoint)?,
    )?;
    Ok(checkpoint)
}

pub async fn execute_frozen_dependencies(
    request: &InstallRequest,
    checkpoint: &InstallCheckpoint,
    approved_lock_sha256: &str,
    cancellation: CancellationToken,
) -> Result<InstallCheckpoint> {
    if !request.allow_dependency_resolution || request.allow_lifecycle_scripts {
        return Err(FrameworkError::new(
            "DEPENDENCIES_BLOCKED",
            "A reviewed lock and explicit dependency authorization are required; lifecycle scripts remain disabled",
        ));
    }
    let project = ProjectRoot::open(&request.target)?;
    verify_checkpoint(&project, checkpoint)?;
    if checkpoint.phase != "candidate_lock_review_required"
        || checkpoint.dependency_lock_sha256.as_deref() != Some(approved_lock_sha256)
        || project.read("pnpm-lock.yaml", MAX_LOCK_BYTES)?.sha256 != approved_lock_sha256
    {
        return Err(FrameworkError::new(
            "LOCKFILE_REVIEW_REQUIRED",
            "The candidate lock must match the reviewed digest",
        ));
    }
    let (node, pnpm) = bound_tools(request)?;
    let home = project.subdirectory(".git/tsukimi-dependency-home")?;
    let mut command = dependency_command(&node, &pnpm, &project, &home);
    command
        .args([
            "install",
            "--frozen-lockfile",
            "--ignore-scripts",
            "--ignore-pnpmfile",
            "--store-dir",
        ])
        .arg(home.path().join("store"));
    run_tool(
        command,
        "pnpm frozen dependencies",
        PNPM_TIMEOUT,
        &cancellation,
    )
    .await?;
    if project.read("pnpm-lock.yaml", MAX_LOCK_BYTES)?.sha256 != approved_lock_sha256 {
        return Err(FrameworkError::new(
            "LOCKFILE_CHANGED",
            "pnpm unexpectedly modified the approved lock",
        ));
    }
    let mut complete = checkpoint.clone();
    complete.phase = "dependencies_present_scripts_disabled".into();
    project.create_file(
        ".git/tsukimi-install-dependencies.json",
        &checkpoint_json(&complete)?,
    )?;
    Ok(complete)
}

pub async fn execute_pinned_dependencies(
    request: &InstallRequest,
    plan: &InstallPlan,
    checkpoint: &InstallCheckpoint,
    cancellation: CancellationToken,
) -> Result<InstallCheckpoint> {
    if cancellation.is_cancelled() {
        return Err(cancelled());
    }
    let (bytes, digest) = pinned_lock(request.provider)?;
    if !cfg!(all(windows, target_arch = "x86_64"))
        || !request.allow_dependency_resolution
        || request.allow_lifecycle_scripts
        || !plan.dependencies_supported
        || plan.dependency_lock_sha256.as_deref() != Some(digest)
        || plan.framework.provider != request.provider
        || plan.node_version != plan.framework.verified_node
        || plan.pnpm_version != plan.framework.verified_pnpm
        || checkpoint.provider != request.provider
        || checkpoint.phase != "source_ready"
    {
        return Err(FrameworkError::new(
            "LOCKFILE_REVIEW_REQUIRED",
            "The explicit pinned dependency plan is required",
        ));
    }
    let project = ProjectRoot::open(&request.target)?;
    verify_checkpoint(&project, checkpoint)?;
    check_dependency_space(&project)?;
    let recorded: InstallCheckpoint =
        serde_json::from_slice(&project.read_bytes(".git/tsukimi-install-source.json", 64 * 1024)?)
            .map_err(|_| {
                FrameworkError::new(
                    "CHECKPOINT_REVIEW_REQUIRED",
                    "Source checkpoint could not be read",
                )
            })?;
    verify_checkpoint(&project, &recorded)?;
    if recorded.phase != "source_ready" || recorded.provider != request.provider {
        return Err(FrameworkError::new(
            "CHECKPOINT_REVIEW_REQUIRED",
            "A new manager-owned source checkout is required",
        ));
    }
    project.create_directory(".git/tsukimi-dependency-home")?;
    project.create_file("pnpm-lock.yaml", bytes)?;
    let mut frozen = checkpoint.clone();
    frozen.phase = "candidate_lock_review_required".into();
    frozen.dependency_lock_sha256 = Some(digest.into());
    execute_frozen_dependencies(request, &frozen, digest, cancellation).await.map_err(|mut error| {
        error.message.push_str("; the source and any partial dependencies remain in the new target; inspect it or choose a new destination");
        error
    })
}

fn dependency_command(
    node: &ApprovedFile,
    pnpm: &ApprovedFile,
    project: &ProjectRoot,
    home: &ProjectRoot,
) -> tokio::process::Command {
    let mut command = tool_command(&node.path, project.path());
    for environment in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_DATA_HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "PNPM_HOME",
    ] {
        command.env(environment, home.path());
    }
    command
        .env("npm_config_manage_package_manager_versions", "false")
        .env("npm_config_userconfig", home.path().join("npmrc"))
        .env("npm_config_globalconfig", home.path().join("npmrc"))
        .env("npm_config_registry", "https://registry.npmjs.org/")
        .env("npm_config_fetch_retries", "2")
        .env("npm_config_strict_ssl", "true")
        .env("PUPPETEER_SKIP_DOWNLOAD", "true")
        .arg(&pnpm.path);
    command
}

fn target_parent(target: &Path) -> Result<(ProjectRoot, String)> {
    validate_absolute(target)?;
    let ancestor = target.parent().ok_or_else(crate::project::unsafe_path)?;
    let name = target
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .filter(|name| crate::project::valid_component(name))
        .ok_or_else(crate::project::unsafe_path)?;
    Ok((ProjectRoot::open(ancestor)?, name.to_owned()))
}

fn ensure_absent(parent: &ProjectRoot, name: &str) -> Result<()> {
    let target = parent.path().join(name);
    match std::fs::symlink_metadata(target) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(_) => Err(FrameworkError::new(
            "TARGET_EXISTS",
            "Install does not overwrite an existing path, even an empty directory",
        )),
    }
}

fn bound_tools(request: &InstallRequest) -> Result<(ApprovedFile, ApprovedFile)> {
    let node = ApprovedFile::open(request.node.clone())?;
    let pnpm = ApprovedFile::open(request.pnpm_script.clone())?;
    let expected = if cfg!(windows) { "node.exe" } else { "node" };
    if !node
        .path
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(expected))
        || !pnpm.path.file_name().is_some_and(|name| {
            ["pnpm.cjs", "pnpm.mjs", "pnpm.js"]
                .iter()
                .any(|allowed| name.eq_ignore_ascii_case(allowed))
        })
    {
        return Err(FrameworkError::new(
            "INVALID_EXECUTABLE",
            "Explicit Node executable and direct pnpm JavaScript entry are required",
        ));
    }
    Ok((node, pnpm))
}

fn version(text: &str, tool: &str) -> Result<String> {
    if text.len() <= 32
        && text.split('.').count() == 3
        && text.split('.').all(|component| {
            !component.is_empty() && component.bytes().all(|byte| byte.is_ascii_digit())
        })
    {
        return Ok(text.into());
    }
    Err(FrameworkError::new(
        "TOOL_VERSION_INVALID",
        format!("{tool} did not report an exact version"),
    ))
}

pub(crate) async fn initialize(
    project: &ProjectRoot,
    git: &GitExecutable,
    cancellation: &CancellationToken,
) -> Result<()> {
    project.ensure_current()?;
    git.run(
        project.path(),
        ["init", "--quiet", "--template="],
        None,
        cancellation,
    )
    .await?;
    Ok(())
}

async fn fetch_pin(
    project: &ProjectRoot,
    git: &GitExecutable,
    repository: &str,
    commit: &str,
    cancellation: &CancellationToken,
) -> Result<()> {
    fetch_commit(project, git, repository, commit, cancellation).await?;
    checkout_commit(project, git, commit, cancellation).await
}

pub(crate) async fn fetch_commit(
    project: &ProjectRoot,
    git: &GitExecutable,
    repository: &str,
    commit: &str,
    cancellation: &CancellationToken,
) -> Result<()> {
    project.ensure_current()?;
    git.fetch(project, repository, commit, cancellation).await?;
    let observed = git
        .run(
            project.path(),
            ["rev-parse", "--verify", "FETCH_HEAD^{commit}"],
            None,
            cancellation,
        )
        .await?;
    if observed.trim() != commit {
        return Err(FrameworkError::new(
            "SOURCE_COMMIT_MISMATCH",
            "Fetched commit does not match the immutable source pin",
        ));
    }
    Ok(())
}

pub(crate) async fn checkout_commit(
    project: &ProjectRoot,
    git: &GitExecutable,
    commit: &str,
    cancellation: &CancellationToken,
) -> Result<()> {
    git.run(
        project.path(),
        ["checkout", "--quiet", "--detach", commit],
        None,
        cancellation,
    )
    .await?;
    if read_head(project)?.1 != commit {
        return Err(FrameworkError::new(
            "SOURCE_COMMIT_MISMATCH",
            "Checked out HEAD does not match the immutable source pin",
        ));
    }
    Ok(())
}

pub(crate) fn verify_checkpoint(
    project: &ProjectRoot,
    checkpoint: &InstallCheckpoint,
) -> Result<()> {
    project.ensure_current()?;
    let framework = framework_info(checkpoint.provider);
    if checkpoint.identity != project.identity()
        || checkpoint.commit != framework.commit
        || read_head(project)?.1 != framework.commit
        || checkpoint.plugin_commits.len() != framework.required_plugins.len()
    {
        return Err(FrameworkError::new(
            "CHECKPOINT_REVIEW_REQUIRED",
            "Source checkpoint no longer matches the pinned project",
        ));
    }
    for (plugin, commit) in framework
        .required_plugins
        .iter()
        .zip(&checkpoint.plugin_commits)
    {
        if commit != &plugin.commit
            || read_head(&project.subdirectory(&plugin.directory)?)?.1 != *commit
        {
            return Err(FrameworkError::new(
                "CHECKPOINT_REVIEW_REQUIRED",
                "Required plugin checkout changed after review",
            ));
        }
    }
    Ok(())
}

fn checkpoint_json(checkpoint: &InstallCheckpoint) -> Result<Vec<u8>> {
    serde_json::to_vec(checkpoint)
        .map_err(|_| FrameworkError::new("CHECKPOINT_FAILED", "Could not encode source checkpoint"))
}
