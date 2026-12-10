#![cfg(windows)]

use std::{fs, path::Path, time::Duration};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{
    ConnectOptions, Connection, SqliteConnection,
    sqlite::{SqliteConnectOptions, SqliteJournalMode},
};
use tsukimi_core::{CoreError, Engine};
use tsukimi_framework::ProjectRoot;

const INSTANCE: &str = "a6000000000000000000000000000001";
const LIVE: &str = "data/db/历史.record";
const RESTORED: &str = "data/db/已恢复.sqlite";

async fn seed_instance(engine: &Engine, project: &Path) {
    fs::create_dir_all(project.join("data/db")).unwrap();
    let root = ProjectRoot::open(project).unwrap();
    sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES (?,'Phase 06 isolated SQLite fixture','trss',?,'{}','stopped','stopped','unavailable',0)")
        .bind(INSTANCE).bind(root.path().to_str().unwrap()).execute(engine.pool()).await.unwrap();
    sqlx::query("INSERT INTO instance_details(instance_id,canonical_key,inspection,configuration,updated_at) VALUES (?,?,'{}','{}',0)")
        .bind(INSTANCE).bind(root.identity()).execute(engine.pool()).await.unwrap();
}

async fn request(
    engine: &Engine,
    principal: &str,
    route: &str,
    body: Value,
    key: &str,
) -> Result<Value, CoreError> {
    engine
        .call(
            "POST",
            &format!("/api/v1/instances/{INSTANCE}/{route}"),
            "",
            body,
            principal,
            Some(key),
        )
        .await
}

async fn local(engine: &Engine, route: &str, body: Value, key: &str) -> Value {
    request(engine, "local", route, body, key).await.unwrap()
}

async fn task(engine: &Engine, route: &str, body: Value, key: &str) -> (String, Value) {
    let accepted = local(engine, route, body, key).await;
    let id = accepted["taskId"].as_str().unwrap().to_owned();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let state = engine
            .call(
                "GET",
                &format!("/api/v1/tasks/{id}"),
                "",
                Value::Null,
                "local",
                None,
            )
            .await
            .unwrap();
        if matches!(
            state["state"].as_str(),
            Some("succeeded" | "failed" | "interrupted" | "cancelled")
        ) {
            return (id, state);
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "Native SQLite task did not settle"
        );
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

fn restore_request(backup_id: &Value, target: &str, preview: &Value) -> Value {
    json!({"backupId":backup_id,"targetPath":target,"revision":preview["revision"],"confirmed":true,"confirmedSensitive":true})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sqlite_live_wal_query_export_backup_restore_and_compensation() {
    let temporary = tempfile::Builder::new()
        .prefix("t6-sqlite-月见-")
        .tempdir()
        .unwrap();
    let owner = tsukimi_local::LocalOwner::acquire(&temporary.path().join("私有 owner")).unwrap();
    let engine = Engine::open(owner.root()).await.unwrap();
    let project = temporary.path().join("中文 数据实例");
    seed_instance(&engine, &project).await;
    let path = project.join(LIVE);
    let mut writer = SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .pragma("wal_autocheckpoint", "0")
        .connect()
        .await
        .unwrap();
    sqlx::raw_sql("CREATE TABLE events(label TEXT NOT NULL, payload BLOB, counter INTEGER, real_value REAL); CREATE INDEX events_label ON events(label); CREATE VIEW read_only_view AS SELECT label FROM events; CREATE TABLE keyed(key TEXT PRIMARY KEY, value TEXT) WITHOUT ROWID;")
        .execute(&mut writer).await.unwrap();
    let checkpoint: (i64, i64, i64) = sqlx::query_as("PRAGMA wal_checkpoint(TRUNCATE)")
        .fetch_one(&mut writer)
        .await
        .unwrap();
    assert_eq!(checkpoint.0, 0);
    let original_main = fs::read(&path).unwrap();
    let private_value = format!("=isolated row {}", std::process::id());
    sqlx::query("INSERT INTO events(rowid,label,payload,counter,real_value) VALUES(702,?,?,9007199254740993,1.2345678901234567),(812,'oversized',zeroblob(600),0,NULL)")
        .bind(&private_value).bind(vec![0u8, 255, 123]).execute(&mut writer).await.unwrap();
    sqlx::query("INSERT INTO keyed(key,value) VALUES('z','后'),('a','先')")
        .execute(&mut writer)
        .await
        .unwrap();
    assert_eq!(
        fs::read(&path).unwrap(),
        original_main,
        "WAL fixture data must not exist in the main file before the backup"
    );
    let wal = project.join(format!("{LIVE}-wal"));
    assert!(fs::metadata(&wal).unwrap().len() > 32);
    let original_wal = fs::read(&wal).unwrap();
    fs::write(
        project.join("data/db/misleading.sqlite"),
        "This is not SQLite",
    )
    .unwrap();
    fs::write(project.join("data/db/credentials.db"), &original_main).unwrap();
    fs::write(project.join("outside.sqlite"), &original_main).unwrap();

    let scan = local(
        &engine,
        "database/sqlite/scan",
        json!({"confirmedSensitive":true}),
        "discover-database",
    )
    .await;
    assert_eq!(scan["limited"], false);
    assert_eq!(
        scan["items"].as_array().unwrap().len(),
        1,
        "Only a bounded in-scope SQLite header qualifies"
    );
    assert_eq!(scan["items"][0]["path"], LIVE);
    assert_eq!(scan["items"][0]["journalMode"], "wal");
    let denied = request(
        &engine,
        "local",
        "database/sqlite/scan",
        json!({"confirmedSensitive":false}),
        "denied-database",
    )
    .await
    .unwrap_err();
    assert_eq!(denied.code, "SQLITE_SENSITIVE_AUTHORIZATION_REQUIRED");
    let denied = request(
        &engine,
        "admin",
        "database/sqlite/scan",
        json!({"confirmedSensitive":true}),
        "remote-database",
    )
    .await
    .unwrap_err();
    assert_eq!(denied.status, 403);
    let schema = local(
        &engine,
        "database/sqlite/schema",
        json!({"path":LIVE,"confirmedSensitive":true}),
        "inspect-schema",
    )
    .await;
    assert_eq!(schema["tables"].as_array().unwrap().len(), 2);
    assert_eq!(schema["tables"][0]["name"], "events");
    assert_eq!(
        schema["tables"][0]["indexes"][0]["columns"],
        json!(["label"])
    );
    let base_query =
        json!({"path":LIVE,"table":"events","limit":1,"offset":0,"confirmedSensitive":true});
    let page = local(
        &engine,
        "database/sqlite/query",
        base_query.clone(),
        "query-first-page",
    )
    .await;
    assert_eq!(page["nextOffset"], 1);
    assert_eq!(
        page["rows"][0][0],
        json!({"kind":"text","value":private_value,"truncated":false})
    );
    assert_eq!(
        page["rows"][0][1],
        json!({"kind":"blob","value":"00ff7b","truncated":false})
    );
    assert_eq!(
        page["rows"][0][2],
        json!({"kind":"integer","value":"9007199254740993","truncated":false})
    );
    assert_eq!(
        page["rows"][0][3]["value"]
            .as_str()
            .unwrap()
            .parse::<f64>()
            .unwrap(),
        1.234_567_890_123_456_7
    );
    let mut csv = base_query.clone();
    csv["format"] = json!("csv");
    let exported = local(&engine, "database/sqlite/export", csv.clone(), "export-csv").await;
    assert!(
        exported["content"]
            .as_str()
            .unwrap()
            .contains(&format!("\"'{private_value}\""))
    );
    assert!(
        exported["content"]
            .as_str()
            .unwrap()
            .contains("blob:hex:00ff7b")
    );
    let mut json_export = base_query.clone();
    json_export["format"] = json!("json");
    let exported = local(
        &engine,
        "database/sqlite/export",
        json_export,
        "export-json",
    )
    .await;
    assert_eq!(
        serde_json::from_str::<Value>(exported["content"].as_str().unwrap()).unwrap(),
        page
    );
    let mut second_query = base_query.clone();
    second_query["offset"] = json!(1);
    let second_page = local(
        &engine,
        "database/sqlite/query",
        second_query,
        "query-second-page",
    )
    .await;
    assert_eq!(second_page["rows"][0][1]["truncated"], true);
    csv["offset"] = json!(1);
    assert_eq!(
        request(
            &engine,
            "local",
            "database/sqlite/export",
            csv,
            "truncated-export"
        )
        .await
        .unwrap_err()
        .code,
        "SQLITE_EXPORT_CELL_LIMIT"
    );
    let mut invalid = base_query.clone();
    invalid["sql"] = json!("SELECT 1");
    assert_eq!(
        request(
            &engine,
            "local",
            "database/sqlite/query",
            invalid,
            "no-arbitrary-sql"
        )
        .await
        .unwrap_err()
        .status,
        400
    );
    let ordered = local(
        &engine,
        "database/sqlite/query",
        json!({"path":LIVE,"table":"keyed","limit":1,"offset":0,"confirmedSensitive":true}),
        "without-rowid",
    )
    .await;
    assert_eq!(ordered["rows"][0][0]["value"], "a");
    assert_eq!(request(&engine, "local", "database/sqlite/query", json!({"path":LIVE,"table":"read_only_view","limit":1,"offset":0,"confirmedSensitive":true}), "view-denied").await.unwrap_err().code, "SQLITE_TABLE_UNSUPPORTED");

    assert_eq!(
        local(
            &engine,
            "backups/sqlite/list",
            json!({"confirmedSensitive":true}),
            "empty-backup-list"
        )
        .await,
        json!({"items":[]})
    );
    sqlx::query("UPDATE instances SET observed_state='running' WHERE id=?")
        .bind(INSTANCE)
        .execute(engine.pool())
        .await
        .unwrap();
    sqlx::raw_sql(
        "BEGIN IMMEDIATE; INSERT INTO events(rowid,label,counter) VALUES(902,'uncommitted',33);",
    )
    .execute(&mut writer)
    .await
    .unwrap();
    let (backup_id, saved) = task(
        &engine,
        "backups/sqlite/create",
        json!({"path":LIVE,"confirmed":true,"confirmedSensitive":true}),
        "online-backup",
    )
    .await;
    assert_eq!(saved["state"], "succeeded", "{:?}", saved["error"]);
    let backup = &saved["result"];
    assert_eq!(backup["backupId"], backup_id);
    assert_eq!(backup["formatVersion"], 1);
    assert_eq!(backup["consistency"], "sqlite_online_backup");
    let artifact = owner
        .root()
        .join(format!("backups/instance-sqlite/{INSTANCE}/{backup_id}"));
    let saved_bytes = fs::read(artifact.join("snapshot.sqlite")).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(&saved_bytes)),
        backup["sha256"]
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(artifact.join("manifest.json")).unwrap())
            .unwrap(),
        *backup
    );
    assert_eq!(fs::read_dir(&artifact).unwrap().count(), 2);
    assert_eq!(
        fs::read(&path).unwrap(),
        original_main,
        "Backing up WAL must not checkpoint the source"
    );
    assert_eq!(fs::read(&wal).unwrap(), original_wal);
    sqlx::query("ROLLBACK").execute(&mut writer).await.unwrap();
    assert_eq!(
        local(
            &engine,
            "backups/sqlite/list",
            json!({"confirmedSensitive":true}),
            "listed-backup"
        )
        .await["items"][0],
        *backup
    );

    let preview = local(
        &engine,
        "backups/sqlite/preview",
        json!({"backupId":backup_id,"targetPath":RESTORED,"confirmedSensitive":true}),
        "restore-preview",
    )
    .await;
    assert_eq!(preview["conflict"], "none");
    assert_eq!(preview["requiresStopped"], true);
    assert_eq!(
        request(
            &engine,
            "local",
            "backups/sqlite/restore",
            restore_request(&backup["backupId"], RESTORED, &preview),
            "restore-while-running"
        )
        .await
        .unwrap_err()
        .code,
        "INSTANCE_ACTIVE"
    );
    sqlx::query("UPDATE events SET counter=10 WHERE rowid=702")
        .execute(&mut writer)
        .await
        .unwrap();
    writer.close().await.unwrap();
    sqlx::query("UPDATE instances SET observed_state='stopped' WHERE id=?")
        .bind(INSTANCE)
        .execute(engine.pool())
        .await
        .unwrap();
    let (_, restored) = task(
        &engine,
        "backups/sqlite/restore",
        restore_request(&backup["backupId"], RESTORED, &preview),
        "restore-confirmed",
    )
    .await;
    assert_eq!(restored["state"], "succeeded", "{:?}", restored["error"]);
    assert_eq!(fs::read(project.join(RESTORED)).unwrap(), saved_bytes);
    let mut copy = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(project.join(RESTORED))
            .immutable(true)
            .read_only(true),
    )
    .await
    .unwrap();
    let row: (i64, i64) = sqlx::query_as("SELECT rowid,counter FROM events WHERE rowid=702")
        .fetch_one(&mut copy)
        .await
        .unwrap();
    assert_eq!(row, (702, 9_007_199_254_740_993));
    let uncommitted: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM events WHERE rowid=902")
        .fetch_one(&mut copy)
        .await
        .unwrap();
    assert_eq!(uncommitted, 0);
    copy.close().await.unwrap();
    let conflict = local(
        &engine,
        "backups/sqlite/preview",
        json!({"backupId":backup_id,"targetPath":RESTORED,"confirmedSensitive":true}),
        "occupied-preview",
    )
    .await;
    assert_eq!(conflict["conflict"], "occupied");
    let (_, occupied) = task(
        &engine,
        "backups/sqlite/restore",
        restore_request(&backup["backupId"], RESTORED, &conflict),
        "occupied-refused",
    )
    .await;
    assert_eq!(occupied["error"]["code"], "SQLITE_RESTORE_TARGET_OCCUPIED");
    assert_eq!(fs::read(project.join(RESTORED)).unwrap(), saved_bytes);

    let failing_target = "data/db/未发布.sqlite";
    let preview = local(
        &engine,
        "backups/sqlite/preview",
        json!({"backupId":backup_id,"targetPath":failing_target,"confirmedSensitive":true}),
        "failure-preview",
    )
    .await;
    sqlx::raw_sql("CREATE TRIGGER native_restore_audit_failure BEFORE INSERT ON audit WHEN NEW.action='instance.sqliteRestored' BEGIN SELECT RAISE(ABORT,'owned test failure'); END;")
        .execute(engine.pool()).await.unwrap();
    let (_, failed) = task(
        &engine,
        "backups/sqlite/restore",
        restore_request(&backup["backupId"], failing_target, &preview),
        "compensate-restore",
    )
    .await;
    assert_eq!(failed["state"], "failed", "{:?}", failed["error"]);
    assert!(
        !project.join(failing_target).exists(),
        "An unaudited restore was exposed"
    );
    assert!(
        !fs::read_dir(project.join("data/db"))
            .unwrap()
            .flatten()
            .any(|entry| entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.ends_with(".tmp")))
    );
    assert_eq!(
        fs::read(artifact.join("snapshot.sqlite")).unwrap(),
        saved_bytes
    );

    sqlx::raw_sql("CREATE TABLE native_backup_parent(id INTEGER PRIMARY KEY); CREATE TABLE native_backup_child(parent_id INTEGER REFERENCES native_backup_parent(id) DEFERRABLE INITIALLY DEFERRED); CREATE TRIGGER native_backup_commit_failure AFTER INSERT ON audit WHEN NEW.action='instance.sqliteBackedUp' BEGIN INSERT INTO native_backup_child VALUES (1); END;")
        .execute(engine.pool()).await.unwrap();
    let (failed_id, failed_commit) = task(
        &engine,
        "backups/sqlite/create",
        json!({"path":LIVE,"confirmed":true,"confirmedSensitive":true}),
        "deferred-backup-failure",
    )
    .await;
    assert_eq!(failed_commit["state"], "failed", "{failed_commit:?}");
    assert!(failed_commit["result"].is_null());
    assert_eq!(fs::read_dir(artifact.parent().unwrap()).unwrap().count(), 1);
    assert!(!artifact.parent().unwrap().join(&failed_id).exists());
    assert_eq!(
        local(
            &engine,
            "backups/sqlite/list",
            json!({"confirmedSensitive":true}),
            "only-committed-backups"
        )
        .await["items"],
        json!([backup])
    );

    let mut corrupted = saved_bytes;
    corrupted[511] ^= 1;
    fs::write(artifact.join("snapshot.sqlite"), corrupted).unwrap();
    assert_eq!(
        request(
            &engine,
            "local",
            "backups/sqlite/preview",
            json!({"backupId":backup_id,"targetPath":failing_target,"confirmedSensitive":true}),
            "tampered-archive"
        )
        .await
        .unwrap_err()
        .code,
        "SQLITE_BACKUP_INTEGRITY"
    );
    let idempotency: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM idempotency WHERE response LIKE ?")
            .bind(format!("%{private_value}%"))
            .fetch_one(engine.pool())
            .await
            .unwrap();
    assert_eq!(
        idempotency, 0,
        "Sensitive database query data must not enter the durable idempotency table"
    );
    engine.shutdown().await.unwrap();
    eprintln!(
        "sqliteNative windows=true walSourceUncheckpointed=true walBytesUnchanged=true immutableArchive=true uncommittedRowExcluded=true preservedRowid=702 intact64Bit=true boundedExport=true restoreConflictProtected=true auditFailureCompensated=true deferredCommitCompensated=true tamperedArchiveRefused=true"
    );
}
