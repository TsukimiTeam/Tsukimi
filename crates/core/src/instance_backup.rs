use std::{
    collections::HashSet,
    fs::File,
    io::{Read, Seek, Write},
    path::Path,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Row, Sqlite, SqliteConnection, Transaction, sqlite::SqliteRow};
use tsukimi_framework::ProjectRoot;
use tsukimi_runtime::{CancellationToken, InstanceArchive, InstanceStage, instance_redis_snapshot};

use crate::{
    CoreError, Engine, Result,
    config_files::ensure_project_idle,
    hex,
    instance_types::InstanceConfiguration,
    instances::{
        blocking, cancelled, configuration, detail, ensure_work_active, input, open_registered,
        require_confirmation, work_instance_id,
    },
    now,
    reads::valid_id,
    record,
    sqlite_data::scoped_project,
    tasks::Work,
    writes::create_work,
};

pub(crate) mod migration;

const CREATE: &str = "instance.snapshotCreate";
const RESTORE: &str = "instance.snapshotRestore";
const MAX_SNAPSHOTS: i64 = 16;
const MAX_ENTRIES: usize = 32_768;
const MAX_BYTES: u64 = 8 * 1024 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Sensitive {
    confirmed_sensitive: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Create {
    confirmed: bool,
    confirmed_sensitive: bool,
    confirmed_offline: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Restore {
    backup_id: String,
    sha256: String,
    name: String,
    confirmed: bool,
    confirmed_sensitive: bool,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Receipt {
    backup_id: String,
    sha256: String,
    bytes: u64,
    entries: usize,
    redis_included: bool,
    created_at: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    format_version: u32,
    instance_id: String,
    backup_id: String,
    framework: String,
    redis: Option<Fingerprint>,
    entries: Vec<Entry>,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Fingerprint {
    bytes: u64,
    sha256: String,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Entry {
    path: String,
    file: Option<Fingerprint>,
}

struct Budget<'token> {
    cancellation: &'token CancellationToken,
    deadline: Instant,
    bytes: u64,
}

impl<'token> Budget<'token> {
    fn new(cancellation: &'token CancellationToken) -> Self {
        Self {
            cancellation,
            deadline: Instant::now() + Duration::from_secs(900),
            bytes: 0,
        }
    }

    fn check(&self) -> Result<()> {
        if self.cancellation.is_cancelled() {
            return Err(cancelled());
        }
        if Instant::now() >= self.deadline {
            return Err(CoreError::new(
                "INSTANCE_SNAPSHOT_TIMEOUT",
                "The snapshot exceeded its time limit",
                422,
            ));
        }
        Ok(())
    }
}

impl Engine {
    pub(crate) async fn list_instance_snapshots(&self, id: &str, body: Value) -> Result<Value> {
        require_platform()?;
        authorize_sensitive(input::<Sensitive>(body)?.confirmed_sensitive)?;
        let mut connection = self.pool().acquire().await?;
        detail(&mut connection, id).await?;
        let records: Vec<String> = sqlx::query_scalar("SELECT result FROM tasks WHERE resource=? AND kind=? AND result IS NOT NULL ORDER BY position DESC LIMIT ?")
            .bind(format!("instance:{id}")).bind(CREATE).bind(MAX_SNAPSHOTS).fetch_all(&mut *connection).await?;
        let items = records
            .iter()
            .map(|encoded| serde_json::from_str::<Receipt>(encoded))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(json!({"items":items}))
    }

    pub(crate) async fn queue_instance_snapshot(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &str,
        action: &str,
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        require_platform()?;
        let resource = format!("instance:{id}");
        let kind = match action {
            "create" => {
                check_create(&input(body.clone())?)?;
                ensure_snapshot_source(transaction, id, "").await?;
                if snapshot_count(transaction, &resource).await? >= MAX_SNAPSHOTS {
                    return Err(limit());
                }
                CREATE
            }
            "restore" => {
                detail(transaction, id).await?;
                migration::require_start_allowed(transaction, id).await?;
                check_restore(&input(body.clone())?)?;
                RESTORE
            }
            _ => return Err(CoreError::not_found()),
        };
        let task = create_work(
            transaction,
            kind,
            &resource,
            &json!({"instanceId":id,"request":body}),
            actor,
            1,
            None,
        )
        .await?;
        Ok(json!({"taskId":task}))
    }

    pub(crate) async fn execute_instance_snapshot(
        &self,
        work: &Work,
        cancellation: CancellationToken,
    ) -> Result<Value> {
        require_platform()?;
        if work.kind == CREATE {
            self.capture_instance_snapshot(work, cancellation).await
        } else {
            self.restore_instance_snapshot(work, cancellation).await
        }
    }

    async fn capture_instance_snapshot(
        &self,
        work: &Work,
        cancellation: CancellationToken,
    ) -> Result<Value> {
        let instance = work_instance_id(work)?;
        check_create(&input(work.spec["request"].clone())?)?;
        self.instance_stage(work, "capturing_stopped_instance")
            .await?;
        let resource = format!("instance:{instance}");
        let row = {
            let mut connection = self.pool().acquire().await?;
            ensure_work_active(&mut connection, &work.id).await?;
            if snapshot_count(&mut connection, &resource).await? >= MAX_SNAPSHOTS {
                return Err(limit());
            }
            ensure_snapshot_source(&mut connection, instance, &work.id).await?
        };
        let root = self.inner.root.clone();
        let backup = work.id.clone();
        let instance_id = instance.to_owned();
        let (mut stage, receipt) = blocking({
            let cancellation = cancellation.clone();
            move || capture(&root, &row, &backup, &instance_id, &cancellation)
        })
        .await?;
        let result = serde_json::to_value(receipt)?;
        let _guard = self.inner.writer.lock().await;
        self.ensure_accepting()?;
        let mut transaction = self.pool().begin().await?;
        ensure_work_active(&mut transaction, &work.id).await?;
        ensure_snapshot_source(&mut transaction, instance, &work.id).await?;
        journal(
            &mut transaction,
            work,
            instance,
            "instance.snapshotCreated",
            &result,
        )
        .await?;
        if cancellation.is_cancelled() {
            return Err(cancelled());
        }
        stage.publish()?;
        self.commit_snapshot(transaction, work, &result, vec![stage])
            .await?;
        Ok(result)
    }

    async fn restore_instance_snapshot(
        &self,
        work: &Work,
        cancellation: CancellationToken,
    ) -> Result<Value> {
        let instance = work_instance_id(work)?;
        self.instance_stage(work, "verifying_instance_snapshot")
            .await?;
        let request: Restore = input(work.spec["request"].clone())?;
        check_restore(&request)?;
        let encoded: String = sqlx::query_scalar(
            "SELECT result FROM tasks WHERE id=? AND kind=? AND resource=? AND result IS NOT NULL",
        )
        .bind(&request.backup_id)
        .bind(CREATE)
        .bind(format!("instance:{instance}"))
        .fetch_optional(self.pool())
        .await?
        .ok_or_else(CoreError::not_found)?;
        let receipt: Receipt = serde_json::from_str(&encoded)?;
        if receipt.sha256 != request.sha256 || receipt.backup_id != request.backup_id {
            return Err(integrity());
        }
        let root = self.inner.root.clone();
        let target = work.id.clone();
        let source = instance.to_owned();
        let (mut project, mut redis, framework) = blocking({
            let cancellation = cancellation.clone();
            move || restore(&root, &receipt, &source, &target, &cancellation)
        })
        .await?;
        let path = project.target_path();
        let path = path
            .to_str()
            .ok_or_else(|| CoreError::invalid("The restore path must be Unicode"))?;
        let identity = project.project_identity()?;
        let restored_id = &work.id;
        let mut config = InstanceConfiguration::default();
        if redis.is_some() {
            config.database.mode = "managed".into();
        }
        let result = json!({"backupId":request.backup_id,"instanceId":restored_id,"projectPath":path,"redisRestored":redis.is_some(),"dependenciesRequireReview":true});
        let _guard = self.inner.writer.lock().await;
        self.ensure_accepting()?;
        let mut transaction = self.pool().begin().await?;
        ensure_work_active(&mut transaction, &work.id).await?;
        detail(&mut transaction, instance).await?;
        migration::require_start_allowed(&mut transaction, instance).await?;
        sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES (?,?,?,?,'{}','stopped','stopped','unavailable',?)")
            .bind(restored_id).bind(request.name.trim()).bind(framework).bind(path).bind(now()).execute(&mut *transaction).await?;
        sqlx::query("INSERT INTO instance_details(instance_id,canonical_key,inspection,configuration,managed,updated_at) VALUES (?,?,'{}',?,1,?)")
            .bind(restored_id).bind(identity).bind(serde_json::to_string(&config)?).bind(now()).execute(&mut *transaction).await?;
        journal(
            &mut transaction,
            work,
            restored_id,
            "instance.snapshotRestored",
            &result,
        )
        .await?;
        if cancellation.is_cancelled() {
            return Err(cancelled());
        }
        project.publish()?;
        if let Some(stage) = &mut redis {
            stage.publish()?;
        }
        self.commit_snapshot(
            transaction,
            work,
            &result,
            std::iter::once(project).chain(redis).collect(),
        )
        .await?;
        Ok(result)
    }

    async fn commit_snapshot(
        &self,
        transaction: Transaction<'_, Sqlite>,
        work: &Work,
        result: &Value,
        stages: Vec<InstanceStage>,
    ) -> Result<()> {
        if let Err(error) = transaction.commit().await {
            let observed =
                sqlx::query_scalar::<_, Option<String>>("SELECT result FROM tasks WHERE id=?")
                    .bind(&work.id)
                    .fetch_one(self.pool())
                    .await;
            match observed {
                Ok(None) => return Err(error.into()),
                Ok(Some(row))
                    if serde_json::from_str::<Value>(&row).as_ref().ok() == Some(result) => {}
                _ => {
                    for stage in stages {
                        stage.keep();
                    }
                    return Err(CoreError::new(
                        "INSTANCE_SNAPSHOT_COMMIT_UNCERTAIN",
                        "The new files were retained; inspect the task receipt before retrying",
                        500,
                    ));
                }
            }
        }
        for stage in stages {
            stage.keep();
        }
        Ok(())
    }
}

async fn snapshot_count(connection: &mut SqliteConnection, resource: &str) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM tasks WHERE kind=? AND resource=? AND result IS NOT NULL",
    )
    .bind(CREATE)
    .bind(resource)
    .fetch_one(connection)
    .await?)
}

async fn ensure_snapshot_source(
    connection: &mut SqliteConnection,
    id: &str,
    task: &str,
) -> Result<SqliteRow> {
    ensure_project_idle(connection, id, task).await?;
    let row = detail(connection, id).await?;
    if row.try_get::<&str, _>("observed_state")? != "stopped"
        || row.try_get::<&str, _>("desired_state")? != "stopped"
    {
        return Err(CoreError::conflict(
            "INSTANCE_ACTIVE",
            "A confirmed stopped state is required for an instance snapshot",
        ));
    }
    let reason: Option<String> = sqlx::query_scalar("SELECT reason FROM instance_processes WHERE instance_id=? ORDER BY generation DESC LIMIT 1")
        .bind(id).fetch_optional(connection).await?;
    if reason.as_deref().is_some_and(|reason| {
        matches!(
            reason,
            "database_shutdown_unconfirmed" | "owner_interrupted" | "tree_cleanup_unconfirmed"
        )
    }) {
        return Err(CoreError::conflict(
            "INSTANCE_SNAPSHOT_SHUTDOWN_UNCONFIRMED",
            "Start and cleanly stop the instance before backing up its data",
        ));
    }
    Ok(row)
}

async fn journal(
    transaction: &mut Transaction<'_, Sqlite>,
    work: &Work,
    instance: &str,
    event: &str,
    value: &Value,
) -> Result<()> {
    sqlx::query("UPDATE tasks SET result=? WHERE id=?")
        .bind(value.to_string())
        .bind(&work.id)
        .execute(&mut **transaction)
        .await?;
    record(
        transaction,
        &work.actor,
        event,
        Some(instance),
        Some(&work.id),
        json!({"backupId":value["backupId"]}),
    )
    .await
}

fn capture(
    root: &Path,
    row: &SqliteRow,
    backup: &str,
    instance: &str,
    cancellation: &CancellationToken,
) -> Result<(InstanceStage, Receipt)> {
    let project = scoped_project(open_registered(row)?, root)?;
    let config = configuration(row)?;
    if config.database.mode == "external" {
        return Err(CoreError::new(
            "INSTANCE_SNAPSHOT_EXTERNAL_DATABASE",
            "An external database is not owned by this instance and cannot be included",
            422,
        ));
    }
    let mut redis = instance_redis_snapshot(root, instance)?;
    let mut budget = Budget::new(cancellation);
    let expected = scan(&project, None, &mut budget, false)?;
    let redis_expected = redis
        .as_mut()
        .map(|source| transfer(source, None, &mut budget))
        .transpose()?;
    let stage = InstanceStage::backup(root, backup)?;
    require_space(&stage, budget.bytes)?;
    stage.create_directory("project")?;
    budget.bytes = 0;
    let entries = scan(&project, Some(&stage), &mut budget, false)?;
    if expected != entries {
        return Err(source_changed());
    }
    if let (Some(source), Some(expected)) = (&mut redis, &redis_expected) {
        source.rewind()?;
        if transfer(source, Some(stage.create_file("redis.rdb")?), &mut budget)? != *expected {
            return Err(source_changed());
        }
    }
    project.ensure_current()?;
    let manifest = Manifest {
        format_version: 1,
        instance_id: instance.into(),
        backup_id: backup.into(),
        framework: row.try_get("framework")?,
        redis: redis_expected,
        entries,
    };
    let bytes = serde_json::to_vec(&manifest)?;
    let receipt = Receipt {
        backup_id: backup.into(),
        sha256: hex(&Sha256::digest(&bytes)),
        bytes: budget.bytes,
        entries: manifest.entries.len(),
        redis_included: manifest.redis.is_some(),
        created_at: now(),
    };
    stage.write_manifest(&bytes)?;
    Ok((stage, receipt))
}

fn scan(
    project: &ProjectRoot,
    stage: Option<&InstanceStage>,
    budget: &mut Budget<'_>,
    migration: bool,
) -> Result<Vec<Entry>> {
    fn walk(
        project: &ProjectRoot,
        prefix: &str,
        stage: Option<&InstanceStage>,
        budget: &mut Budget<'_>,
        entries: &mut Vec<Entry>,
        names: &mut HashSet<String>,
        migration: bool,
    ) -> Result<()> {
        let items = project.list(prefix, 4096)?;
        let filenames: HashSet<_> = items
            .iter()
            .filter(|item| item.kind == "file")
            .map(|item| item.name.to_ascii_lowercase())
            .collect();
        if filenames.iter().any(|name| {
            ["-journal", "-wal", "-shm"].iter().any(|suffix| {
                name.strip_suffix(suffix)
                    .is_some_and(|base| filenames.contains(base))
            })
        }) {
            return Err(CoreError::conflict(
                "INSTANCE_SNAPSHOT_SQLITE_SIDECAR",
                "Close and checkpoint SQLite databases before this offline snapshot; use the SQLite backup operation for active WAL databases",
            ));
        }
        for item in items {
            budget.check()?;
            let path = if prefix.is_empty() {
                item.name.clone()
            } else {
                format!("{prefix}/{}", item.name)
            };
            if (item.name.eq_ignore_ascii_case("node_modules")
                && matches!(item.kind.as_str(), "directory" | "unsupported"))
                || (item.kind == "directory"
                    && path.eq_ignore_ascii_case(".git/tsukimi-dependency-home"))
            {
                continue;
            }
            if migration && item.kind == "file" && migration::native_payload(&path) {
                return Err(migration::native_payload_error());
            }
            if entries.len() >= MAX_ENTRIES
                || path.len() > 1024
                || path.bytes().filter(|byte| *byte == b'/').count() >= 32
                || !names.insert(path.to_lowercase())
            {
                return Err(limit());
            }
            let destination = format!("project/{path}");
            match item.kind.as_str() {
                "directory" => {
                    if let Some(stage) = stage {
                        stage.create_directory(&destination)?;
                    }
                    entries.push(Entry {
                        path: path.clone(),
                        file: None,
                    });
                    walk(project, &path, stage, budget, entries, names, migration)?;
                }
                "file" => {
                    let mut source = project.hold_file(&path)?;
                    let output = stage
                        .map(|stage| stage.create_file(&destination))
                        .transpose()?;
                    entries.push(Entry {
                        path,
                        file: Some(transfer(&mut source, output, budget)?),
                    });
                }
                _ => {
                    return Err(CoreError::new(
                        "INSTANCE_SNAPSHOT_UNSAFE_ENTRY",
                        "The project includes a link, reparse point, or another unsupported file",
                        422,
                    ));
                }
            }
        }
        Ok(())
    }

    let mut entries = Vec::new();
    walk(
        project,
        "",
        stage,
        budget,
        &mut entries,
        &mut HashSet::new(),
        migration,
    )?;
    Ok(entries)
}

fn restore(
    root: &Path,
    receipt: &Receipt,
    source: &str,
    target: &str,
    cancellation: &CancellationToken,
) -> Result<(InstanceStage, Option<InstanceStage>, String)> {
    let archive = InstanceArchive::open(root, &receipt.backup_id)?;
    let bytes = archive.manifest()?;
    if hex(&Sha256::digest(&bytes)) != receipt.sha256 {
        return Err(integrity());
    }
    let manifest: Manifest = serde_json::from_slice(&bytes).map_err(|_| integrity())?;
    if manifest.format_version != 1
        || manifest.instance_id != source
        || manifest.backup_id != receipt.backup_id
        || manifest.entries.len() != receipt.entries
        || manifest.entries.len() > MAX_ENTRIES
        || manifest.redis.is_some() != receipt.redis_included
        || !matches!(manifest.framework.as_str(), "miao" | "trss")
        || receipt.bytes > MAX_BYTES
    {
        return Err(integrity());
    }
    let project = InstanceStage::project(root, target)?;
    require_space(&project, receipt.bytes)?;
    let mut budget = Budget::new(cancellation);
    for entry in manifest.entries {
        budget.check()?;
        if let Some(expected) = entry.file {
            let mut file = archive.file(&format!("project/{}", entry.path))?;
            if file.metadata()?.len() != expected.bytes
                || transfer(
                    &mut file,
                    Some(project.create_file(&entry.path)?),
                    &mut budget,
                )? != expected
            {
                return Err(integrity());
            }
        } else {
            project.create_directory(&entry.path)?;
        }
    }
    let redis = if let Some(expected) = manifest.redis {
        let stage = InstanceStage::database(root, target)?;
        let mut file = archive.file("redis.rdb")?;
        if file.metadata()?.len() != expected.bytes
            || transfer(
                &mut file,
                Some(stage.create_file("data/dump.rdb")?),
                &mut budget,
            )? != expected
        {
            return Err(integrity());
        }
        Some(stage)
    } else {
        None
    };
    if budget.bytes != receipt.bytes {
        return Err(integrity());
    }
    Ok((project, redis, manifest.framework))
}

fn transfer(
    source: &mut impl Read,
    mut target: Option<File>,
    budget: &mut Budget<'_>,
) -> Result<Fingerprint> {
    let mut hash = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let before = budget.bytes;
    loop {
        budget.check()?;
        let count = source.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        budget.bytes += count as u64;
        if budget.bytes > MAX_BYTES {
            return Err(limit());
        }
        hash.update(&buffer[..count]);
        if let Some(file) = &mut target {
            file.write_all(&buffer[..count])?;
        }
    }
    if let Some(file) = target {
        file.sync_all()?;
    }
    Ok(Fingerprint {
        bytes: budget.bytes - before,
        sha256: hex(&hash.finalize()),
    })
}

fn check_create(request: &Create) -> Result<()> {
    require_confirmation(request.confirmed && request.confirmed_offline)?;
    authorize_sensitive(request.confirmed_sensitive)
}

fn check_restore(request: &Restore) -> Result<()> {
    require_confirmation(request.confirmed)?;
    authorize_sensitive(request.confirmed_sensitive)?;
    if !valid_id(&request.backup_id)
        || request.sha256.len() != 64
        || !request.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
        || request.name.trim().is_empty()
        || request.name.len() > 128
        || request.name.chars().any(char::is_control)
    {
        return Err(CoreError::invalid("Invalid snapshot restore review"));
    }
    Ok(())
}

fn require_space(stage: &InstanceStage, bytes: u64) -> Result<()> {
    if stage.available_space()? < bytes + 64 * 1024 * 1024 {
        return Err(CoreError::new(
            "INSUFFICIENT_SPACE",
            "Not enough free space in the private snapshot destination",
            422,
        ));
    }
    Ok(())
}

fn require_platform() -> Result<()> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err(CoreError::new(
            "INSTANCE_SNAPSHOT_PLATFORM_UNVERIFIED",
            "Instance snapshots currently require native Windows x64",
            422,
        ));
    }
    Ok(())
}

fn authorize_sensitive(confirmed: bool) -> Result<()> {
    if !confirmed {
        return Err(CoreError::new(
            "INSTANCE_SNAPSHOT_SENSITIVE_CONFIRMATION_REQUIRED",
            "Project and private database backups can contain sensitive data",
            403,
        ));
    }
    Ok(())
}

fn limit() -> CoreError {
    CoreError::new(
        "INSTANCE_SNAPSHOT_LIMIT",
        "Snapshot path, count, entry or size limit exceeded; existing backups were not removed",
        422,
    )
}

fn integrity() -> CoreError {
    CoreError::conflict(
        "INSTANCE_SNAPSHOT_INTEGRITY",
        "Snapshot data does not match its committed SHA-256 manifest",
    )
}

fn source_changed() -> CoreError {
    CoreError::conflict(
        "INSTANCE_SNAPSHOT_CHANGED",
        "Project bytes changed during capture; stop all other writers before retrying",
    )
}
