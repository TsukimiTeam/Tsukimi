use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use crate::{
    FrameworkError, FrameworkProvider, GitExecutable, ProjectFile, ProjectRoot, Result,
    framework_info,
    git::{cancelled, inspect_git, is_commit, read_head},
    install::{checkout_commit, fetch_commit},
    project::{MAX_FILE_BYTES, valid_component},
};

const CATALOG: &str = include_str!("../../../manifests/plugins/catalog.json");
const FRAMEWORK_PINS: &str = include_str!("../../../packages/manager-bridge/framework-pins.json");
const STORE: &str = ".tsukimi-plugins";
const STORE_FORMAT: &[u8] = b"tsukimi-plugin-store-v1\n";
const SOURCE_RECORD: &str = ".git/tsukimi-plugin-source.json";
const MAX_RECORD: u64 = 64 * 1024;
const MAX_GUOBA_SUPPORT_BYTES: u64 = 256 * 1024;
const MAX_PLUGIN_BYTES: u64 = 128 * 1024 * 1024;
const MAX_PLUGIN_ENTRIES: usize = 4096;
const MINIMUM_SPACE: u64 = 3 * MAX_PLUGIN_BYTES;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CatalogVersion {
    pub commit: String,
    pub tree: String,
    pub version: Option<String>,
    pub dependencies: BTreeMap<String, String>,
    pub lifecycle_scripts: Vec<String>,
    pub license_blob: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lockfile_sha256: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CatalogEntry {
    pub id: String,
    pub name: String,
    pub directory: String,
    pub repository: String,
    pub frameworks: Vec<FrameworkProvider>,
    pub license: Option<String>,
    pub versions: Vec<CatalogVersion>,
    pub category: String,
    pub checkout_available: bool,
    pub reason: Option<String>,
    pub reviewed_on: String,
    pub redistribution_allowed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginAction {
    Install,
    Update,
    Disable,
    Enable,
    Uninstall,
    Rollback,
}

impl PluginPlan {
    pub fn load_repository(&self) -> Option<&str> {
        match self.request.action {
            PluginAction::Enable => self.previous.as_ref()?.source.repository.as_deref(),
            PluginAction::Rollback => self.restore.as_ref()?.source.repository.as_deref(),
            PluginAction::Install | PluginAction::Update => Some(&self.repository),
            _ => None,
        }
    }

    pub fn load_commit(&self) -> Option<&str> {
        match self.request.action {
            PluginAction::Install | PluginAction::Update => {
                self.source.as_ref().map(|v| v.commit.as_str())
            }
            PluginAction::Enable => self.previous.as_ref().map(|r| r.head.as_str()),
            PluginAction::Rollback => self.restore.as_ref().map(|r| r.head.as_str()),
            _ => None,
        }
    }
}

impl PluginAction {
    pub fn requires_git(self) -> bool {
        matches!(self, Self::Install | Self::Update)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginRequest {
    pub plugin_id: String,
    pub action: PluginAction,
    pub commit: Option<String>,
    pub snapshot_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginState {
    Enabled,
    Disabled,
    Retained,
    Uninstalled,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskPlugin {
    pub id: String,
    pub path: String,
    pub kind: String,
    pub state: PluginState,
    pub managed: bool,
    pub loader_candidate: Option<bool>,
    pub runtime_state: &'static str,
    pub package_name: Option<String>,
    pub version: Option<String>,
    pub repository: Option<String>,
    pub branch: Option<String>,
    pub commit: Option<String>,
    pub dirty: Option<bool>,
    pub dependencies: Vec<String>,
    pub lifecycle_scripts: Vec<String>,
    pub guoba_support_file: Option<String>,
    pub guoba_support_sha256: Option<String>,
    pub snapshot_id: Option<String>,
    pub issues: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginPlan {
    pub operation_id: String,
    pub request: PluginRequest,
    pub framework: FrameworkProvider,
    pub target: String,
    pub repository: String,
    pub source: Option<CatalogVersion>,
    pub requires_git: bool,
    pub warnings: Vec<String>,
    project_identity: String,
    plugins_identity: String,
    previous: Option<PluginReview>,
    restore: Option<PluginReview>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginReceipt {
    pub operation_id: String,
    pub plugin_id: String,
    pub action: PluginAction,
    pub state: PluginState,
    pub commit: String,
    pub path: String,
    pub snapshot_id: Option<String>,
    pub scripts_executed: bool,
    pub data_retained: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Generation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    repository: Option<String>,
    plugin_id: String,
    commit: String,
    identity: String,
    clean_sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PluginReview {
    source: Generation,
    state: PluginState,
    worktree_sha256: String,
    head: String,
    branch: Option<String>,
}

impl PluginReview {
    fn dirty(&self) -> bool {
        self.source.clean_sha256 != self.worktree_sha256
            || self.head != self.source.commit
            || self.branch.is_some()
    }
}

pub fn mutation_available() -> bool {
    cfg!(windows)
}

pub fn catalog() -> Result<Vec<CatalogEntry>> {
    let entries: Vec<CatalogEntry> = serde_json::from_str(CATALOG).map_err(record_error)?;
    let mut identifiers = BTreeSet::new();
    for entry in &entries {
        if !identifiers.insert(&entry.id)
            || !valid_component(&entry.id)
            || !valid_component(&entry.directory)
            || !safe_repository(&entry.repository)
            || entry.redistribution_allowed
            || entry.frameworks.is_empty()
            || (entry.checkout_available && (entry.license.is_none() || entry.versions.is_empty()))
            || entry.versions.iter().any(|version| {
                !valid_hex(&version.commit, 40)
                    || !valid_hex(&version.tree, 40)
                    || (entry.checkout_available && version.license_blob.is_none())
                    || version
                        .license_blob
                        .as_ref()
                        .is_some_and(|hash| !valid_hex(hash, 40))
            })
        {
            return Err(FrameworkError::new(
                "PLUGIN_CATALOG_INVALID",
                "Bundled plugin metadata violates its immutable source requirements",
            ));
        }
    }
    Ok(entries)
}

pub async fn discover(
    project: &ProjectRoot,
    git: Option<&GitExecutable>,
    cancellation: CancellationToken,
) -> Result<Vec<DiskPlugin>> {
    discover_entries(project, git, cancellation, Vec::new()).await
}

pub async fn discover_entries(
    project: &ProjectRoot,
    git: Option<&GitExecutable>,
    cancellation: CancellationToken,
    additional: Vec<CatalogEntry>,
) -> Result<Vec<DiskPlugin>> {
    check_cancellation(&cancellation)?;
    let mut entries = catalog()?;
    entries.extend(additional);
    let loader = loader_is_known(project);
    let mut discovered = Vec::new();
    let mut git_budget = 24usize;
    if let Some(plugins) = open_directory(project, "plugins")? {
        for entry in plugins.list("", 1024)? {
            check_cancellation(&cancellation)?;
            if entry.kind == "directory" {
                let relative = format!("plugins/{}", entry.name);
                let directory = project.subdirectory(&relative)?;
                let probe = git.filter(|_| git_budget > 0);
                if probe.is_some() && open_directory(&directory, ".git").ok().flatten().is_some() {
                    git_budget -= 1;
                }
                let mut disk = disk_directory(
                    &directory,
                    &entries,
                    &entry.name,
                    relative,
                    PluginState::Enabled,
                    probe,
                    &cancellation,
                )
                .await?;
                let index = has_file(&directory, "index.js", &mut disk.issues);
                disk.loader_candidate = loader.then_some(index);
                if loader && !index {
                    for script in directory.list("", 1024)? {
                        if script.kind == "file" && script.name.ends_with(".js") {
                            let relative = format!("plugins/{}/{}", entry.name, script.name);
                            let _file = project.hold_file(&relative)?;
                            discovered.push(disk_script(relative, Some(true)));
                        }
                    }
                }
                discovered.push(disk);
            } else if entry.kind == "file" && entry.name.ends_with(".js") {
                let relative = format!("plugins/{}", entry.name);
                let _file = project.hold_file(&relative)?;
                discovered.push(disk_script(relative, loader.then_some(false)));
            } else if entry.kind == "unsupported" {
                let relative = format!("plugins/{}", entry.name);
                let mut disk = disk_script(relative, None);
                disk.kind = "unsupported".into();
                disk.issues.push("PLUGIN_PATH_UNSAFE".into());
                discovered.push(disk);
            }
            if discovered.len() > MAX_PLUGIN_ENTRIES {
                return Err(limit_error());
            }
        }
    }
    if let Some(store) = open_store(project)? {
        for entry in &entries {
            check_cancellation(&cancellation)?;
            let relative = disabled_path(entry);
            if let Some(directory) = open_directory(project, &relative)? {
                let mut disk = disk_directory(
                    &directory,
                    &entries,
                    &entry.directory,
                    relative,
                    PluginState::Disabled,
                    git.filter(|_| git_budget > 0),
                    &cancellation,
                )
                .await?;
                git_budget = git_budget.saturating_sub(1);
                disk.loader_candidate = loader.then_some(false);
                discovered.push(disk);
            }
        }
        for operation in store.list("operations", 1024)? {
            check_cancellation(&cancellation)?;
            if operation.kind != "directory" || !valid_hex(&operation.name, 32) {
                continue;
            }
            let relative = retained_path(&operation.name);
            if let Some(directory) = open_directory(project, &relative)? {
                let marker: Generation = required_record(&directory, SOURCE_RECORD)?;
                if let Some(entry) = entries.iter().find(|entry| entry.id == marker.plugin_id) {
                    let mut disk = disk_directory(
                        &directory,
                        &entries,
                        &entry.directory,
                        relative,
                        PluginState::Retained,
                        None,
                        &cancellation,
                    )
                    .await?;
                    disk.snapshot_id = Some(operation.name);
                    disk.loader_candidate = loader.then_some(false);
                    discovered.push(disk);
                }
            }
        }
    }
    project.ensure_current()?;
    Ok(discovered)
}

pub async fn plan(
    project: &ProjectRoot,
    framework: FrameworkProvider,
    request: &PluginRequest,
    git: Option<&GitExecutable>,
    cancellation: CancellationToken,
) -> Result<PluginPlan> {
    let entry = supported_entry(framework, &request.plugin_id)?;
    plan_entry(project, framework, request, git, cancellation, entry).await
}

pub async fn plan_entry(
    project: &ProjectRoot,
    framework: FrameworkProvider,
    request: &PluginRequest,
    git: Option<&GitExecutable>,
    cancellation: CancellationToken,
    entry: CatalogEntry,
) -> Result<PluginPlan> {
    check_cancellation(&cancellation)?;
    validate_request(request)?;
    validate_entry(&entry, framework)?;
    if entry.id != request.plugin_id {
        return Err(changed());
    }
    let source = source_version(&entry, request)?;
    if source.is_some() && git.is_none() {
        return Err(git_required());
    }
    let root = project.path().to_owned();
    let identity = project.identity().to_owned();
    let request = request.clone();
    tokio::task::spawn_blocking(move || {
        let project = ProjectRoot::open(&root)?;
        if project.identity() != identity {
            return Err(changed());
        }
        let _pins = hold_framework_pins(&project, framework)?;
        let plugins = project.subdirectory("plugins")?;
        let _store = open_store(&project)?;
        let active = review_at(&project, &active_path(&entry), &entry, PluginState::Enabled, &cancellation)?;
        let disabled = review_at(&project, &disabled_path(&entry), &entry, PluginState::Disabled, &cancellation)?;
        if active.is_some() && disabled.is_some() {
            return Err(occupied());
        }
        let previous = active.or(disabled);
        let restore = request.snapshot_id.as_ref().map(|snapshot| {
            review_at(&project, &retained_path(snapshot), &entry, PluginState::Retained, &cancellation)?
                .ok_or_else(|| FrameworkError::new("PLUGIN_SNAPSHOT_NOT_FOUND", "Reviewed retained plugin directory was not found"))
        }).transpose()?;
        validate_transition(&request, previous.as_ref(), restore.as_ref(), source.as_ref(), &entry.repository)?;
        if source.is_some() && fs2::available_space(project.path())? < MINIMUM_SPACE {
            return Err(FrameworkError::new("INSUFFICIENT_SPACE", "A plugin checkout needs at least 384 MiB of free space"));
        }
        let operation_id = operation_id()?;
        let target = expected_target(&entry, request.action, previous.as_ref(), &operation_id);
        let mut warnings = vec![
            "Source checkout only, no dependency installation, script execution or runtime health check".into(),
            "Plugin code is not sandboxed when the framework later runs it".into(),
            "Only stopped-instance changes; retained directories and data are never automatically deleted".into(),
        ];
        if previous.as_ref().is_some_and(PluginReview::dirty) || restore.as_ref().is_some_and(PluginReview::dirty) {
            warnings.push("This operation preserves a locally modified checkout; review its files before allowing the framework to run".into());
        }
        Ok(PluginPlan {
            operation_id,
            framework,
            target,
            repository: entry.repository,
            requires_git: source.is_some(),
            source,
            warnings,
            request,
            project_identity: project.identity().into(),
            plugins_identity: plugins.identity().into(),
            previous,
            restore,
        })
    }).await.map_err(|_| io::Error::other("Plugin planning worker did not complete"))?
}

pub async fn apply(
    project: &ProjectRoot,
    plan: &PluginPlan,
    git: Option<&GitExecutable>,
    cancellation: CancellationToken,
) -> Result<PluginReceipt> {
    let entry = supported_entry(plan.framework, &plan.request.plugin_id)?;
    apply_entry(project, plan, git, cancellation, entry).await
}

pub async fn apply_entry(
    project: &ProjectRoot,
    plan: &PluginPlan,
    git: Option<&GitExecutable>,
    cancellation: CancellationToken,
    entry: CatalogEntry,
) -> Result<PluginReceipt> {
    apply_entry_with_dependencies(project, plan, git, cancellation, entry, None).await
}

pub struct FrozenPluginDependencies<'a> {
    pub tools: &'a crate::dependencies::DependencyTools,
    pub private_state: &'a std::path::Path,
}

pub async fn apply_entry_with_dependencies(
    project: &ProjectRoot,
    plan: &PluginPlan,
    git: Option<&GitExecutable>,
    cancellation: CancellationToken,
    entry: CatalogEntry,
    dependencies: Option<FrozenPluginDependencies<'_>>,
) -> Result<PluginReceipt> {
    check_cancellation(&cancellation)?;
    validate_entry(&entry, plan.framework)?;
    validate_request(&plan.request)?;
    validate_transition(
        &plan.request,
        plan.previous.as_ref(),
        plan.restore.as_ref(),
        plan.source.as_ref(),
        &plan.repository,
    )?;
    if project.identity() != plan.project_identity
        || !valid_hex(&plan.operation_id, 32)
        || plan.repository != entry.repository
        || source_version(&entry, &plan.request)? != plan.source
        || plan.requires_git != plan.request.action.requires_git()
        || plan.target
            != expected_target(
                &entry,
                plan.request.action,
                plan.previous.as_ref(),
                &plan.operation_id,
            )
    {
        return Err(changed());
    }
    let plugins = project.subdirectory("plugins")?;
    if plugins.identity() != plan.plugins_identity {
        return Err(changed());
    }
    let _pins = hold_framework_pins(project, plan.framework)?;
    let store = ensure_store(project)?;
    let operation_relative = format!("operations/{}", plan.operation_id);
    let operation = open_or_create_directory(&store, &operation_relative)?;
    let encoded = serde_json::to_vec(plan).map_err(record_error)?;
    match operation.read_bytes("plan.json", MAX_RECORD) {
        Ok(observed) if observed == encoded => {}
        Ok(_) => return Err(changed()),
        Err(error) if error.code == "NOT_FOUND" => operation.create_file("plan.json", &encoded)?,
        Err(error) => return Err(error),
    }
    let existing_receipt = read_record::<PluginReceipt>(&operation, "receipt.json")?;
    if let Some(receipt) = existing_receipt {
        if receipt.operation_id != plan.operation_id
            || receipt.plugin_id != entry.id
            || receipt.action != plan.request.action
            || receipt.path != plan.target
            || receipt.scripts_executed
        {
            return Err(changed());
        }
        return Ok(receipt);
    }
    let staged = if let Some(source) = &plan.source {
        Some(
            prepare_source(
                &operation,
                &entry,
                source,
                git.ok_or_else(git_required)?,
                &cancellation,
                dependencies.as_ref(),
            )
            .await?,
        )
    } else {
        None
    };
    check_cancellation(&cancellation)?;
    let state = target_state(plan.request.action, plan.previous.as_ref());
    let expected = staged
        .as_ref()
        .or(plan.restore.as_ref())
        .or(plan.previous.as_ref())
        .ok_or_else(changed)?;
    let archived = matches!(
        plan.request.action,
        PluginAction::Update | PluginAction::Rollback | PluginAction::Uninstall
    ) && plan.previous.is_some();
    let archive = retained_path(&plan.operation_id);
    let original = plan
        .previous
        .as_ref()
        .map(|review| current_path(&entry, review.state));
    let incoming = match plan.request.action {
        PluginAction::Install | PluginAction::Update => {
            format!("{STORE}/{operation_relative}/staged")
        }
        PluginAction::Rollback => {
            retained_path(plan.request.snapshot_id.as_deref().ok_or_else(changed)?)
        }
        _ => original.clone().ok_or_else(changed)?,
    };
    let fresh = CancellationToken::new();
    let other = match state {
        PluginState::Enabled => Some(disabled_path(&entry)),
        PluginState::Disabled => Some(active_path(&entry)),
        PluginState::Uninstalled => original.as_ref().map(|_| {
            if plan
                .previous
                .as_ref()
                .is_some_and(|review| review.state == PluginState::Enabled)
            {
                disabled_path(&entry)
            } else {
                active_path(&entry)
            }
        }),
        PluginState::Retained => return Err(changed()),
    };
    if let Some(other) = other
        && original.as_deref() != Some(other.as_str())
        && !path_absent(project, &other)?
    {
        return Err(occupied());
    }
    if archived && plan.request.action != PluginAction::Uninstall {
        move_reviewed(
            project,
            &entry,
            original.as_deref().ok_or_else(changed)?,
            &archive,
            plan.previous.as_ref().ok_or_else(changed)?,
            &fresh,
        )?;
    }
    let destination_result =
        move_reviewed(project, &entry, &incoming, &plan.target, expected, &fresh);
    if let Err(mut error) = destination_result {
        if archived && plan.request.action != PluginAction::Uninstall {
            if let (Some(original), Some(previous)) = (&original, &plan.previous)
                && path_absent(project, original).unwrap_or(false)
                && move_reviewed(project, &entry, &archive, original, previous, &fresh).is_ok()
            {
                error
                    .message
                    .push_str("; the original checkout was restored");
            } else {
                error
                    .message
                    .push_str("; the original checkout is retained in the operation checkpoint");
            }
        }
        return Err(error);
    }
    let receipt = PluginReceipt {
        operation_id: plan.operation_id.clone(),
        plugin_id: entry.id,
        action: plan.request.action,
        state,
        commit: expected.head.clone(),
        path: plan.target.clone(),
        snapshot_id: archived.then(|| plan.operation_id.clone()),
        scripts_executed: false,
        data_retained: true,
    };
    write_record(&operation, "receipt.json", &receipt)?;
    Ok(receipt)
}

async fn prepare_source(
    operation: &ProjectRoot,
    entry: &CatalogEntry,
    version: &CatalogVersion,
    git: &GitExecutable,
    cancellation: &CancellationToken,
    frozen_dependencies: Option<&FrozenPluginDependencies<'_>>,
) -> Result<PluginReview> {
    if let Some(prepared) = read_record::<PluginReview>(operation, "prepared.json")? {
        if prepared.source.plugin_id != entry.id
            || prepared.source.commit != version.commit
            || prepared.dirty()
        {
            return Err(changed());
        }
        return Ok(prepared);
    }
    if fs2::available_space(operation.path())? < MINIMUM_SPACE {
        return Err(FrameworkError::new(
            "INSUFFICIENT_SPACE",
            "A plugin checkout needs at least 384 MiB of free space",
        ));
    }
    let stage = match open_directory(operation, "staged")? {
        Some(stage) => {
            if !has_file(&stage, SOURCE_RECORD, &mut Vec::new()) {
                return Err(FrameworkError::new(
                    "PLUGIN_CHECKPOINT_REVIEW_REQUIRED",
                    "A partial staged checkout was retained for inspection; it will not be overwritten",
                ));
            }
            stage
        }
        None => {
            let stage = operation.create_directory("staged")?;
            let checked = async {
                fetch_commit(
                    &stage,
                    git,
                    &entry.repository,
                    &version.commit,
                    cancellation,
                )
                .await?;
                let object = format!("{}^{{tree}}", version.commit);
                let tree = git
                    .run(
                        stage.path(),
                        ["rev-parse", "--verify", &object],
                        None,
                        cancellation,
                    )
                    .await?;
                if tree.trim() != version.tree {
                    return Err(source_mismatch());
                }
                if let Some(expected_license) = &version.license_blob {
                    let license = format!("{}:LICENSE", version.commit);
                    let blob = git
                    .run(
                        stage.path(),
                        ["rev-parse", "--verify", &license],
                        None,
                        cancellation,
                    )
                    .await?;
                    if blob.trim() != expected_license {
                        return Err(source_mismatch());
                    }
                }
                let listing = git
                    .run(
                        stage.path(),
                        ["ls-tree", "-r", "-l", "-z", &version.commit],
                        None,
                        cancellation,
                    )
                    .await?;
                validate_source_tree(&listing)?;
                checkout_commit(&stage, git, &version.commit, cancellation).await?;
                let metadata: Value = read_record(&stage, "package.json")?.unwrap_or_else(|| serde_json::json!({}));
                let dependencies: BTreeMap<String, String> = metadata
                    .get("dependencies")
                    .cloned()
                    .map(serde_json::from_value)
                    .transpose()
                    .map_err(record_error)?
                    .unwrap_or_default();
                if metadata.get("version").and_then(Value::as_str) != version.version.as_deref()
                    || dependencies != version.dependencies
                    || map_keys(metadata.get("scripts")) != version.lifecycle_scripts
                {
                    return Err(source_mismatch());
                }
                if !has_file(&stage,"index.js",&mut Vec::new()) && !stage.list("",1024)?.iter().any(|entry|entry.kind=="file" && entry.name.ends_with(".js")) {
                    return Err(FrameworkError::new("PLUGIN_ENTRYPOINT_MISSING", "The reviewed loader cannot identify a plugin entry file"));
                }
                if let Some(dependencies)=frozen_dependencies && !version.dependencies.is_empty() {
                    let expected=version.lockfile_sha256.as_deref().ok_or_else(||FrameworkError::new("DEPENDENCY_LOCK_REQUIRED","Automatic plugin dependencies require a reviewed upstream frozen pnpm lock"))?;
                    stage.hold_digest("pnpm-lock.yaml",expected)?;
                    let mode=crate::dependencies::DependencyMode::OfficialRegistry;
                    let approved=crate::dependencies::inspect(&stage,None,dependencies.tools,mode)?;
                    crate::dependencies::apply_frozen(&stage,None,dependencies.tools,mode,&approved.revision,dependencies.private_state,cancellation.clone()).await?;
                }
                let source = Generation {
                    repository: Some(entry.repository.clone()),
                    plugin_id: entry.id.clone(),
                    commit: version.commit.clone(),
                    identity: stage.identity().into(),
                    clean_sha256: scan_worktree(&stage, cancellation)?,
                };
                write_record(&stage, SOURCE_RECORD, &source)
            }
            .await;
            if let Err(mut error) = checked {
                error
                    .message
                    .push_str("; the isolated checkout checkpoint was retained outside the loader");
                return Err(error);
            }
            stage
        }
    };
    let prepared = review_directory(&stage, entry, PluginState::Retained, cancellation)?;
    if prepared.dirty() || prepared.source.commit != version.commit {
        return Err(changed());
    }
    write_record(operation, "prepared.json", &prepared)?;
    Ok(prepared)
}

fn validate_source_tree(listing: &str) -> Result<()> {
    let mut listed = BTreeSet::new();
    let mut total = 0u64;
    for record in listing.split_terminator('\0') {
        let (header, path) = record.split_once('\t').ok_or_else(source_mismatch)?;
        let columns: Vec<_> = header.split_whitespace().collect();
        if columns.len() != 4
            || !matches!(columns[0], "100644" | "100755")
            || columns[1] != "blob"
            || !is_commit(columns[2])
            || path.len() > 4096
            || path.contains('\u{fffd}')
            || !path.split('/').all(safe_source_component)
            || !listed.insert(path.to_lowercase())
        {
            return Err(FrameworkError::new(
                "PLUGIN_SOURCE_UNSAFE",
                "Source contains a linked, special or unsafe Git tree entry",
            ));
        }
        let bytes: u64 = columns[3].parse().map_err(|_| source_mismatch())?;
        total = total.checked_add(bytes).ok_or_else(limit_error)?;
        if listed.len() > MAX_PLUGIN_ENTRIES || total > MAX_PLUGIN_BYTES || bytes > MAX_FILE_BYTES {
            return Err(limit_error());
        }
    }
    if listed.is_empty() {
        return Err(source_mismatch());
    }
    Ok(())
}

fn safe_source_component(part: &str) -> bool {
    valid_component(part)
        && !part.eq_ignore_ascii_case(".git")
        && !part.eq_ignore_ascii_case(".gitmodules")
        && !part.contains('~')
}

fn move_reviewed(
    project: &ProjectRoot,
    entry: &CatalogEntry,
    from: &str,
    to: &str,
    expected: &PluginReview,
    cancellation: &CancellationToken,
) -> Result<()> {
    if let Some(already_moved) = review_at(project, to, entry, expected.state, cancellation)? {
        if already_moved == *expected {
            return Ok(());
        }
        return Err(occupied());
    }
    if review_at(project, from, entry, expected.state, cancellation)?.as_ref() != Some(expected) {
        return Err(changed());
    }
    project.move_directory(from, &expected.source.identity, project, to)
}

fn review_at(
    project: &ProjectRoot,
    relative: &str,
    entry: &CatalogEntry,
    state: PluginState,
    cancellation: &CancellationToken,
) -> Result<Option<PluginReview>> {
    open_directory(project, relative)?
        .map(|directory| review_directory(&directory, entry, state, cancellation))
        .transpose()
}

fn review_directory(
    directory: &ProjectRoot,
    entry: &CatalogEntry,
    state: PluginState,
    cancellation: &CancellationToken,
) -> Result<PluginReview> {
    let mut source: Generation = read_record(directory, SOURCE_RECORD)?.ok_or_else(|| {
        FrameworkError::new(
            "PLUGIN_NOT_MANAGED",
            "An existing plugin directory is not an owned catalog checkout; no data was moved",
        )
    })?;
    if source.identity != directory.identity()
        || source.plugin_id != entry.id
        || !valid_hex(&source.clean_sha256, 64)
        || !entry
            .versions
            .iter()
            .any(|version| version.commit == source.commit)
    {
        return Err(changed());
    }
    if source.repository.is_none() {
        source.repository = read_repository(directory);
    }
    if source
        .repository
        .as_ref()
        .is_some_and(|url| !safe_repository(url) && !safe_repository(&format!("{url}.git")))
    {
        return Err(changed());
    }
    let (branch, head) = read_head(directory)?;
    let worktree_sha256 = scan_worktree(directory, cancellation)?;
    directory.ensure_current()?;
    Ok(PluginReview {
        source,
        state,
        worktree_sha256,
        head,
        branch,
    })
}

#[derive(Default)]
struct TreeScan {
    hashed: Sha256,
    entries: usize,
    bytes: u64,
}

fn scan_worktree(root: &ProjectRoot, cancellation: &CancellationToken) -> Result<String> {
    let mut scan = TreeScan::default();
    scan.directory(root, "", 0, true, cancellation)?;
    Ok(hex::encode(scan.hashed.finalize()))
}

impl TreeScan {
    fn directory(
        &mut self,
        root: &ProjectRoot,
        prefix: &str,
        depth: usize,
        hash: bool,
        cancellation: &CancellationToken,
    ) -> Result<()> {
        if depth > 24 {
            return Err(limit_error());
        }
        let mut names = BTreeSet::new();
        for entry in root.list("", MAX_PLUGIN_ENTRIES)? {
            check_cancellation(cancellation)?;
            self.entries += 1;
            if self.entries > MAX_PLUGIN_ENTRIES || !names.insert(entry.name.to_lowercase()) {
                return Err(limit_error());
            }
            let relative = format!("{prefix}{}", entry.name);
            let hash = hash && !(depth == 0 && entry.name == ".git");
            match entry.kind.as_str() {
                "file" if hash => {
                    if entry.bytes.unwrap_or(u64::MAX) > MAX_PLUGIN_BYTES.saturating_sub(self.bytes)
                    {
                        return Err(limit_error());
                    }
                    let content = root.read_bytes(&entry.name, MAX_PLUGIN_BYTES - self.bytes)?;
                    self.bytes += content.len() as u64;
                    self.record(b'f', &relative);
                    self.hashed.update(Sha256::digest(content));
                }
                "file" => {
                    root.hold_file(&entry.name)?;
                }
                "directory" => {
                    if hash {
                        self.record(b'd', &relative);
                    }
                    self.directory(
                        &root.subdirectory(&entry.name)?,
                        &format!("{relative}/"),
                        depth + 1,
                        hash,
                        cancellation,
                    )?;
                }
                _ => {
                    return Err(FrameworkError::new(
                        "PLUGIN_PATH_UNSAFE",
                        "Plugin contains a symlink, reparse point or non-regular file",
                    ));
                }
            }
        }
        Ok(())
    }

    fn record(&mut self, kind: u8, relative: &str) {
        self.hashed.update([kind]);
        self.hashed.update((relative.len() as u64).to_le_bytes());
        self.hashed.update(relative.as_bytes());
    }
}

fn supported_entry(framework: FrameworkProvider, id: &str) -> Result<CatalogEntry> {
    if !mutation_available() {
        return Err(FrameworkError::new(
            "PLUGIN_PLATFORM_UNVERIFIED",
            "Managed plugin mutation currently requires Windows",
        ));
    }
    let entry = catalog()?
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| {
            FrameworkError::new(
                "PLUGIN_SOURCE_UNSUPPORTED",
                "Only immutable entries from the bundled plugin catalog can be changed",
            )
        })?;
    if !entry.checkout_available || !entry.frameworks.contains(&framework) {
        return Err(FrameworkError::new(
            "PLUGIN_SOURCE_UNSUPPORTED",
            "The selected catalog checkout is not approved for this framework",
        ));
    }
    Ok(entry)
}

fn validate_entry(entry: &CatalogEntry, framework: FrameworkProvider) -> Result<()> {
    if !mutation_available()
        || !valid_component(&entry.id)
        || !valid_component(&entry.directory)
        || !safe_repository(&entry.repository)
        || !entry.checkout_available
        || !entry.frameworks.contains(&framework)
        || entry.versions.iter().any(|version| {
            !valid_hex(&version.commit, 40)
                || !valid_hex(&version.tree, 40)
                || version
                    .license_blob
                    .as_ref()
                    .is_some_and(|blob| !valid_hex(blob, 40))
        })
    {
        return Err(source_mismatch());
    }
    Ok(())
}

pub async fn inspect_source(
    project: &ProjectRoot,
    git: &GitExecutable,
    repository: &str,
    commit: &str,
    cancellation: &CancellationToken,
) -> Result<CatalogVersion> {
    if !safe_repository(repository) || !is_commit(commit) {
        return Err(source_mismatch());
    }
    let store = ensure_store(project)?;
    let temporary = tempfile::Builder::new()
        .prefix("inspect-")
        .tempdir_in(store.path())?;
    let stage = ProjectRoot::open(temporary.path())?;
    fetch_commit(&stage, git, repository, commit, cancellation).await?;
    let listing = git
        .run(
            stage.path(),
            ["ls-tree", "-r", "-l", "-z", commit],
            None,
            cancellation,
        )
        .await?;
    validate_source_tree(&listing)?;
    let tree = git
        .run(
            stage.path(),
            ["rev-parse", "--verify", &format!("{commit}^{{tree}}")],
            None,
            cancellation,
        )
        .await?;
    let license_blob = if listing.split_terminator('\0').any(|row| {
        row.split_once('\t')
            .is_some_and(|(_, path)| path == "LICENSE")
    }) {
        Some(
            git.run(
                stage.path(),
                ["rev-parse", "--verify", &format!("{commit}:LICENSE")],
                None,
                cancellation,
            )
            .await?
            .trim()
            .to_owned(),
        )
    } else {
        None
    };
    checkout_commit(&stage, git, commit, cancellation).await?;
    let metadata: Value =
        read_record(&stage, "package.json")?.unwrap_or_else(|| serde_json::json!({}));
    let dependencies = metadata
        .get("dependencies")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(record_error)?
        .unwrap_or_default();
    let lockfile_sha256 = stage
        .read_bytes("pnpm-lock.yaml", 2 * 1024 * 1024)
        .ok()
        .map(|bytes| hex::encode(Sha256::digest(bytes)));
    let version = CatalogVersion {
        commit: commit.into(),
        tree: tree.trim().into(),
        version: metadata
            .get("version")
            .and_then(Value::as_str)
            .map(str::to_owned),
        dependencies,
        lifecycle_scripts: map_keys(metadata.get("scripts")),
        license_blob,
        lockfile_sha256,
    };
    drop(stage);
    temporary.close()?;
    Ok(version)
}

fn source_version(entry: &CatalogEntry, request: &PluginRequest) -> Result<Option<CatalogVersion>> {
    request
        .commit
        .as_ref()
        .map(|commit| {
            entry
                .versions
                .iter()
                .find(|version| &version.commit == commit)
                .cloned()
                .ok_or_else(|| {
                    FrameworkError::new(
                        "PLUGIN_COMMIT_UNSUPPORTED",
                        "Select the exact immutable commit from the bundled catalog",
                    )
                })
        })
        .transpose()
}

fn validate_request(request: &PluginRequest) -> Result<()> {
    if !valid_component(&request.plugin_id)
        || request.action.requires_git() != request.commit.is_some()
        || (request.action == PluginAction::Rollback) != request.snapshot_id.is_some()
        || request
            .commit
            .as_ref()
            .is_some_and(|commit| !valid_hex(commit, 40))
        || request
            .snapshot_id
            .as_ref()
            .is_some_and(|id| !valid_hex(id, 32))
    {
        return Err(FrameworkError::new(
            "PLUGIN_REQUEST_INVALID",
            "Choose a catalog ID, a supported action and its exact commit or retained snapshot",
        ));
    }
    Ok(())
}

fn validate_transition(
    request: &PluginRequest,
    previous: Option<&PluginReview>,
    restore: Option<&PluginReview>,
    source: Option<&CatalogVersion>,
    repository: &str,
) -> Result<()> {
    if previous.is_some_and(|current| {
        current.source.plugin_id != request.plugin_id
            || !matches!(current.state, PluginState::Enabled | PluginState::Disabled)
    }) || restore.is_some_and(|snapshot| {
        snapshot.source.plugin_id != request.plugin_id || snapshot.state != PluginState::Retained
    }) {
        return Err(changed());
    }
    match request.action {
        PluginAction::Install => {
            if previous.is_some() {
                return Err(occupied());
            }
        }
        PluginAction::Update | PluginAction::Rollback => {
            if previous.is_some_and(PluginReview::dirty) {
                return Err(FrameworkError::new(
                    "PLUGIN_DIRTY",
                    "Plugin files, local data or Git HEAD changed; update and rollback never replace a dirty checkout",
                ));
            }
            if request.action == PluginAction::Update {
                let current = previous.ok_or_else(not_installed)?;
                if source.is_some_and(|next| current.source.commit == next.commit)
                    && current.source.repository.as_deref() == Some(repository)
                {
                    return Err(FrameworkError::new(
                        "PLUGIN_COMMIT_UNCHANGED",
                        "The installed plugin already has that commit",
                    ));
                }
            } else if restore.is_none() {
                return Err(changed());
            }
        }
        PluginAction::Disable
            if !previous.is_some_and(|current| current.state == PluginState::Enabled) =>
        {
            return Err(not_installed());
        }
        PluginAction::Enable
            if !previous.is_some_and(|current| current.state == PluginState::Disabled) =>
        {
            return Err(not_installed());
        }
        PluginAction::Uninstall if previous.is_none() => return Err(not_installed()),
        PluginAction::Disable | PluginAction::Enable | PluginAction::Uninstall => {}
    }
    Ok(())
}

fn active_path(entry: &CatalogEntry) -> String {
    format!("plugins/{}", entry.directory)
}

fn disabled_path(entry: &CatalogEntry) -> String {
    format!("{STORE}/disabled/{}", entry.id)
}

fn retained_path(id: &str) -> String {
    format!("{STORE}/operations/{id}/retained")
}

fn current_path(entry: &CatalogEntry, state: PluginState) -> String {
    if state == PluginState::Disabled {
        disabled_path(entry)
    } else {
        active_path(entry)
    }
}

fn target_state(action: PluginAction, previous: Option<&PluginReview>) -> PluginState {
    match action {
        PluginAction::Disable => PluginState::Disabled,
        PluginAction::Update | PluginAction::Rollback => {
            previous.map_or(PluginState::Enabled, |current| current.state)
        }
        PluginAction::Uninstall => PluginState::Uninstalled,
        PluginAction::Enable | PluginAction::Install => PluginState::Enabled,
    }
}

fn expected_target(
    entry: &CatalogEntry,
    action: PluginAction,
    previous: Option<&PluginReview>,
    id: &str,
) -> String {
    match target_state(action, previous) {
        PluginState::Disabled => disabled_path(entry),
        PluginState::Uninstalled => retained_path(id),
        PluginState::Enabled | PluginState::Retained => active_path(entry),
    }
}

#[derive(Deserialize)]
struct FrameworkPins {
    commit: String,
    files: BTreeMap<String, String>,
}

fn hold_framework_pins(
    project: &ProjectRoot,
    framework: FrameworkProvider,
) -> Result<Vec<ProjectFile>> {
    let pins: BTreeMap<String, FrameworkPins> =
        serde_json::from_str(FRAMEWORK_PINS).map_err(record_error)?;
    let entry = pins
        .get(match framework {
            FrameworkProvider::Trss => "trss",
            FrameworkProvider::Miao => "miao",
        })
        .filter(|entry| {
            entry.commit == framework_info(framework).commit
                && entry.files.contains_key("lib/plugins/loader.js")
        })
        .ok_or_else(source_mismatch)?;
    entry
        .files
        .iter()
        .map(|(name, digest)| {
            project.hold_digest(name, digest).map_err(|_| {
                FrameworkError::new(
                    "PLUGIN_LOADER_UNVERIFIED",
                    "Only the exact reviewed framework plugin loader can be changed",
                )
            })
        })
        .collect()
}

fn loader_is_known(project: &ProjectRoot) -> bool {
    [FrameworkProvider::Trss, FrameworkProvider::Miao]
        .into_iter()
        .any(|framework| hold_framework_pins(project, framework).is_ok())
}

fn open_store(project: &ProjectRoot) -> Result<Option<ProjectRoot>> {
    let store = open_directory(project, STORE)?;
    if let Some(root) = &store
        && !root
            .read_bytes("format", MAX_RECORD)
            .is_ok_and(|bytes| bytes == STORE_FORMAT)
    {
        return Err(FrameworkError::new(
            "PLUGIN_STORE_UNVERIFIED",
            "The plugin storage path is not an owned versioned store",
        ));
    }
    Ok(store)
}

fn ensure_store(project: &ProjectRoot) -> Result<ProjectRoot> {
    let store = match open_store(project)? {
        Some(store) => store,
        None => {
            let store = project.create_directory(STORE)?;
            store.create_file("format", STORE_FORMAT)?;
            store
        }
    };
    open_or_create_directory(&store, "operations")?;
    open_or_create_directory(&store, "disabled")?;
    Ok(store)
}

fn open_or_create_directory(root: &ProjectRoot, relative: &str) -> Result<ProjectRoot> {
    match open_directory(root, relative)? {
        Some(directory) => Ok(directory),
        None => root.create_directory(relative),
    }
}

fn open_directory(project: &ProjectRoot, relative: &str) -> Result<Option<ProjectRoot>> {
    match project.subdirectory(relative) {
        Ok(directory) => Ok(Some(directory)),
        Err(error) if error.code == "NOT_FOUND" => Ok(None),
        Err(error) => Err(error),
    }
}

fn path_absent(project: &ProjectRoot, path: &str) -> Result<bool> {
    match std::fs::symlink_metadata(project.path().join(path)) {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error.into()),
    }
}

async fn disk_directory(
    directory: &ProjectRoot,
    entries: &[CatalogEntry],
    name: &str,
    relative: String,
    state: PluginState,
    git: Option<&GitExecutable>,
    cancellation: &CancellationToken,
) -> Result<DiskPlugin> {
    let mut issues = Vec::new();
    let package = match read_record::<Value>(directory, "package.json") {
        Ok(value) => value,
        Err(error) => {
            issues.push(error.code.into());
            None
        }
    }
    .unwrap_or_default();
    let mut source = match read_record::<Generation>(directory, SOURCE_RECORD) {
        Ok(marker) => marker,
        Err(error) => {
            issues.push(error.code.into());
            None
        }
    }
    .filter(|marker| marker.identity == directory.identity());
    let catalogued = source.as_ref().and_then(|marker| {
        entries.iter().find(|entry| {
            entry.id == marker.plugin_id
                && entry
                    .versions
                    .iter()
                    .any(|version| version.commit == marker.commit)
        })
    });
    if catalogued.is_none() {
        source = None;
    }
    let mut branch = None;
    let mut commit = None;
    let mut dirty = None;
    if let Ok(head) = read_head(directory) {
        branch = head.0;
        commit = Some(head.1);
        if let Some(git) = git {
            match inspect_git(directory, git, cancellation).await {
                Ok(status) => dirty = Some(status.dirty),
                Err(error) if error.code == "CANCELLED" => return Err(error),
                Err(error) => issues.push(error.code.into()),
            }
        } else {
            issues.push("GIT_STATUS_NOT_PROBED".into());
        }
    }
    if let Some(source) = &source {
        match scan_worktree(directory, cancellation) {
            Ok(sha256) => {
                dirty = Some(
                    sha256 != source.clean_sha256
                        || commit.as_deref() != Some(&source.commit)
                        || branch.is_some()
                        || dirty.unwrap_or(false),
                )
            }
            Err(error) if error.code == "CANCELLED" => return Err(error),
            Err(error) => {
                dirty = None;
                issues.push(error.code.into());
            }
        }
    }
    let repository = catalogued
        .map(|entry| entry.repository.clone())
        .or_else(|| read_repository(directory));
    let (guoba_support_file, guoba_support_sha256) =
        guoba_support(directory, &relative, &mut issues);
    let mut dependencies = BTreeSet::new();
    for group in [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
    ] {
        dependencies.extend(map_keys(package.get(group)));
    }
    Ok(DiskPlugin {
        id: catalogued.map_or_else(|| name.into(), |entry| entry.id.clone()),
        path: relative,
        kind: "directory".into(),
        state,
        managed: source.is_some(),
        loader_candidate: None,
        runtime_state: "not_observed",
        package_name: package
            .get("name")
            .and_then(Value::as_str)
            .filter(|value| safe_metadata(value))
            .map(str::to_owned),
        version: package
            .get("version")
            .and_then(Value::as_str)
            .filter(|value| safe_metadata(value))
            .map(str::to_owned),
        repository,
        branch,
        commit,
        dirty,
        dependencies: dependencies.into_iter().take(256).collect(),
        lifecycle_scripts: map_keys(package.get("scripts")),
        guoba_support_file,
        guoba_support_sha256,
        snapshot_id: None,
        issues,
    })
}

fn disk_script(path: String, loader_candidate: Option<bool>) -> DiskPlugin {
    DiskPlugin {
        id: path.strip_prefix("plugins/").unwrap_or(&path).to_owned(),
        path,
        state: PluginState::Enabled,
        kind: "script".into(),
        managed: false,
        loader_candidate,
        runtime_state: "not_observed",
        package_name: None,
        version: None,
        repository: None,
        branch: None,
        commit: None,
        dirty: None,
        dependencies: Vec::new(),
        lifecycle_scripts: Vec::new(),
        guoba_support_file: None,
        guoba_support_sha256: None,
        snapshot_id: None,
        issues: Vec::new(),
    }
}

fn guoba_support(
    project: &ProjectRoot,
    relative: &str,
    issues: &mut Vec<String>,
) -> (Option<String>, Option<String>) {
    let entry = "guoba.support.js";
    let path = || format!("{relative}/{entry}");
    match project.read_bytes(entry, MAX_GUOBA_SUPPORT_BYTES) {
        Ok(bytes) => (Some(path()), Some(hex::encode(Sha256::digest(bytes)))),
        Err(error) if error.code == "NOT_FOUND" => (None, None),
        Err(error) => {
            issues.push(error.code.into());
            ((error.code == "FILE_TOO_LARGE").then(path), None)
        }
    }
}

fn has_file(project: &ProjectRoot, path: &str, issues: &mut Vec<String>) -> bool {
    match project.hold_file(path) {
        Ok(_) => true,
        Err(error) if error.code == "NOT_FOUND" => false,
        Err(error) => {
            issues.push(error.code.into());
            false
        }
    }
}

fn read_repository(directory: &ProjectRoot) -> Option<String> {
    let config = directory.read(".git/config", MAX_RECORD).ok()?.content;
    let mut origin = false;
    let mut repository = None;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            origin = line == "[remote \"origin\"]";
        } else if origin
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("url")
        {
            let value = value.trim();
            let url = if let Some(rest) = value.strip_prefix("git@") {
                let (host, path) = rest.split_once(':')?;
                format!("https://{host}/{path}")
            } else if let Some(rest) = value.strip_prefix("ssh://git@") {
                format!("https://{rest}")
            } else {
                value.to_owned()
            };
            if repository.is_some()
                || !(safe_repository(&url) || safe_repository(&format!("{url}.git")))
            {
                return None;
            }
            repository = Some(url);
        }
    }
    repository
}

fn safe_repository(value: &str) -> bool {
    value
        .strip_prefix("https://")
        .and_then(|value| value.split_once('/'))
        .filter(|(host, _)| matches!(*host, "github.com" | "gitee.com" | "gitcode.com"))
        .map(|(_, path)| path)
        .and_then(|path| path.strip_suffix(".git"))
        .and_then(|path| path.split_once('/'))
        .is_some_and(|(owner, repo)| {
            [owner, repo].iter().all(|component| {
                component.len() <= 100
                    && valid_component(component)
                    && component
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
            })
        })
}

fn map_keys(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|object| object.keys())
        .filter(|name| safe_metadata(name))
        .take(256)
        .cloned()
        .collect()
}

fn safe_metadata(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
}

fn read_record<T: DeserializeOwned>(root: &ProjectRoot, relative: &str) -> Result<Option<T>> {
    match root.read_bytes(relative, MAX_RECORD) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(record_error),
        Err(error) if error.code == "NOT_FOUND" => Ok(None),
        Err(error) => Err(error),
    }
}

fn required_record<T: DeserializeOwned>(root: &ProjectRoot, relative: &str) -> Result<T> {
    read_record(root, relative)?.ok_or_else(changed)
}

fn write_record<T: Serialize>(root: &ProjectRoot, relative: &str, value: &T) -> Result<()> {
    root.create_file(relative, &serde_json::to_vec(value).map_err(record_error)?)
}

fn record_error(_: serde_json::Error) -> FrameworkError {
    FrameworkError::new(
        "PLUGIN_METADATA_INVALID",
        "Plugin metadata could not be safely parsed",
    )
}

fn operation_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|_| io::Error::other("Could not obtain a plugin operation identifier"))?;
    Ok(hex::encode(bytes))
}

fn valid_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn check_cancellation(cancellation: &CancellationToken) -> Result<()> {
    if cancellation.is_cancelled() {
        Err(cancelled())
    } else {
        Ok(())
    }
}

fn source_mismatch() -> FrameworkError {
    FrameworkError::new(
        "PLUGIN_SOURCE_MISMATCH",
        "Resolved plugin sources or metadata do not match the reviewed tree",
    )
}

fn changed() -> FrameworkError {
    FrameworkError::new(
        "PLUGIN_CHANGED",
        "Plugin paths, contents or reviewed operation changed",
    )
}

fn occupied() -> FrameworkError {
    FrameworkError::new(
        "PLUGIN_TARGET_OCCUPIED",
        "Plugin action does not overwrite an occupied path",
    )
}

fn limit_error() -> FrameworkError {
    FrameworkError::new(
        "PLUGIN_LIMIT",
        "Plugin exceeds the managed source size, nesting or entry budget",
    )
}

fn not_installed() -> FrameworkError {
    FrameworkError::new(
        "PLUGIN_STATE_CONFLICT",
        "The plugin is not installed in the required managed state",
    )
}

fn git_required() -> FrameworkError {
    FrameworkError::new(
        "PLUGIN_GIT_REQUIRED",
        "A bound, verified Git runtime is required for this action",
    )
}

pub mod javascript;
pub mod quarantine;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_commit_source_switch_is_reviewed_as_an_update() {
        let repository = "https://github.com/example/plugin.git";
        let current = PluginReview {
            source: Generation {
                repository: Some(repository.into()),
                plugin_id: "fixture".into(),
                commit: "a".repeat(40),
                identity: "fixture".into(),
                clean_sha256: "b".repeat(64),
            },
            state: PluginState::Enabled,
            worktree_sha256: "b".repeat(64),
            head: "a".repeat(40),
            branch: None,
        };
        let request = PluginRequest {
            plugin_id: "fixture".into(),
            action: PluginAction::Update,
            commit: Some(current.head.clone()),
            snapshot_id: None,
        };
        let source = CatalogVersion {
            commit: current.head.clone(),
            tree: "c".repeat(40),
            version: None,
            dependencies: BTreeMap::new(),
            lifecycle_scripts: Vec::new(),
            license_blob: None,
            lockfile_sha256: None,
        };
        assert_eq!(
            validate_transition(&request, Some(&current), None, Some(&source), repository)
                .unwrap_err()
                .code,
            "PLUGIN_COMMIT_UNCHANGED"
        );
        validate_transition(
            &request,
            Some(&current),
            None,
            Some(&source),
            "https://gitee.com/example/plugin.git",
        )
        .unwrap();
        let mut dirty = current;
        dirty.worktree_sha256 = "d".repeat(64);
        assert_eq!(
            validate_transition(
                &request,
                Some(&dirty),
                None,
                Some(&source),
                "https://gitee.com/example/plugin.git"
            )
            .unwrap_err()
            .code,
            "PLUGIN_DIRTY"
        );
    }

    #[test]
    fn hashes_only_a_bounded_regular_guoba_support_file() {
        let temporary = tempfile::tempdir().unwrap();
        let project = ProjectRoot::open(&temporary.path().canonicalize().unwrap()).unwrap();
        let support = temporary.path().join("guoba.support.js");
        let relative = "plugins/reviewed";
        let mut issues = Vec::new();
        assert_eq!(guoba_support(&project, relative, &mut issues), (None, None));
        assert!(issues.is_empty());

        let content = b"export const supportGuoba = () => ({});\r\n";
        std::fs::write(&support, content).unwrap();
        let path = Some(format!("{relative}/guoba.support.js"));
        assert_eq!(
            guoba_support(&project, relative, &mut issues),
            (path.clone(), Some(hex::encode(Sha256::digest(content))))
        );
        assert!(issues.is_empty());

        std::fs::write(&support, vec![0; MAX_GUOBA_SUPPORT_BYTES as usize + 1]).unwrap();
        assert_eq!(guoba_support(&project, relative, &mut issues), (path, None));
        assert_eq!(issues, ["FILE_TOO_LARGE"]);

        issues.clear();
        std::fs::hard_link(&support, temporary.path().join("alias.js")).unwrap();
        assert_eq!(guoba_support(&project, relative, &mut issues), (None, None));
        assert_eq!(issues, ["UNSAFE_PATH"]);
    }
}
