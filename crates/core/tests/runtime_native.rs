#![cfg(windows)]

use std::{
    fs::File,
    io::Read,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tsukimi_core::Engine;
use tsukimi_local::LocalOwner;

fn file_digest(path: &Path) -> String {
    let mut file = File::open(path).unwrap();
    let mut digest = Sha256::new();
    let mut buffer = [0_u8; 65536];
    loop {
        let count = file.read(&mut buffer).unwrap();
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    format!("{:x}", digest.finalize())
}

async fn terminal_task(engine: &Engine, accepted: &Value) -> Value {
    let route = format!("/api/v1/tasks/{}", accepted["taskId"].as_str().unwrap());
    let deadline = tokio::time::Instant::now() + Duration::from_secs(45);
    loop {
        let task = engine
            .call("GET", &route, "", Value::Null, "local", None)
            .await
            .unwrap();
        if matches!(
            task["state"].as_str(),
            Some("succeeded" | "failed" | "cancelled" | "interrupted")
        ) {
            return task;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "Native runtime task exceeded its deadline: {task}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn task_count(engine: &Engine) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM tasks")
        .fetch_one(engine.pool())
        .await
        .unwrap()
}

async fn admin_denied(engine: &Engine, route: &str, body: Value, key: &str) {
    let previous = task_count(engine).await;
    let error = engine
        .call("POST", route, "", body, "admin", Some(key))
        .await
        .unwrap_err();
    assert_eq!(error.code, "LOCAL_AUTHORIZATION_REQUIRED");
    assert_eq!(error.status, 403);
    assert_eq!(task_count(engine).await, previous);
}

fn wait_database_handles_released(root: &Path) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let state = root.join("私有 管理目录").join("state");
        let locked = std::fs::read_dir(state).unwrap().find_map(|entry| {
            let path = entry.unwrap().path();
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&path)
                .err()
                .map(|error| (path, error))
        });
        let Some((path, error)) = locked else {
            break;
        };
        assert!(
            std::time::Instant::now() < deadline,
            "Database handle remained open after shutdown: {}: {error}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
#[ignore = "Requires explicitly selected TSUKIMI_RUNTIME_NODE and authorized native Node execution"]
fn real_external_node_registration_permissions_and_non_destructive_removal() {
    let node = PathBuf::from(
        std::env::var_os("TSUKIMI_RUNTIME_NODE")
            .expect("Set TSUKIMI_RUNTIME_NODE to the explicitly selected existing node.exe"),
    );
    assert!(node.is_absolute());
    assert!(node.is_file());
    let original_digest = file_digest(&node);
    let original_path = std::env::var_os("PATH");
    let temporary = tempfile::Builder::new()
        .prefix("月见 external node ")
        .tempdir()
        .unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
    let owner = LocalOwner::acquire(&temporary.path().join("私有 管理目录")).unwrap();
    let engine = Engine::open(owner.root()).await.unwrap();
    let registration = json!({
        "provider":"node",
        "ownership":"custom",
        "executablePath":node,
        "confirmed":true
    });
    admin_denied(
        &engine,
        "/api/v1/runtimes/register",
        registration.clone(),
        "web-register-denied",
    )
    .await;
    let accepted = engine
        .call(
            "POST",
            "/api/v1/runtimes/register",
            "",
            registration.clone(),
            "local",
            Some("selected-node-registration"),
        )
        .await
        .unwrap();
    for _ in 0..2 {
        let replayed = engine
            .call(
                "POST",
                "/api/v1/runtimes/register",
                "",
                registration.clone(),
                "local",
                Some("selected-node-registration"),
            )
            .await
            .unwrap();
        assert_eq!(replayed, accepted);
    }
    let registered = terminal_task(&engine, &accepted).await;
    assert_eq!(registered["state"], "succeeded", "{registered}");
    assert_eq!(registered["result"]["health"]["healthy"], true);
    assert_eq!(registered["result"]["health"]["provider"], "node");
    assert_eq!(
        engine.call("POST","/api/v1/runtimes/register","",registration.clone(),"local",Some("selected-node-registration")).await.unwrap(),
        accepted
    );
    assert_eq!(
        registered["result"]["health"]["checks"]["versionCommand"],
        true
    );
    let runtime_id = registered["result"]["runtimeId"].as_str().unwrap();
    let runtime_route = format!("/api/v1/runtimes/{runtime_id}");
    assert_eq!(task_count(&engine).await, 1);
    let inventory = engine
        .call("GET", "/api/v1/runtimes", "", Value::Null, "local", None)
        .await
        .unwrap();
    assert_eq!(inventory["items"].as_array().unwrap().len(), 1);
    assert_eq!(inventory["items"][0]["id"], runtime_id);
    assert_eq!(inventory["items"][0]["ownership"], "custom");
    assert_eq!(inventory["items"][0]["location"], json!(node));
    println!(
        "{}",
        json!({"check":"real_external_node_registration","health":registered["result"]["health"],"idempotentReplay":true,"inventoryCount":1})
    );
    admin_denied(
        &engine,
        &format!("{runtime_route}/health"),
        json!({"confirmed":true}),
        "web-health-denied",
    )
    .await;
    let health = engine
        .call(
            "POST",
            &format!("{runtime_route}/health"),
            "",
            json!({"confirmed":true}),
            "local",
            Some("selected-node-health"),
        )
        .await
        .unwrap();
    let healthy = terminal_task(&engine, &health).await;
    assert_eq!(healthy["state"], "succeeded", "{healthy}");
    assert_eq!(healthy["result"]["health"]["healthy"], true);
    let missing = temporary.path().join("未安装 node.exe");
    assert!(!missing.exists());
    let failed_request = engine
        .call(
            "POST",
            "/api/v1/runtimes/register",
            "",
            json!({"provider":"node","ownership":"custom","executablePath":missing,"confirmed":true}),
            "local",
            Some("missing-node-registration"),
        )
        .await
        .unwrap();
    let failed = terminal_task(&engine, &failed_request).await;
    assert_eq!(failed["state"], "failed", "{failed}");
    assert_eq!(failed["error"]["code"], "RUNTIME_IO");
    assert_eq!(failed["error"]["detail"]["kind"], "NotFound");
    admin_denied(
        &engine,
        &format!(
            "/api/v1/tasks/{}/retry",
            failed_request["taskId"].as_str().unwrap()
        ),
        json!({}),
        "web-retry-denied",
    )
    .await;
    println!(
        "{}",
        json!({"check":"external_execution_authorization","adminRegister":403,"adminHealth":403,"adminRetry":403,"deniedRequestsQueuedNoTasks":true,"retryFixture":"actual missing executable failure"})
    );
    let removal = engine
        .call(
            "POST",
            &format!("{runtime_route}/uninstall"),
            "",
            json!({"confirmed":true}),
            "local",
            Some("forget-external-node"),
        )
        .await
        .unwrap();
    let removed = terminal_task(&engine, &removal).await;
    assert_eq!(removed["state"], "succeeded", "{removed}");
    assert_eq!(removed["result"]["removed"], true);
    assert_eq!(
        engine
            .call("GET", &runtime_route, "", Value::Null, "local", None)
            .await
            .unwrap_err()
            .status,
        404
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runtime_inventory")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        0
    );
    assert_eq!(file_digest(&node), original_digest);
    assert_eq!(std::env::var_os("PATH"), original_path);
    engine.shutdown().await.unwrap();
    drop(engine);
    drop(owner);
    });
    runtime.shutdown_timeout(Duration::from_secs(10));
    wait_database_handles_released(temporary.path());
    let temporary_path = temporary.path().to_owned();
    temporary.close().unwrap();
    assert!(!temporary_path.exists());
    println!(
        "{}",
        json!({"check":"external_runtime_removed_registration_only","nodeSha256":original_digest,"executableUnchanged":true,"pathUnchanged":true,"privateTestTreeRemoved":true})
    );
}
