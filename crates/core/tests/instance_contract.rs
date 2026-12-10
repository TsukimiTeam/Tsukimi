use std::{path::Path, time::Duration};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Connection, Row, SqliteConnection, sqlite::SqliteConnectOptions};
use tsukimi_core::Engine;
use tsukimi_framework::ProjectRoot;

const FIXTURE_INSTANCE: &str = "a3000000000000000000000000000001";
const FIXTURE_RUNTIME: &str = "a3000000000000000000000000000002";
const FIXTURE_TASK: &str = "a3000000000000000000000000000003";

fn configuration_fixture() -> Value {
    json!({
        "revision":0,"notes":"","icon":null,"inheritEnvironment":false,"environment":{},
        "entrypoint":null,"arguments":[],"cwd":".",
        "database":{"mode":"disabled","host":"127.0.0.1","port":0},
        "restart":{"enabled":false,"maxAttempts":3,"windowSeconds":60,"baseDelayMs":2000,"maxDelayMs":30000,"stopTimeoutMs":5000},
        "logs":{"maxBytes":8388608,"maxRows":10000},
        "terminal":{"columns":120,"rows":30},"bridgeRequested":false
    })
}

async fn call(
    engine: &Engine,
    method: &str,
    endpoint: &str,
    body: Value,
    key: Option<&str>,
) -> Value {
    engine
        .call(
            method,
            &format!("/api/v1/{endpoint}"),
            "",
            body,
            "local",
            key,
        )
        .await
        .unwrap()
}

async fn instance_fixture(engine: &Engine, project: &Path) {
    std::fs::create_dir(project).unwrap();
    std::fs::write(project.join("readme.txt"), "原始用户文件\n").unwrap();
    let root = ProjectRoot::open(project).unwrap();
    sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES (?,'Database-only contract fixture','trss',?,'{}','stopped','stopped','unavailable',0)")
        .bind(FIXTURE_INSTANCE).bind(root.path().to_str().unwrap()).execute(engine.pool()).await.unwrap();
    sqlx::query("INSERT INTO instance_details(instance_id,canonical_key,inspection,configuration,updated_at) VALUES (?,?,'{}',?,0)")
        .bind(FIXTURE_INSTANCE).bind(root.identity()).bind(configuration_fixture().to_string()).execute(engine.pool()).await.unwrap();
}

async fn task_fixture(engine: &Engine, kind: &str, state: &str, spec: Value) {
    sqlx::query("INSERT INTO tasks(id,kind,state,attempt,resource,actor,spec,completed,total,created_at,updated_at) VALUES (?,?,?,1,?,'local',?,0,1,0,0)")
        .bind(FIXTURE_TASK).bind(kind).bind(state).bind(format!("instance:{FIXTURE_INSTANCE}")).bind(spec.to_string()).execute(engine.pool()).await.unwrap();
}

async fn terminal_task(engine: &Engine, id: &str) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let task = call(engine, "GET", &format!("tasks/{id}"), Value::Null, None).await;
        if matches!(
            task["state"].as_str(),
            Some("succeeded" | "failed" | "cancelled" | "interrupted")
        ) {
            return task;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "Fixture did not settle: {task}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn offline_config_exact_bytes_backups_rollback_and_conflict() {
    let temporary = tempfile::tempdir().unwrap();
    let owner =
        tsukimi_local::LocalOwner::acquire(&temporary.path().join("private owner")).unwrap();
    let engine = Engine::open(owner.root()).await.unwrap();
    let project = temporary.path().join("配置 中文");
    instance_fixture(&engine, &project).await;
    std::fs::create_dir_all(project.join("config/config")).unwrap();
    std::fs::create_dir_all(project.join("config/default_config")).unwrap();
    let relative = "config/config/bot.yaml";
    let path = project.join(relative);
    let original = "\u{feff}# 保留备注\r\nlog_level: info # 行尾\r\nunknown: [甲, 乙]\r\n";
    let updated = original.replace("info", "warn");
    let defaults = "log_level: info\n";
    std::fs::write(&path, original).unwrap();
    let default_path = project.join("config/default_config/bot.yaml");
    std::fs::write(&default_path, defaults).unwrap();
    let endpoint = format!("instances/{FIXTURE_INSTANCE}/config/files");
    let request_path = |action: &str| format!("/api/v1/{endpoint}/{action}");
    let config_path = |action: &str| format!("{endpoint}/{action}");
    let target = json!({"path":relative,"confirmedSensitive":true});
    let response = call(
        &engine,
        "POST",
        &config_path("read"),
        target.clone(),
        Some("read-config"),
    )
    .await;
    assert_eq!(response["content"], original);
    assert_eq!(response["syntaxValid"], true);
    assert_eq!(
        response["format"],
        json!({"encoding":"utf-8","utf8Bom":true,"lineEndings":"crlf"})
    );
    let revision = response["sha256"].as_str().unwrap();
    for (actor, sensitive, status) in [
        ("admin", true, 403),
        ("viewer", true, 403),
        ("local", false, 403),
    ] {
        assert_eq!(
            engine
                .call(
                    "POST",
                    &request_path("read"),
                    "",
                    json!({"path":relative,"confirmedSensitive":sensitive}),
                    actor,
                    Some("denied-config")
                )
                .await
                .unwrap_err()
                .status,
            status
        );
    }
    let edit = |content: &str| json!({"path":relative,"confirmedSensitive":true,"expectedSha256":revision,"content":content,"allowFormatChange":false});
    let error = engine
        .call(
            "POST",
            &request_path("preview"),
            "",
            edit("# changed\nlog_level: warn\n"),
            "local",
            Some("check-format"),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, "CONFIG_FORMAT_CHANGED");
    for invalid in [
        "&node [*node]",
        "!exec value",
        "a: 1\r\na: 2",
        "a: [broken",
        "a: 1\r\n---\r\nb: 2",
    ] {
        let text = format!("\u{feff}{invalid}\r\n");
        let error = engine
            .call(
                "POST",
                &request_path("preview"),
                "",
                edit(&text),
                "local",
                Some("check-syntax"),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, "CONFIG_SYNTAX_INVALID");
    }
    let review = call(
        &engine,
        "POST",
        &config_path("preview"),
        edit(&updated),
        Some("preview-edit"),
    )
    .await;
    assert_eq!(review["changed"], true);
    assert_eq!(std::fs::read(&path).unwrap(), original.as_bytes());
    let authorized = json!({"confirmed":true,"edit":edit(&updated)});
    let task = call(
        &engine,
        "POST",
        &config_path("write"),
        authorized.clone(),
        Some("first-edit"),
    )
    .await;
    let applied = terminal_task(&engine, task["taskId"].as_str().unwrap()).await;
    assert_eq!(applied["state"], "succeeded", "{applied}");
    assert_eq!(applied["result"]["sha256"], review["sha256"]);
    assert_eq!(std::fs::read(&path).unwrap(), updated.as_bytes());
    assert_eq!(std::fs::read(&default_path).unwrap(), defaults.as_bytes());
    assert_eq!(
        call(
            &engine,
            "POST",
            &config_path("write"),
            authorized.clone(),
            Some("first-edit")
        )
        .await,
        task
    );
    let history = call(
        &engine,
        "POST",
        &config_path("history"),
        target.clone(),
        Some("history"),
    )
    .await;
    let backup_id = history["items"][0]["backupId"].as_str().unwrap();
    assert_eq!(history["items"][0]["sha256"], revision);
    assert_eq!(history["items"][0]["applied"], true);
    let stale = call(
        &engine,
        "POST",
        &config_path("write"),
        authorized,
        Some("stale-edit"),
    )
    .await;
    let stale_id = stale["taskId"].as_str().unwrap();
    assert_eq!(
        terminal_task(&engine, stale_id).await["error"]["code"],
        "FILE_CONFLICT"
    );
    assert_eq!(
        engine
            .call(
                "POST",
                &format!("/api/v1/tasks/{stale_id}/retry"),
                "",
                json!({}),
                "local",
                Some("no-replay")
            )
            .await
            .unwrap_err()
            .code,
        "CONFIG_REVIEW_REQUIRED"
    );

    sqlx::raw_sql("CREATE TRIGGER reject_config_audit BEFORE INSERT ON audit WHEN NEW.action='instance.configEdited' BEGIN SELECT RAISE(ABORT,'isolated test failure'); END;").execute(engine.pool()).await.unwrap();
    let restore = json!({"confirmed":true,"confirmedSensitive":true,"backupId":backup_id,"expectedSha256":review["sha256"]});
    let failing = call(
        &engine,
        "POST",
        &config_path("restore"),
        restore.clone(),
        Some("failed-restore"),
    )
    .await;
    assert_eq!(
        terminal_task(&engine, failing["taskId"].as_str().unwrap()).await["error"]["code"],
        "STORAGE_ERROR"
    );
    assert_eq!(std::fs::read(&path).unwrap(), updated.as_bytes());
    assert_eq!(
        call(
            &engine,
            "POST",
            &config_path("history"),
            target,
            Some("history-after-fault")
        )
        .await["items"][0]["applied"],
        false
    );
    sqlx::raw_sql("DROP TRIGGER reject_config_audit")
        .execute(engine.pool())
        .await
        .unwrap();
    let result = call(
        &engine,
        "POST",
        &config_path("restore"),
        restore,
        Some("restore-original"),
    )
    .await;
    assert_eq!(
        terminal_task(&engine, result["taskId"].as_str().unwrap()).await["state"],
        "succeeded"
    );
    assert_eq!(std::fs::read(&path).unwrap(), original.as_bytes());
    let persisted: Vec<String> =
        sqlx::query_scalar("SELECT spec FROM tasks WHERE kind='instance.configEdit'")
            .fetch_all(engine.pool())
            .await
            .unwrap();
    assert!(
        persisted
            .iter()
            .all(|spec| serde_json::from_str::<Value>(spec).unwrap()
                == json!({"instanceId":FIXTURE_INSTANCE}))
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn offline_config_json_toml_encoding_and_read_only_defaults() {
    let temporary = tempfile::tempdir().unwrap();
    let engine = Engine::open(temporary.path()).await.unwrap();
    let project = temporary.path().join("private config project");
    instance_fixture(&engine, &project).await;
    std::fs::create_dir_all(project.join("plugins/test/config")).unwrap();
    let endpoint = format!("instances/{FIXTURE_INSTANCE}/config/files");
    for (name, content, invalid) in [
        ("test.json", "{\"甲\":1}\n", "{\"甲\":}\n"),
        ("test.toml", "# 保存注释\nvalue = 1\n", "value = [\n"),
    ] {
        let path = format!("plugins/test/config/{name}");
        std::fs::write(project.join(&path), content).unwrap();
        let read = call(
            &engine,
            "POST",
            &format!("{endpoint}/read"),
            json!({"path":path,"confirmedSensitive":true}),
            Some("read-declared-config"),
        )
        .await;
        assert_eq!(read["syntaxValid"], true);
        assert_eq!(read["content"], content);
        let error = engine.call("POST", &format!("/api/v1/{endpoint}/preview"), "", json!({"path":path,"confirmedSensitive":true,"expectedSha256":read["sha256"],"content":invalid,"allowFormatChange":false}), "local", Some("reject-invalid-config")).await.unwrap_err();
        assert_eq!(error.code, "CONFIG_SYNTAX_INVALID");
    }
    for path in [
        "config/default_config/bot.yaml",
        "plugins/test/config/.hidden.toml",
        "plugins/test/config/../../test.json",
        "plugins/test/config/source.js",
    ] {
        assert!(
            engine
                .call(
                    "POST",
                    &format!("/api/v1/{endpoint}/read"),
                    "",
                    json!({"path":path,"confirmedSensitive":true}),
                    "local",
                    Some("deny-out-of-scope-config")
                )
                .await
                .is_err()
        );
    }
    std::fs::write(
        project.join("plugins/test/config/utf16.yaml"),
        [0xff, 0xfe, b'a', 0],
    )
    .unwrap();
    assert!(
        engine
            .call(
                "POST",
                &format!("/api/v1/{endpoint}/read"),
                "",
                json!({"path":"plugins/test/config/utf16.yaml","confirmedSensitive":true}),
                "local",
                Some("deny-non-utf8")
            )
            .await
            .is_err()
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn instance_routes_and_task_controls_require_current_user_ipc() {
    let temporary = tempfile::tempdir().unwrap();
    let engine = Engine::open(temporary.path()).await.unwrap();
    task_fixture(
        &engine,
        "instance.start",
        "failed",
        json!({"instanceId":FIXTURE_INSTANCE,"intentGeneration":0}),
    )
    .await;
    for actor in ["admin", "viewer"] {
        for (method, endpoint) in [
            ("POST", "instances/inspect".into()),
            ("POST", "instances/import".into()),
            ("POST", "instances/plan".into()),
            ("POST", "instances/install".into()),
            ("GET", format!("instances/{FIXTURE_INSTANCE}/configuration")),
            ("GET", format!("instances/{FIXTURE_INSTANCE}/process")),
            ("GET", format!("instances/{FIXTURE_INSTANCE}/logs")),
            ("GET", format!("instances/{FIXTURE_INSTANCE}/metrics")),
            (
                "POST",
                format!("instances/{FIXTURE_INSTANCE}/terminal/input"),
            ),
            ("POST", format!("instances/{FIXTURE_INSTANCE}/files/read")),
            ("POST", format!("instances/{FIXTURE_INSTANCE}/start")),
            ("GET", format!("tasks/{FIXTURE_TASK}")),
            ("POST", format!("tasks/{FIXTURE_TASK}/retry")),
            ("POST", format!("tasks/{FIXTURE_TASK}/cancel")),
        ] {
            let error = engine
                .call(
                    method,
                    &format!("/api/v1/{endpoint}"),
                    "",
                    json!({}),
                    actor,
                    Some("fixture-denied"),
                )
                .await
                .unwrap_err();
            assert_eq!(error.status, 403, "{actor} {method} {endpoint}: {error:?}");
        }
        let tasks = engine
            .call("GET", "/api/v1/tasks", "", Value::Null, actor, None)
            .await
            .unwrap();
        assert!(tasks["items"].as_array().unwrap().is_empty());
        let snapshot = engine
            .call("GET", "/api/v1/snapshot", "", Value::Null, actor, None)
            .await
            .unwrap();
        assert!(snapshot["tasks"].as_array().unwrap().is_empty());
    }
    let retry = engine
        .call(
            "POST",
            &format!("/api/v1/tasks/{FIXTURE_TASK}/retry"),
            "",
            json!({}),
            "local",
            Some("local-stale-intent"),
        )
        .await
        .unwrap_err();
    assert_eq!(retry.code, "STALE_INSTANCE_ACTION");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM tasks")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM idempotency")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        0
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn configuration_rejects_unsafe_values_and_rolls_back_failed_audit() {
    let temporary = tempfile::tempdir().unwrap();
    std::fs::create_dir(temporary.path().join("manager")).unwrap();
    let engine = Engine::open(&temporary.path().join("manager"))
        .await
        .unwrap();
    instance_fixture(&engine, &temporary.path().join("月见 配置")).await;
    let route = format!("/api/v1/instances/{FIXTURE_INSTANCE}/configuration");
    for (index, patch) in [
        json!({"environment":{"NODE_OPTIONS":"--require unsafe.js"}}),
        json!({"environment":{"API_TOKEN":"sensitive-contract-fixture"}}),
        json!({"entrypoint":"../outside.js"}),
        json!({"entrypoint":"safe.js","cwd":"../outside"}),
        json!({"database":{"mode":"external","host":"0.0.0.0","port":6379}}),
        json!({"bridgeRequested":true}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut config = configuration_fixture();
        config
            .as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        let error = engine
            .call(
                "PUT",
                &route,
                "",
                json!({"confirmed":true,"configuration":config}),
                "local",
                Some(&format!("invalid-{index}")),
            )
            .await
            .unwrap_err();
        assert!(matches!(error.status, 400 | 422));
    }
    let mut modified = configuration_fixture();
    modified["notes"] = "只修改测试备注".into();
    let payload = json!({"confirmed":true,"configuration":modified});
    sqlx::raw_sql("CREATE TRIGGER fixture_configuration_failure BEFORE INSERT ON events WHEN NEW.event_type='instance.configuration' BEGIN SELECT RAISE(ABORT,'injected contract failure'); END;").execute(engine.pool()).await.unwrap();
    assert!(
        engine
            .call(
                "PUT",
                &route,
                "",
                payload.clone(),
                "local",
                Some("configuration-atomic")
            )
            .await
            .is_err()
    );
    assert_eq!(
        engine
            .call("GET", &route, "", Value::Null, "local", None)
            .await
            .unwrap(),
        configuration_fixture()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM idempotency")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM audit")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        0
    );
    sqlx::raw_sql("DROP TRIGGER fixture_configuration_failure;")
        .execute(engine.pool())
        .await
        .unwrap();
    let saved = engine
        .call(
            "PUT",
            &route,
            "",
            payload.clone(),
            "local",
            Some("configuration-atomic"),
        )
        .await
        .unwrap();
    assert_eq!(saved["revision"], 1);
    assert_eq!(
        engine
            .call(
                "PUT",
                &route,
                "",
                payload.clone(),
                "local",
                Some("configuration-atomic")
            )
            .await
            .unwrap(),
        saved
    );
    assert_eq!(
        engine
            .call(
                "PUT",
                &route,
                "",
                payload,
                "local",
                Some("stale-configuration")
            )
            .await
            .unwrap_err()
            .code,
        "REVISION_CONFLICT"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM events WHERE event_type='instance.configuration'"
        )
        .fetch_one(engine.pool())
        .await
        .unwrap(),
        1
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn rejected_runtime_fixture_aborts_start_and_releases_session_leases() {
    let temporary = tempfile::tempdir().unwrap();
    let owner =
        tsukimi_local::LocalOwner::acquire(&temporary.path().join("private-manager")).unwrap();
    let engine = Engine::open(owner.root()).await.unwrap();
    let project = temporary.path().join("月见 启动失败");
    instance_fixture(&engine, &project).await;
    let runtime = json!({
        "id":FIXTURE_RUNTIME,"manifestId":"contract-intentionally-missing-runtime","provider":"node","version":"invalid-fixture",
        "target":{"os":"test-fixture","arch":"test-fixture","abi":"test-fixture","minimumOs":null},
        "relativePath":"runtimes/contract-missing","entrypoints":{"node":"missing.exe"},"archiveSha256":"invalid-fixture",
        "health":{"healthy":true,"provider":"node","observedVersion":"invalid-fixture","checks":{},"warnings":[],"checkedAt":0},"installedAt":0
    });
    sqlx::query("INSERT INTO runtime_inventory(id,provider,version,target,location,ownership,health,installed,created_at) VALUES (?,'node','invalid-fixture','test-fixture','runtimes/contract-missing','managed',?,?,0)")
        .bind(FIXTURE_RUNTIME).bind(runtime["health"].to_string()).bind(runtime.to_string()).execute(engine.pool()).await.unwrap();
    sqlx::query("INSERT INTO runtime_bindings(scope,provider,runtime_id) VALUES (?,'node',?)")
        .bind(FIXTURE_INSTANCE)
        .bind(FIXTURE_RUNTIME)
        .execute(engine.pool())
        .await
        .unwrap();
    let accepted = call(
        &engine,
        "POST",
        &format!("instances/{FIXTURE_INSTANCE}/start"),
        json!({"confirmed":true}),
        Some("missing-runtime-start"),
    )
    .await;
    let task = terminal_task(&engine, accepted["taskId"].as_str().unwrap()).await;
    assert_eq!(task["state"], "failed", "{task}");
    let session =
        sqlx::query("SELECT reason,process,ended_at FROM instance_processes WHERE instance_id=?")
            .bind(FIXTURE_INSTANCE)
            .fetch_one(engine.pool())
            .await
            .unwrap();
    assert_eq!(session.get::<String, _>("reason"), "start_failed");
    assert!(session.get::<Option<String>, _>("process").is_none());
    assert!(session.get::<Option<i64>, _>("ended_at").is_some());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runtime_leases")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM task_locks")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        0
    );
    let process = call(
        &engine,
        "GET",
        &format!("instances/{FIXTURE_INSTANCE}/process"),
        Value::Null,
        None,
    )
    .await;
    assert_eq!(process["state"], "failed");
    assert_eq!(process["desiredState"], "stopped");
    assert_eq!(
        std::fs::read_to_string(project.join("readme.txt")).unwrap(),
        "原始用户文件\n"
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn cancelled_start_fixture_preserves_stop_intent_and_queues_compensation() {
    let temporary = tempfile::tempdir().unwrap();
    std::fs::create_dir(temporary.path().join("manager")).unwrap();
    let engine = Engine::open(&temporary.path().join("manager"))
        .await
        .unwrap();
    instance_fixture(&engine, &temporary.path().join("月见 取消启动")).await;
    task_fixture(
        &engine,
        "instance.start",
        "paused",
        json!({"instanceId":FIXTURE_INSTANCE,"intentGeneration":0}),
    )
    .await;
    call(
        &engine,
        "POST",
        &format!("tasks/{FIXTURE_TASK}/cancel"),
        json!({}),
        Some("cancel-start-fixture"),
    )
    .await;
    assert_eq!(
        terminal_task(&engine, FIXTURE_TASK).await["state"],
        "cancelled"
    );
    let stop = sqlx::query("SELECT id,spec FROM tasks WHERE kind='instance.stop'")
        .fetch_one(engine.pool())
        .await
        .unwrap();
    let specification: Value = serde_json::from_str(stop.get::<&str, _>("spec")).unwrap();
    assert_eq!(specification["instanceId"], FIXTURE_INSTANCE);
    assert_eq!(specification["intentGeneration"], 1);
    assert_eq!(
        terminal_task(&engine, stop.get("id")).await["state"],
        "succeeded"
    );
    let process = call(
        &engine,
        "GET",
        &format!("instances/{FIXTURE_INSTANCE}/process"),
        Value::Null,
        None,
    )
    .await;
    assert_eq!(process["state"], "stopped");
    assert_eq!(process["desiredState"], "stopped");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM instance_processes")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runtime_leases")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        0
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn migration_four_to_five_preserves_legacy_rows_and_real_backup() {
    let temporary = tempfile::tempdir().unwrap();
    let state = temporary.path().join("state");
    std::fs::create_dir(&state).unwrap();
    let mut database = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(state.join("manager.sqlite"))
            .create_if_missing(true),
    )
    .await
    .unwrap();
    for (index, migration) in [
        include_str!("../migrations/0001_initial.sql"),
        include_str!("../migrations/0002_query_indexes.sql"),
        include_str!("../migrations/0003_audit_request_id.sql"),
        include_str!("../migrations/0004_runtime_tasks.sql"),
    ]
    .into_iter()
    .enumerate()
    {
        sqlx::raw_sql(migration)
            .execute(&mut database)
            .await
            .unwrap();
        let checksum = format!("{:x}", Sha256::digest(migration.replace("\r\n", "\n")));
        sqlx::query("INSERT INTO schema_migrations(version,checksum,applied_at) VALUES (?,?,0)")
            .bind((index + 1) as i64)
            .bind(checksum)
            .execute(&mut database)
            .await
            .unwrap();
    }
    sqlx::raw_sql("PRAGMA user_version=4;")
        .execute(&mut database)
        .await
        .unwrap();
    sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES (?,'Legacy fixture','custom',?,'{}','stopped','unknown','unavailable',0)")
        .bind(FIXTURE_INSTANCE).bind(temporary.path().join("untouched legacy project").to_str().unwrap()).execute(&mut database).await.unwrap();
    database.close().await.unwrap();
    let engine = Engine::open(temporary.path()).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("PRAGMA user_version")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        14
    );
    let legacy = call(
        &engine,
        "GET",
        &format!("instances/{FIXTURE_INSTANCE}"),
        Value::Null,
        None,
    )
    .await;
    assert_eq!(legacy["name"], "Legacy fixture");
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('instance_details','instance_processes','instance_logs','runtime_leases','instance_restart_history','instance_plans')").fetch_one(engine.pool()).await.unwrap(), 6);
    let backups = std::fs::read_dir(temporary.path().join("backups"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    assert_eq!(backups.len(), 1);
    let mut backup = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(&backups[0])
            .read_only(true),
    )
    .await
    .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("PRAGMA user_version")
            .fetch_one(&mut backup)
            .await
            .unwrap(),
        4
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT name FROM instances WHERE id=?")
            .bind(FIXTURE_INSTANCE)
            .fetch_one(&mut backup)
            .await
            .unwrap(),
        "Legacy fixture"
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("PRAGMA integrity_check")
            .fetch_one(&mut backup)
            .await
            .unwrap(),
        "ok"
    );
    backup.close().await.unwrap();
    engine.shutdown().await.unwrap();
    let reopened = Engine::open(temporary.path()).await.unwrap();
    assert_eq!(
        call(
            &reopened,
            "GET",
            &format!("instances/{FIXTURE_INSTANCE}"),
            Value::Null,
            None
        )
        .await,
        legacy
    );
    reopened.shutdown().await.unwrap();
}

#[tokio::test]
async fn local_instance_task_events_are_not_disclosed_to_web_actors() {
    let temporary = tempfile::tempdir().unwrap();
    let engine = Engine::open(temporary.path()).await.unwrap();
    task_fixture(&engine, "instance.inspect", "succeeded", json!({})).await;
    let private_result = json!({"inspection":{"projectPath":"local-private-fixture-path","configDirectories":["local-private-fixture-config"]}});
    sqlx::query("UPDATE tasks SET result=? WHERE id=?")
        .bind(private_result.to_string())
        .bind(FIXTURE_TASK)
        .execute(engine.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO events(timestamp,event_type,task_id,data) VALUES (0,'task.succeeded',?,?)",
    )
    .bind(FIXTURE_TASK)
    .bind(json!({"state":"succeeded","result":private_result}).to_string())
    .execute(engine.pool())
    .await
    .unwrap();
    let local = call(&engine, "GET", "events", Value::Null, None).await;
    assert!(local.to_string().contains("local-private-fixture-path"));
    for actor in ["admin", "viewer"] {
        let exposed = engine
            .call("GET", "/api/v1/events", "", Value::Null, actor, None)
            .await
            .unwrap();
        assert!(
            !exposed.to_string().contains("local-private-fixture-"),
            "Protected instance task leaked through general events to {actor}: {exposed}"
        );
        assert_eq!(exposed["cursor"], local["cursor"]);
        assert_eq!(exposed["items"], json!([]));
    }
    sqlx::query("INSERT INTO events(timestamp,event_type,data) VALUES (0,'task.progress','{}')")
        .execute(engine.pool())
        .await
        .unwrap();
    let hidden = engine
        .call(
            "GET",
            "/api/v1/events",
            "limit=1",
            Value::Null,
            "viewer",
            None,
        )
        .await
        .unwrap();
    assert_eq!(hidden["items"], json!([]));
    assert_eq!(hidden["hasMore"], true);
    let visible = engine
        .call(
            "GET",
            "/api/v1/events",
            &format!("after={}&limit=1", hidden["cursor"]),
            Value::Null,
            "viewer",
            None,
        )
        .await
        .unwrap();
    assert_eq!(visible["items"][0]["type"], "task.progress");
    assert_eq!(visible["hasMore"], false);
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn terminal_delivery_is_committed_once_and_unknown_receipts_are_not_replayed() {
    let temporary = tempfile::tempdir().unwrap();
    std::fs::create_dir(temporary.path().join("manager")).unwrap();
    let engine = Engine::open(&temporary.path().join("manager"))
        .await
        .unwrap();
    instance_fixture(&engine, &temporary.path().join("月见 终端收据")).await;
    sqlx::query("UPDATE instances SET desired_state='running' WHERE id=?")
        .bind(FIXTURE_INSTANCE)
        .execute(engine.pool())
        .await
        .unwrap();
    let route = format!("instances/{FIXTURE_INSTANCE}/terminal/input");
    let body =
        json!({"sessionId":FIXTURE_TASK,"input":"explicit input fixture\r\n","confirmed":true});
    sqlx::raw_sql("CREATE TRIGGER fixture_terminal_audit_failure BEFORE INSERT ON events WHEN NEW.event_type='instance.terminalInput' BEGIN SELECT RAISE(ABORT,'injected terminal audit failure'); END;")
        .execute(engine.pool()).await.unwrap();
    let failed = engine
        .call(
            "POST",
            &format!("/api/v1/{route}"),
            "",
            body.clone(),
            "local",
            Some("before-send-fault"),
        )
        .await;
    assert_eq!(failed.unwrap_err().code, "STORAGE_ERROR");
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM idempotency WHERE key='before-send-fault'"
        )
        .fetch_one(engine.pool())
        .await
        .unwrap(),
        0
    );
    sqlx::raw_sql("DROP TRIGGER fixture_terminal_audit_failure;")
        .execute(engine.pool())
        .await
        .unwrap();
    let receipt = call(&engine, "POST", &route, body.clone(), Some("not-active")).await;
    assert_eq!(receipt["deliveryState"], "not_sent");
    assert!(receipt["errorCode"].is_string());
    assert_eq!(
        call(&engine, "POST", &route, body.clone(), Some("not-active")).await,
        receipt
    );
    sqlx::raw_sql("CREATE TRIGGER fixture_terminal_receipt_failure BEFORE UPDATE ON idempotency WHEN OLD.key='receipt-fault' BEGIN SELECT RAISE(ABORT,'injected terminal receipt failure'); END;")
        .execute(engine.pool()).await.unwrap();
    let unknown = call(&engine, "POST", &route, body.clone(), Some("receipt-fault")).await;
    assert_eq!(unknown["deliveryState"], "unknown");
    sqlx::raw_sql("DROP TRIGGER fixture_terminal_receipt_failure;")
        .execute(engine.pool())
        .await
        .unwrap();
    assert_eq!(
        call(&engine, "POST", &route, body, Some("receipt-fault")).await,
        unknown
    );
    let audit = sqlx::query_scalar::<_, String>(
        "SELECT data FROM events WHERE event_type='instance.terminalInput'",
    )
    .fetch_all(engine.pool())
    .await
    .unwrap();
    assert_eq!(audit.len(), 3);
    assert!(
        audit
            .iter()
            .all(|entry| !entry.contains("explicit input fixture"))
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn unknown_process_with_retained_lease_cannot_edit_files_or_configuration() {
    let temporary = tempfile::tempdir().unwrap();
    std::fs::create_dir(temporary.path().join("manager")).unwrap();
    let engine = Engine::open(&temporary.path().join("manager"))
        .await
        .unwrap();
    let project = temporary.path().join("月见 未确认进程");
    instance_fixture(&engine, &project).await;
    sqlx::query("INSERT INTO runtime_inventory(id,provider,version,target,location,ownership,created_at) VALUES (?,'node','fixture','fixture','never-executed-runtime-fixture','custom',0)")
        .bind(FIXTURE_RUNTIME).execute(engine.pool()).await.unwrap();
    sqlx::query("INSERT INTO instance_processes(session_id,instance_id,generation,runtime_ids,started_at,reason,owner_generation) VALUES (?,?,1,'[]',0,'tree_cleanup_unconfirmed','fixture-owner')")
        .bind(FIXTURE_TASK).bind(FIXTURE_INSTANCE).execute(engine.pool()).await.unwrap();
    sqlx::query("INSERT INTO runtime_leases(instance_id,session_id,runtime_id) VALUES (?,?,?)")
        .bind(FIXTURE_INSTANCE)
        .bind(FIXTURE_TASK)
        .bind(FIXTURE_RUNTIME)
        .execute(engine.pool())
        .await
        .unwrap();
    sqlx::query("UPDATE instances SET observed_state='unknown' WHERE id=?")
        .bind(FIXTURE_INSTANCE)
        .execute(engine.pool())
        .await
        .unwrap();
    let before = std::fs::read(project.join("readme.txt")).unwrap();
    for (method, suffix, body) in [
        (
            "PUT",
            "configuration",
            json!({"configuration": configuration_fixture(), "confirmed":true}),
        ),
        (
            "POST",
            "files/write",
            json!({"path":"readme.txt","content":"must not replace","expectedSha256":format!("{:x}", Sha256::digest(&before)),"confirmed":true}),
        ),
    ] {
        let error = engine
            .call(
                method,
                &format!("/api/v1/instances/{FIXTURE_INSTANCE}/{suffix}"),
                "",
                body,
                "local",
                Some("retained-lease"),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, "OWNER_RECONCILIATION_REQUIRED");
    }
    assert_eq!(std::fs::read(project.join("readme.txt")).unwrap(), before);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runtime_leases")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        1
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn failed_project_file_audit_does_not_silently_commit_file_bytes() {
    let temporary = tempfile::tempdir().unwrap();
    std::fs::create_dir(temporary.path().join("manager")).unwrap();
    let engine = Engine::open(&temporary.path().join("manager"))
        .await
        .unwrap();
    let project = temporary.path().join("月见 文件事务");
    instance_fixture(&engine, &project).await;
    let route = format!("instances/{FIXTURE_INSTANCE}/files");
    let before = call(
        &engine,
        "POST",
        &format!("{route}/read"),
        json!({"path":"readme.txt","confirmed":true}),
        Some("file-read"),
    )
    .await;
    sqlx::raw_sql("CREATE TRIGGER fixture_file_audit_failure BEFORE INSERT ON events WHEN NEW.event_type='instance.fileEdited' BEGIN SELECT RAISE(ABORT,'injected file audit failure'); END;").execute(engine.pool()).await.unwrap();
    let outcome = engine.call("POST", &format!("/api/v1/{route}/write"), "", json!({"path":"readme.txt","confirmed":true,"content":"新测试内容\n","expectedSha256":before["sha256"]}), "local", Some("file-audit-fault")).await;
    assert!(outcome.is_err());
    assert_eq!(
        std::fs::read_to_string(project.join("readme.txt")).unwrap(),
        before["content"].as_str().unwrap(),
        "A failed mutation changed the project without a durable receipt or audit"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM idempotency WHERE key='file-audit-fault'"
        )
        .fetch_one(engine.pool())
        .await
        .unwrap(),
        0
    );
    engine.shutdown().await.unwrap();
}
