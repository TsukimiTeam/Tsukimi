use std::time::Duration;

use serde_json::{Value, json};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tsukimi_core::Engine;

const FIXTURE_RESOURCE: &str = "fixture-runtime-recovery";
const FIXTURE_COMMITTED_RUNTIME_ID: &str = "feed0000000000000000000000000001";

fn committed_result_fixture() -> Value {
    json!({"runtimeIds":[FIXTURE_COMMITTED_RUNTIME_ID]})
}

async fn seed_task_fixture(
    connection: &mut SqliteConnection,
    id: &str,
    kind: &str,
    state: &str,
    spec: Value,
    result: &Value,
) {
    sqlx::query("INSERT INTO tasks(id,kind,state,attempt,resource,actor,spec,completed,total,created_at,updated_at,result) VALUES (?,?,?,1,?,'local',?,0,4096,0,0,?)")
        .bind(id)
        .bind(kind)
        .bind(state)
        .bind(FIXTURE_RESOURCE)
        .bind(spec.to_string())
        .bind(result.to_string())
        .execute(connection)
        .await
        .unwrap();
}

async fn task(engine: &Engine, id: &str) -> Value {
    engine
        .call(
            "GET",
            &format!("/api/v1/tasks/{id}"),
            "",
            Value::Null,
            "local",
            None,
        )
        .await
        .unwrap()
}

async fn wait_state(engine: &Engine, id: &str, expected: &str) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let current = task(engine, id).await;
        let state = current["state"].as_str().unwrap();
        if state == expected {
            return current;
        }
        assert!(
            !matches!(state, "succeeded" | "failed" | "cancelled" | "interrupted"),
            "Fixture unexpectedly reached a terminal state: {current}"
        );
        assert!(
            tokio::time::Instant::now() < deadline,
            "Fixture did not reach {expected}: {current}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn state_events(engine: &Engine, id: &str) -> Vec<String> {
    sqlx::query_scalar("SELECT event_type FROM events WHERE task_id=? AND event_type!='task.progress' ORDER BY seq")
        .bind(id)
        .fetch_all(engine.pool())
        .await
        .unwrap()
}

async fn assert_no_runtime_or_lock(engine: &Engine) {
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runtime_inventory")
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
}

#[tokio::test]
async fn restart_recovery_fixtures_preserve_committed_results_and_release_stale_locks() {
    let directory = tempfile::tempdir().unwrap();
    let initial = Engine::open(directory.path()).await.unwrap();
    initial.shutdown().await.unwrap();
    let mut database = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(directory.path().join("state/manager.sqlite"))
            .foreign_keys(true),
    )
    .await
    .unwrap();
    let result = committed_result_fixture();
    let states = [
        "pending",
        "running",
        "paused",
        "cancel_requested",
        "interrupted",
    ];
    let mut fixtures = Vec::new();
    for (index, state) in states.into_iter().enumerate() {
        let id = format!("{index:032x}");
        seed_task_fixture(
            &mut database,
            &id,
            "runtime.install",
            state,
            json!({"manifestIds":["fixture-missing-manifest"],"confirmed":true}),
            &result,
        )
        .await;
        if state == "running" {
            sqlx::query("INSERT INTO task_locks(resource,task_id) VALUES (?,?)")
                .bind(FIXTURE_RESOURCE)
                .bind(&id)
                .execute(&mut database)
                .await
                .unwrap();
        }
        fixtures.push((id, state));
    }
    database.close().await.unwrap();
    for _ in 0..2 {
        let reopened = Engine::open(directory.path()).await.unwrap();
        for (id, original_state) in &fixtures {
            let recovered = task(&reopened, id).await;
            assert_eq!(recovered["state"], "interrupted");
            assert_eq!(recovered["result"], result);
            if *original_state == "interrupted" {
                assert!(recovered["error"].is_null());
                assert!(state_events(&reopened, id).await.is_empty());
            } else {
                assert_eq!(recovered["error"]["code"], "OWNER_INTERRUPTED");
                assert_eq!(state_events(&reopened, id).await, ["task.interrupted"]);
            }
        }
        assert_no_runtime_or_lock(&reopened).await;
        reopened.shutdown().await.unwrap();
    }
}

#[tokio::test]
async fn unconfigured_network_probe_fixture_preserves_checkpoint_when_worker_fails() {
    let directory = tempfile::tempdir().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    let id = "00000000000000000000000000000010";
    let result = committed_result_fixture();
    seed_task_fixture(
        &mut engine.pool().acquire().await.unwrap(),
        id,
        "network.probe",
        "pending",
        json!({"source":"bridge"}),
        &result,
    )
    .await;
    let failed = wait_state(&engine, id, "failed").await;
    assert_eq!(failed["result"], result);
    assert_eq!(failed["error"]["code"], "SOURCE_NOT_CONFIGURED");
    assert_eq!(
        state_events(&engine, id).await,
        ["task.running", "task.failed"]
    );
    assert_no_runtime_or_lock(&engine).await;
    let retry = engine
        .call(
            "POST",
            &format!("/api/v1/tasks/{id}/retry"),
            "",
            json!({}),
            "local",
            Some("fixture-retry-has-independent-result"),
        )
        .await
        .unwrap();
    let retried = wait_state(&engine, retry["taskId"].as_str().unwrap(), "failed").await;
    assert_eq!(retried["retryOf"], id);
    assert_eq!(retried["attempt"], 2);
    assert!(retried["result"].is_null());
    assert_eq!(task(&engine, id).await["result"], result);
    assert_no_runtime_or_lock(&engine).await;
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn running_hash_probe_cancellation_fixture_preserves_committed_checkpoint() {
    let directory = tempfile::tempdir().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    let id = "00000000000000000000000000000020";
    let result = committed_result_fixture();
    seed_task_fixture(
        &mut engine.pool().acquire().await.unwrap(),
        id,
        "probe.sha256",
        "pending",
        json!({"blocks":4096,"delayMs":100,"resource":FIXTURE_RESOURCE}),
        &result,
    )
    .await;
    let running = wait_state(&engine, id, "running").await;
    assert_eq!(running["result"], result);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM task_locks WHERE task_id=?")
            .bind(id)
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        1
    );
    engine
        .call(
            "POST",
            &format!("/api/v1/tasks/{id}/cancel"),
            "",
            json!({}),
            "local",
            Some("fixture-cancel-running-worker"),
        )
        .await
        .unwrap();
    let cancelled = wait_state(&engine, id, "cancelled").await;
    assert_eq!(cancelled["result"], result);
    assert!(cancelled["error"].is_null());
    assert_eq!(
        state_events(&engine, id).await,
        ["task.running", "task.cancel_requested", "task.cancelled"]
    );
    assert_no_runtime_or_lock(&engine).await;
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn queued_cancellation_fixture_preserves_checkpoint_without_starting_worker() {
    let directory = tempfile::tempdir().unwrap();
    let engine = Engine::open(directory.path()).await.unwrap();
    let id = "00000000000000000000000000000030";
    let result = committed_result_fixture();
    seed_task_fixture(
        &mut engine.pool().acquire().await.unwrap(),
        id,
        "runtime.install",
        "cancel_requested",
        json!({"manifestIds":["fixture-missing-manifest"],"confirmed":true}),
        &result,
    )
    .await;
    let cancelled = wait_state(&engine, id, "cancelled").await;
    assert_eq!(cancelled["result"], result);
    assert_eq!(state_events(&engine, id).await, ["task.cancelled"]);
    assert_no_runtime_or_lock(&engine).await;
    assert!(!directory.path().join("runtimes").exists());
    engine.shutdown().await.unwrap();
}
