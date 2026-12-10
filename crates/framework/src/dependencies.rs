use crate::git::{ApprovedFile, cancelled, run_tool, tool_command};
use crate::{FrameworkError, ProjectRoot, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::bufread::GzDecoder;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256, Sha512};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use tsukimi_runtime::requirements::{PnpmPackageMetadata, resolve_project_versions};
use yaml_rust2::parser::{Event, Parser};
use yaml_rust2::yaml::Hash as YamlMap;
use yaml_rust2::{Yaml, YamlEmitter, YamlLoader};

const PNPM_VERSION: &str = "10.32.1";
const PNPM_PIN: &str = "pnpm@10.32.1";
const REGISTRY: &str = "https://registry.npmjs.org";
const PACKAGE_FILE: &str = "package.json";
const WORKSPACE_FILE: &str = "pnpm-workspace.yaml";
const LOCK_FILE: &str = "pnpm-lock.yaml";
const MODULES: &str = "node_modules";
const MAX_MANIFEST_BYTES: u64 = 128 * 1024;
const MAX_LOCK_BYTES: u64 = 2 * 1024 * 1024;
const MAX_ARCHIVE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_ARCHIVE_EXPANDED: u64 = 32 * 1024 * 1024;
const MAX_INSTALL_EXPANDED: u64 = 192 * 1024 * 1024;
const MAX_ARCHIVE_CACHE: u64 = 256 * 1024 * 1024;
const MAX_ARCHIVE_COUNT: usize = 256;
const MAX_WORKSPACE_PACKAGES: usize = 32;
const MAX_OUTPUT_ENTRIES: usize = 50_000;
const GROUPS: [&str; 3] = ["dependencies", "devDependencies", "optionalDependencies"];
const FORBIDDEN_CONFIG: [&str; 5] = [
    ".npmrc",
    ".pnpmfile.cjs",
    ".pnpmfile.js",
    ".pnpmfile.mjs",
    "pnpmfile.cjs",
];
const SCRIPTS: [&str; 8] = [
    "preinstall",
    "install",
    "postinstall",
    "prepublish",
    "preprepare",
    "prepare",
    "postprepare",
    "pnpm:devPreinstall",
];

static APPLY_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Debug)]
pub struct DependencyTools {
    pub node: PathBuf,
    pub node_version: String,
    pub pnpm_script: PathBuf,
    pub pnpm_version: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DependencyMode {
    Offline,
    OfficialRegistry,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DependencyScope {
    Root,
    Workspace,
    Plugin,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyPlan {
    pub revision: String,
    pub scope: DependencyScope,
    pub mode: DependencyMode,
    pub package_path: Option<String>,
    pub packages: Vec<String>,
    pub package_manager: String,
    pub node_version: String,
    pub pnpm_version: String,
    pub lockfile_sha256: String,
    pub registry_packages: usize,
    pub lifecycle_scripts: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyResult {
    pub plan_revision: String,
    pub lockfile_sha256: String,
    pub installed_paths: Vec<String>,
    pub scripts_executed: bool,
    pub reused: bool,
}

struct Inputs {
    plan: DependencyPlan,
    target: ProjectRoot,
    files: Vec<(String, String)>,
    manifests: BTreeMap<String, Value>,
    lock: Yaml,
    archives: Vec<RegistryArchive>,
}

struct RegistryArchive {
    lock_key: String,
    name: String,
    version: String,
    digest: [u8; 64],
}

#[derive(Deserialize, Serialize)]
struct Receipt {
    revision: String,
    modules_identity: String,
    tree_sha256: String,
}

pub fn inspect(
    project: &ProjectRoot,
    package_path: Option<&str>,
    tools: &DependencyTools,
    mode: DependencyMode,
) -> Result<DependencyPlan> {
    Ok(collect(project, package_path, tools, mode)?.plan)
}

pub async fn apply_frozen(
    project: &ProjectRoot,
    package_path: Option<&str>,
    tools: &DependencyTools,
    mode: DependencyMode,
    approved_revision: &str,
    private_state: &Path,
    cancellation: CancellationToken,
) -> Result<DependencyResult> {
    if !cfg!(windows) {
        return Err(error(
            "DEPENDENCY_PLATFORM_UNVERIFIED",
            "No-overwrite dependency publication is currently verified on Windows only",
        ));
    }
    check_cancelled(&cancellation)?;
    let _exclusive = APPLY_LOCK.try_lock().map_err(|_| {
        error(
            "DEPENDENCY_BUSY",
            "Another frozen dependency operation is in progress",
        )
    })?;
    let mut inputs = collect(project, package_path, tools, mode)?;
    if inputs.plan.revision != approved_revision {
        return Err(plan_changed());
    }
    let state = ProjectRoot::open(private_state)?;
    if state.path().starts_with(project.path()) || project.path().starts_with(state.path()) {
        return Err(error(
            "DEPENDENCY_STATE_INVALID",
            "Dependency state must be an independent manager-owned directory",
        ));
    }
    ensure_same_volume(&state, &inputs.target)?;
    let receipt_name = format!("applied-{approved_revision}.json");
    reject_member_modules(&inputs.target, &inputs.manifests)?;
    if let Some(reused) = existing_installation(&state, &receipt_name, &inputs, &cancellation)? {
        return Ok(reused);
    }
    let _held = inputs
        .files
        .iter()
        .map(|(path, digest)| project.hold_digest(path, digest))
        .collect::<Result<Vec<_>>>()?;
    let minimum = (MAX_INSTALL_EXPANDED * 3) + MAX_ARCHIVE_CACHE;
    if fs2::available_space(state.path())? < minimum {
        return Err(error(
            "DEPENDENCY_DISK_SPACE",
            "Insufficient space for the bounded archive cache, staging and package copies",
        ));
    }
    let temp = tempfile::Builder::new()
        .prefix("dep-")
        .tempdir_in(state.path())?;
    {
        let stage = ProjectRoot::open(temp.path())?;
        let sandbox_home = stage.create_directory("home")?;
        let staged = stage.create_directory("project")?;
        let tarballs = stage.create_directory("tarballs")?;
        let node = ApprovedFile::open(tools.node.clone())?;
        let pnpm = ApprovedFile::open(tools.pnpm_script.clone())?;
        check_tool_versions(&node, &pnpm, tools, &sandbox_home, &cancellation).await?;
        let cache = cache_directory(&state)?;
        tokio::time::timeout(
            Duration::from_secs(180),
            prepare_archives(&mut inputs, &cache, &tarballs, &cancellation),
        )
        .await
        .map_err(|_| {
            error(
                "DEPENDENCY_RESOLUTION_TIMEOUT",
                "Bounded package archive preparation timed out",
            )
        })??;
        write_staged_project(&staged, &inputs)?;
        run_frozen(
            &staged,
            &sandbox_home,
            &stage.path().join("pnpm-store"),
            &node,
            &pnpm,
            inputs.plan.scope,
            &cancellation,
        )
        .await?;
        reject_member_modules(&staged, &inputs.manifests)?;
        let (modules_id, tree_sha256) = {
            let modules = staged.subdirectory(MODULES)?;
            remove_staging_metadata(&modules)?;
            (
                modules.identity().to_owned(),
                modules_digest(&modules, &cancellation)?,
            )
        };
        if collect(project, package_path, tools, mode)?.plan.revision != approved_revision {
            return Err(plan_changed());
        }
        reject_member_modules(&inputs.target, &inputs.manifests)?;
        check_cancelled(&cancellation)?;
        record_receipt(
            &state,
            &receipt_name,
            approved_revision,
            &modules_id,
            &tree_sha256,
        )?;
        check_cancelled(&cancellation)?;
        staged
            .move_directory(MODULES, &modules_id, &inputs.target, MODULES)
            .map_err(|failure| match failure.code {
                "PLUGIN_TARGET_OCCUPIED" | "ALREADY_EXISTS" => existing_modules(),
                _ => error(
                    "DEPENDENCY_PUBLISH_FAILED",
                    "The staged dependencies could not be published without overwriting an existing tree",
                ),
            })?;
    }
    Ok(applied(&inputs.plan, false))
}

fn error(code: &'static str, message: &'static str) -> FrameworkError {
    FrameworkError::new(code, message)
}

fn undefined() -> FrameworkError {
    error(
        "DEPENDENCY_LOCK_UNSUPPORTED",
        "Only pnpm v9 frozen registry locks with exact package versions and SHA-512 integrity are supported",
    )
}

fn plan_changed() -> FrameworkError {
    error(
        "DEPENDENCY_PLAN_CHANGED",
        "Dependency metadata, target or runtime selection changed; review a new plan",
    )
}

fn existing_modules() -> FrameworkError {
    error(
        "DEPENDENCY_MODULES_EXIST",
        "Existing dependency trees are not overwritten; inspect and preserve them before retrying",
    )
}

fn check_cancelled(cancellation: &CancellationToken) -> Result<()> {
    if cancellation.is_cancelled() {
        return Err(cancelled());
    }
    Ok(())
}

fn collect(
    project: &ProjectRoot,
    package_path: Option<&str>,
    tools: &DependencyTools,
    mode: DependencyMode,
) -> Result<Inputs> {
    project.ensure_current()?;
    validate_tools(tools)?;
    reject_config(project)?;
    let mut files = Vec::new();
    let workspace = workspace_packages(project, &mut files)?;
    let (target, scope, packages) = match package_path {
        Some(path) => {
            if !path
                .strip_prefix("plugins/")
                .is_some_and(|name| !name.contains('/') && crate::project::valid_component(name))
                || workspace
                    .iter()
                    .any(|member| member.eq_ignore_ascii_case(path))
            {
                return Err(error(
                    "DEPENDENCY_SCOPE_UNSUPPORTED",
                    "Select an independent plugins/<directory> package; workspace members use the workspace plan",
                ));
            }
            let package = project.subdirectory(path)?;
            if optional_bytes(&package, WORKSPACE_FILE, MAX_MANIFEST_BYTES)?.is_some() {
                return Err(error(
                    "DEPENDENCY_SCOPE_UNSUPPORTED",
                    "Nested plugin workspaces are not supported",
                ));
            }
            (package, DependencyScope::Plugin, vec![".".to_owned()])
        }
        None => {
            let scope = if workspace.is_empty() {
                DependencyScope::Root
            } else {
                DependencyScope::Workspace
            };
            let mut packages = vec![".".to_owned()];
            packages.extend(workspace);
            (ProjectRoot::open(project.path())?, scope, packages)
        }
    };
    let prefix = package_path.unwrap_or(".");
    let lock_name = relative(prefix, LOCK_FILE);
    let lock_bytes = tracked(project, &lock_name, MAX_LOCK_BYTES, &mut files)?;
    let lockfile_sha256 = digest(&lock_bytes);
    let lock = strict_yaml(&lock_bytes)?;
    let mut manifests = BTreeMap::new();
    let mut lifecycle_scripts = Vec::new();
    let mut names = BTreeSet::new();
    for package in &packages {
        let directory = if package == "." {
            ProjectRoot::open(target.path())?
        } else {
            target.subdirectory(package)?
        };
        reject_config(&directory)?;
        if package != "."
            && optional_bytes(&directory, WORKSPACE_FILE, MAX_MANIFEST_BYTES)?.is_some()
        {
            return Err(error(
                "DEPENDENCY_SCOPE_UNSUPPORTED",
                "Nested pnpm workspaces are not supported",
            ));
        }
        let manifest_name = relative(prefix, &relative(package, PACKAGE_FILE));
        let manifest_bytes = tracked(project, &manifest_name, MAX_MANIFEST_BYTES, &mut files)?;
        let (manifest, scripts) = manifest(&manifest_bytes, tools, package == ".")?;
        let name = manifest["name"].as_str().ok_or_else(invalid_manifest)?;
        if !names.insert(name.to_owned()) {
            return Err(invalid_manifest());
        }
        let package_label = relative(prefix, package);
        lifecycle_scripts.extend(scripts.iter().map(|name| format!("{package_label}:{name}")));
        manifests.insert(package.clone(), manifest);
    }
    let archives = validate_lock(&lock, &manifests)?;
    let revision = digest(
        &serde_json::to_vec(&json!({
            "contract": 1,
            "projectIdentity": project.identity(),
            "targetIdentity": target.identity(),
            "scope": scope,
            "mode": mode,
            "packagePath": package_path,
            "node": tools.node,
            "nodeVersion": tools.node_version,
            "pnpmScript": tools.pnpm_script,
            "pnpmVersion": tools.pnpm_version,
            "files": files,
        }))
        .map_err(|_| {
            error(
                "DEPENDENCY_PLAN_INVALID",
                "Could not encode dependency plan",
            )
        })?,
    );
    let mut warnings = vec![
        "First installation only: never replaces or repairs an existing node_modules tree".to_owned(),
        "Lifecycle scripts are never executed; application readiness and native health are not certified".to_owned(),
        "Workspace output must be a single hoisted tree without local package links".to_owned(),
        "Apply requires the private state and project to be on the same volume".to_owned(),
    ];
    warnings.push(match mode {
        DependencyMode::Offline => "Offline: a missing or damaged private cached archive fails without network fallback".to_owned(),
        DependencyMode::OfficialRegistry => "Direct HTTPS to registry.npmjs.org only; no system/project proxy, credentials, redirects or custom registries".to_owned(),
    });
    let plan = DependencyPlan {
        revision,
        scope,
        mode,
        package_path: package_path.map(str::to_owned),
        packages: packages
            .into_iter()
            .map(|package| relative(prefix, &package))
            .collect(),
        package_manager: PNPM_PIN.to_owned(),
        node_version: tools.node_version.clone(),
        pnpm_version: tools.pnpm_version.clone(),
        lockfile_sha256,
        registry_packages: archives.len(),
        lifecycle_scripts,
        warnings,
    };
    Ok(Inputs {
        plan,
        target,
        files,
        manifests,
        lock,
        archives,
    })
}

fn validate_tools(tools: &DependencyTools) -> Result<()> {
    let node_name = if cfg!(windows) { "node.exe" } else { "node" };
    crate::project::validate_absolute(&tools.node)?;
    crate::project::validate_absolute(&tools.pnpm_script)?;
    if tools.pnpm_version != PNPM_VERSION
        || !tools
            .node
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(node_name))
        || !tools
            .pnpm_script
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("pnpm.cjs"))
        || Version::parse(&tools.node_version)
            .ok()
            .is_none_or(|version| {
                version.major != 24 || !version.pre.is_empty() || !version.build.is_empty()
            })
    {
        return Err(error(
            "DEPENDENCY_TOOLS_UNSUPPORTED",
            "Choose a verified exact Node 24 and bound pnpm 10.32.1 JavaScript entry",
        ));
    }
    Ok(())
}

fn relative(directory: &str, name: &str) -> String {
    match (directory, name) {
        (".", _) => name.to_owned(),
        (_, ".") => directory.to_owned(),
        _ => format!("{directory}/{name}"),
    }
}

fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn tracked(
    project: &ProjectRoot,
    path: &str,
    maximum: u64,
    files: &mut Vec<(String, String)>,
) -> Result<Vec<u8>> {
    let bytes = project.read_bytes(path, maximum)?;
    files.push((path.to_owned(), digest(&bytes)));
    Ok(bytes)
}

fn optional_bytes(root: &ProjectRoot, path: &str, maximum: u64) -> Result<Option<Vec<u8>>> {
    match root.read_bytes(path, maximum) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(failure) if failure.code == "NOT_FOUND" => Ok(None),
        Err(failure) => Err(failure),
    }
}

fn reject_config(root: &ProjectRoot) -> Result<()> {
    for name in FORBIDDEN_CONFIG {
        match root.hold_file(name) {
            Err(failure) if failure.code == "NOT_FOUND" => {}
            _ => {
                return Err(error(
                    "DEPENDENCY_CONFIG_UNSUPPORTED",
                    "Project package-manager config or hook exists; it is never read or executed by dependency apply",
                ));
            }
        }
    }
    Ok(())
}

fn workspace_packages(
    project: &ProjectRoot,
    files: &mut Vec<(String, String)>,
) -> Result<Vec<String>> {
    let Some(bytes) = optional_bytes(project, WORKSPACE_FILE, MAX_MANIFEST_BYTES)? else {
        return Ok(Vec::new());
    };
    let value = strict_yaml(&bytes)?;
    let map = value.as_hash().ok_or_else(invalid_workspace)?;
    if !allowed_keys(map, &["packages"]) {
        return Err(invalid_workspace());
    }
    let entries = map
        .get(&text("packages"))
        .and_then(Yaml::as_vec)
        .ok_or_else(invalid_workspace)?;
    if entries.is_empty() || entries.len() > MAX_WORKSPACE_PACKAGES {
        return Err(invalid_workspace());
    }
    let mut packages = BTreeSet::new();
    for entry in entries {
        let entry = entry.as_str().ok_or_else(invalid_workspace)?;
        let directory = entry.strip_suffix("/*").unwrap_or(entry);
        if !workspace_path(directory) {
            return Err(invalid_workspace());
        }
        let anchor = project.subdirectory(directory)?;
        if entry == directory {
            packages.insert(directory.to_owned());
        } else {
            for child in anchor.list("", 512)? {
                if child.kind == "unsupported" {
                    return Err(invalid_workspace());
                }
                if child.kind == "directory" {
                    let package = anchor.subdirectory(&child.name)?;
                    if optional_bytes(&package, PACKAGE_FILE, MAX_MANIFEST_BYTES)?.is_some() {
                        let path = relative(directory, &child.name);
                        if !workspace_path(&path) {
                            return Err(invalid_workspace());
                        }
                        packages.insert(path);
                    }
                }
            }
        }
        if packages.len() > MAX_WORKSPACE_PACKAGES {
            return Err(invalid_workspace());
        }
    }
    let folded: BTreeSet<_> = packages
        .iter()
        .map(|path| path.to_ascii_lowercase())
        .collect();
    if packages.is_empty() || folded.len() != packages.len() {
        return Err(invalid_workspace());
    }
    files.push((WORKSPACE_FILE.into(), digest(&bytes)));
    Ok(packages.into_iter().collect())
}

fn invalid_workspace() -> FrameworkError {
    error(
        "DEPENDENCY_WORKSPACE_UNSUPPORTED",
        "Only bounded pnpm workspaces with literal paths or one-level directory globs and no workspace settings are supported",
    )
}

fn workspace_path(path: &str) -> bool {
    path.len() <= 240
        && path.split('/').count() <= 4
        && path.split('/').all(|part| {
            !part.starts_with('.')
                && !part.eq_ignore_ascii_case(MODULES)
                && crate::project::valid_component(part)
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_ .".contains(&byte))
        })
}

fn manifest(bytes: &[u8], tools: &DependencyTools, root: bool) -> Result<(Value, Vec<String>)> {
    let document: Value = serde_json::from_slice(bytes).map_err(|_| invalid_manifest())?;
    let document = document.as_object().ok_or_else(invalid_manifest)?;
    if [
        "pnpm",
        "overrides",
        "resolutions",
        "workspaces",
        "dependenciesMeta",
        "peerDependencies",
        "peerDependenciesMeta",
        "config",
        "publishConfig",
    ]
    .iter()
    .any(|key| document.contains_key(*key))
    {
        return Err(invalid_manifest());
    }
    let mut output = Map::new();
    let name = document
        .get("name")
        .and_then(Value::as_str)
        .filter(|value| valid_name(value))
        .ok_or_else(invalid_manifest)?;
    output.insert("name".to_owned(), json!(name));
    if let Some(version) = document.get("version") {
        if version.as_str().is_none_or(|value| !exact_version(value)) {
            return Err(invalid_manifest());
        }
        output.insert("version".into(), version.clone());
    }
    if let Some(pin) = document.get("packageManager") {
        if pin.as_str() != Some(PNPM_PIN) {
            return Err(invalid_pin());
        }
    } else if root {
        return Err(invalid_pin());
    }
    output.insert("packageManager".into(), json!(PNPM_PIN));
    output.insert("private".into(), json!(true));
    if let Some(engines) = document.get("engines") {
        let engines = engines.as_object().ok_or_else(invalid_manifest)?;
        let selected: Map<_, _> = engines
            .iter()
            .filter(|(key, _)| matches!(key.as_str(), "node" | "pnpm"))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        output.insert("engines".into(), Value::Object(selected));
    }
    let selected = resolve_project_versions(
        &Value::Object(output.clone()).to_string(),
        std::slice::from_ref(&tools.node_version),
        &[PnpmPackageMetadata {
            version: PNPM_VERSION.into(),
            engines_node: ">=18.12".into(),
        }],
        Some("9.0"),
    );
    if selected.selected.is_none() {
        return Err(error(
            "DEPENDENCY_ENGINE_CONFLICT",
            "The selected Node/pnpm does not satisfy supported package engine ranges",
        ));
    }
    for group in GROUPS {
        if let Some(dependencies) = document.get(group) {
            let mapping = dependencies.as_object().ok_or_else(invalid_manifest)?;
            if mapping.len() > MAX_ARCHIVE_COUNT
                || mapping.iter().any(|(name, specifier)| {
                    !valid_name(name)
                        || specifier
                            .as_str()
                            .is_none_or(|value| !valid_specifier(value))
                })
            {
                return Err(invalid_manifest());
            }
            output.insert(group.into(), dependencies.clone());
        }
    }
    let scripts = match document.get("scripts") {
        Some(scripts) => {
            let scripts = scripts.as_object().ok_or_else(invalid_manifest)?;
            SCRIPTS
                .into_iter()
                .filter(|name| scripts.contains_key(*name))
                .map(str::to_owned)
                .collect()
        }
        None => Vec::new(),
    };
    Ok((Value::Object(output), scripts))
}

fn invalid_manifest() -> FrameworkError {
    error(
        "DEPENDENCY_MANIFEST_UNSUPPORTED",
        "Only plain npm registry dependency manifests are supported; aliases, local, Git, peer or package-manager config need separate review",
    )
}

fn invalid_pin() -> FrameworkError {
    error(
        "DEPENDENCY_PIN_REQUIRED",
        "An explicit pnpm@10.32.1 packageManager pin is required at the selected package root",
    )
}

fn strict_yaml(bytes: &[u8]) -> Result<Yaml> {
    let source = std::str::from_utf8(bytes).map_err(|_| undefined())?;
    let mut parser = Parser::new_from_str(source);
    let mut depth = 0usize;
    let mut documents = 0usize;
    for _ in 0..100_000 {
        let (event, _) = parser.next_token().map_err(|_| undefined())?;
        match event {
            Event::DocumentStart => documents += 1,
            Event::MappingStart(0, None) | Event::SequenceStart(0, None) => depth += 1,
            Event::MappingEnd | Event::SequenceEnd => {
                depth = depth.checked_sub(1).ok_or_else(undefined)?
            }
            Event::Alias(_) | Event::MappingStart(..) | Event::SequenceStart(..) => {
                return Err(undefined());
            }
            Event::Scalar(_, _, anchor, tag) if anchor != 0 || tag.is_some() => {
                return Err(undefined());
            }
            Event::StreamEnd if documents == 1 && depth == 0 => {
                return YamlLoader::load_from_str(source)
                    .map_err(|_| undefined())?
                    .pop()
                    .ok_or_else(undefined);
            }
            Event::StreamEnd => return Err(undefined()),
            _ => {}
        }
        if depth > 28 || documents > 1 {
            return Err(undefined());
        }
    }
    Err(undefined())
}

fn text(value: &str) -> Yaml {
    Yaml::String(value.to_owned())
}

fn allowed_keys(map: &YamlMap, allowed: &[&str]) -> bool {
    map.keys()
        .all(|key| key.as_str().is_some_and(|name| allowed.contains(&name)))
}

fn mapping<'value>(value: &'value Yaml, name: &str) -> Result<&'value YamlMap> {
    value[name].as_hash().ok_or_else(undefined)
}

fn exact_version(version: &str) -> bool {
    version.len() <= 80 && Version::parse(version).is_ok_and(|value| value.build.is_empty())
}

fn valid_name(name: &str) -> bool {
    if name.len() > 128 {
        return false;
    }
    let component = |part: &str| {
        !part.starts_with(['.', '_'])
            && crate::project::valid_component(part)
            && part.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte)
            })
    };
    match name.strip_prefix('@') {
        Some(scoped) => scoped
            .split_once('/')
            .is_some_and(|(scope, package)| component(scope) && component(package)),
        None => component(name),
    }
}

fn valid_specifier(specifier: &str) -> bool {
    !specifier.is_empty()
        && specifier.len() <= 128
        && specifier
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b" .^~<>|*=+-".contains(&byte))
}

fn validate_lock(lock: &Yaml, manifests: &BTreeMap<String, Value>) -> Result<Vec<RegistryArchive>> {
    let map = lock.as_hash().ok_or_else(undefined)?;
    if !allowed_keys(
        map,
        &[
            "lockfileVersion",
            "settings",
            "importers",
            "packages",
            "snapshots",
        ],
    ) || lock["lockfileVersion"].as_str() != Some("9.0")
    {
        return Err(undefined());
    }
    let settings = mapping(lock, "settings")?;
    if !allowed_keys(settings, &["autoInstallPeers", "excludeLinksFromLockfile"])
        || lock["settings"]["autoInstallPeers"].as_bool() != Some(true)
        || lock["settings"]["excludeLinksFromLockfile"].as_bool() != Some(false)
    {
        return Err(undefined());
    }
    let packages = mapping(lock, "packages")?;
    let snapshots = mapping(lock, "snapshots")?;
    let importers = mapping(lock, "importers")?;
    if packages.is_empty()
        || packages.len() > MAX_ARCHIVE_COUNT
        || packages.len() != snapshots.len()
        || manifests.len() != importers.len()
    {
        return Err(undefined());
    }
    let mut archives = Vec::new();
    let mut graph = BTreeMap::new();
    for (key, package) in packages {
        let Some(key) = key.as_str() else {
            return Err(undefined());
        };
        let (name, version) = key.rsplit_once('@').ok_or_else(undefined)?;
        let fields = package.as_hash().ok_or_else(undefined)?;
        if !valid_name(name)
            || !exact_version(version)
            || !allowed_keys(fields, &["resolution", "engines", "deprecated"])
            || !allowed_keys(mapping(package, "resolution")?, &["integrity"])
        {
            return Err(undefined());
        }
        let digest = package["resolution"]["integrity"]
            .as_str()
            .and_then(|value| value.strip_prefix("sha512-"))
            .and_then(|value| STANDARD.decode(value).ok())
            .and_then(|value| value.try_into().ok())
            .ok_or_else(undefined)?;
        let snapshot = snapshots.get(&text(key)).ok_or_else(undefined)?;
        let fields = snapshot.as_hash().ok_or_else(undefined)?;
        if !allowed_keys(fields, &["dependencies", "optionalDependencies"]) {
            return Err(undefined());
        }
        let mut edges = Vec::new();
        for group in ["dependencies", "optionalDependencies"] {
            if let Some(dependencies) = fields.get(&text(group)) {
                for (name, version) in dependencies.as_hash().ok_or_else(undefined)? {
                    edges.push(locked_reference(name.as_str(), version.as_str(), packages)?);
                }
            }
        }
        graph.insert(key.to_owned(), edges);
        archives.push(RegistryArchive {
            lock_key: key.to_owned(),
            name: name.to_owned(),
            version: version.to_owned(),
            digest,
        });
    }
    let mut pending = Vec::new();
    for (path, manifest) in manifests {
        let importer = importers.get(&text(path)).ok_or_else(undefined)?;
        let fields = importer.as_hash().ok_or_else(undefined)?;
        if !allowed_keys(fields, &GROUPS) {
            return Err(undefined());
        }
        for group in GROUPS {
            let expected = manifest[group].as_object();
            let actual = fields
                .get(&text(group))
                .map(|value| value.as_hash().ok_or_else(undefined))
                .transpose()?;
            if actual.map_or(0, YamlMap::len) != expected.map_or(0, Map::len) {
                return Err(lock_outdated());
            }
            if let Some(actual) = actual {
                for (name, value) in actual {
                    if !allowed_keys(
                        value.as_hash().ok_or_else(undefined)?,
                        &["specifier", "version"],
                    ) {
                        return Err(undefined());
                    }
                    let name = name.as_str().ok_or_else(undefined)?;
                    pending.push(locked_reference(
                        Some(name),
                        value["version"].as_str(),
                        packages,
                    )?);
                    if expected
                        .and_then(|values| values.get(name))
                        .and_then(Value::as_str)
                        != value["specifier"].as_str()
                    {
                        return Err(lock_outdated());
                    }
                }
            }
        }
    }
    let mut reachable = BTreeSet::new();
    while let Some(key) = pending.pop() {
        if reachable.insert(key.clone()) {
            pending.extend(graph.get(&key).ok_or_else(undefined)?.iter().cloned());
        }
    }
    if reachable.len() != archives.len() {
        return Err(lock_outdated());
    }
    Ok(archives)
}

fn lock_outdated() -> FrameworkError {
    error(
        "DEPENDENCY_LOCK_OUTDATED",
        "The existing lock does not exactly match the reviewed manifest dependency specifiers",
    )
}

fn locked_reference(
    name: Option<&str>,
    version: Option<&str>,
    packages: &YamlMap,
) -> Result<String> {
    let name = name
        .filter(|candidate| valid_name(candidate))
        .ok_or_else(undefined)?;
    let version = version
        .filter(|candidate| exact_version(candidate))
        .ok_or_else(undefined)?;
    let key = format!("{name}@{version}");
    if !packages.contains_key(&text(&key)) {
        return Err(undefined());
    }
    Ok(key)
}

fn ensure_same_volume(state: &ProjectRoot, target: &ProjectRoot) -> Result<()> {
    let volume = |identity: &str| {
        identity
            .rsplit_once(':')
            .map(|(volume, _)| volume.to_owned())
    };
    if volume(state.identity()) != volume(target.identity()) {
        return Err(error(
            "DEPENDENCY_VOLUME_UNSUPPORTED",
            "Private dependency state and target must be on the same volume for no-overwrite publication",
        ));
    }
    Ok(())
}

fn applied(plan: &DependencyPlan, reused: bool) -> DependencyResult {
    DependencyResult {
        plan_revision: plan.revision.clone(),
        lockfile_sha256: plan.lockfile_sha256.clone(),
        installed_paths: vec![relative(
            plan.package_path.as_deref().unwrap_or("."),
            MODULES,
        )],
        scripts_executed: false,
        reused,
    }
}

fn existing_installation(
    state: &ProjectRoot,
    receipt_name: &str,
    inputs: &Inputs,
    cancellation: &CancellationToken,
) -> Result<Option<DependencyResult>> {
    match inputs.target.subdirectory(MODULES) {
        Ok(modules) => {
            let receipt: Receipt = optional_bytes(state, receipt_name, 4096)?
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .ok_or_else(existing_modules)?;
            if receipt.revision != inputs.plan.revision
                || receipt.modules_identity != modules.identity()
            {
                return Err(existing_modules());
            }
            if modules_digest(&modules, cancellation)? != receipt.tree_sha256 {
                return Err(existing_modules());
            }
            Ok(Some(applied(&inputs.plan, true)))
        }
        Err(failure) if failure.code == "NOT_FOUND" => Ok(None),
        Err(_) => Err(existing_modules()),
    }
}

fn reject_member_modules(root: &ProjectRoot, manifests: &BTreeMap<String, Value>) -> Result<()> {
    for name in manifests.keys().filter(|name| name.as_str() != ".") {
        let package = root.subdirectory(name)?;
        match package.subdirectory(MODULES) {
            Err(failure) if failure.code == "NOT_FOUND" => {}
            _ => {
                return Err(error(
                    "DEPENDENCY_MULTIPLE_MODULES",
                    "Workspace members have individual node_modules; a single no-overwrite workspace publication is not possible",
                ));
            }
        }
    }
    Ok(())
}

fn record_receipt(
    state: &ProjectRoot,
    name: &str,
    revision: &str,
    identity: &str,
    tree_sha256: &str,
) -> Result<()> {
    let receipt = serde_json::to_vec(&Receipt {
        revision: revision.to_owned(),
        modules_identity: identity.to_owned(),
        tree_sha256: tree_sha256.to_owned(),
    })
    .map_err(|_| {
        error(
            "DEPENDENCY_RECEIPT_FAILED",
            "Could not encode dependency commit receipt",
        )
    })?;
    if let Some(previous) = optional_bytes(state, name, 4096)? {
        state.atomic_write(name, &digest(&previous), &receipt)?;
    } else {
        state.create_file(name, &receipt)?;
    }
    Ok(())
}

fn cache_directory(state: &ProjectRoot) -> Result<ProjectRoot> {
    match state.subdirectory("archives") {
        Err(failure) if failure.code == "NOT_FOUND" => state.create_directory("archives"),
        outcome => outcome,
    }
}

fn npm_tool(
    node: &ApprovedFile,
    directory: &ProjectRoot,
    home: &ProjectRoot,
) -> tokio::process::Command {
    let mut command = tool_command(&node.path, directory.path());
    for key in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_DATA_HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "PNPM_HOME",
        "TEMP",
        "TMP",
        "TMPDIR",
    ] {
        command.env(key, home.path());
    }
    command
        .env("CI", "true")
        .env("npm_config_userconfig", home.path().join("empty.npmrc"))
        .env("npm_config_globalconfig", home.path().join("empty.npmrc"))
        .env("npm_config_manage_package_manager_versions", "false")
        .env("npm_config_prefer_workspace_packages", "false")
        .env("npm_config_hoist_workspace_packages", "false")
        .env("npm_config_offline", "true")
        .env("npm_config_update_notifier", "false")
        .env("NO_UPDATE_NOTIFIER", "1")
        .env("npm_config_strict_ssl", "true")
        .env("npm_config_registry", format!("{REGISTRY}/"))
        .env("PUPPETEER_SKIP_DOWNLOAD", "true");
    command
}

async fn check_tool_versions(
    node: &ApprovedFile,
    pnpm: &ApprovedFile,
    tools: &DependencyTools,
    home: &ProjectRoot,
    cancellation: &CancellationToken,
) -> Result<()> {
    home.create_file("empty.npmrc", b"")?;
    let mut node_command = npm_tool(node, home, home);
    node_command.arg("--version");
    let observed_node = run_tool(
        node_command,
        "bound Node",
        Duration::from_secs(15),
        cancellation,
    )
    .await?;
    let mut pnpm_command = npm_tool(node, home, home);
    pnpm_command.arg(&pnpm.path).arg("--version");
    let observed_pnpm = run_tool(
        pnpm_command,
        "bound pnpm",
        Duration::from_secs(15),
        cancellation,
    )
    .await?;
    if observed_node.trim().strip_prefix('v') != Some(tools.node_version.as_str())
        || observed_pnpm.trim() != tools.pnpm_version
    {
        return Err(error(
            "DEPENDENCY_TOOL_VERSION_CHANGED",
            "The bound tools did not report the exact reviewed Node and pnpm versions",
        ));
    }
    Ok(())
}

async fn prepare_archives(
    inputs: &mut Inputs,
    cache: &ProjectRoot,
    tarballs: &ProjectRoot,
    cancellation: &CancellationToken,
) -> Result<()> {
    let client = if inputs.plan.mode == DependencyMode::OfficialRegistry {
        Some(
            reqwest::Client::builder()
                .https_only(true)
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(8))
                .timeout(Duration::from_secs(30))
                .build()
                .map_err(|_| {
                    error(
                        "DEPENDENCY_REGISTRY_UNAVAILABLE",
                        "Could not initialize the fixed HTTPS registry client",
                    )
                })?,
        )
    } else {
        None
    };
    let cached = cache.list("", 2048)?;
    let mut cache_bytes = cached.iter().try_fold(0u64, |sum, entry| {
        entry
            .bytes
            .filter(|bytes| entry.kind == "file" && *bytes <= MAX_ARCHIVE_BYTES)
            .map(|bytes| sum.saturating_add(bytes))
            .ok_or_else(unsafe_cache)
    })?;
    if cache_bytes > MAX_ARCHIVE_CACHE {
        return Err(error(
            "DEPENDENCY_CACHE_FULL",
            "The private reviewed archive cache reached its limit",
        ));
    }
    let mut cached_count = cached.len();
    let mut expanded = 0u64;
    let packages = match &mut inputs.lock {
        Yaml::Hash(lock) => match lock.get_mut(&text("packages")) {
            Some(Yaml::Hash(packages)) => packages,
            _ => return Err(undefined()),
        },
        _ => return Err(undefined()),
    };
    for (position, archive) in inputs.archives.iter().enumerate() {
        check_cancelled(cancellation)?;
        let name = format!("{}.tgz", hex::encode(archive.digest));
        let (bytes, from_cache) = match optional_bytes(cache, &name, MAX_ARCHIVE_BYTES)? {
            Some(bytes) => (bytes, true),
            None => {
                let client = client.as_ref().ok_or_else(|| {
                    error(
                        "DEPENDENCY_OFFLINE_MISS",
                        "A reviewed package archive is missing from the private offline cache",
                    )
                })?;
                (fetch_archive(client, archive, cancellation).await?, false)
            }
        };
        expanded = expanded.saturating_add(validate_archive(archive, &bytes, cancellation)?);
        if expanded > MAX_INSTALL_EXPANDED {
            return Err(archive_limit());
        }
        if !from_cache {
            cache_bytes = cache_bytes.saturating_add(bytes.len() as u64);
            cached_count += 1;
            if cache_bytes > MAX_ARCHIVE_CACHE || cached_count > 2048 {
                return Err(error(
                    "DEPENDENCY_CACHE_FULL",
                    "The private reviewed archive cache reached its limit",
                ));
            }
            cache.create_file(&name, &bytes)?;
        }
        let staging_name = format!("package-{position}.tgz");
        tarballs.create_file(&staging_name, &bytes)?;
        let path = tarballs.path().join(staging_name);
        let local = local_tarball(&path)?;
        if let Some(Yaml::Hash(package)) = packages.get_mut(&text(&archive.lock_key))
            && let Some(Yaml::Hash(resolution)) = package.get_mut(&text("resolution"))
        {
            resolution.insert(text("tarball"), text(&local));
        } else {
            return Err(undefined());
        }
    }
    Ok(())
}

fn unsafe_cache() -> FrameworkError {
    error(
        "DEPENDENCY_CACHE_INVALID",
        "The private archive cache contains an unsafe entry",
    )
}

fn archive_limit() -> FrameworkError {
    error(
        "DEPENDENCY_ARCHIVE_LIMIT",
        "A package archive exceeded the permitted compressed, expanded or entry limit",
    )
}

async fn fetch_archive(
    client: &reqwest::Client,
    archive: &RegistryArchive,
    cancellation: &CancellationToken,
) -> Result<Vec<u8>> {
    let basename = archive.name.rsplit('/').next().ok_or_else(undefined)?;
    let url = format!(
        "{REGISTRY}/{}/-/{}-{}.tgz",
        archive.name, basename, archive.version
    );
    let failed = || {
        error(
            "DEPENDENCY_REGISTRY_UNAVAILABLE",
            "The direct official registry request did not complete; no alternate source was attempted",
        )
    };
    let mut response = tokio::select! {
        biased;
        () = cancellation.cancelled() => return Err(cancelled()),
        response = client.get(url).send() => response.map_err(|_| failed())?,
    };
    if response.status() != reqwest::StatusCode::OK {
        return Err(failed());
    }
    if response
        .content_length()
        .is_some_and(|size| size > MAX_ARCHIVE_BYTES)
    {
        return Err(archive_limit());
    }
    let mut bytes = Vec::new();
    loop {
        let chunk = tokio::select! {
            biased;
            () = cancellation.cancelled() => return Err(cancelled()),
            chunk = response.chunk() => chunk.map_err(|_| failed())?,
        };
        let Some(chunk) = chunk else {
            break;
        };
        if bytes.len().saturating_add(chunk.len()) as u64 > MAX_ARCHIVE_BYTES {
            return Err(archive_limit());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn validate_archive(
    archive: &RegistryArchive,
    bytes: &[u8],
    cancellation: &CancellationToken,
) -> Result<u64> {
    if Sha512::digest(bytes)[..] != archive.digest {
        return Err(error(
            "DEPENDENCY_ARCHIVE_INTEGRITY",
            "Package archive does not match the reviewed lock SHA-512",
        ));
    }
    let unsafe_entry = || {
        error(
            "DEPENDENCY_ARCHIVE_UNSAFE",
            "The package tarball contains unsafe paths, links, special files or invalid metadata",
        )
    };
    let mut tar =
        tar::Archive::new(GzDecoder::new(bytes).take(MAX_ARCHIVE_EXPANDED + 8 * 1024 * 1024));
    let mut seen = BTreeSet::new();
    let mut expanded = 0u64;
    let mut package_manifest = false;
    for (index, entry) in tar
        .entries()
        .map_err(|_| unsafe_entry())?
        .raw(true)
        .enumerate()
    {
        check_cancelled(cancellation)?;
        if index >= 4096 {
            return Err(archive_limit());
        }
        let mut entry = entry.map_err(|_| unsafe_entry())?;
        let kind = entry.header().entry_type();
        let raw_path = entry.path_bytes();
        let path = std::str::from_utf8(&raw_path).map_err(|_| unsafe_entry())?;
        let path = if kind.is_dir() {
            path.trim_end_matches('/')
        } else {
            path
        };
        if path.len() > 384
            || path.split('/').count() > 28
            || !path.is_ascii()
            || !path.split('/').all(crate::project::valid_component)
            || path
                .split('/')
                .any(|part| part.eq_ignore_ascii_case(MODULES))
            || !(path.starts_with("package/") || kind.is_dir() && path == "package")
            || !seen.insert(path.to_ascii_lowercase())
            || !(kind.is_file() || kind.is_dir())
            || kind.is_dir() && entry.size() != 0
        {
            return Err(unsafe_entry());
        }
        expanded = expanded.saturating_add(entry.size());
        if expanded > MAX_ARCHIVE_EXPANDED || entry.size() > crate::project::MAX_FILE_BYTES {
            return Err(archive_limit());
        }
        let final_name = path
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if final_name.ends_with(".node") || final_name == "binding.gyp" {
            return Err(error(
                "DEPENDENCY_NATIVE_UNVERIFIED",
                "This package contains a native addon; build or ABI verification is not supported",
            ));
        }
        if path == "package/package.json" {
            if !kind.is_file() || entry.size() > MAX_MANIFEST_BYTES {
                return Err(unsafe_entry());
            }
            let mut metadata = Vec::new();
            entry
                .read_to_end(&mut metadata)
                .map_err(|_| unsafe_entry())?;
            let metadata: Value = serde_json::from_slice(&metadata).map_err(|_| unsafe_entry())?;
            if metadata["name"].as_str() != Some(&archive.name)
                || metadata["version"].as_str() != Some(&archive.version)
            {
                return Err(unsafe_entry());
            }
            let descriptor = metadata.as_object().ok_or_else(unsafe_entry)?;
            if ["bin", "binary", "bundleDependencies", "bundledDependencies"]
                .iter()
                .any(|key| descriptor.contains_key(*key))
                || metadata["directories"].get("bin").is_some()
            {
                return Err(error(
                    "DEPENDENCY_PACKAGE_UNSUPPORTED",
                    "Package executables, binary download metadata and bundled dependencies require separate review",
                ));
            }
            package_manifest = true;
        } else {
            io::copy(&mut entry, &mut io::sink()).map_err(|_| unsafe_entry())?;
        }
    }
    let mut remaining = tar.into_inner();
    let mut trailing = [0u8; 4096];
    loop {
        check_cancelled(cancellation)?;
        let count = remaining.read(&mut trailing).map_err(|_| unsafe_entry())?;
        if count == 0 {
            break;
        }
        if trailing[..count].iter().any(|byte| *byte != 0) {
            return Err(unsafe_entry());
        }
    }
    if remaining.limit() == 0 {
        return Err(archive_limit());
    }
    if !package_manifest || !remaining.into_inner().get_ref().is_empty() {
        return Err(unsafe_entry());
    }
    Ok(expanded)
}

fn local_tarball(path: &Path) -> Result<String> {
    let path = path.to_str().ok_or_else(unsafe_cache)?;
    let path = path
        .strip_prefix(r"\\?\")
        .unwrap_or(path)
        .replace('\\', "/");
    if path
        .chars()
        .any(|value| value.is_control() || "#?%".contains(value))
    {
        return Err(unsafe_cache());
    }
    Ok(format!("file:{path}"))
}

fn write_staged_project(staged: &ProjectRoot, inputs: &Inputs) -> Result<()> {
    let mut parents = BTreeSet::new();
    for (name, value) in &inputs.manifests {
        if name != "." {
            let mut parent = String::new();
            for part in name.split('/') {
                if !parent.is_empty() {
                    parent.push('/');
                }
                parent.push_str(part);
                if parents.insert(parent.clone()) {
                    staged.create_directory(&parent)?;
                }
            }
        }
        staged.create_file(&relative(name, PACKAGE_FILE), value.to_string().as_bytes())?;
    }
    if inputs.plan.scope == DependencyScope::Workspace {
        let mut map = YamlMap::new();
        map.insert(
            text("packages"),
            Yaml::Array(
                inputs
                    .manifests
                    .keys()
                    .filter(|name| name.as_str() != ".")
                    .map(|name| text(name))
                    .collect(),
            ),
        );
        staged.create_file(WORKSPACE_FILE, yaml_bytes(&Yaml::Hash(map))?.as_bytes())?;
    }
    staged.create_file(LOCK_FILE, yaml_bytes(&inputs.lock)?.as_bytes())?;
    Ok(())
}

fn yaml_bytes(value: &Yaml) -> Result<String> {
    let mut output = String::new();
    YamlEmitter::new(&mut output)
        .dump(value)
        .map_err(|_| undefined())?;
    output.push('\n');
    Ok(output)
}

async fn run_frozen(
    staged: &ProjectRoot,
    home: &ProjectRoot,
    store: &Path,
    node: &ApprovedFile,
    pnpm: &ApprovedFile,
    scope: DependencyScope,
    cancellation: &CancellationToken,
) -> Result<()> {
    let mut command = npm_tool(node, staged, home);
    command
        .arg(&pnpm.path)
        .arg("install")
        .args([
            "--frozen-lockfile",
            "--offline",
            "--ignore-scripts",
            "--ignore-pnpmfile",
            "--node-linker=hoisted",
            "--package-import-method=copy",
            "--link-workspace-packages=false",
            "--verify-store-integrity=true",
            "--engine-strict=true",
            "--reporter=append-only",
            "--store-dir",
        ])
        .arg(store);
    if scope != DependencyScope::Workspace {
        command.arg("--ignore-workspace");
    }
    run_tool(
        command,
        "frozen pnpm dependency installation",
        Duration::from_secs(120),
        cancellation,
    )
    .await?;
    Ok(())
}

fn modules_digest(root: &ProjectRoot, cancellation: &CancellationToken) -> Result<String> {
    let mut pending = vec![(ProjectRoot::open(root.path())?, ".".to_owned(), 0usize)];
    let mut visited = 0usize;
    let mut total = 0u64;
    let mut hasher = Sha256::new();
    while let Some((directory, parent, depth)) = pending.pop() {
        check_cancelled(cancellation)?;
        for entry in directory.list("", 4096)? {
            visited += 1;
            total = total.saturating_add(entry.bytes.unwrap_or(0));
            if depth > 30 || visited > MAX_OUTPUT_ENTRIES || total > MAX_INSTALL_EXPANDED * 2 {
                return Err(archive_limit());
            }
            let path = relative(&parent, &entry.name);
            hasher.update((path.len() as u64).to_be_bytes());
            hasher.update(path.as_bytes());
            match entry.kind.as_str() {
                "directory" => {
                    hasher.update(b"d");
                    pending.push((directory.subdirectory(&entry.name)?, path, depth + 1));
                }
                "file" => {
                    hasher.update(b"f");
                    let bytes =
                        directory.read_bytes(&entry.name, crate::project::MAX_FILE_BYTES)?;
                    if entry.bytes != Some(bytes.len() as u64) {
                        return Err(existing_modules());
                    }
                    hasher.update(Sha256::digest(bytes));
                }
                _ => {
                    return Err(error(
                        "DEPENDENCY_OUTPUT_UNSAFE",
                        "The staged dependency output contains an indirect or unsupported path",
                    ));
                }
            }
        }
    }
    if visited == 0 {
        return Err(error(
            "DEPENDENCY_OUTPUT_EMPTY",
            "pnpm did not materialize an installation",
        ));
    }
    Ok(hex::encode(hasher.finalize()))
}

fn remove_staging_metadata(modules: &ProjectRoot) -> Result<()> {
    modules.ensure_current()?;
    let virtual_store = modules.subdirectory(".pnpm")?;
    let entries = virtual_store.list("", 8)?;
    if entries.len() != 1 || entries[0].name != "lock.yaml" || entries[0].kind != "file" {
        return Err(error(
            "DEPENDENCY_OUTPUT_UNSAFE",
            "The verified hoisted layout contains unexpected virtual-store files",
        ));
    }
    std::fs::remove_file(virtual_store.path().join("lock.yaml"))?;
    drop(virtual_store);
    std::fs::remove_dir(modules.path().join(".pnpm"))?;
    for name in [".modules.yaml", ".pnpm-workspace-state-v1.json"] {
        match modules.hold_file(name) {
            Ok(file) => {
                drop(file);
                std::fs::remove_file(modules.path().join(name))?;
            }
            Err(failure) if failure.code == "NOT_FOUND" => {}
            Err(failure) => return Err(failure),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
