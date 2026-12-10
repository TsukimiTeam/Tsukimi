use std::{io::Seek, path::Path};

use serde_json::json;

use super::*;
use crate::{identifier, instance_types::validate_relative, lifecycle::bound};

pub(crate) const EXPORT: &str = "instance.migrationExport";
pub(crate) const IMPORT: &str = "instance.migrationImport";
const TARGET: &str = "x86_64-pc-windows-msvc";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Export {
    target_host_id: String,
    confirmed: bool,
    confirmed_sensitive: bool,
    confirmed_offline: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Import {
    migration_id: String,
    sha256: String,
    handoff_code: String,
    review_only: bool,
    confirmed: bool,
    confirmed_sensitive: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Activate {
    sha256: String,
    confirmed: bool,
    confirmed_paths_and_dependencies: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Package {
    format_version: u32,
    migration_id: String,
    source_host_id: String,
    source_instance_id: String,
    source_target: String,
    target_host_id: String,
    handoff_sha256: String,
    name: String,
    framework: String,
    configuration: InstanceConfiguration,
    redis: Option<Redis>,
    entries: Vec<Entry>,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Redis {
    version: String,
    file: Fingerprint,
}

pub(crate) const fn supported() -> bool {
    cfg!(all(windows, target_arch = "x86_64", target_env = "msvc"))
}

fn require_supported() -> Result<()> {
    if !supported() {
        return Err(CoreError::new(
            "INSTANCE_MIGRATION_PLATFORM",
            "Offline migration is currently limited to Windows x64 MSVC on both hosts",
            422,
        ));
    }
    Ok(())
}

impl Engine {
    pub(crate) async fn migration_target(&self) -> Result<Value> {
        require_supported()?;
        let mut connection = self.pool().acquire().await?;
        let id = host_id(&mut connection).await?;
        drop(connection);
        let root = self.inner.root.clone();
        blocking(move || {
            InstanceArchive::prepare_migration_inbox(&root)?;
            Ok(())
        })
        .await?;
        Ok(json!({"hostId":id,"target":TARGET,"formatVersion":1}))
    }

    pub(crate) async fn migration_ticket(&self, id: &str, body: Value) -> Result<Value> {
        require_supported()?;
        authorize_sensitive(input::<Sensitive>(body)?.confirmed_sensitive)?;
        let mut connection = self.pool().acquire().await?;
        detail(&mut connection, id).await?;
        let (migration, target, sha, code): (String, String, String, String) = sqlx::query_as(
            "SELECT migration_id,target_host,manifest_sha256,handoff_code FROM instance_migration_exports WHERE instance_id=?",
        )
        .bind(id)
        .fetch_optional(&mut *connection)
        .await?
        .ok_or_else(CoreError::not_found)?;
        Ok(json!({"migrationId":migration,"targetHostId":target,"sha256":sha,"handoffCode":code}))
    }

    pub(crate) async fn queue_migration_export(
        &self,
        tx: &mut Transaction<'_, Sqlite>,
        id: &str,
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        require_supported()?;
        let request: Export = input(body.clone())?;
        require_confirmation(request.confirmed && request.confirmed_offline)?;
        authorize_sensitive(request.confirmed_sensitive)?;
        if !valid_id(&request.target_host_id) || request.target_host_id == host_id(tx).await? {
            return Err(CoreError::invalid(
                "Select a different migration target host",
            ));
        }
        ensure_snapshot_source(tx, id, "").await?;
        require_start_allowed(tx, id).await?;
        let task = create_work(
            tx,
            EXPORT,
            &format!("instance:{id}"),
            &json!({"instanceId":id,"request":body}),
            actor,
            1,
            None,
        )
        .await?;
        Ok(json!({"taskId":task}))
    }

    pub(crate) async fn queue_migration_import(
        &self,
        tx: &mut Transaction<'_, Sqlite>,
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        require_supported()?;
        let request: Import = input(body)?;
        require_confirmation(request.confirmed)?;
        authorize_sensitive(request.confirmed_sensitive)?;
        if !valid_id(&request.migration_id)
            || !valid_id(&request.handoff_code)
            || !valid_digest(&request.sha256)
        {
            return Err(CoreError::invalid(
                "Supply the exact offline migration ticket",
            ));
        }
        let task = create_work(tx, IMPORT, &format!("migration:{}", request.migration_id),
            &json!({"migrationId":request.migration_id,"sha256":request.sha256,
                "handoffSha256":handoff_sha(&request.handoff_code),"reviewOnly":request.review_only}),
            actor, 1, None).await?;
        Ok(json!({"taskId":task}))
    }

    pub(crate) async fn execute_migration(
        &self,
        work: &Work,
        cancellation: CancellationToken,
    ) -> Result<Value> {
        require_supported()?;
        if work.kind == EXPORT {
            self.export_migration(work, cancellation).await
        } else {
            self.import_migration(work, cancellation).await
        }
    }

    async fn export_migration(
        &self,
        work: &Work,
        cancellation: CancellationToken,
    ) -> Result<Value> {
        self.instance_stage(work, "capturing_migration").await?;
        let id = work_instance_id(work)?;
        let request: Export = input(work.spec["request"].clone())?;
        let code = identifier();
        let (row, package, redis_version) = {
            let mut connection = self.pool().acquire().await?;
            let row = ensure_snapshot_source(&mut connection, id, &work.id).await?;
            require_start_allowed(&mut connection, id).await?;
            let source_config = configuration(&row)?;
            if source_config.database.mode == "external" {
                return Err(CoreError::conflict(
                    "INSTANCE_MIGRATION_EXTERNAL_DATABASE",
                    "External databases must be migrated independently",
                ));
            }
            let framework: String = row.try_get("framework")?;
            if !matches!(framework.as_str(), "miao" | "trss") {
                return Err(incompatible());
            }
            let redis_version: Option<String> = sqlx::query_scalar(
                "SELECT r.version FROM (SELECT runtime_ids FROM instance_processes WHERE instance_id=? AND database_process IS NOT NULL ORDER BY generation DESC LIMIT 1) p JOIN json_each(p.runtime_ids) ids JOIN runtime_inventory r ON r.id=ids.value WHERE r.provider='redis_windows' AND r.ownership='managed'",
            ).bind(id).fetch_optional(&mut *connection).await?;
            let package = Package {
                format_version: 1,
                migration_id: work.id.clone(),
                source_host_id: host_id(&mut connection).await?,
                source_instance_id: id.into(),
                source_target: TARGET.into(),
                target_host_id: request.target_host_id,
                handoff_sha256: handoff_sha(&code),
                name: row.try_get("name")?,
                framework,
                configuration: portable_config(source_config),
                redis: None,
                entries: Vec::new(),
            };
            (row, package, redis_version)
        };
        let root = self.inner.root.clone();
        let (mut stage, sha, package, bytes) = blocking({
            let cancellation = cancellation.clone();
            move || capture_package(&root, &row, package, redis_version, &cancellation)
        })
        .await?;
        let value = package_summary(&package, &sha, bytes, "exported");
        let _guard = self.inner.writer.lock().await;
        self.ensure_accepting()?;
        let mut tx = self.pool().begin().await?;
        ensure_work_active(&mut tx, &work.id).await?;
        ensure_snapshot_source(&mut tx, id, &work.id).await?;
        require_start_allowed(&mut tx, id).await?;
        sqlx::query("INSERT INTO instance_migration_exports(instance_id,migration_id,target_host,manifest_sha256,handoff_code) VALUES (?,?,?,?,?)")
            .bind(id).bind(&work.id).bind(&package.target_host_id).bind(&sha).bind(code).execute(&mut *tx).await?;
        sqlx::query("UPDATE instance_details SET restart_at=NULL,operation_generation=operation_generation+1 WHERE instance_id=?")
            .bind(id).execute(&mut *tx).await?;
        sqlx::query("UPDATE schedules SET enabled=0,next_run_at=NULL,revision=revision+1,updated_at=? WHERE instance_id=? AND enabled=1")
            .bind(now()).bind(id).execute(&mut *tx).await?;
        migration_journal(&mut tx, work, id, "instance.migrationExported", &value).await?;
        if cancellation.is_cancelled() {
            return Err(cancelled());
        }
        stage.publish()?;
        self.commit_snapshot(tx, work, &value, vec![stage]).await?;
        Ok(value)
    }

    async fn import_migration(
        &self,
        work: &Work,
        cancellation: CancellationToken,
    ) -> Result<Value> {
        self.instance_stage(work, "verifying_migration").await?;
        let review = ImportReview {
            id: spec_text(work, "migrationId")?.to_owned(),
            sha: spec_text(work, "sha256")?.to_owned(),
            handoff: spec_text(work, "handoffSha256")?.to_owned(),
            preview: work.spec["reviewOnly"]
                .as_bool()
                .ok_or_else(CoreError::internal)?,
            host: {
                let mut connection = self.pool().acquire().await?;
                host_id(&mut connection).await?
            },
        };
        let root = self.inner.root.clone();
        let target = work.id.clone();
        let (package, bytes, project, mut redis) = blocking({
            let cancellation = cancellation.clone();
            let review = review.clone();
            move || verify_package(&root, &review, &target, &cancellation)
        })
        .await?;
        let mut value = package_summary(
            &package,
            &review.sha,
            bytes,
            if review.preview { "preview" } else { "held" },
        );
        let _guard = self.inner.writer.lock().await;
        self.ensure_accepting()?;
        let mut tx = self.pool().begin().await?;
        ensure_work_active(&mut tx, &work.id).await?;
        let claimed: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM instance_migration_imports WHERE migration_id=? OR (source_host=? AND source_instance=?))")
            .bind(&package.migration_id).bind(&package.source_host_id).bind(&package.source_instance_id).fetch_one(&mut *tx).await?;
        if claimed {
            return Err(CoreError::conflict(
                "INSTANCE_MIGRATION_ALREADY_IMPORTED",
                "That source or ticket was already registered on this host",
            ));
        }
        let Some(mut project) = project else {
            return Ok(value);
        };
        let path = project.target_path();
        let path = path
            .to_str()
            .ok_or_else(|| CoreError::invalid("Target must use a Unicode path"))?;
        let identity = project.project_identity()?;
        let instance = &work.id;
        value["instanceId"] = json!(instance);
        sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES (?,?,?,?,'{}','stopped','stopped','unavailable',?)")
            .bind(instance).bind(&package.name).bind(&package.framework).bind(path).bind(now()).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO instance_details(instance_id,canonical_key,inspection,configuration,managed,updated_at) VALUES (?,?,'{}',?,1,?)")
            .bind(instance).bind(identity).bind(serde_json::to_string(&package.configuration)?).bind(now()).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO instance_migration_imports(migration_id,source_host,source_instance,instance_id,manifest_sha256,redis_version) VALUES (?,?,?,?,?,?)")
            .bind(&package.migration_id).bind(&package.source_host_id).bind(&package.source_instance_id)
            .bind(instance).bind(&review.sha).bind(package.redis.as_ref().map(|saved| &saved.version)).execute(&mut *tx).await?;
        migration_journal(
            &mut tx,
            work,
            instance,
            "instance.migrationImported",
            &value,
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
            tx,
            work,
            &value,
            std::iter::once(project).chain(redis).collect(),
        )
        .await?;
        Ok(value)
    }

    pub(crate) async fn activate_migration(
        &self,
        tx: &mut Transaction<'_, Sqlite>,
        id: &str,
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        require_supported()?;
        let request: Activate = input(body)?;
        require_confirmation(request.confirmed && request.confirmed_paths_and_dependencies)?;
        let row = ensure_snapshot_source(tx, id, "").await?;
        require_not_exported(tx, id).await?;
        let (migration, sha): (String, String) = sqlx::query_as("SELECT migration_id,manifest_sha256 FROM instance_migration_imports WHERE instance_id=? AND active=0")
            .bind(id).fetch_optional(&mut **tx).await?.ok_or_else(CoreError::not_found)?;
        if request.sha256 != sha {
            return Err(integrity_error());
        }
        let config = configuration(&row)?;
        let node = bound(tx, id, "node", true).await?;
        let db = if config.database.mode == "managed" {
            bound(tx, id, "redis_windows", true).await?
        } else {
            None
        };
        require_redis_version(tx, id, db.as_ref().map(|runtime| runtime.version.as_str())).await?;
        if config.entrypoint.is_none() {
            bound(tx, id, "browser", true).await?;
            if node.is_none_or(|runtime| runtime.version != "24.14.1") || db.is_none() {
                return Err(incompatible());
            }
        }
        blocking(move || {
            let project = open_registered(&row)?;
            project.hold_file(config.entrypoint.as_deref().unwrap_or("app.js"))?;
            if config.cwd != "." {
                project.subdirectory(&config.cwd)?;
            }
            Ok(())
        })
        .await?;
        sqlx::query(
            "UPDATE instance_migration_imports SET active=1 WHERE instance_id=? AND active=0",
        )
        .bind(id)
        .execute(&mut **tx)
        .await?;
        record(
            tx,
            actor,
            "instance.migrationActivated",
            Some(id),
            None,
            json!({"migrationId":migration}),
        )
        .await?;
        Ok(json!({"instanceId":id,"migrationId":migration,"startAllowed":true}))
    }
}

pub(crate) async fn require_not_exported(
    connection: &mut SqliteConnection,
    id: &str,
) -> Result<()> {
    let exported: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM instance_migration_exports WHERE instance_id=?)",
    )
    .bind(id)
    .fetch_one(connection)
    .await?;
    if exported {
        return Err(CoreError::conflict(
            "INSTANCE_MIGRATION_SOURCE_FENCED",
            "This source was handed off; its original data is retained but cannot be started or cloned here",
        ));
    }
    Ok(())
}

pub(crate) async fn require_start_allowed(
    connection: &mut SqliteConnection,
    id: &str,
) -> Result<()> {
    require_not_exported(connection, id).await?;
    let held: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM instance_migration_imports WHERE instance_id=? AND active=0)",
    )
    .bind(id)
    .fetch_one(connection)
    .await?;
    if held {
        return Err(CoreError::conflict(
            "INSTANCE_MIGRATION_TARGET_HELD",
            "Review destination paths, dependencies and runtimes before lifting the migration hold",
        ));
    }
    Ok(())
}

pub(crate) async fn require_redis_version(
    connection: &mut SqliteConnection,
    id: &str,
    selected: Option<&str>,
) -> Result<()> {
    let expected: Option<String> = sqlx::query_scalar("SELECT redis_version FROM instance_migration_imports WHERE instance_id=? AND redis_version IS NOT NULL")
        .bind(id).fetch_optional(connection).await?;
    if expected
        .as_deref()
        .is_some_and(|expected| selected != Some(expected))
    {
        return Err(CoreError::conflict(
            "INSTANCE_MIGRATION_REDIS_VERSION",
            "Bind the same reviewed private Redis version as the source before opening the migrated RDB",
        ));
    }
    Ok(())
}

async fn host_id(connection: &mut SqliteConnection) -> Result<String> {
    let id: String = sqlx::query_scalar("SELECT id FROM migration_host WHERE singleton=1")
        .fetch_one(connection)
        .await?;
    if !valid_id(&id) {
        return Err(CoreError::internal());
    }
    Ok(id)
}

async fn migration_journal(
    tx: &mut Transaction<'_, Sqlite>,
    work: &Work,
    instance: &str,
    event: &str,
    value: &Value,
) -> Result<()> {
    sqlx::query("UPDATE tasks SET result=? WHERE id=?")
        .bind(value.to_string())
        .bind(&work.id)
        .execute(&mut **tx)
        .await?;
    record(
        tx,
        &work.actor,
        event,
        Some(instance),
        Some(&work.id),
        json!({"migrationId":value["migrationId"]}),
    )
    .await
}

fn capture_package(
    root: &Path,
    row: &SqliteRow,
    mut package: Package,
    redis_version: Option<String>,
    cancellation: &CancellationToken,
) -> Result<(InstanceStage, String, Package, u64)> {
    let project = scoped_project(open_registered(row)?, root)?;
    let mut source_redis = instance_redis_snapshot(root, &package.source_instance_id)?;
    let mut budget = Budget::new(cancellation);
    let expected = scan(&project, None, &mut budget, true)?;
    if let Some(redis) = &mut source_redis {
        let version = redis_version.ok_or_else(incompatible)?;
        package.redis = Some(Redis {
            version,
            file: transfer(redis, None, &mut budget)?,
        });
    }
    let stage = InstanceStage::migration_out(root, &package.migration_id)?;
    require_space(&stage, budget.bytes)?;
    stage.create_directory("project")?;
    budget.bytes = 0;
    package.entries = scan(&project, Some(&stage), &mut budget, true)?;
    if package.entries != expected {
        return Err(source_changed());
    }
    if let (Some(source), Some(saved)) = (&mut source_redis, &package.redis) {
        source.rewind()?;
        if transfer(source, Some(stage.create_file("redis.rdb")?), &mut budget)? != saved.file {
            return Err(source_changed());
        }
    }
    project.ensure_current()?;
    let bytes = serde_json::to_vec(&package)?;
    validate_package(&package)?;
    stage.write_manifest(&bytes)?;
    Ok((stage, hex(&Sha256::digest(&bytes)), package, budget.bytes))
}

#[derive(Clone)]
struct ImportReview {
    id: String,
    sha: String,
    handoff: String,
    host: String,
    preview: bool,
}

fn verify_package(
    root: &Path,
    review: &ImportReview,
    target: &str,
    cancellation: &CancellationToken,
) -> Result<(Package, u64, Option<InstanceStage>, Option<InstanceStage>)> {
    let archive = InstanceArchive::migration_in(root, &review.id)?;
    let bytes = archive.manifest()?;
    if hex(&Sha256::digest(&bytes)) != review.sha {
        return Err(integrity_error());
    }
    let package: Package = serde_json::from_slice(&bytes).map_err(|_| integrity_error())?;
    if package.migration_id != review.id || package.handoff_sha256 != review.handoff {
        return Err(integrity_error());
    }
    if package.target_host_id != review.host || package.source_host_id == review.host {
        return Err(CoreError::conflict(
            "INSTANCE_MIGRATION_WRONG_TARGET",
            "The ticket is bound to a different target owner",
        ));
    }
    let bytes = validate_package(&package)?;
    let project = InstanceStage::project(root, target)?;
    let redis = package
        .redis
        .as_ref()
        .map(|_| InstanceStage::database(root, target))
        .transpose()?;
    require_space(&project, bytes)?;
    if let (Some(stage), Some(redis)) = (&redis, &package.redis) {
        require_space(stage, redis.file.bytes)?;
    }
    let mut budget = Budget::new(cancellation);
    for entry in &package.entries {
        budget.check()?;
        if let Some(expected) = &entry.file {
            let mut file = archive.file(&format!("project/{}", entry.path))?;
            let output = if review.preview {
                None
            } else {
                Some(project.create_file(&entry.path)?)
            };
            verify_transfer(&mut file, output, expected, &mut budget)?;
        } else if !review.preview {
            project.create_directory(&entry.path)?;
        }
    }
    if let (Some(stage), Some(saved)) = (&redis, &package.redis) {
        let output = if review.preview {
            None
        } else {
            Some(stage.create_file("data/dump.rdb")?)
        };
        verify_transfer(
            &mut archive.file("redis.rdb")?,
            output,
            &saved.file,
            &mut budget,
        )?;
    }
    if budget.bytes != bytes {
        return Err(integrity_error());
    }
    Ok((
        package,
        bytes,
        (!review.preview).then_some(project),
        redis.filter(|_| !review.preview),
    ))
}

fn verify_transfer(
    file: &mut File,
    output: Option<File>,
    expected: &Fingerprint,
    budget: &mut Budget<'_>,
) -> Result<()> {
    if file.metadata()?.len() != expected.bytes
        || transfer(&mut file.take(expected.bytes + 1), output, budget)? != *expected
    {
        return Err(integrity_error());
    }
    Ok(())
}

fn validate_package(package: &Package) -> Result<u64> {
    if package.format_version != 1
        || package.source_target != TARGET
        || !matches!(package.framework.as_str(), "miao" | "trss")
    {
        return Err(incompatible());
    }
    if ![
        &package.migration_id,
        &package.source_host_id,
        &package.source_instance_id,
        &package.target_host_id,
    ]
    .into_iter()
    .all(|id| valid_id(id))
        || package.name.trim().is_empty()
        || package.name.len() > 120
        || package.name.chars().any(char::is_control)
        || package.entries.len() > MAX_ENTRIES
        || package.source_host_id == package.target_host_id
        || serde_json::to_value(&package.configuration)?
            != serde_json::to_value(portable_config(package.configuration.clone()))?
        || package.redis.as_ref().is_some_and(|redis| {
            package.configuration.database.mode != "managed"
                || redis.version.is_empty()
                || redis.version.len() > 48
        })
    {
        return Err(integrity_error());
    }
    package.configuration.validate()?;
    let mut files = HashSet::new();
    let mut directories = HashSet::new();
    let mut names = HashSet::new();
    let mut bytes = 0u64;
    for entry in &package.entries {
        validate_relative(&entry.path)?;
        if entry.path.len() > 1024
            || entry.path.split('/').count() > 32
            || !names.insert(entry.path.to_lowercase())
            || entry
                .path
                .split('/')
                .any(|part| part.eq_ignore_ascii_case("node_modules"))
            || entry
                .path
                .rsplit_once('/')
                .is_some_and(|(parent, _)| !directories.contains(parent))
        {
            return Err(integrity_error());
        }
        if let Some(file) = &entry.file {
            if native_payload(&entry.path) {
                return Err(native_payload_error());
            }
            add_file(&mut bytes, file)?;
            files.insert(entry.path.as_str());
        } else {
            directories.insert(entry.path.as_str());
        }
    }
    if files.iter().any(|path| {
        ["-wal", "-shm", "-journal"].iter().any(|suffix| {
            path.strip_suffix(suffix)
                .is_some_and(|base| files.contains(base))
        })
    }) || !files.contains(
        package
            .configuration
            .entrypoint
            .as_deref()
            .unwrap_or("app.js"),
    ) {
        return Err(integrity_error());
    }
    if let Some(redis) = &package.redis {
        add_file(&mut bytes, &redis.file)?;
    }
    Ok(bytes)
}

fn add_file(total: &mut u64, file: &Fingerprint) -> Result<()> {
    if !valid_digest(&file.sha256) {
        return Err(integrity_error());
    }
    *total = total
        .checked_add(file.bytes)
        .filter(|total| *total <= MAX_BYTES)
        .ok_or_else(limit)?;
    Ok(())
}

fn portable_config(mut config: InstanceConfiguration) -> InstanceConfiguration {
    config.revision = 0;
    config.icon = None;
    config.inherit_environment = false;
    config.environment.clear();
    config.arguments.clear();
    config.database.host = "127.0.0.1".into();
    config.database.port = 0;
    config.restart.enabled = false;
    config.bridge_requested = false;
    config
}

fn package_summary(package: &Package, sha: &str, bytes: u64, phase: &str) -> Value {
    json!({"migrationId":package.migration_id,"phase":phase,"sha256":sha,"bytes":bytes,
        "entries":package.entries.len(),"sourceTarget":package.source_target,"targetHostId":package.target_host_id,
        "framework":package.framework,"redisVersion":package.redis.as_ref().map(|saved| &saved.version),
        "dependenciesRequireReview":true,"pathAndPortReviewRequired":true})
}

fn handoff_sha(code: &str) -> String {
    hex(&Sha256::digest(
        [
            b"tsukimi:offline-migration:v1\0".as_slice(),
            code.as_bytes(),
        ]
        .concat(),
    ))
}

fn spec_text<'work>(work: &'work Work, key: &str) -> Result<&'work str> {
    work.spec[key].as_str().ok_or_else(CoreError::internal)
}

fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub(super) fn native_payload(path: &str) -> bool {
    let leaf = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    [".node", ".dll", ".exe", ".so", ".dylib"]
        .iter()
        .any(|suffix| leaf.ends_with(suffix))
        || leaf.contains(".so.")
}

pub(super) fn native_payload_error() -> CoreError {
    CoreError::new(
        "INSTANCE_MIGRATION_NATIVE_PAYLOAD",
        "This project has a standalone native binary; review and rebuild it on the destination before migrating",
        422,
    )
}

fn integrity_error() -> CoreError {
    CoreError::conflict(
        "INSTANCE_MIGRATION_INTEGRITY",
        "The offline package or ticket does not match the verified manifest",
    )
}

fn incompatible() -> CoreError {
    CoreError::new(
        "INSTANCE_MIGRATION_COMPATIBILITY",
        "The source platform, format, framework or private runtime is not compatible with this migration",
        422,
    )
}
