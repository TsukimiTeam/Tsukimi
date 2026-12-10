use crate::{
    FrameworkProvider, GitExecutable, InspectReport, ProjectRoot, Result,
    git::{cancelled, inspect_git},
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

pub async fn inspect_project(
    project: &ProjectRoot,
    git: &GitExecutable,
    cancellation: CancellationToken,
) -> Result<InspectReport> {
    if cancellation.is_cancelled() {
        return Err(cancelled());
    }
    let mut issues = Vec::new();
    let package = match project.read("package.json", 1024 * 1024) {
        Ok(file) => match serde_json::from_str::<Value>(&file.content) {
            Ok(value) if value.is_object() => value,
            _ => {
                issues.push("PACKAGE_METADATA_INVALID".into());
                Value::Null
            }
        },
        Err(error) => {
            issues.push(format!("PACKAGE_METADATA_{}", error.code));
            Value::Null
        }
    };
    let package_name = package.get("name").and_then(bounded_value);
    let package_version = package.get("version").and_then(bounded_value);
    let entry = exists_file(project, "app.js", &mut issues);
    let provider = match (package_name.as_deref(), entry) {
        (Some("trss-yunzai"), true) => Some(FrameworkProvider::Trss),
        (Some("miao-yunzai"), true) => Some(FrameworkProvider::Miao),
        _ => None,
    };
    let git = match inspect_git(project, git, &cancellation).await {
        Ok(state) => Some(state),
        Err(error) if error.code == "CANCELLED" => return Err(error),
        Err(error) => {
            issues.push(format!("GIT_STATUS_UNAVAILABLE:{}", error.code));
            None
        }
    };
    let engines = json!({
        "node": package.pointer("/engines/node").and_then(bounded_value),
        "pnpm": package.pointer("/engines/pnpm").and_then(bounded_value),
        "packageManager": package.get("packageManager").and_then(bounded_value)
    });
    let lockfiles = [
        "pnpm-lock.yaml",
        "package-lock.json",
        "npm-shrinkwrap.json",
        "yarn.lock",
        "bun.lock",
        "bun.lockb",
    ]
    .into_iter()
    .filter(|name| exists_file(project, name, &mut issues))
    .map(str::to_owned)
    .collect();
    let plugins = safe_list(project, "plugins", "PLUGIN_LIST_UNAVAILABLE", &mut issues)
        .into_iter()
        .filter_map(|entry| {
            (entry.kind == "directory" || (entry.kind == "file" && entry.name.ends_with(".js")))
                .then_some(entry.name)
        })
        .collect::<Vec<_>>();
    if provider == Some(FrameworkProvider::Miao)
        && !plugins.iter().any(|plugin| plugin == "miao-plugin")
    {
        issues.push("REQUIRED_MIAO_PLUGIN_NOT_FOUND".into());
    }
    let configuration_files = ["config/config", "config/default_config"]
        .into_iter()
        .flat_map(|directory| {
            safe_list(project, directory, "CONFIG_LIST_UNAVAILABLE", &mut issues)
                .into_iter()
                .filter_map(move |entry| {
                    (entry.kind == "file").then(|| format!("{directory}/{}", entry.name))
                })
        })
        .collect::<Vec<_>>();
    let data_directories = ["data", "logs", "log", "temp", "resources"]
        .into_iter()
        .filter(|directory| match project.subdirectory(directory) {
            Ok(_) => true,
            Err(error) if error.code == "NOT_FOUND" => false,
            Err(error) => {
                issues.push(format!(
                    "DATA_DIRECTORY_UNAVAILABLE:{directory}:{}",
                    error.code
                ));
                false
            }
        })
        .map(str::to_owned)
        .collect();
    let sqlite_present = exists_file(project, "data/db/data.db", &mut issues);
    let database = json!({
        "redisConfig": configuration_files.iter().find(|name| name.ends_with("/redis.yaml")),
        "sqliteDataPresent": sqlite_present,
        "connectionState": "not_probed"
    });
    let browser = json!({
        "puppeteerVersionRange": package.pointer("/dependencies/puppeteer").and_then(bounded_value),
        "puppeteerCoreVersionRange": package.pointer("/dependencies/puppeteer-core").and_then(bounded_value),
        "state": "not_probed"
    });
    let bridge_present = exists_file(project, "plugins/tsukimi-bridge/index.js", &mut issues);
    let bridge = json!({"state": if bridge_present { "file_present_unverified" } else { "not_detected" }, "sessionVerified": false});
    let external_processes = json!({"state":"not_probed", "attachSupported":false});
    if cancellation.is_cancelled() {
        return Err(cancelled());
    }
    project.ensure_current()?;
    Ok(InspectReport {
        project_path: project.path().to_owned(),
        identity: project.identity().to_owned(),
        provider,
        package_name,
        package_version,
        engines,
        git,
        lockfiles,
        plugins,
        configuration_files,
        data_directories,
        database,
        browser,
        bridge,
        external_processes,
        issues,
    })
}

fn bounded_value(input: &Value) -> Option<String> {
    input
        .as_str()
        .filter(|text| !text.is_empty() && text.len() <= 256 && !text.chars().any(char::is_control))
        .map(str::to_owned)
}

fn exists_file(project: &ProjectRoot, path: &str, issues: &mut Vec<String>) -> bool {
    match project.hold_file(path) {
        Ok(_) => true,
        Err(error) if error.code == "NOT_FOUND" => false,
        Err(error) => {
            issues.push(format!("METADATA_FILE_UNAVAILABLE:{path}:{}", error.code));
            false
        }
    }
}

fn safe_list(
    project: &ProjectRoot,
    path: &str,
    label: &str,
    issues: &mut Vec<String>,
) -> Vec<crate::FileEntry> {
    match project.list(path, 2048) {
        Ok(entries) => entries,
        Err(error) if error.code == "NOT_FOUND" => Vec::new(),
        Err(error) => {
            issues.push(format!("{label}:{path}:{}", error.code));
            Vec::new()
        }
    }
}
