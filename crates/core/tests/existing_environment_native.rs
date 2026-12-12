#![cfg(windows)]

use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path, time::Duration};
use tsukimi_core::Engine;

async fn call(engine: &Engine, method: &str, route: &str, body: Value) -> Value {
    let key = format!("existing-{}", rand::random::<u64>());
    engine
        .call(
            method,
            &format!("/api/v1/{route}"),
            "",
            body,
            "local",
            (method != "GET").then_some(key.as_str()),
        )
        .await
        .unwrap()
}

async fn task(engine: &Engine, route: &str, body: Value) -> Value {
    let accepted = call(engine, "POST", route, body).await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        let task = call(
            engine,
            "GET",
            &format!("tasks/{}", accepted["taskId"].as_str().unwrap()),
            Value::Null,
        )
        .await;
        if matches!(
            task["state"].as_str(),
            Some("succeeded" | "failed" | "cancelled" | "interrupted")
        ) {
            return task;
        }
        assert!(tokio::time::Instant::now() < deadline, "{task}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

fn contents(root: &Path) -> BTreeMap<std::path::PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, files: &mut BTreeMap<std::path::PathBuf, Vec<u8>>) {
        for item in std::fs::read_dir(dir).unwrap() {
            let path = item.unwrap().path();
            if path.is_dir() {
                walk(root, &path, files);
            } else {
                files.insert(
                    path.strip_prefix(root).unwrap().to_owned(),
                    std::fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(root, root, &mut files);
    files
}

#[tokio::test]
#[ignore = "Executes explicitly selected TSUKIMI_RUNTIME_NODE and TSUKIMI_RUNTIME_GIT in an isolated launcher fixture"]
async fn existing_git_node_import_start_stop_without_managed_installation() {
    let node = std::env::var("TSUKIMI_RUNTIME_NODE").unwrap();
    let git = std::env::var("TSUKIMI_RUNTIME_GIT").unwrap();
    let temporary = tempfile::Builder::new()
        .prefix("月见 existing launcher ")
        .tempdir()
        .unwrap();
    let project = temporary.path().join("已有 项目");
    std::fs::create_dir(&project).unwrap();
    std::fs::create_dir(project.join("plugins")).unwrap();
    assert!(
        std::process::Command::new(&git)
            .args(["init", "--quiet"])
            .arg(&project)
            .status()
            .unwrap()
            .success()
    );
    std::fs::write(
        project.join("package.json"),
        r#"{"name":"trss-yunzai","version":"0.0.0","private":true}"#,
    )
    .unwrap();
    // A launcher fixture, not a claim of a complete upstream bot login/health test.
    std::fs::write(project.join("app.js"), r#"const {spawnSync}=require('node:child_process');
const git=spawnSync('git',['--version'],{encoding:'utf8'});
const shell=spawnSync('cmd.exe',['/d','/c','echo TSUKIMI_CMD_OK'],{encoding:'utf8'});
console.log('WINDOWS_SHELL_READY',shell.status===0 && shell.stdout.trim()==='TSUKIMI_CMD_OK' && require('node:path').isAbsolute(process.env.COMSPEC));
console.log('EXISTING_ENV_READY',git.status===0,process.env.PATH.includes(require('node:path').dirname(process.execPath)));
setInterval(()=>{},1000);"#).unwrap();
    for arguments in [
        vec!["add", "package.json", "app.js"],
        vec!["commit", "--quiet", "-m", "launcher fixture"],
    ] {
        assert!(
            std::process::Command::new(&git)
                .current_dir(&project)
                .args([
                    "-c",
                    "core.hooksPath=.no-hooks",
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "user.name=Launcher Test",
                    "-c",
                    "user.email=launcher@example.invalid"
                ])
                .args(arguments)
                .status()
                .unwrap()
                .success()
        );
    }
    let original = contents(&project);
    let owner = tsukimi_local::LocalOwner::acquire(&temporary.path().join("private")).unwrap();
    let engine = Engine::open(owner.root()).await.unwrap();
    let mut ids = BTreeMap::new();
    for (provider, executable) in [("git", &git), ("node", &node)] {
        let registered = task(&engine, "runtimes/register", json!({"provider":provider,"ownership":"system","executablePath":executable,"confirmed":true})).await;
        assert_eq!(registered["state"], "succeeded", "{registered}");
        ids.insert(
            provider,
            registered["result"]["runtimeId"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let request = json!({"projectPath":project,"name":"Existing launcher fixture","gitRuntimeId":ids["git"],"executionMode":"normal","confirmed":true});
    for route in ["instances/inspect", "instances/import"] {
        assert_eq!(
            engine
                .call(
                    "POST",
                    &format!("/api/v1/{route}"),
                    "",
                    request.clone(),
                    "admin",
                    Some(route)
                )
                .await
                .unwrap_err()
                .code,
            "LOCAL_AUTHORIZATION_REQUIRED"
        );
    }
    let mut wrong = request.clone();
    wrong["gitRuntimeId"] = json!(ids["node"]);
    let rejected = task(&engine, "instances/inspect", wrong).await;
    assert_eq!(
        rejected["error"]["code"], "RUNTIME_BINDING_REQUIRED",
        "{rejected}"
    );
    let inspected = task(&engine, "instances/inspect", request.clone()).await;
    assert_eq!(inspected["state"], "succeeded", "{inspected}");
    assert!(
        inspected["result"]["inspection"]["git"].is_object(),
        "{inspected}"
    );
    let imported = task(&engine, "instances/import", request).await;
    assert_eq!(imported["state"], "succeeded", "{imported}");
    let id = imported["result"]["instanceId"].as_str().unwrap();
    let base = format!("instances/{id}");
    call(&engine, "PUT", &format!("{base}/bindings"), json!({"bindings":[{"provider":"git","runtimeId":ids["git"]},{"provider":"node","runtimeId":ids["node"]}]})).await;
    let scan = task(
        &engine,
        &format!("{base}/plugins/scan"),
        json!({"confirmed":true}),
    )
    .await;
    assert_eq!(scan["state"], "succeeded", "{scan}");
    assert!(scan["result"]["items"].is_array());
    // External runtimes must not silently enter the reviewed managed-default path.
    let default = task(&engine, &format!("{base}/start"), json!({"confirmed":true})).await;
    assert_eq!(
        default["error"]["code"], "FRAMEWORK_MANAGED_BINDINGS_REQUIRED",
        "{default}"
    );
    let mut config = call(
        &engine,
        "GET",
        &format!("{base}/configuration"),
        Value::Null,
    )
    .await;
    config["entrypoint"] = json!("app.js");
    config["inheritEnvironment"] = json!(true);
    call(
        &engine,
        "PUT",
        &format!("{base}/configuration"),
        json!({"configuration":config,"confirmed":true}),
    )
    .await;
    assert_eq!(
        engine
            .call(
                "POST",
                &format!("/api/v1/{base}/start"),
                "",
                json!({"confirmed":true}),
                "admin",
                Some("remote-start")
            )
            .await
            .unwrap_err()
            .code,
        "LOCAL_AUTHORIZATION_REQUIRED"
    );
    let started = task(&engine, &format!("{base}/start"), json!({"confirmed":true})).await;
    assert_eq!(started["state"], "succeeded", "{started}");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let logs = call(&engine, "GET", &format!("{base}/logs"), Value::Null).await;
        if logs.to_string().contains("EXISTING_ENV_READY true true")
            && logs.to_string().contains("WINDOWS_SHELL_READY true")
        {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "{logs}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let leased: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM runtime_leases WHERE runtime_id=?")
        .bind(&ids["node"])
        .fetch_one(engine.pool())
        .await
        .unwrap();
    assert_eq!(leased, 1);
    let managed: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM runtime_inventory WHERE ownership='managed'")
            .fetch_one(engine.pool())
            .await
            .unwrap();
    assert_eq!(managed, 0);
    let stopped = task(&engine, &format!("{base}/stop"), json!({"confirmed":true})).await;
    assert_eq!(stopped["state"], "succeeded", "{stopped}");
    assert_eq!(
        contents(&project),
        original,
        "Import and launch must not rewrite the project"
    );
    sqlx::query("UPDATE runtime_inventory SET version='changed-version-fixture' WHERE id=?")
        .bind(&ids["node"])
        .execute(engine.pool())
        .await
        .unwrap();
    let changed = task(&engine, &format!("{base}/start"), json!({"confirmed":true})).await;
    assert_eq!(changed["error"]["code"], "RUNTIME_NOT_HEALTHY", "{changed}");
    sqlx::query("UPDATE runtime_inventory SET health=NULL WHERE id=?")
        .bind(&ids["node"])
        .execute(engine.pool())
        .await
        .unwrap();
    let unhealthy = task(&engine, &format!("{base}/start"), json!({"confirmed":true})).await;
    assert_eq!(
        unhealthy["error"]["code"], "RUNTIME_NOT_HEALTHY",
        "{unhealthy}"
    );
    engine.shutdown().await.unwrap();
    println!(
        "PASS: real external Git + Node; read-only import; explicit entrypoint; inherited PATH; logs; lease; stop; no managed installations; local authorization retained"
    );
}
