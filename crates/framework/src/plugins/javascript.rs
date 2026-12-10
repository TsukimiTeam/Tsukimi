use super::*;

const MARKER: &str = ".tsukimi-javascript.json";
pub const MAX_JAVASCRIPT_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScriptSource {
    pub plugin_id: String,
    pub filename: String,
    pub url: String,
    pub commit: Option<String>,
    pub sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ScriptReview {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    commit: Option<String>,
    identity: String,
    sha256: String,
    dirty: bool,
    tree: String,
    state: PluginState,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScriptPlan {
    pub operation_id: String,
    pub framework: FrameworkProvider,
    pub source: ScriptSource,
    pub action: PluginAction,
    pub snapshot_id: Option<String>,
    pub target: String,
    pub warnings: Vec<String>,
    project_identity: String,
    plugins_identity: String,
    previous: Option<ScriptReview>,
    restore: Option<ScriptReview>,
    staged: Option<ScriptReview>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScriptReceipt {
    pub operation_id: String,
    pub plugin_id: String,
    pub action: PluginAction,
    pub state: PluginState,
    pub sha256: String,
    pub commit: Option<String>,
    pub path: String,
    pub snapshot_id: Option<String>,
    pub scripts_executed: bool,
    pub data_retained: bool,
}

pub fn validate_javascript(bytes: &[u8]) -> Result<&str> {
    if bytes.is_empty() || bytes.len() > MAX_JAVASCRIPT_BYTES || bytes.contains(&0) {
        return Err(FrameworkError::new(
            "JAVASCRIPT_CONTENT_INVALID",
            "JavaScript must be nonempty UTF-8 within 256 KiB",
        ));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| {
        FrameworkError::new("JAVASCRIPT_CONTENT_INVALID", "JavaScript is not UTF-8")
    })?;
    let beginning = text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .to_ascii_lowercase();
    if beginning.starts_with('<')
        || beginning.starts_with("{\"error\"")
        || (!text.contains("export")
            && !text.contains("module.exports")
            && !text.contains("exports."))
    {
        return Err(FrameworkError::new(
            "JAVASCRIPT_CONTENT_INVALID",
            "Response is not an identifiable JavaScript module; no code was executed",
        ));
    }
    Ok(text)
}

impl ScriptPlan {
    fn load_review(&self) -> Option<&ScriptReview> {
        match self.action {
            PluginAction::Install | PluginAction::Update => self.staged.as_ref(),
            PluginAction::Enable => self.previous.as_ref(),
            PluginAction::Rollback => self.restore.as_ref(),
            _ => None,
        }
    }
    pub fn load_url(&self) -> Option<&str> {
        self.load_review()?.url.as_deref()
    }
    pub fn load_hash(&self) -> Option<&str> {
        self.load_review().map(|r| r.sha256.as_str())
    }
    pub fn load_commit(&self) -> Option<&str> {
        self.load_review()?.commit.as_deref()
    }
}

fn active(id: &str) -> String {
    format!("plugins/tsukimi-js-{}", &id[..12])
}
fn disabled(id: &str) -> String {
    format!("{STORE}/disabled/js-{id}")
}
fn path(id: &str, state: PluginState) -> String {
    if state == PluginState::Disabled {
        disabled(id)
    } else {
        active(id)
    }
}

fn review(
    project: &ProjectRoot,
    relative: &str,
    source: &ScriptSource,
    state: PluginState,
) -> Result<Option<ScriptReview>> {
    let Some(directory) = open_directory(project, relative)? else {
        return Ok(None);
    };
    let marker: ScriptSource = required_record(&directory, MARKER)?;
    if marker.plugin_id != source.plugin_id
        || marker.filename != source.filename
        || !valid_hex(&marker.sha256, 64)
    {
        return Err(changed());
    }
    let current = directory.read_bytes(&marker.filename, MAX_JAVASCRIPT_BYTES as u64)?;
    let sha256 = hex::encode(Sha256::digest(&current));
    let dirty = sha256 != marker.sha256
        || directory
            .list("", 1024)?
            .iter()
            .any(|entry| ![MARKER, &marker.filename].contains(&entry.name.as_str()));
    Ok(Some(ScriptReview {
        url: Some(marker.url),
        commit: marker.commit,
        identity: directory.identity().into(),
        sha256,
        dirty,
        tree: scan_worktree(&directory, &CancellationToken::new())?,
        state,
    }))
}

pub fn inspect(project: &ProjectRoot, source: &ScriptSource) -> Result<Value> {
    if !valid_hex(&source.plugin_id, 64) || !valid_component(&source.filename) {
        return Err(changed());
    }
    for state in [PluginState::Enabled, PluginState::Disabled] {
        let relative = path(&source.plugin_id, state);
        if let Some(current) = review(project, &relative, source, state)? {
            return Ok(
                serde_json::json!({"state":state,"path":format!("{relative}/{}",source.filename),"sha256":current.sha256,"dirty":current.dirty,"runtimeState":"unknown"}),
            );
        }
    }
    Ok(
        serde_json::json!({"state":"uninstalled","path":null,"sha256":null,"dirty":null,"runtimeState":"unknown"}),
    )
}

pub async fn check_staged_syntax(
    project: &ProjectRoot,
    plan: &ScriptPlan,
    node: &std::path::Path,
    cancel: &CancellationToken,
) -> Result<()> {
    if plan.staged.is_none() {
        return Ok(());
    }
    let stage =
        project.subdirectory(&format!("{STORE}/operations/{}/staged", plan.operation_id))?;
    let _source = stage.hold_digest(&plan.source.filename, &plan.source.sha256)?;
    let node = crate::git::ApprovedFile::open(node.to_path_buf())?;
    let mut command = crate::git::tool_command(&node.path, stage.path());
    command
        .args(["--check", "--"])
        .arg(stage.path().join(&plan.source.filename));
    crate::git::run_tool(command,"Node",std::time::Duration::from_secs(15),cancel).await.map_err(|error|if cancel.is_cancelled(){error}else{FrameworkError::new("JAVASCRIPT_SYNTAX_INVALID","The bound Node executable rejected JS syntax; the source remains outside the loader")})?;
    Ok(())
}

pub fn plan(
    project: &ProjectRoot,
    framework: FrameworkProvider,
    source: ScriptSource,
    action: PluginAction,
    snapshot_id: Option<String>,
    bytes: Option<&[u8]>,
) -> Result<ScriptPlan> {
    let _pins = hold_framework_pins(project, framework)?;
    if !mutation_available()
        || !valid_hex(&source.plugin_id, 64)
        || !valid_component(&source.filename)
        || !source.filename.to_ascii_lowercase().ends_with(".js")
        || !valid_hex(&source.sha256, 64)
        || (action == PluginAction::Rollback) != snapshot_id.is_some()
        || snapshot_id
            .as_deref()
            .is_some_and(|value| !valid_hex(value, 32))
    {
        return Err(changed());
    }
    let enabled = review(
        project,
        &active(&source.plugin_id),
        &source,
        PluginState::Enabled,
    )?;
    let disabled = review(
        project,
        &disabled(&source.plugin_id),
        &source,
        PluginState::Disabled,
    )?;
    if enabled.is_some() && disabled.is_some() {
        return Err(occupied());
    }
    let previous = enabled.or(disabled);
    let restore = snapshot_id
        .as_deref()
        .map(|id| {
            review(project, &retained_path(id), &source, PluginState::Retained)?
                .ok_or_else(not_installed)
        })
        .transpose()?;
    match action {
        PluginAction::Install if previous.is_some() => return Err(occupied()),
        PluginAction::Update | PluginAction::Rollback
            if previous.as_ref().is_none_or(|entry| entry.dirty) =>
        {
            return Err(FrameworkError::new(
                "PLUGIN_DIRTY",
                "Missing or locally changed JavaScript will not be replaced",
            ));
        }
        PluginAction::Enable
            if previous
                .as_ref()
                .is_none_or(|entry| entry.state != PluginState::Disabled) =>
        {
            return Err(not_installed());
        }
        PluginAction::Disable
            if previous
                .as_ref()
                .is_none_or(|entry| entry.state != PluginState::Enabled) =>
        {
            return Err(not_installed());
        }
        PluginAction::Uninstall if previous.is_none() => return Err(not_installed()),
        _ => {}
    }
    if restore.as_ref().is_some_and(|entry| entry.dirty) {
        return Err(changed());
    }
    let operation_id = operation_id()?;
    let store = ensure_store(project)?;
    let operation = store.create_directory(&format!("operations/{operation_id}"))?;
    let staged = if matches!(action, PluginAction::Install | PluginAction::Update) {
        let bytes = bytes.ok_or_else(changed)?;
        validate_javascript(bytes)?;
        if hex::encode(Sha256::digest(bytes)) != source.sha256 {
            return Err(source_mismatch());
        }
        let stage = operation.create_directory("staged")?;
        stage.create_file(&source.filename, bytes)?;
        write_record(&stage, MARKER, &source)?;
        review(
            project,
            &format!("{STORE}/operations/{operation_id}/staged"),
            &source,
            PluginState::Retained,
        )?
    } else {
        None
    };
    let state = match action {
        PluginAction::Disable => PluginState::Disabled,
        PluginAction::Uninstall => PluginState::Uninstalled,
        PluginAction::Rollback | PluginAction::Update => previous
            .as_ref()
            .map_or(PluginState::Enabled, |entry| entry.state),
        _ => PluginState::Enabled,
    };
    let target = if state == PluginState::Uninstalled {
        retained_path(&operation_id)
    } else {
        path(&source.plugin_id, state)
    };
    let plan = ScriptPlan { operation_id, framework, source, action, snapshot_id, target,
        warnings: vec!["Third-party JavaScript runs with the framework user's permissions, not in a sandbox".into(), "Requires a stopped instance and restart; dependencies are not inferred or executed".into(), "Previous files and all identifiable data remain outside the loader on uninstall and replacement".into()],
        project_identity: project.identity().into(), plugins_identity: project.subdirectory("plugins")?.identity().into(), previous, restore, staged };
    write_record(&operation, "script-plan.json", &plan)?;
    Ok(plan)
}

fn move_script(
    project: &ProjectRoot,
    from: &str,
    to: &str,
    source: &ScriptSource,
    expected: &ScriptReview,
) -> Result<()> {
    if let Some(current) = review(project, to, source, expected.state)? {
        return if current == *expected {
            Ok(())
        } else {
            Err(occupied())
        };
    }
    if review(project, from, source, expected.state)?.as_ref() != Some(expected) {
        return Err(changed());
    }
    project.move_directory(from, &expected.identity, project, to)
}

pub fn apply(
    project: &ProjectRoot,
    plan: &ScriptPlan,
    cancellation: &CancellationToken,
) -> Result<ScriptReceipt> {
    check_cancellation(cancellation)?;
    if project.identity() != plan.project_identity
        || project.subdirectory("plugins")?.identity() != plan.plugins_identity
    {
        return Err(changed());
    }
    let _pins = hold_framework_pins(project, plan.framework)?;
    let operation = project.subdirectory(&format!("{STORE}/operations/{}", plan.operation_id))?;
    if serde_json::to_vec(&required_record::<ScriptPlan>(
        &operation,
        "script-plan.json",
    )?)
    .map_err(record_error)?
        != serde_json::to_vec(plan).map_err(record_error)?
    {
        return Err(changed());
    }
    if let Some(receipt) = read_record::<ScriptReceipt>(&operation, "script-receipt.json")? {
        return Ok(receipt);
    }
    let original = plan
        .previous
        .as_ref()
        .map(|previous| path(&plan.source.plugin_id, previous.state));
    let incoming = match plan.action {
        PluginAction::Install | PluginAction::Update => {
            format!("{STORE}/operations/{}/staged", plan.operation_id)
        }
        PluginAction::Rollback => retained_path(plan.snapshot_id.as_deref().ok_or_else(changed)?),
        _ => original.clone().ok_or_else(changed)?,
    };
    let expected = plan
        .staged
        .as_ref()
        .or(plan.restore.as_ref())
        .or(plan.previous.as_ref())
        .ok_or_else(changed)?;
    let archived =
        matches!(plan.action, PluginAction::Update | PluginAction::Rollback) && original.is_some();
    let archive = retained_path(&plan.operation_id);
    if archived {
        move_script(
            project,
            original.as_deref().ok_or_else(changed)?,
            &archive,
            &plan.source,
            plan.previous.as_ref().ok_or_else(changed)?,
        )?;
    }
    if let Err(mut error) = move_script(project, &incoming, &plan.target, &plan.source, expected) {
        if archived {
            if let (Some(original), Some(previous)) = (&original, &plan.previous)
                && move_script(project, &archive, original, &plan.source, previous).is_ok()
            {
                error
                    .message
                    .push_str("; previous JavaScript and data were restored");
            } else {
                error
                    .message
                    .push_str("; previous JavaScript and data are retained in the checkpoint");
            }
        }
        return Err(error);
    }
    let state = match plan.action {
        PluginAction::Disable => PluginState::Disabled,
        PluginAction::Uninstall => PluginState::Uninstalled,
        _ if plan.target.starts_with("plugins/") => PluginState::Enabled,
        _ => PluginState::Disabled,
    };
    let installed_source: ScriptSource =
        required_record(&project.subdirectory(&plan.target)?, MARKER)?;
    let receipt = ScriptReceipt {
        operation_id: plan.operation_id.clone(),
        plugin_id: plan.source.plugin_id.clone(),
        action: plan.action,
        state,
        sha256: expected.sha256.clone(),
        commit: installed_source.commit,
        path: format!("{}/{}", plan.target, plan.source.filename),
        snapshot_id: (archived || plan.action == PluginAction::Uninstall)
            .then(|| plan.operation_id.clone()),
        scripts_executed: false,
        data_retained: true,
    };
    write_record(&operation, "script-receipt.json", &receipt)?;
    Ok(receipt)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_error_pages_binary_empty_and_large_sources_without_execution() {
        for bytes in [
            b"".as_slice(),
            b"<!doctype html>login",
            b"<html>not found",
            b"module.exports = 1\0",
            b"{\"error\":\"missing\"}",
        ] {
            assert!(validate_javascript(bytes).is_err());
        }
        assert!(validate_javascript(&vec![b' '; MAX_JAVASCRIPT_BYTES + 1]).is_err());
        assert!(validate_javascript("\u{feff}export class 月 {}".as_bytes()).is_ok());
    }
}
