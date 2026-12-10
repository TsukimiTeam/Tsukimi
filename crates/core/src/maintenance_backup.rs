use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{ConnectOptions, Connection, Sqlite, SqliteConnection, Transaction};
use tsukimi_framework::ProjectRoot;
use tsukimi_runtime::{CancellationToken, MAX_SQLITE_BACKUPS, SqliteArchive, SqliteArchiveStage};

use crate::{
    CoreError, Engine, Result,
    config_files::ensure_project_idle,
    hex, identifier,
    instances::{
        blocking, cancelled, detail, ensure_work_active, input, open_registered,
        require_confirmation, work_instance_id,
    },
    now,
    reads::valid_id,
    record,
    sqlite_data::{
        MAX_DATABASE_BYTES, SqliteSource, authorize_sensitive, database_limit, database_parent,
        options, pin_regular, require_platform, scoped_project, set_limits, sqlite_error,
        sqlite_read_permit, storage_busy, validate_database_path,
    },
    tasks::Work,
    writes::create_work,
};

const BACKUP_DEADLINE: Duration = Duration::from_secs(12);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ListInput {
    confirmed_sensitive: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BackupInput {
    path: String,
    confirmed: bool,
    confirmed_sensitive: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PreviewInput {
    backup_id: String,
    target_path: String,
    confirmed_sensitive: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RestoreInput {
    backup_id: String,
    target_path: String,
    revision: String,
    confirmed: bool,
    confirmed_sensitive: bool,
}

#[derive(Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    format_version: u32,
    backup_id: String,
    source_path: String,
    created_at: i64,
    bytes: u64,
    sha256: String,
    consistency: String,
    artifact: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Preview<'input> {
    backup_id: &'input str,
    target_path: &'input str,
    sha256: &'input str,
    bytes: u64,
    revision: String,
    conflict: &'static str,
    requires_stopped: bool,
}

impl Engine {
    pub(crate) async fn list_sqlite_backups(&self, id: &str, body: Value) -> Result<Value> {
        require_platform()?;
        authorize_sensitive(input::<ListInput>(body)?.confirmed_sensitive)?;
        let _permit = sqlite_read_permit()?;
        self.sqlite_project(id).await?;
        let records: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, result FROM tasks WHERE resource=? AND kind IN ('instance.sqliteBackup','instance.scheduledSqliteBackup') AND result IS NOT NULL ORDER BY position DESC LIMIT ?",
        )
        .bind(format!("instance:{id}"))
        .bind((MAX_SQLITE_BACKUPS + 1) as i64)
        .fetch_all(self.pool())
        .await?;
        if records.is_empty() {
            return Ok(json!({"items":[]}));
        }
        if records.len() > MAX_SQLITE_BACKUPS {
            return Err(integrity_failure());
        }
        let root = self.inner.root.clone();
        let id = id.to_owned();
        blocking(move || {
            let archive = SqliteArchive::open(&root, &id, false)?;
            let items = records
                .into_iter()
                .map(|(id, record)| {
                    read_manifest(&archive, &parse_manifest(record.as_bytes(), &id)?)
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(json!({"items":items}))
        })
        .await
    }

    pub(crate) async fn preview_sqlite_restore(&self, id: &str, body: Value) -> Result<Value> {
        require_platform()?;
        let request: PreviewInput = input(body)?;
        authorize_sensitive(request.confirmed_sensitive)?;
        validate_restore(&request.backup_id, &request.target_path)?;
        let _permit = sqlite_read_permit()?;
        let project = self.sqlite_project(id).await?;
        let expected = self.committed_sqlite_backup(id, &request.backup_id).await?;
        let root = self.inner.root.clone();
        let id = id.to_owned();
        let generation = self.inner.owner_generation.clone();
        blocking(move || {
            let archive = SqliteArchive::open(&root, &id, false)?;
            let (manifest, _) = verified_snapshot(&archive, &expected, &CancellationToken::new())?;
            let (directory, leaf) = database_parent(&project, &request.target_path)?;
            Ok(serde_json::to_value(restore_preview(
                &project,
                &directory,
                &leaf,
                &manifest,
                &request.target_path,
                &generation,
            )?)?)
        })
        .await
    }

    async fn committed_sqlite_backup(&self, instance: &str, id: &str) -> Result<Manifest> {
        let record: String = sqlx::query_scalar(
            "SELECT result FROM tasks WHERE id=? AND resource=? AND kind IN ('instance.sqliteBackup','instance.scheduledSqliteBackup') AND result IS NOT NULL",
        )
        .bind(id)
        .bind(format!("instance:{instance}"))
        .fetch_optional(self.pool())
        .await?
        .ok_or_else(CoreError::not_found)?;
        parse_manifest(record.as_bytes(), id)
    }

    pub(crate) async fn queue_sqlite_backup(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &str,
        action: &str,
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        require_platform()?;
        detail(transaction, id).await?;
        let (kind, request) = match action {
            "create" => {
                let request: BackupInput = input(body)?;
                require_confirmation(request.confirmed)?;
                authorize_sensitive(request.confirmed_sensitive)?;
                validate_database_path(&request.path)?;
                ("instance.sqliteBackup", serde_json::to_value(request)?)
            }
            "restore" => {
                let request: RestoreInput = input(body)?;
                require_confirmation(request.confirmed)?;
                authorize_sensitive(request.confirmed_sensitive)?;
                validate_restore(&request.backup_id, &request.target_path)?;
                if !valid_sha256(&request.revision) {
                    return Err(stale_preview());
                }
                ensure_project_idle(transaction, id, "").await?;
                ("instance.sqliteRestore", serde_json::to_value(request)?)
            }
            _ => return Err(CoreError::not_found()),
        };
        let task = create_work(
            transaction,
            kind,
            &format!("instance:{id}"),
            &json!({"instanceId":id,"request":request}),
            actor,
            1,
            None,
        )
        .await?;
        Ok(json!({"taskId":task}))
    }

    pub(crate) async fn execute_sqlite_backup(
        &self,
        work: &Work,
        cancellation: CancellationToken,
    ) -> Result<Value> {
        require_platform()?;
        let id = work_instance_id(work)?;
        let restoring = work.kind == "instance.sqliteRestore";
        self.instance_stage(
            work,
            if restoring {
                "verifying_sqlite_backup"
            } else {
                "capturing_sqlite_snapshot"
            },
        )
        .await?;
        let row = {
            let mut connection = self.pool().acquire().await?;
            ensure_work_active(&mut connection, &work.id).await?;
            if restoring {
                ensure_project_idle(&mut connection, id, &work.id).await?;
            }
            detail(&mut connection, id).await?
        };
        let root = self.inner.root.clone();
        let project = blocking({
            let root = root.clone();
            move || scoped_project(open_registered(&row)?, &root)
        })
        .await?;
        let instance = id.to_owned();
        if restoring {
            let request: RestoreInput = input(work.spec["request"].clone())?;
            require_confirmation(request.confirmed)?;
            authorize_sensitive(request.confirmed_sensitive)?;
            validate_restore(&request.backup_id, &request.target_path)?;
            let expected = self.committed_sqlite_backup(id, &request.backup_id).await?;
            let generation = self.inner.owner_generation.clone();
            let mut prepared = blocking({
                let cancellation = cancellation.clone();
                move || {
                    prepare_restore(
                        &root,
                        &instance,
                        &project,
                        request,
                        &expected,
                        &generation,
                        &cancellation,
                    )
                }
            })
            .await?;
            let _guard = self.inner.writer.lock().await;
            self.ensure_accepting()?;
            let mut transaction = self.pool().begin().await?;
            ensure_work_active(&mut transaction, &work.id).await?;
            ensure_project_idle(&mut transaction, id, &work.id).await?;
            check_cancellation(&cancellation)?;
            prepared.publish()?;
            let result = prepared.result();
            if let Err(error) = journal(
                &mut transaction,
                work,
                id,
                "instance.sqliteRestored",
                &result,
            )
            .await
            {
                prepared.file.rollback()?;
                return Err(error);
            }
            if let Err(error) = transaction.commit().await {
                match self.verify_sqlite_task_commit(work, &result).await {
                    Ok(true) => {}
                    Ok(false) => {
                        prepared.file.rollback()?;
                        return Err(error.into());
                    }
                    Err(_) => {
                        prepared.file.commit();
                        return Err(commit_uncertain());
                    }
                }
            }
            prepared.file.commit();
            Ok(result)
        } else if work.kind == "instance.sqliteBackup" {
            let request: BackupInput = input(work.spec["request"].clone())?;
            require_confirmation(request.confirmed)?;
            authorize_sensitive(request.confirmed_sensitive)?;
            let backup_id = work.id.clone();
            let runtime = tokio::runtime::Handle::current();
            let (stage, manifest) = blocking({
                let cancellation = cancellation.clone();
                move || {
                    let source = SqliteSource::open(&project, &request.path)?;
                    let archive = SqliteArchive::open(&root, &instance, true)?;
                    require_space(archive.path(), MAX_DATABASE_BYTES * 3)?;
                    let stage = archive.stage(&backup_id, &identifier())?;
                    runtime.block_on(capture(&source, &stage, &cancellation))?;
                    let (bytes, sha256) = fingerprint(&mut stage.snapshot()?, &cancellation)?;
                    Ok((
                        stage,
                        Manifest {
                            format_version: 1,
                            backup_id,
                            source_path: request.path,
                            created_at: now(),
                            bytes,
                            sha256,
                            consistency: "sqlite_online_backup".into(),
                            artifact: "sqlite".into(),
                        },
                    ))
                }
            })
            .await?;
            let result = serde_json::to_value(&manifest)?;
            let payload = serde_json::to_vec(&manifest)?;
            let _guard = self.inner.writer.lock().await;
            self.ensure_accepting()?;
            let mut transaction = self.pool().begin().await?;
            ensure_work_active(&mut transaction, &work.id).await?;
            check_cancellation(&cancellation)?;
            journal(
                &mut transaction,
                work,
                id,
                "instance.sqliteBackedUp",
                &result,
            )
            .await?;
            let stage = blocking(move || {
                let mut stage = stage;
                stage.publish(&payload)?;
                Ok(stage)
            })
            .await?;
            if let Err(error) = transaction.commit().await {
                match self.verify_sqlite_task_commit(work, &result).await {
                    Ok(true) => {}
                    Ok(false) => {
                        stage.rollback().map_err(|_| {
                            CoreError::new(
                                "SQLITE_BACKUP_COMPENSATION_FAILED",
                                "The uncommitted archive could not be removed; existing backups were not changed",
                                500,
                            )
                        })?;
                        return Err(error.into());
                    }
                    Err(_) => {
                        stage.commit();
                        return Err(commit_uncertain());
                    }
                }
            }
            stage.commit();
            Ok(result)
        } else {
            Err(CoreError::not_found())
        }
    }

    async fn verify_sqlite_task_commit(&self, work: &Work, expected: &Value) -> Result<bool> {
        let result: Option<String> = sqlx::query_scalar(
            "SELECT result FROM tasks WHERE id=? AND (kind=? OR (?='instance.sqliteBackup' AND kind='instance.scheduledSqliteBackup'))",
        )
        .bind(&work.id)
        .bind(&work.kind)
        .bind(&work.kind)
        .fetch_one(self.pool())
        .await?;
        match result {
            None => Ok(false),
            Some(result) if serde_json::from_str::<Value>(&result)? == *expected => Ok(true),
            Some(_) => Err(commit_uncertain()),
        }
    }
}

async fn journal(
    transaction: &mut Transaction<'_, Sqlite>,
    work: &Work,
    id: &str,
    event: &str,
    result: &Value,
) -> Result<()> {
    sqlx::query("UPDATE tasks SET result=? WHERE id=?")
        .bind(result.to_string())
        .bind(&work.id)
        .execute(&mut **transaction)
        .await?;
    record(
        transaction,
        &work.actor,
        event,
        Some(id),
        Some(&work.id),
        json!({"backupId":result["backupId"],"bytes":result["bytes"]}),
    )
    .await?;
    Ok(())
}

async fn capture(
    source: &SqliteSource,
    stage: &SqliteArchiveStage,
    cancellation: &CancellationToken,
) -> Result<()> {
    let mut source = source.connect().await?;
    let outcome = async {
        sqlx::query("BEGIN")
            .execute(&mut source)
            .await
            .map_err(sqlite_error)?;
        let page_size: i64 = sqlx::query_scalar("PRAGMA main.page_size")
            .fetch_one(&mut source)
            .await
            .map_err(sqlite_error)?;
        let page_count: i64 = sqlx::query_scalar("PRAGMA main.page_count")
            .fetch_one(&mut source)
            .await
            .map_err(sqlite_error)?;
        if page_size <= 0
            || page_count <= 0
            || page_size.saturating_mul(page_count) as u64 > MAX_DATABASE_BYTES
        {
            return Err(database_limit());
        }
        let snapshot = stage.snapshot_path()?;
        let _destination_pin = pin_regular(&snapshot, true)?;
        let mut destination = options(&snapshot)
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Delete)
            .synchronous(sqlx::sqlite::SqliteSynchronous::Full)
            .connect()
            .await
            .map_err(sqlite_error)?;
        let copied = async {
            copy_sqlite(
                &mut source,
                &mut destination,
                page_size as u64,
                cancellation,
            )
            .await?;
            check_cancellation(cancellation)?;
            let mode: String = sqlx::query_scalar("PRAGMA main.journal_mode=DELETE")
                .fetch_one(&mut destination)
                .await
                .map_err(sqlite_error)?;
            if mode != "delete" {
                return Err(integrity_failure());
            }
            set_limits(&mut destination, Duration::from_secs(5)).await?;
            let result: String = sqlx::query_scalar("PRAGMA main.quick_check(1)")
                .fetch_one(&mut destination)
                .await
                .map_err(sqlite_error)?;
            if result != "ok" {
                return Err(integrity_failure());
            }
            Ok(())
        }
        .await;
        let close = destination.close().await.map_err(sqlite_error);
        copied?;
        close
    }
    .await;
    let close = source.close().await.map_err(sqlite_error);
    outcome?;
    close
}

async fn copy_sqlite(
    source: &mut SqliteConnection,
    destination: &mut SqliteConnection,
    page_size: u64,
    cancellation: &CancellationToken,
) -> Result<()> {
    use libsqlite3_sys::*;
    let mut source = source.lock_handle().await.map_err(sqlite_error)?;
    let mut destination = destination.lock_handle().await.map_err(sqlite_error)?;
    let finish = Instant::now() + BACKUP_DEADLINE;
    let backup = unsafe {
        sqlite3_backup_init(
            destination.as_raw_handle().as_ptr(),
            c"main".as_ptr(),
            source.as_raw_handle().as_ptr(),
            c"main".as_ptr(),
        )
    };
    if backup.is_null() {
        return Err(integrity_failure());
    }
    let copied = loop {
        if let Err(error) = check_cancellation(cancellation) {
            break Err(error);
        }
        if Instant::now() >= finish {
            break Err(storage_busy());
        }
        let step = unsafe { sqlite3_backup_step(backup, 32) };
        let pages = unsafe { sqlite3_backup_pagecount(backup) } as u64;
        if pages.saturating_mul(page_size) > MAX_DATABASE_BYTES {
            break Err(database_limit());
        }
        match step {
            SQLITE_DONE => break Ok(()),
            SQLITE_OK => {}
            SQLITE_BUSY | SQLITE_LOCKED => std::thread::sleep(Duration::from_millis(20)),
            _ => break Err(integrity_failure()),
        }
    };
    let end = unsafe { sqlite3_backup_finish(backup) };
    copied?;
    if end != SQLITE_OK {
        return Err(integrity_failure());
    }
    Ok(())
}

fn parse_manifest(bytes: &[u8], id: &str) -> Result<Manifest> {
    let manifest: Manifest = serde_json::from_slice(bytes).map_err(|_| integrity_failure())?;
    if manifest.format_version != 1
        || manifest.backup_id != id
        || manifest.bytes == 0
        || manifest.bytes > MAX_DATABASE_BYTES
        || !valid_sha256(&manifest.sha256)
        || manifest.consistency != "sqlite_online_backup"
        || manifest.artifact != "sqlite"
        || validate_database_path(&manifest.source_path).is_err()
    {
        return Err(integrity_failure());
    }
    Ok(manifest)
}

fn read_manifest(archive: &SqliteArchive, expected: &Manifest) -> Result<Manifest> {
    let id = &expected.backup_id;
    let manifest = parse_manifest(&archive.manifest(id)?, id)?;
    if &manifest != expected {
        return Err(integrity_failure());
    }
    Ok(manifest)
}

fn verified_snapshot(
    archive: &SqliteArchive,
    expected: &Manifest,
    cancellation: &CancellationToken,
) -> Result<(Manifest, File)> {
    let manifest = read_manifest(archive, expected)?;
    let mut file = archive.snapshot(&expected.backup_id)?;
    let (bytes, sha256) = fingerprint(&mut file, cancellation)?;
    if bytes != manifest.bytes || sha256 != manifest.sha256 {
        return Err(integrity_failure());
    }
    file.seek(SeekFrom::Start(0))?;
    Ok((manifest, file))
}

fn fingerprint(file: &mut File, cancellation: &CancellationToken) -> Result<(u64, String)> {
    file.seek(SeekFrom::Start(0))?;
    copy_checked(file, &mut io::sink(), cancellation)
}

fn copy_checked(
    source: &mut File,
    destination: &mut impl Write,
    cancellation: &CancellationToken,
) -> Result<(u64, String)> {
    let expected = source.metadata()?.len();
    if !(512..=MAX_DATABASE_BYTES).contains(&expected) {
        return Err(database_limit());
    }
    let deadline = Instant::now() + BACKUP_DEADLINE;
    let mut digest = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut bytes = 0u64;
    loop {
        check_cancellation(cancellation)?;
        let length = source.read(&mut buffer)?;
        if length == 0 {
            break;
        }
        bytes += length as u64;
        if bytes > expected || Instant::now() >= deadline {
            return Err(database_limit());
        }
        digest.update(&buffer[..length]);
        destination.write_all(&buffer[..length])?;
    }
    if bytes != expected {
        return Err(integrity_failure());
    }
    Ok((bytes, hex(&digest.finalize())))
}

fn restore_preview<'input>(
    project: &ProjectRoot,
    directory: &ProjectRoot,
    leaf: &str,
    manifest: &'input Manifest,
    target_path: &'input str,
    generation: &str,
) -> Result<Preview<'input>> {
    let conflict = if occupied_path(directory.path(), leaf)? {
        "occupied"
    } else {
        "none"
    };
    let revision_material = json!([
        "sqlite-restore-v1",
        generation,
        project.identity(),
        directory.identity(),
        manifest.backup_id,
        manifest.sha256,
        manifest.bytes,
        target_path,
        conflict
    ]);
    Ok(Preview {
        backup_id: &manifest.backup_id,
        target_path,
        sha256: &manifest.sha256,
        bytes: manifest.bytes,
        revision: hex(&Sha256::digest(serde_json::to_vec(&revision_material)?)),
        conflict,
        requires_stopped: true,
    })
}

struct PreparedRestore {
    directory: ProjectRoot,
    leaf: String,
    request: RestoreInput,
    manifest: Manifest,
    file: native::RestoreFile,
}

impl PreparedRestore {
    fn publish(&mut self) -> Result<()> {
        self.directory.ensure_current()?;
        if occupied_path(self.directory.path(), &self.leaf)? {
            return Err(target_occupied());
        }
        self.file.publish(&self.directory.path().join(&self.leaf))?;
        match occupied_sidecars(self.directory.path(), &self.leaf) {
            Ok(false) => Ok(()),
            Ok(true) => {
                self.file.rollback()?;
                Err(target_occupied())
            }
            Err(error) => {
                self.file.rollback()?;
                Err(error)
            }
        }
    }

    fn result(&self) -> Value {
        json!({"backupId":self.request.backup_id,"targetPath":self.request.target_path,
            "sha256":self.manifest.sha256,"bytes":self.manifest.bytes,"created":true})
    }
}

fn prepare_restore(
    root: &Path,
    instance: &str,
    project: &ProjectRoot,
    request: RestoreInput,
    expected: &Manifest,
    generation: &str,
    cancellation: &CancellationToken,
) -> Result<PreparedRestore> {
    let archive = SqliteArchive::open(root, instance, false)?;
    let (manifest, mut snapshot) = verified_snapshot(&archive, expected, cancellation)?;
    let (directory, leaf) = database_parent(project, &request.target_path)?;
    let preview = restore_preview(
        project,
        &directory,
        &leaf,
        &manifest,
        &request.target_path,
        generation,
    )?;
    if preview.conflict != "none" {
        return Err(target_occupied());
    }
    if preview.revision != request.revision {
        return Err(stale_preview());
    }
    require_space(directory.path(), manifest.bytes.saturating_add(1024 * 1024))?;
    let temporary = directory
        .path()
        .join(format!(".tsukimi-sqlite-{}.tmp", identifier()));
    let mut file = native::RestoreFile::create(&temporary, &snapshot)?;
    let (bytes, sha256) = copy_checked(&mut snapshot, &mut file.file, cancellation)?;
    if bytes != manifest.bytes || sha256 != manifest.sha256 {
        return Err(integrity_failure());
    }
    file.file.sync_all()?;
    Ok(PreparedRestore {
        directory,
        leaf,
        request,
        manifest,
        file,
    })
}

fn occupied_path(parent: &Path, leaf: &str) -> Result<bool> {
    Ok(exists(&parent.join(leaf))? || occupied_sidecars(parent, leaf)?)
}

fn occupied_sidecars(parent: &Path, leaf: &str) -> Result<bool> {
    for suffix in ["-wal", "-shm", "-journal"] {
        if exists(&parent.join(format!("{leaf}{suffix}")))? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn exists(path: &Path) -> Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(target_occupied()),
    }
}

fn validate_restore(id: &str, path: &str) -> Result<()> {
    if !valid_id(id) {
        return Err(CoreError::invalid("Invalid SQLite backup identifier"));
    }
    validate_database_path(path)
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn check_cancellation(token: &CancellationToken) -> Result<()> {
    if token.is_cancelled() {
        Err(cancelled())
    } else {
        Ok(())
    }
}

fn require_space(path: &Path, bytes: u64) -> Result<()> {
    if native::available_space(path)? < bytes {
        return Err(CoreError::new(
            "INSUFFICIENT_SPACE",
            "The backup or restore needs additional space on the target volume",
            422,
        ));
    }
    Ok(())
}

fn target_occupied() -> CoreError {
    CoreError::conflict(
        "SQLITE_RESTORE_TARGET_OCCUPIED",
        "Restore does not overwrite an existing SQLite file or sidecar",
    )
}

fn stale_preview() -> CoreError {
    CoreError::conflict(
        "SQLITE_RESTORE_REVIEW_REQUIRED",
        "Review the verified backup and empty target again before restoring",
    )
}

fn integrity_failure() -> CoreError {
    CoreError::new(
        "SQLITE_BACKUP_INTEGRITY",
        "The bounded SQLite snapshot or manifest could not be verified",
        422,
    )
}

fn commit_uncertain() -> CoreError {
    CoreError::new(
        "SQLITE_MAINTENANCE_COMMIT_UNCERTAIN",
        "The receipt could not be verified; the new bytes were preserved for local review",
        500,
    )
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::{
        ffi::OsStr,
        mem::{offset_of, size_of},
        os::windows::{
            ffi::OsStrExt,
            io::{AsRawHandle, FromRawHandle},
        },
        path::{Component, Prefix},
        ptr::null_mut,
    };
    use windows_sys::Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        Storage::FileSystem::*,
    };

    pub(super) struct RestoreFile {
        pub(super) file: File,
        committed: bool,
    }

    struct Descriptor(PSECURITY_DESCRIPTOR);
    impl Drop for Descriptor {
        fn drop(&mut self) {
            unsafe {
                LocalFree(self.0);
            }
        }
    }

    impl RestoreFile {
        pub(super) fn create(path: &Path, private_source: &File) -> Result<Self> {
            let mut descriptor = null_mut();
            let status = unsafe {
                GetSecurityInfo(
                    private_source.as_raw_handle(),
                    SE_FILE_OBJECT,
                    OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    &mut descriptor,
                )
            };
            if status != ERROR_SUCCESS {
                return Err(CoreError::internal());
            }
            let descriptor = Descriptor(descriptor);
            let mut control = 0;
            let mut revision = 0;
            if unsafe { GetSecurityDescriptorControl(descriptor.0, &mut control, &mut revision) }
                == 0
                || control & SE_DACL_PROTECTED == 0
            {
                return Err(integrity_failure());
            }
            let attributes = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor.0,
                bInheritHandle: 0,
            };
            let handle = unsafe {
                CreateFileW(
                    wide(path).as_ptr(),
                    GENERIC_READ | GENERIC_WRITE | DELETE,
                    0,
                    &attributes,
                    CREATE_NEW,
                    FILE_FLAG_OPEN_REPARSE_POINT,
                    null_mut(),
                )
            };
            if handle == INVALID_HANDLE_VALUE || handle.is_null() {
                return Err(crate::sqlite_data::sqlite_io(io::Error::last_os_error()));
            }
            Ok(Self {
                file: unsafe { File::from_raw_handle(handle) },
                committed: false,
            })
        }

        pub(super) fn publish(&mut self, target: &Path) -> Result<()> {
            let name = wide(target);
            let size =
                offset_of!(FILE_RENAME_INFO, FileName) + std::mem::size_of_val(name.as_slice());
            let mut data = vec![0u64; size.div_ceil(size_of::<u64>())];
            unsafe {
                let rename = data.as_mut_ptr().cast::<FILE_RENAME_INFO>();
                (*rename).Anonymous.ReplaceIfExists = false;
                (*rename).RootDirectory = null_mut();
                (*rename).FileNameLength = std::mem::size_of_val(&name[..name.len() - 1]) as u32;
                std::ptr::copy_nonoverlapping(
                    name.as_ptr(),
                    (&raw mut (*rename).FileName).cast(),
                    name.len(),
                );
                if SetFileInformationByHandle(
                    self.file.as_raw_handle(),
                    FileRenameInfo,
                    rename.cast(),
                    size as u32,
                ) == 0
                {
                    let error = io::Error::last_os_error();
                    if matches!(error.raw_os_error(), Some(80 | 183)) {
                        return Err(target_occupied());
                    }
                    return Err(crate::sqlite_data::sqlite_io(error));
                }
            }
            Ok(())
        }

        pub(super) fn commit(&mut self) {
            self.committed = true;
        }

        pub(super) fn rollback(&mut self) -> Result<()> {
            let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
            let result = unsafe {
                SetFileInformationByHandle(
                    self.file.as_raw_handle(),
                    FileDispositionInfo,
                    (&raw const disposition).cast(),
                    size_of::<FILE_DISPOSITION_INFO>() as u32,
                )
            };
            if result == 0 {
                return Err(CoreError::new(
                    "SQLITE_RESTORE_COMPENSATION_FAILED",
                    "The new restore cannot be confirmed as removed; inspect it locally before use",
                    500,
                ));
            }
            self.committed = true;
            Ok(())
        }
    }

    impl Drop for RestoreFile {
        fn drop(&mut self) {
            if !self.committed {
                let _ = self.rollback();
            }
        }
    }

    pub(super) fn available_space(path: &Path) -> Result<u64> {
        let mut available = 0u64;
        if unsafe {
            GetDiskFreeSpaceExW(wide(path).as_ptr(), &mut available, null_mut(), null_mut())
        } == 0
        {
            return Err(crate::sqlite_data::sqlite_io(io::Error::last_os_error()));
        }
        Ok(available)
    }

    fn wide(path: &Path) -> Vec<u16> {
        let mut output = Vec::new();
        if matches!(path.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_)))
        {
            output.extend(OsStr::new(r"\\?\").encode_wide());
        }
        output.extend(path.as_os_str().encode_wide().chain(Some(0)));
        output
    }
}

#[cfg(not(windows))]
mod native {
    use super::*;

    pub(super) struct RestoreFile {
        pub(super) file: File,
    }

    impl RestoreFile {
        pub(super) fn create(_path: &Path, _source: &File) -> Result<Self> {
            require_platform()?;
            Err(CoreError::internal())
        }
        pub(super) fn publish(&mut self, _path: &Path) -> Result<()> {
            require_platform()
        }
        pub(super) fn commit(&mut self) {}
        pub(super) fn rollback(&mut self) -> Result<()> {
            require_platform()
        }
    }

    pub(super) fn available_space(_path: &Path) -> Result<u64> {
        require_platform()?;
        Err(CoreError::internal())
    }
}
