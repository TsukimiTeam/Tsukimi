use serde_json::{Value, json};
use tsukimi_core::Engine;

#[tokio::test]
async fn runtime_network_permissions_confirmation_persistence_and_rollback_watermark() {
    let directory = tempfile::tempdir().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    for route in [
        "runtimes/catalog",
        "runtimes",
        "network/settings",
        "runtime-bindings",
    ] {
        let denied = engine
            .call(
                "GET",
                &format!("/api/v1/{route}"),
                "",
                Value::Null,
                "viewer",
                None,
            )
            .await
            .unwrap_err();
        assert_eq!(denied.status, 403);
    }
    let catalog = engine
        .call(
            "GET",
            "/api/v1/runtimes/catalog",
            "",
            Value::Null,
            "admin",
            None,
        )
        .await
        .unwrap();
    assert!(!catalog["items"].as_array().unwrap().is_empty());
    let rejected = engine.call("POST", "/api/v1/runtimes/import", "", json!({
        "manifestId":catalog["items"][0]["id"], "fileName":"../outside.zip", "confirmed":true
    }), "admin", Some("reject-escape")).await.unwrap_err();
    assert_eq!(rejected.status, 400);
    assert!(!directory.path().join("runtimes").exists());
    assert_eq!(
        engine
            .call(
                "POST",
                "/api/v1/runtimes/register",
                "",
                json!({"provider":"node","ownership":"custom","executablePath":std::env::current_exe().unwrap(),"confirmed":true}),
                "admin",
                Some("web-execution-denied"),
            )
            .await
            .unwrap_err()
            .code,
        "LOCAL_AUTHORIZATION_REQUIRED"
    );
    let mut configuration = engine
        .call(
            "GET",
            "/api/v1/network/settings",
            "",
            Value::Null,
            "admin",
            None,
        )
        .await
        .unwrap();
    let robot = configuration["runtime"].clone();
    configuration["manager"]["proxy"] = json!({"mode":"direct","endpoint":null});
    let saved = engine
        .call(
            "PUT",
            "/api/v1/network/settings",
            "",
            configuration.clone(),
            "admin",
            Some("settings"),
        )
        .await
        .unwrap();
    assert_eq!(saved["runtime"], robot);
    assert_eq!(
        engine
            .call(
                "PUT",
                "/api/v1/network/settings",
                "",
                configuration.clone(),
                "admin",
                Some("settings")
            )
            .await
            .unwrap(),
        saved
    );
    let mut invalid = configuration.clone();
    invalid["manager"]["proxy"] = json!({"mode":"manual", "endpoint":{"url":"http://user:rejected@127.0.0.1:7890","credentialId":null}});
    assert_eq!(
        engine
            .call(
                "PUT",
                "/api/v1/network/settings",
                "",
                invalid,
                "admin",
                Some("invalid-proxy")
            )
            .await
            .unwrap_err()
            .status,
        400
    );
    sqlx::query("UPDATE runtime_trust SET catalog_sequence=9223372036854775807 WHERE singleton=1")
        .execute(engine.pool())
        .await
        .unwrap();
    assert_eq!(
        engine
            .call(
                "GET",
                "/api/v1/runtimes/catalog",
                "",
                Value::Null,
                "admin",
                None
            )
            .await
            .unwrap_err()
            .code,
        "CATALOG_REJECTED"
    );
    engine.shutdown().await.unwrap();
    let reopened = Engine::open(directory.path()).await.unwrap();
    assert_eq!(
        reopened
            .call(
                "GET",
                "/api/v1/network/settings",
                "",
                Value::Null,
                "admin",
                None
            )
            .await
            .unwrap(),
        configuration
    );
    assert!(
        reopened
            .call("GET", "/api/v1/settings", "", Value::Null, "admin", None)
            .await
            .is_ok()
    );
    assert_eq!(
        reopened
            .call(
                "GET",
                "/api/v1/runtimes/catalog",
                "",
                Value::Null,
                "admin",
                None
            )
            .await
            .unwrap_err()
            .code,
        "CATALOG_REJECTED"
    );
    reopened.shutdown().await.unwrap();
}

#[tokio::test]
async fn web_cannot_execute_external_health_or_retry_local_registration() {
    let directory = tempfile::tempdir().unwrap();
    let owner =
        tsukimi_local::LocalOwner::acquire(&directory.path().join("private-owner")).unwrap();
    let engine = Engine::open(owner.root()).await.unwrap();
    let runtime_id = "abcdef0123456789abcdef0123456789";
    sqlx::query("INSERT INTO runtime_inventory(id,provider,version,target,location,ownership,created_at) VALUES (?,'node','unverified','test',?,'custom',0)")
        .bind(runtime_id)
        .bind(directory.path().join("absent-executable").to_string_lossy().as_ref())
        .execute(engine.pool())
        .await
        .unwrap();
    assert_eq!(
        engine
            .call(
                "POST",
                &format!("/api/v1/runtimes/{runtime_id}/health"),
                "",
                json!({"confirmed":true}),
                "admin",
                Some("external-health")
            )
            .await
            .unwrap_err()
            .code,
        "LOCAL_AUTHORIZATION_REQUIRED"
    );
    for (index, (kind, spec)) in [
        ("runtime.register", json!({"provider":"node","ownership":"custom","executablePath":directory.path().join("absent-executable"),"confirmed":true})),
        ("runtime.health", json!({"runtimeId":runtime_id,"confirmed":true})),
    ].into_iter().enumerate() {
        let task_id = format!("{index:032x}");
        sqlx::query("INSERT INTO tasks(id,kind,state,attempt,resource,actor,spec,completed,total,created_at,updated_at) VALUES (?,?,'failed',1,'runtime-store','local',?,0,1,0,0)")
            .bind(&task_id).bind(kind).bind(spec.to_string()).execute(engine.pool()).await.unwrap();
        assert_eq!(
            engine.call("POST", &format!("/api/v1/tasks/{task_id}/retry"), "", json!({}), "admin", Some(&format!("web-retry-{index}"))).await.unwrap_err().code,
            "LOCAL_AUTHORIZATION_REQUIRED"
        );
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM tasks WHERE state='pending'")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        0
    );
    sqlx::query("UPDATE runtime_inventory SET health=? WHERE id=?")
        .bind(json!({"healthy":true}).to_string())
        .bind(runtime_id)
        .execute(engine.pool())
        .await
        .unwrap();
    let accepted = engine
        .call(
            "POST",
            &format!("/api/v1/runtimes/{runtime_id}/health"),
            "",
            json!({"confirmed":true}),
            "local",
            Some("local-missing-health"),
        )
        .await
        .unwrap();
    let task_path = format!("/api/v1/tasks/{}", accepted["taskId"].as_str().unwrap());
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    let terminal_task = loop {
        let task = engine
            .call("GET", &task_path, "", Value::Null, "local", None)
            .await
            .unwrap();
        if task["state"] == "failed" {
            break task;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "Missing executable health did not fail"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    };
    let runtime = engine
        .call(
            "GET",
            &format!("/api/v1/runtimes/{runtime_id}"),
            "",
            Value::Null,
            "local",
            None,
        )
        .await
        .unwrap();
    assert!(runtime["health"].is_null(), "{terminal_task}");
    assert_eq!(
        engine
            .call(
                "PUT",
                "/api/v1/runtime-bindings",
                "",
                json!({"bindings":[{"provider":"node","runtimeId":runtime_id}]}),
                "local",
                Some("failed-health-binding")
            )
            .await
            .unwrap_err()
            .code,
        "RUNTIME_UNHEALTHY"
    );
    engine.shutdown().await.unwrap();
}
