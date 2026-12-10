use std::{
    process::{Child, Command, Stdio},
    time::Duration,
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Connection, Row, SqliteConnection, sqlite::SqliteConnectOptions};
use tempfile::TempDir;
use tsukimi_core::{Engine, TaskState};

async fn request(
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

async fn wait_state(engine: &Engine, id: &str, states: &[&str]) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(12);
    loop {
        let task = request(engine, "GET", &format!("tasks/{id}"), Value::Null, None).await;
        if states.contains(&task["state"].as_str().unwrap()) {
            return task;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "Task failed to reach {states:?}: {task}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn settings_idempotency_survives_restart_with_atomic_events() {
    let directory = TempDir::new().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    let input =
        json!({"locale":"en","theme":"dark","onboardingComplete":true,"runtimeRoot":"runtimes"});
    let changed = request(
        &engine,
        "PUT",
        "settings",
        input.clone(),
        Some("settings-one"),
    )
    .await;
    assert_eq!(changed["revision"], 1);
    assert_eq!(
        request(
            &engine,
            "PUT",
            "settings",
            input.clone(),
            Some("settings-one")
        )
        .await,
        changed
    );
    let conflicting = engine
        .call(
            "PUT",
            "/api/v1/settings",
            "",
            json!({"locale":"zh-CN"}),
            "local",
            Some("settings-one"),
        )
        .await
        .unwrap_err();
    assert_eq!(conflicting.code, "IDEMPOTENCY_CONFLICT");
    let stale = engine
        .call(
            "PUT",
            "/api/v1/settings",
            "",
            json!({"revision":0,"theme":"light"}),
            "local",
            Some("stale"),
        )
        .await
        .unwrap_err();
    assert_eq!(stale.code, "SETTINGS_CONFLICT");
    let counts = sqlx::query("SELECT (SELECT COUNT(*) FROM events) events, (SELECT COUNT(*) FROM audit) audit, (SELECT COUNT(*) FROM idempotency) keys")
        .fetch_one(engine.pool()).await.unwrap();
    assert_eq!(counts.get::<i64, _>("events"), 1);
    assert_eq!(counts.get::<i64, _>("audit"), 1);
    assert_eq!(counts.get::<i64, _>("keys"), 1);
    engine.shutdown().await.unwrap();
    let reopened = Engine::open(directory.path()).await.unwrap();
    assert_eq!(
        request(&reopened, "GET", "settings", Value::Null, None).await,
        changed
    );
    assert_eq!(
        request(&reopened, "PUT", "settings", input, Some("settings-one")).await,
        changed
    );
    reopened.shutdown().await.unwrap();
}

#[tokio::test]
async fn concurrent_same_key_commits_once_and_backup_is_consistent() {
    let directory = TempDir::new().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    let mut calls = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let clone = engine.clone();
        calls.spawn(async move {
            request(
                &clone,
                "PUT",
                "settings",
                json!({"theme":"dark"}),
                Some("shared-key"),
            )
            .await
        });
    }
    while let Some(result) = calls.join_next().await {
        assert_eq!(result.unwrap()["revision"], 1);
    }
    let backup = engine.backup().await.unwrap();
    let mut saved = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(&backup)
            .read_only(true),
    )
    .await
    .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, String>("PRAGMA integrity_check")
            .fetch_one(&mut saved)
            .await
            .unwrap(),
        "ok"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT revision FROM settings")
            .fetch_one(&mut saved)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM audit")
            .fetch_one(&mut saved)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM events")
            .fetch_one(&mut saved)
            .await
            .unwrap(),
        1
    );
    saved.close().await.unwrap();
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn viewer_redaction_and_filtered_cursor_are_consistent() {
    let directory = TempDir::new().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    request(
        &engine,
        "PUT",
        "settings",
        json!({"runtimeRoot":"private-preference"}),
        Some("settings"),
    )
    .await;
    let project = directory.path().join("月见 项目");
    let instance = request(
        &engine,
        "POST",
        "instances",
        json!({
            "name":"月见","framework":"custom","projectPath":project,"overrides":{"theme":"dark"}
        }),
        Some("instance"),
    )
    .await;
    assert!(!project.exists());
    assert_eq!(instance["desiredState"], "stopped");
    assert_eq!(instance["observedState"], "unknown");
    assert_eq!(instance["bridgeConnectivity"], "unavailable");
    assert_eq!(instance["effectiveSettings"]["theme"], "dark");
    let first = engine
        .call(
            "GET",
            "/api/v1/events",
            "after=0&limit=1",
            Value::Null,
            "viewer",
            None,
        )
        .await
        .unwrap();
    assert_eq!(first, json!({"items":[],"cursor":1,"hasMore":true}));
    let second = engine
        .call(
            "GET",
            "/api/v1/events",
            "after=1&limit=1",
            Value::Null,
            "viewer",
            None,
        )
        .await
        .unwrap();
    assert_eq!(second["items"][0]["type"], "instance.registered");
    assert_eq!(second["cursor"], 2);
    let snapshot = engine
        .call("GET", "/api/v1/snapshot", "", Value::Null, "viewer", None)
        .await
        .unwrap();
    assert_eq!(snapshot["settings"], Value::Null);
    assert_eq!(snapshot["instances"][0]["effectiveSettings"], Value::Null);
    assert_eq!(snapshot["instances"][0]["overrides"], json!({}));
    assert!(!snapshot.to_string().contains("private-preference"));
    assert_eq!(snapshot["cursor"], 2);
    assert_eq!(
        engine
            .call("GET", "/api/v1/settings", "", Value::Null, "viewer", None)
            .await
            .unwrap_err()
            .status,
        403
    );
    assert_eq!(
        engine
            .call(
                "POST",
                "/api/v1/tasks/probe",
                "",
                json!({}),
                "viewer",
                Some("no")
            )
            .await
            .unwrap_err()
            .status,
        403
    );
    assert_eq!(
        engine
            .call(
                "GET",
                "/api/v1/events",
                "after=999",
                Value::Null,
                "local",
                None
            )
            .await
            .unwrap_err()
            .code,
        "RESYNC_REQUIRED"
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn real_probe_hash_matches_independent_golden_and_rejects_shell() {
    let directory = TempDir::new().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    let invalid = engine
        .call(
            "POST",
            "/api/v1/tasks/probe",
            "",
            json!({"shell":"whoami"}),
            "local",
            Some("bad"),
        )
        .await
        .unwrap_err();
    assert_eq!(invalid.code, "VALIDATION_ERROR");
    let task = request(
        &engine,
        "POST",
        "tasks/probe",
        json!({"blocks":3,"delayMs":0}),
        Some("hash"),
    )
    .await;
    let id = task["taskId"].as_str().unwrap();
    let done = wait_state(&engine, id, &["succeeded", "failed"]).await;
    assert_eq!(done["state"], "succeeded");
    assert_eq!(
        done["progress"],
        json!({"completed":3,"total":3,"unit":"blocks"})
    );
    assert_eq!(
        done["result"]["sha256"],
        "e24ad3d7fa0f43835f2ab09363d3e06cb1803e2c6802ffd4822069b6d6ca4f4c"
    );
    assert_eq!(
        request(
            &engine,
            "POST",
            "tasks/probe",
            json!({"blocks":3,"delayMs":0}),
            Some("hash")
        )
        .await,
        task
    );
    assert_eq!(
        engine
            .call(
                "POST",
                &format!("/api/v1/tasks/{id}/retry"),
                "",
                json!({}),
                "local",
                Some("bad-retry")
            )
            .await
            .unwrap_err()
            .code,
        "INVALID_TASK_STATE"
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn cancellation_retry_and_resource_parallelism_use_persistent_locks() {
    let directory = TempDir::new().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    let input = json!({"blocks":4096,"delayMs":100,"resource":"resource-a"});
    let first = request(&engine, "POST", "tasks/probe", input.clone(), Some("first")).await;
    let first_id = first["taskId"].as_str().unwrap();
    wait_state(&engine, first_id, &["running"]).await;
    let second = request(&engine, "POST", "tasks/probe", input, Some("second")).await;
    let second_id = second["taskId"].as_str().unwrap();
    let third = request(
        &engine,
        "POST",
        "tasks/probe",
        json!({"blocks":4096,"delayMs":100,"resource":"resource-b"}),
        Some("third"),
    )
    .await;
    let third_id = third["taskId"].as_str().unwrap();
    wait_state(&engine, third_id, &["running"]).await;
    assert_eq!(
        request(
            &engine,
            "GET",
            &format!("tasks/{second_id}"),
            Value::Null,
            None
        )
        .await["state"],
        "pending"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM task_locks")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        2
    );
    for (id, key) in [
        (first_id, "cancel-first"),
        (second_id, "cancel-second"),
        (third_id, "cancel-third"),
    ] {
        request(
            &engine,
            "POST",
            &format!("tasks/{id}/cancel"),
            json!({}),
            Some(key),
        )
        .await;
        wait_state(&engine, id, &["cancelled"]).await;
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM task_locks")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        0
    );
    let retry = request(
        &engine,
        "POST",
        &format!("tasks/{first_id}/retry"),
        json!({}),
        Some("retry"),
    )
    .await;
    let retry_id = retry["taskId"].as_str().unwrap();
    assert_ne!(retry_id, first_id);
    let retry_task = request(
        &engine,
        "GET",
        &format!("tasks/{retry_id}"),
        Value::Null,
        None,
    )
    .await;
    assert_eq!(retry_task["attempt"], 2);
    assert_eq!(retry_task["retryOf"], first_id);
    request(
        &engine,
        "POST",
        &format!("tasks/{retry_id}/cancel"),
        json!({}),
        Some("cancel-retry"),
    )
    .await;
    wait_state(&engine, retry_id, &["cancelled"]).await;
    assert_eq!(
        request(
            &engine,
            "GET",
            &format!("tasks/{first_id}"),
            Value::Null,
            None
        )
        .await["state"],
        "cancelled"
    );
    engine.shutdown().await.unwrap();
}

struct KillOnDrop(Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
async fn actual_owner_process_death_recovers_interrupted_task() {
    const ROOT_VARIABLE: &str = "TSUKIMI_CORE_CRASH_FIXTURE_ROOT";
    if let Some(root) = std::env::var_os(ROOT_VARIABLE) {
        let root = std::path::PathBuf::from(root);
        let engine = Engine::open(&root).await.unwrap();
        let created = request(
            &engine,
            "POST",
            "tasks/probe",
            json!({"blocks":4096,"delayMs":100}),
            Some("crash-fixture"),
        )
        .await;
        let id = created["taskId"].as_str().unwrap();
        wait_state(&engine, id, &["running"]).await;
        std::fs::write(root.join("ready-task"), id).unwrap();
        std::future::pending::<()>().await;
        return;
    }
    let directory = TempDir::new().unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "actual_owner_process_death_recovers_interrupted_task",
            "--nocapture",
        ])
        .env(ROOT_VARIABLE, directory.path())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut owned = KillOnDrop(child);
    let marker = directory.path().join("ready-task");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while !marker.exists() {
        assert!(
            owned.0.try_wait().unwrap().is_none(),
            "Child exited before readiness"
        );
        assert!(
            tokio::time::Instant::now() < deadline,
            "Child readiness timed out"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let id = std::fs::read_to_string(marker).unwrap();
    owned.0.kill().unwrap();
    owned.0.wait().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    let recovered = request(&engine, "GET", &format!("tasks/{id}"), Value::Null, None).await;
    assert_eq!(recovered["state"], "interrupted");
    assert_eq!(recovered["error"]["code"], "OWNER_INTERRUPTED");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM task_locks")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        0
    );
    let events = request(&engine, "GET", "events", Value::Null, None).await;
    assert!(
        events["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["type"] == "task.interrupted")
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn known_schema_upgrade_backs_up_and_future_schema_is_refused() {
    let directory = TempDir::new().unwrap();
    let state = directory.path().join("state");
    std::fs::create_dir(&state).unwrap();
    let database = state.join("manager.sqlite");
    let mut old = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(&database)
            .create_if_missing(true),
    )
    .await
    .unwrap();
    let first = include_str!("../migrations/0001_initial.sql");
    sqlx::raw_sql(first).execute(&mut old).await.unwrap();
    let checksum = Sha256::digest(first.replace("\r\n", "\n").as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    sqlx::query("INSERT INTO schema_migrations(version,checksum,applied_at) VALUES (1,?,0)")
        .bind(checksum)
        .execute(&mut old)
        .await
        .unwrap();
    sqlx::query("PRAGMA user_version=1")
        .execute(&mut old)
        .await
        .unwrap();
    old.close().await.unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("PRAGMA user_version")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        14
    );
    let backups: Vec<_> = std::fs::read_dir(directory.path().join("backups"))
        .unwrap()
        .collect();
    assert_eq!(backups.len(), 1);
    sqlx::query("PRAGMA user_version=999")
        .execute(engine.pool())
        .await
        .unwrap();
    engine.shutdown().await.unwrap();
    let error = match Engine::open(directory.path()).await {
        Ok(engine) => {
            engine.shutdown().await.unwrap();
            panic!("future schema accepted")
        }
        Err(error) => error,
    };
    assert_eq!(error.code, "SCHEMA_TOO_NEW");
}

#[tokio::test]
async fn version_eight_upgrade_preserves_state_backup_and_host_identity() {
    const HISTORY: &str =
        "SELECT version,checksum,applied_at FROM schema_migrations ORDER BY version";
    const LEGACY_STATE: &str = "SELECT json_array(
        (SELECT json_group_array(json_array(singleton,revision,value)) FROM settings),
        (SELECT json_group_array(json_array(position,id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at)) FROM instances),
        (SELECT json_group_array(json_array(seq,timestamp,event_type,instance_id,task_id,data)) FROM events),
        (SELECT json_group_array(json_array(position,id,instance_id,action,sqlite_path,recurrence,missed_policy,enabled,revision,next_run_at,created_at,updated_at)) FROM schedules)
    )";
    const HOST: &str = "SELECT id FROM remote_host WHERE singleton=1";
    let directory = TempDir::new().unwrap();
    let state = directory.path().join("state");
    std::fs::create_dir(&state).unwrap();
    let mut old = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(state.join("manager.sqlite"))
            .create_if_missing(true)
            .foreign_keys(true),
    )
    .await
    .unwrap();
    let mut setup = old.begin().await.unwrap();
    for (index, migration) in [
        include_str!("../migrations/0001_initial.sql"),
        include_str!("../migrations/0002_query_indexes.sql"),
        include_str!("../migrations/0003_audit_request_id.sql"),
        include_str!("../migrations/0004_runtime_tasks.sql"),
        include_str!("../migrations/0005_instance_lifecycle.sql"),
        include_str!("../migrations/0006_bridge.sql"),
        include_str!("../migrations/0007_config_file_backups.sql"),
        include_str!("../migrations/0008_resource_history_schedules.sql"),
    ]
    .into_iter()
    .enumerate()
    {
        sqlx::raw_sql(migration).execute(&mut *setup).await.unwrap();
        let checksum = format!("{:x}", Sha256::digest(migration.replace("\r\n", "\n")));
        let version = index as i64 + 1;
        sqlx::query("INSERT INTO schema_migrations(version,checksum,applied_at) VALUES (?,?,?)")
            .bind(version)
            .bind(checksum)
            .bind(1_000 + version)
            .execute(&mut *setup)
            .await
            .unwrap();
    }
    let settings = json!({
        "schemaVersion":1,"revision":17,"locale":"en","theme":"dark","onboardingComplete":true,
        "installStrategy":"hybrid","runtimeMode":"managed","runtimeRoot":"legacy-runtimes",
        "projectRoot":null,"dataRoot":null
    });
    sqlx::query("INSERT INTO settings(singleton,revision,value) VALUES (1,17,?)")
        .bind(settings.to_string())
        .execute(&mut *setup)
        .await
        .unwrap();
    let instance_id = "1".repeat(32);
    sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES (?,'月见旧实例','custom',?,'{}','stopped','unknown','unavailable',1234)")
        .bind(&instance_id).bind(directory.path().join("旧项目").to_str().unwrap()).execute(&mut *setup).await.unwrap();
    sqlx::query("INSERT INTO events(seq,timestamp,event_type,instance_id,data) VALUES (41,1234,'instance.registered',?,'{}')")
        .bind(&instance_id).execute(&mut *setup).await.unwrap();
    sqlx::query("INSERT INTO schedules(id,instance_id,action,recurrence,missed_policy,enabled,revision,created_at,updated_at) VALUES (?,?,'restart',?,'skip',0,7,1234,2345)")
        .bind("2".repeat(32)).bind(&instance_id).bind(r#"{"kind":"interval","intervalSeconds":300}"#)
        .execute(&mut *setup).await.unwrap();
    sqlx::query("PRAGMA user_version=8")
        .execute(&mut *setup)
        .await
        .unwrap();
    setup.commit().await.unwrap();
    let prior_state: String = sqlx::query_scalar(LEGACY_STATE)
        .fetch_one(&mut old)
        .await
        .unwrap();
    let prior_history: Vec<(i64, String, i64)> =
        sqlx::query_as(HISTORY).fetch_all(&mut old).await.unwrap();
    assert_eq!(prior_history.len(), 8);
    old.close().await.unwrap();

    let engine = Engine::open(directory.path()).await.unwrap();
    let history: Vec<(i64, String, i64)> = sqlx::query_as(HISTORY)
        .fetch_all(engine.pool())
        .await
        .unwrap();
    assert_eq!(&history[..8], prior_history.as_slice());
    assert_eq!(
        history[8..].iter().map(|entry| entry.0).collect::<Vec<_>>(),
        vec![9, 10, 11, 12, 13, 14]
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("PRAGMA user_version")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        14
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>(LEGACY_STATE)
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        prior_state
    );
    assert_eq!(
        request(&engine, "GET", "settings", Value::Null, None).await,
        settings
    );
    let backup_directory = directory.path().join("backups");
    let backups = std::fs::read_dir(&backup_directory)
        .unwrap()
        .collect::<std::io::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(backups.len(), 1);
    let mut backup = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(backups[0].path())
            .read_only(true),
    )
    .await
    .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, String>("PRAGMA integrity_check")
            .fetch_one(&mut backup)
            .await
            .unwrap(),
        "ok"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("PRAGMA user_version")
            .fetch_one(&mut backup)
            .await
            .unwrap(),
        8
    );
    assert_eq!(
        sqlx::query_as::<_, (i64, String, i64)>(HISTORY)
            .fetch_all(&mut backup)
            .await
            .unwrap(),
        prior_history
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>(LEGACY_STATE)
            .fetch_one(&mut backup)
            .await
            .unwrap(),
        prior_state
    );
    assert!(
        !sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='remote_host')"
        )
        .fetch_one(&mut backup)
        .await
        .unwrap()
    );
    backup.close().await.unwrap();

    let host_id: String = sqlx::query_scalar(HOST)
        .fetch_one(engine.pool())
        .await
        .unwrap();
    let separate = TempDir::new().unwrap();
    let other = Engine::open(separate.path()).await.unwrap();
    let other_id: String = sqlx::query_scalar(HOST)
        .fetch_one(other.pool())
        .await
        .unwrap();
    for id in [&host_id, &other_id] {
        assert_eq!(id.len(), 32);
        assert!(
            id.bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        );
    }
    assert_ne!(host_id, other_id);
    assert!(
        request(&other, "GET", "instances", Value::Null, None).await["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    engine.shutdown().await.unwrap();
    drop(engine);
    let reopened = Engine::open(directory.path()).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, String>(HOST)
            .fetch_one(reopened.pool())
            .await
            .unwrap(),
        host_id
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>(HOST)
            .fetch_one(other.pool())
            .await
            .unwrap(),
        other_id
    );
    assert_eq!(std::fs::read_dir(&backup_directory).unwrap().count(), 1);
    reopened.shutdown().await.unwrap();
    other.shutdown().await.unwrap();
    println!(
        "schema 8 -> 9: settings and legacy instance/event/schedule rows preserved; pre-upgrade backup verified; host identity persists and is isolated by data root"
    );
}

#[test]
fn task_transition_rules_reject_terminal_reentry() {
    assert!(TaskState::Pending.allows(TaskState::Running));
    assert!(TaskState::Running.allows(TaskState::Paused));
    assert!(TaskState::Paused.allows(TaskState::Running));
    assert!(TaskState::CancelRequested.allows(TaskState::Cancelled));
    assert!(!TaskState::Running.allows(TaskState::Pending));
    for terminal in [
        TaskState::Succeeded,
        TaskState::Failed,
        TaskState::Cancelled,
        TaskState::Interrupted,
    ] {
        assert!(!terminal.allows(TaskState::Running));
        assert!(!terminal.allows(TaskState::Pending));
    }
}

#[tokio::test]
async fn hardlinked_database_and_sidecars_are_rejected_without_touching_target() {
    for name in [
        "manager.sqlite",
        "manager.sqlite-wal",
        "manager.sqlite-shm",
        "manager.sqlite-journal",
    ] {
        let directory = TempDir::new().unwrap();
        let state = directory.path().join("state");
        std::fs::create_dir(&state).unwrap();
        let external = directory.path().join("keep-original");
        std::fs::write(&external, b"original-user-data").unwrap();
        std::fs::hard_link(&external, state.join(name)).unwrap();
        let error = match Engine::open(directory.path()).await {
            Ok(engine) => {
                engine.shutdown().await.unwrap();
                panic!("hardlink accepted: {name}");
            }
            Err(error) => error,
        };
        assert_eq!(error.code, "UNSAFE_PATH");
        assert_eq!(std::fs::read(&external).unwrap(), b"original-user-data");
    }
}

#[tokio::test]
async fn event_failure_rolls_back_setting_audit_and_idempotency_together() {
    let directory = TempDir::new().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    sqlx::query(
        "CREATE TRIGGER refuse_test_event BEFORE INSERT ON events BEGIN SELECT RAISE(ABORT, 'injected test failure'); END",
    )
    .execute(engine.pool())
    .await
    .unwrap();
    let error = engine
        .call(
            "PUT",
            "/api/v1/settings",
            "",
            json!({"locale":"en"}),
            "local",
            Some("rollback-key"),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, "STORAGE_ERROR");
    assert!(!error.message.contains("injected"));
    let before = request(&engine, "GET", "snapshot", Value::Null, None).await;
    assert_eq!(before["cursor"], 0);
    assert_eq!(before["settings"]["revision"], 0);
    assert_eq!(before["settings"]["locale"], "zh-CN");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM audit")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        0
    );
    sqlx::query("DROP TRIGGER refuse_test_event")
        .execute(engine.pool())
        .await
        .unwrap();
    request(
        &engine,
        "PUT",
        "settings",
        json!({"locale":"en"}),
        Some("rollback-key"),
    )
    .await;
    let after = request(&engine, "GET", "snapshot", Value::Null, None).await;
    assert_eq!(after["cursor"], 1);
    assert_eq!(after["settings"]["revision"], 1);
    assert_eq!(after["settings"]["locale"], "en");
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn snapshot_state_and_high_water_share_one_read_transaction() {
    let directory = TempDir::new().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    let writer = engine.clone();
    let updates = tokio::spawn(async move {
        for revision in 0..40 {
            request(
                &writer,
                "PUT",
                "settings",
                json!({"theme":if revision % 2 == 0 {"dark"} else {"light"}}),
                Some(&format!("snapshot-{revision}")),
            )
            .await;
        }
    });
    for _ in 0..40 {
        let snapshot = request(&engine, "GET", "snapshot", Value::Null, None).await;
        assert_eq!(snapshot["cursor"], snapshot["settings"]["revision"]);
        tokio::task::yield_now().await;
    }
    updates.await.unwrap();
    let final_snapshot = request(&engine, "GET", "snapshot", Value::Null, None).await;
    assert_eq!(final_snapshot["cursor"], 40);
    assert_eq!(final_snapshot["settings"]["revision"], 40);
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn layout_defaults_follow_a_relocated_portable_root() {
    let directory = TempDir::new().unwrap();
    let original = directory.path().join("original");
    let relocated = directory.path().join("relocated");
    std::fs::create_dir(&original).unwrap();
    let engine = Engine::open(&original).await.unwrap();
    let before = engine.layout(None).await.unwrap();
    assert_eq!(before.active_data_root, original.canonicalize().unwrap());
    for (actual, name) in [
        (&before.state, "state"),
        (&before.runtimes, "runtimes"),
        (&before.instances, "instances"),
        (&before.databases, "databases"),
        (&before.cache, "cache"),
        (&before.logs, "logs"),
        (&before.backups, "backups"),
    ] {
        assert_eq!(actual, &before.active_data_root.join(name));
    }
    assert_eq!(before.preferred_data_root, before.active_data_root);
    engine.shutdown().await.unwrap();
    assert!(engine.pool().is_closed());
    assert_eq!(engine.pool().size(), 0);
    drop(engine);
    assert_eq!(original.parent(), Some(directory.path()));
    assert_eq!(relocated.parent(), Some(directory.path()));
    std::fs::rename(&original, &relocated).unwrap();
    let engine = Engine::open(&relocated).await.unwrap();
    let after = engine.layout(None).await.unwrap();
    assert_eq!(after.active_data_root, relocated.canonicalize().unwrap());
    assert_eq!(after.state, after.active_data_root.join("state"));
    assert_eq!(after.runtimes, after.active_data_root.join("runtimes"));
    assert_eq!(after.instances, after.active_data_root.join("instances"));
    assert_eq!(after.databases, after.active_data_root.join("databases"));
    assert_ne!(after.active_data_root, before.active_data_root);
    assert!(!original.exists());
    assert!(!after.runtimes.exists());
    assert!(!after.instances.exists());
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn layout_applies_global_and_instance_preferences_without_creating_external_paths() {
    let directory = TempDir::new().unwrap();
    let external_parent = TempDir::new().unwrap();
    let absolute_projects = external_parent.path().join("uncreated-projects");
    let future_data = external_parent.path().join("future-data");
    let engine = Engine::open(directory.path()).await.unwrap();
    request(
        &engine,
        "PUT",
        "settings",
        json!({
            "runtimeRoot":"managed/node",
            "projectRoot":absolute_projects,
            "dataRoot":future_data
        }),
        Some("layout-settings"),
    )
    .await;
    let global = engine.layout(None).await.unwrap();
    assert_eq!(
        global.runtimes,
        global.active_data_root.join("managed/node")
    );
    assert_eq!(global.instances, absolute_projects);
    assert_eq!(global.preferred_data_root, future_data);
    assert_eq!(global.state, global.active_data_root.join("state"));
    assert_eq!(global.databases, global.active_data_root.join("databases"));
    assert_eq!(global.backups, global.active_data_root.join("backups"));
    let instance = request(&engine,"POST","instances",json!({
        "name":"layout", "framework":"custom", "projectPath":directory.path().join("imported"),
        "overrides":{"runtimeRoot":"per-instance/runtime","projectRoot":null,"dataRoot":"future/private"}
    }),Some("layout-instance")).await;
    let scoped = engine.layout(instance["id"].as_str()).await.unwrap();
    assert_eq!(
        scoped.runtimes,
        scoped.active_data_root.join("per-instance/runtime")
    );
    assert_eq!(scoped.instances, scoped.active_data_root.join("instances"));
    assert_eq!(
        scoped.preferred_data_root,
        scoped.active_data_root.join("future/private")
    );
    assert_eq!(scoped.state, global.state);
    assert!(scoped.state.join("manager.sqlite").is_file());
    assert!(!future_data.exists());
    assert!(!absolute_projects.exists());
    assert!(!scoped.runtimes.exists());
    assert!(!scoped.preferred_data_root.exists());
    assert_eq!(
        std::fs::read_dir(external_parent.path()).unwrap().count(),
        0
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn root_validation_is_shared_by_settings_and_instance_overrides() {
    let directory = TempDir::new().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    for (index, invalid) in [
        "../outside",
        r"C:drive-relative",
        r"\\server\share",
        "a\0b",
        "a/./b",
    ]
    .iter()
    .enumerate()
    {
        let error = engine
            .call(
                "PUT",
                "/api/v1/settings",
                "",
                json!({"dataRoot":invalid}),
                "local",
                Some(&format!("invalid-global-{index}")),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, "VALIDATION_ERROR");
        let error = engine.call("POST","/api/v1/instances","",json!({
            "name":"invalid","framework":"custom","projectPath":directory.path().join(format!("instance-{index}")),
            "overrides":{"runtimeRoot":invalid}
        }),"local",Some(&format!("invalid-instance-{index}"))).await.unwrap_err();
        assert_eq!(error.code, "VALIDATION_ERROR");
    }
    assert_eq!(
        request(&engine, "GET", "settings", Value::Null, None).await["revision"],
        0
    );
    assert_eq!(
        request(&engine, "GET", "instances", Value::Null, None).await["items"],
        json!([])
    );
    assert_eq!(
        engine.layout(Some("invalid")).await.unwrap_err().code,
        "VALIDATION_ERROR"
    );
    assert_eq!(
        engine
            .layout(Some("01234567890123456789012345678901"))
            .await
            .unwrap_err()
            .code,
        "NOT_FOUND"
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn request_ids_are_isolated_and_follow_background_task_audit() {
    let directory = TempDir::new().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    let mut concurrent = tokio::task::JoinSet::new();
    for index in 0..4 {
        let engine = engine.clone();
        concurrent.spawn(async move {
            let request_id = format!("request-{index}");
            tsukimi_core::with_request_id(
                &request_id,
                engine.call(
                    "PUT",
                    "/api/v1/settings",
                    "",
                    json!({"theme":"dark"}),
                    "local",
                    Some(&request_id),
                ),
            )
            .await
            .unwrap()
        });
    }
    while let Some(result) = concurrent.join_next().await {
        result.unwrap();
    }
    let ids = sqlx::query_scalar::<_, String>(
        "SELECT request_id FROM audit WHERE action='settings.updated' ORDER BY request_id",
    )
    .fetch_all(engine.pool())
    .await
    .unwrap();
    assert_eq!(ids, ["request-0", "request-1", "request-2", "request-3"]);
    request(
        &engine,
        "PUT",
        "settings",
        json!({"theme":"light"}),
        Some("legacy-call"),
    )
    .await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM audit WHERE request_id IS NULL")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        1
    );
    let created = tsukimi_core::with_request_id(
        "probe-origin",
        engine.call(
            "POST",
            "/api/v1/tasks/probe",
            "",
            json!({"blocks":3,"delayMs":0}),
            "local",
            Some("request-probe"),
        ),
    )
    .await
    .unwrap();
    let id = created["taskId"].as_str().unwrap();
    wait_state(&engine, id, &["succeeded"]).await;
    let background_ids = sqlx::query_scalar::<_, String>(
        "SELECT request_id FROM audit WHERE resource=? ORDER BY id",
    )
    .bind(id)
    .fetch_all(engine.pool())
    .await
    .unwrap();
    assert!(background_ids.len() >= 3);
    assert!(
        background_ids
            .iter()
            .all(|request_id| request_id == "probe-origin")
    );
    let count_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM audit")
        .fetch_one(engine.pool())
        .await
        .unwrap();
    let invalid = tsukimi_core::with_request_id(
        "bad\nid",
        engine.call(
            "PUT",
            "/api/v1/settings",
            "",
            json!({"theme":"dark"}),
            "local",
            Some("rejected"),
        ),
    )
    .await
    .unwrap_err();
    assert_eq!(invalid.code, "VALIDATION_ERROR");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM audit")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        count_before
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn version_two_upgrade_preserves_old_audit_with_nullable_request_id() {
    let directory = TempDir::new().unwrap();
    let state = directory.path().join("state");
    std::fs::create_dir(&state).unwrap();
    let mut old = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(state.join("manager.sqlite"))
            .create_if_missing(true),
    )
    .await
    .unwrap();
    for (index, migration) in [
        include_str!("../migrations/0001_initial.sql"),
        include_str!("../migrations/0002_query_indexes.sql"),
    ]
    .iter()
    .enumerate()
    {
        sqlx::raw_sql(*migration).execute(&mut old).await.unwrap();
        let checksum = Sha256::digest(migration.replace("\r\n", "\n").as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        sqlx::query("INSERT INTO schema_migrations(version,checksum,applied_at) VALUES (?,?,0)")
            .bind(index as i64 + 1)
            .bind(checksum)
            .execute(&mut old)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO audit(timestamp,actor,action,outcome) VALUES (123,'local','legacy.check','success')")
        .execute(&mut old).await.unwrap();
    sqlx::query("PRAGMA user_version=2")
        .execute(&mut old)
        .await
        .unwrap();
    old.close().await.unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("PRAGMA user_version")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        14
    );
    let row = sqlx::query("SELECT timestamp,action,request_id FROM audit")
        .fetch_one(engine.pool())
        .await
        .unwrap();
    assert_eq!(row.get::<i64, _>("timestamp"), 123);
    assert_eq!(row.get::<String, _>("action"), "legacy.check");
    assert_eq!(row.get::<Option<String>, _>("request_id"), None);
    assert_eq!(
        std::fs::read_dir(directory.path().join("backups"))
            .unwrap()
            .count(),
        1
    );
    engine.shutdown().await.unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn symlink_state_directory_is_rejected_without_touching_target() {
    let directory = TempDir::new().unwrap();
    let other = TempDir::new().unwrap();
    std::os::unix::fs::symlink(other.path(), directory.path().join("state")).unwrap();
    let error = match Engine::open(directory.path()).await {
        Ok(engine) => {
            engine.shutdown().await.unwrap();
            panic!("state symlink accepted");
        }
        Err(error) => error,
    };
    assert_eq!(error.code, "UNSAFE_PATH");
    assert_eq!(std::fs::read_dir(other.path()).unwrap().count(), 0);
}
