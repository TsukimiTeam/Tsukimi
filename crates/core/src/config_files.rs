use std::{collections::HashMap, path::Path};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Row, Sqlite, SqliteConnection, Transaction};
use tsukimi_framework::ProjectRoot;
use tsukimi_runtime::{ConfigArchive, MAX_CONFIG_BYTES};
use yaml_rust2::{
    Yaml, YamlLoader,
    parser::{Event, Parser},
};

use crate::{
    CoreError, Engine, Result, hex, identifier,
    instance_types::validate_relative,
    instances::{
        FileCompensation, blocking, detail, ensure_no_runtime_lease, ensure_work_active, input,
        open_registered, require_confirmation, work_instance_id,
    },
    now,
    reads::valid_id,
    record,
    tasks::Work,
    writes::create_work,
};

pub(crate) type ConfigQueue = tokio::sync::Mutex<HashMap<String, ConfigChange>>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ConfigTarget {
    path: String,
    confirmed_sensitive: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EditInput {
    path: String,
    confirmed_sensitive: bool,
    expected_sha256: String,
    content: String,
    allow_format_change: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WriteInput {
    confirmed: bool,
    edit: EditInput,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RestoreInput {
    confirmed: bool,
    confirmed_sensitive: bool,
    backup_id: String,
    expected_sha256: String,
}

pub(crate) enum ConfigChange {
    Edit {
        path: String,
        expected: String,
        candidate: String,
        allow_format_change: bool,
    },
    Restore {
        backup_id: String,
        expected: String,
    },
    Guoba(crate::bridge_guoba::GuobaSave),
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Syntax {
    Yaml,
    Json,
    Toml,
}

#[derive(PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct TextFormat {
    encoding: &'static str,
    utf8_bom: bool,
    line_endings: &'static str,
}

const TRSS_CONFIG_SHA: &str = "f4c06623b7007ed23b8646f1182981a00e9740c3659de906e23991c07ef3f760";
const MIAO_CONFIG_SHA: &str = "aa62e59ef32d3226de4dd67f9c54951e2940fb5d9320de7ad137b2c1fe8f2617";
const BACKUPS_PER_INSTANCE: i64 = 128;

impl Engine {
    pub(crate) async fn read_config_file(
        &self,
        id: &str,
        action: &str,
        body: Value,
    ) -> Result<Value> {
        if action == "preview" {
            let request: EditInput = input(body)?;
            let syntax = request.validate()?;
            let mut connection = self.pool().acquire().await?;
            let row = detail(&mut connection, id).await?;
            drop(connection);
            return blocking(move || {
                let root = open_registered(&row)?;
                let file = root.read(&request.path, MAX_CONFIG_BYTES)?;
                compare_revision(&request.expected_sha256, &file.sha256)?;
                check_candidate(syntax, &file.content, &request.content, request.allow_format_change)?;
                Ok(json!({"editMode":"text","previousSha256":file.sha256,"sha256":digest(request.content.as_bytes()),"previousFormat":format(&file.content),"format":format(&request.content),"changed":file.content!=request.content}))
            }).await;
        }
        let request: ConfigTarget = input(body)?;
        authorize_sensitive(request.confirmed_sensitive)?;
        let syntax = config_path(&request.path)?;
        let mut connection = self.pool().acquire().await?;
        let row = detail(&mut connection, id).await?;
        if action == "history" {
            let rows = sqlx::query("SELECT id,sha256,replacement_sha256,applied,created_at FROM config_file_backups WHERE instance_id=? AND relative_path=? ORDER BY created_at DESC,id DESC LIMIT ?")
                .bind(id).bind(&request.path).bind(BACKUPS_PER_INSTANCE).fetch_all(&mut *connection).await?;
            let items = rows.iter().map(|row| -> Result<Value> {
                Ok(json!({"backupId":row.try_get::<String,_>("id")?,"sha256":row.try_get::<String,_>("sha256")?,"replacementSha256":row.try_get::<String,_>("replacement_sha256")?,"applied":row.try_get::<bool,_>("applied")?,"createdAt":row.try_get::<i64,_>("created_at")?}))
            }).collect::<Result<Vec<_>>>()?;
            return Ok(json!({"items":items}));
        }
        if action != "read" {
            return Err(CoreError::not_found());
        }
        drop(connection);
        blocking(move || {
            let root = open_registered(&row)?;
            let file = root.read(&request.path, MAX_CONFIG_BYTES)?;
            let file_format = format(&file.content);
            let valid = validate_document(syntax, &file.content).is_ok();
            Ok(json!({"path":request.path,"syntax":syntax,"editMode":"text","content":file.content,"sha256":file.sha256,"format":file_format,"syntaxValid":valid}))
        }).await
    }

    pub(crate) async fn queue_config_change(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &str,
        action: &str,
        body: Value,
        actor: &str,
    ) -> Result<(Value, String, ConfigChange)> {
        let change = match action {
            "write" => {
                let request: WriteInput = input(body)?;
                require_confirmation(request.confirmed)?;
                let syntax = request.edit.validate()?;
                validate_document(syntax, &request.edit.content)?;
                ConfigChange::Edit {
                    path: request.edit.path,
                    expected: request.edit.expected_sha256,
                    candidate: request.edit.content,
                    allow_format_change: request.edit.allow_format_change,
                }
            }
            "restore" => {
                let request: RestoreInput = input(body)?;
                require_confirmation(request.confirmed)?;
                authorize_sensitive(request.confirmed_sensitive)?;
                validate_digest(&request.expected_sha256)?;
                if !valid_id(&request.backup_id) {
                    return Err(CoreError::invalid(
                        "Invalid configuration backup identifier",
                    ));
                }
                ConfigChange::Restore {
                    backup_id: request.backup_id,
                    expected: request.expected_sha256,
                }
            }
            _ => return Err(CoreError::not_found()),
        };
        ensure_config_writable(transaction, id, "").await?;
        let task_id = create_work(
            transaction,
            "instance.configEdit",
            &format!("instance:{id}"),
            &json!({"instanceId":id}),
            actor,
            1,
            None,
        )
        .await?;
        Ok((json!({"taskId":task_id}), task_id, change))
    }

    pub(crate) async fn execute_config_change(&self, work: &Work) -> Result<Value> {
        let change = self
            .inner
            .config_queue
            .lock()
            .await
            .remove(&work.id)
            .ok_or_else(|| {
                CoreError::conflict(
                    "CONFIG_REVIEW_REQUIRED",
                    "Submit a fresh confirmed edit with the current file revision",
                )
            })?;
        if let ConfigChange::Guoba(input) = change {
            return self.save_guoba(work, input).await;
        }
        self.instance_stage(work, "backing_up_config").await?;
        let id = work_instance_id(work)?;
        let _guard = self.inner.writer.lock().await;
        self.ensure_accepting()?;
        let mut transaction = self.pool().begin().await?;
        ensure_work_active(&mut transaction, &work.id).await?;
        let row = detail(&mut transaction, id).await?;
        ensure_config_writable(&mut transaction, id, &work.id).await?;
        let archive_root = self.inner.root.clone();
        let instance = id.to_owned();
        let (path, expected, candidate, allow_format_change) = match change {
            ConfigChange::Edit {
                path,
                expected,
                candidate,
                allow_format_change,
            } => (path, expected, candidate, allow_format_change),
            ConfigChange::Restore {
                backup_id,
                expected,
            } => {
                let backup = sqlx::query("SELECT relative_path,sha256 FROM config_file_backups WHERE id=? AND instance_id=?")
                    .bind(&backup_id).bind(id).fetch_optional(&mut *transaction).await?.ok_or_else(CoreError::not_found)?;
                let path: String = backup.try_get("relative_path")?;
                let sha256: String = backup.try_get("sha256")?;
                let bytes = blocking({
                    let instance = instance.clone();
                    let archive_root = archive_root.clone();
                    move || {
                        Ok(ConfigArchive::open(&archive_root, &instance, false)?
                            .read(&backup_id)?)
                    }
                })
                .await?;
                if digest(&bytes) != sha256 {
                    return Err(CoreError::conflict(
                        "CONFIG_BACKUP_CHANGED",
                        "The archived bytes do not match the recorded revision",
                    ));
                }
                (
                    path,
                    expected,
                    String::from_utf8(bytes).map_err(|_| invalid_encoding())?,
                    true,
                )
            }
            ConfigChange::Guoba(_) => return Err(CoreError::internal()),
        };
        let syntax = config_path(&path)?;
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM config_file_backups WHERE instance_id=?")
                .bind(id)
                .fetch_one(&mut *transaction)
                .await?;
        if count >= BACKUPS_PER_INSTANCE {
            return Err(CoreError::conflict(
                "CONFIG_BACKUP_LIMIT",
                "The instance reached its config history limit; no backups were removed",
            ));
        }
        let archive = identifier();
        let (root, original, candidate, revised, changed) = blocking({
            let path = path.clone();
            let expected = expected.clone();
            let archive = archive.clone();
            move || {
                let root = open_registered(&row)?;
                let file = root.read(&path, MAX_CONFIG_BYTES)?;
                compare_revision(&expected, &file.sha256)?;
                check_candidate(syntax, &file.content, &candidate, allow_format_change)?;
                let changed = file.content != candidate;
                if changed {
                    ConfigArchive::open(&archive_root, &instance, true)?
                        .store(&archive, file.content.as_bytes())?;
                }
                let revised = digest(candidate.as_bytes());
                Ok((root, file.content.into_bytes(), candidate, revised, changed))
            }
        })
        .await?;
        if !changed {
            transaction.commit().await?;
            return Ok(json!({"sha256":revised,"backupId":null,"changed":false,"editMode":"text"}));
        }
        sqlx::query("INSERT INTO config_file_backups(id,instance_id,relative_path,sha256,replacement_sha256,created_at) VALUES (?,?,?,?,?,?)")
            .bind(&archive).bind(id).bind(&path).bind(&expected).bind(&revised).bind(now()).execute(&mut *transaction).await?;
        transaction.commit().await?;
        self.ensure_accepting()?;
        let mut compensation = blocking(move || {
            root.ensure_current()?;
            let edited = root.atomic_write(&path, &expected, candidate.as_bytes())?;
            Ok(FileCompensation::new(root, path, original, edited.sha256))
        })
        .await?;
        let result = json!({"sha256":revised,"backupId":archive,"changed":true,"editMode":"text"});
        let mut transaction = self.pool().begin().await?;
        sqlx::query("UPDATE config_file_backups SET applied=1 WHERE id=?")
            .bind(archive)
            .execute(&mut *transaction)
            .await?;
        sqlx::query("UPDATE tasks SET result=? WHERE id=?")
            .bind(result.to_string())
            .bind(&work.id)
            .execute(&mut *transaction)
            .await?;
        record(
            &mut transaction,
            &work.actor,
            "instance.configEdited",
            Some(id),
            Some(&work.id),
            result.clone(),
        )
        .await?;
        transaction.commit().await?;
        compensation.commit();
        Ok(result)
    }

    pub(crate) async fn config_profile(&self, id: &str) -> Result<Value> {
        let mut connection = self.pool().acquire().await?;
        let row = detail(&mut connection, id).await?;
        drop(connection);
        let framework: String = row.try_get("framework")?;
        blocking(move || profile(&open_registered(&row)?, &framework)).await
    }
}

pub(crate) async fn ensure_config_writable(
    connection: &mut SqliteConnection,
    id: &str,
    excluding: &str,
) -> Result<()> {
    let row = detail(connection, id).await?;
    let state = row.try_get::<&str, _>("observed_state")?;
    if !matches!(state, "running" | "starting" | "stopping" | "backoff") {
        ensure_no_runtime_lease(connection, id).await?;
    }
    let occupied: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM tasks WHERE resource=? AND id<>? AND state IN ('pending','running','cancel_requested','paused'))")
        .bind(format!("instance:{id}")).bind(excluding).fetch_one(connection).await?;
    if occupied {
        return Err(CoreError::conflict(
            "INSTANCE_BUSY",
            "Wait for the ongoing instance action before modifying its configuration",
        ));
    }
    Ok(())
}

pub(crate) async fn ensure_project_idle(
    connection: &mut SqliteConnection,
    id: &str,
    excluding: &str,
) -> Result<()> {
    let row = detail(connection, id).await?;
    if matches!(
        row.try_get::<&str, _>("observed_state")?,
        "running" | "starting" | "stopping" | "backoff"
    ) {
        return Err(CoreError::conflict(
            "INSTANCE_ACTIVE",
            "Stop this instance before modifying its project",
        ));
    }
    ensure_no_runtime_lease(connection, id).await?;
    let occupied: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM tasks WHERE resource=? AND id<>? AND state IN ('pending','running','cancel_requested','paused'))")
        .bind(format!("instance:{id}")).bind(excluding).fetch_one(connection).await?;
    if occupied {
        return Err(CoreError::conflict(
            "INSTANCE_BUSY",
            "Wait for the ongoing instance action before modifying its project",
        ));
    }
    Ok(())
}

impl EditInput {
    fn validate(&self) -> Result<Syntax> {
        authorize_sensitive(self.confirmed_sensitive)?;
        validate_digest(&self.expected_sha256)?;
        config_path(&self.path)
    }
}

fn authorize_sensitive(confirmed: bool) -> Result<()> {
    if !confirmed {
        return Err(CoreError::new(
            "CONFIG_SENSITIVE_AUTHORIZATION_REQUIRED",
            "Authorize access to this exact configuration document; it can contain secrets",
            403,
        ));
    }
    Ok(())
}

fn config_path(path: &str) -> Result<Syntax> {
    validate_relative(path)?;
    let parts = path.split('/').collect::<Vec<_>>();
    if path.len() > 256
        || parts.iter().any(|part| {
            part.starts_with('.')
                || ["node_modules", "backups", "state", "runtimes"]
                    .iter()
                    .any(|reserved| part.eq_ignore_ascii_case(reserved))
        })
        || !matches!(
            parts.as_slice(),
            ["config", "config", _, ..] | ["plugins", _, "config", _, ..]
        )
    {
        return Err(CoreError::new(
            "CONFIG_PATH_RESTRICTED",
            "Only existing user config documents in config/config or plugin config directories are allowed",
            403,
        ));
    }
    match Path::new(path)
        .extension()
        .and_then(std::ffi::OsStr::to_str)
    {
        Some("yaml" | "yml") => Ok(Syntax::Yaml),
        Some("json") => Ok(Syntax::Json),
        Some("toml") => Ok(Syntax::Toml),
        _ => Err(CoreError::invalid("Expected .yaml, .yml, .json or .toml")),
    }
}

fn validate_digest(value: &str) -> Result<()> {
    if value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Ok(());
    }
    Err(CoreError::invalid(
        "Expected an exact lowercase SHA-256 revision",
    ))
}

fn compare_revision(expected: &str, current: &str) -> Result<()> {
    if expected == current {
        return Ok(());
    }
    Err(CoreError::conflict(
        "FILE_CONFLICT",
        "The configuration document changed; reload it and review the diff",
    ))
}

fn digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn text_without_bom(content: &str) -> &str {
    content.strip_prefix('\u{feff}').unwrap_or(content)
}

fn format(content: &str) -> TextFormat {
    let crlf = content.matches("\r\n").count();
    let lf = content.matches('\n').count() - crlf;
    let cr = content.matches('\r').count() - crlf;
    let line_endings = match (crlf > 0, lf > 0, cr > 0) {
        (true, false, false) => "crlf",
        (false, true, false) => "lf",
        (false, false, true) => "cr",
        (false, false, false) => "none",
        _ => "mixed",
    };
    TextFormat {
        encoding: "utf-8",
        utf8_bom: content.starts_with('\u{feff}'),
        line_endings,
    }
}

fn check_candidate(
    syntax: Syntax,
    original: &str,
    candidate: &str,
    allow_change: bool,
) -> Result<()> {
    if !allow_change && format(original) != format(candidate) {
        return Err(CoreError::conflict(
            "CONFIG_FORMAT_CHANGED",
            "Review and explicitly approve the BOM or newline format change",
        ));
    }
    validate_document(syntax, candidate)
}

fn invalid_encoding() -> CoreError {
    CoreError::new(
        "CONFIG_ENCODING_UNSUPPORTED",
        "Only UTF-8 text with an optional UTF-8 BOM is supported",
        422,
    )
}

fn invalid_syntax() -> CoreError {
    CoreError::new(
        "CONFIG_SYNTAX_INVALID",
        "The text is invalid or exceeds the format safety limits",
        422,
    )
}

fn validate_document(syntax: Syntax, content: &str) -> Result<()> {
    if content.len() as u64 > MAX_CONFIG_BYTES || content.contains('\0') {
        return Err(invalid_encoding());
    }
    let content = text_without_bom(content);
    match syntax {
        Syntax::Yaml => parse_yaml(content).map(|_| ()),
        Syntax::Json => serde_json::from_str::<Value>(content)
            .map(|_| ())
            .map_err(|_| invalid_syntax()),
        Syntax::Toml => content
            .parse::<toml::Table>()
            .map(|_| ())
            .map_err(|_| invalid_syntax()),
    }
}

fn parse_yaml(content: &str) -> Result<Yaml> {
    let mut parser = Parser::new_from_str(content);
    let mut count = 0_u32;
    let mut depth = 0_u32;
    let mut documents = 0_u32;
    loop {
        count += 1;
        if count > 4096 || depth > 32 {
            return Err(invalid_syntax());
        }
        let (event, _) = parser.next_token().map_err(|_| invalid_syntax())?;
        match event {
            Event::StreamEnd => break,
            Event::DocumentStart => {
                documents += 1;
                if documents > 1 {
                    return Err(invalid_syntax());
                }
            }
            Event::Scalar(_, _, 0, None) => (),
            Event::MappingStart(0, None) | Event::SequenceStart(0, None) => depth += 1,
            Event::MappingEnd | Event::SequenceEnd => {
                depth = depth.checked_sub(1).ok_or_else(invalid_syntax)?
            }
            Event::StreamStart | Event::DocumentEnd => (),
            _ => return Err(invalid_syntax()),
        }
    }
    Ok(YamlLoader::load_from_str(content)
        .map_err(|_| invalid_syntax())?
        .pop()
        .unwrap_or(Yaml::Null))
}

#[derive(Clone, Copy)]
struct Field {
    file: &'static str,
    key: &'static str,
    kind: &'static str,
    category: &'static str,
    description: &'static str,
    sensitive: bool,
    restart: bool,
}

const COMMON_FIELDS: &[Field] = &[
    Field {
        file: "bot",
        key: "log_level",
        kind: "log_level",
        category: "logging",
        description: "Framework log severity",
        sensitive: false,
        restart: false,
    },
    Field {
        file: "bot",
        key: "puppeteer_timeout",
        kind: "nullable_integer",
        category: "browser",
        description: "Puppeteer screenshot timeout; null leaves the backend default",
        sensitive: false,
        restart: true,
    },
    Field {
        file: "bot",
        key: "puppeteer_ws",
        kind: "nullable_string",
        category: "browser",
        description: "Optional external Puppeteer endpoint",
        sensitive: true,
        restart: true,
    },
    Field {
        file: "other",
        key: "masterQQ",
        kind: "account_list",
        category: "owners",
        description: "Privileged account identifiers",
        sensitive: true,
        restart: false,
    },
    Field {
        file: "other",
        key: "disablePrivate",
        kind: "boolean",
        category: "basic",
        description: "Restrict private commands for non-owners",
        sensitive: false,
        restart: false,
    },
    Field {
        file: "group",
        key: "default.singleCD",
        kind: "integer",
        category: "groups",
        description: "Default per-user command cooldown in milliseconds, before group-specific overrides",
        sensitive: false,
        restart: false,
    },
    Field {
        file: "redis",
        key: "port",
        kind: "port",
        category: "redis",
        description: "Framework Redis port; not a Tsukimi database binding",
        sensitive: false,
        restart: true,
    },
    Field {
        file: "redis",
        key: "password",
        kind: "nullable_string",
        category: "redis",
        description: "Framework Redis credential; never returned by this profile",
        sensitive: true,
        restart: true,
    },
];
const MIAO_FIELDS: &[Field] = &[
    Field {
        file: "qq",
        key: "platform",
        kind: "integer",
        category: "adapter",
        description: "Built-in ICQQ client platform number",
        sensitive: false,
        restart: true,
    },
    Field {
        file: "qq",
        key: "pwd",
        kind: "nullable_string",
        category: "adapter",
        description: "Built-in ICQQ credential",
        sensitive: true,
        restart: true,
    },
];
const TRSS_FIELDS: &[Field] = &[Field {
    file: "bot",
    key: "plugin_load_timeout",
    kind: "integer",
    category: "basic",
    description: "Timeout in seconds for loading directory plugins",
    sensitive: false,
    restart: true,
}];

fn profile(root: &ProjectRoot, framework: &str) -> Result<Value> {
    let (pin, extra) = match framework {
        "trss" => (TRSS_CONFIG_SHA, TRSS_FIELDS),
        "miao" => (MIAO_CONFIG_SHA, MIAO_FIELDS),
        _ => return Err(profile_unsupported()),
    };
    if root.read("lib/config/config.js", 64 * 1024)?.sha256 != pin {
        return Err(profile_unsupported());
    }
    let mut documents = HashMap::new();
    let mut fields = Vec::new();
    for field in COMMON_FIELDS.iter().chain(extra) {
        let (defaults, overrides) = match documents.entry(field.file) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => entry.insert((
                read_yaml(root, &format!("config/default_config/{}.yaml", field.file))?,
                optional_yaml(root, &format!("config/config/{}.yaml", field.file))?,
            )),
        };
        let default = yaml_key(defaults, field.key);
        let override_value = overrides
            .as_ref()
            .and_then(|value| yaml_key(value, field.key));
        let miao_user_only = framework == "miao"
            && (matches!(field.file, "redis" | "qq") || field.key == "masterQQ");
        let default_shadowed = framework == "trss"
            && field.file == "group"
            && overrides
                .as_ref()
                .and_then(|value| yaml_key(value, "default"))
                .is_some();
        let (effective, source) = if let Some(value) = override_value {
            (Some(value), "override")
        } else if !miao_user_only && !default_shadowed && default.is_some() {
            (default, "default")
        } else {
            (None, "missing")
        };
        let represent = |value: Option<&Yaml>| {
            (!field.sensitive)
                .then(|| value.and_then(|value| typed_value(field.kind, value)))
                .flatten()
                .unwrap_or(Value::Null)
        };
        let valid = effective.map(|value| {
            if field.sensitive && field.kind == "account_list" {
                matches!(
                    value,
                    Yaml::Array(_) | Yaml::Integer(_) | Yaml::String(_) | Yaml::Null
                )
            } else {
                typed_value(field.kind, value).is_some()
            }
        });
        fields.push(json!({"path":format!("config/config/{}.yaml",field.file),"key":field.key,"category":field.category,"kind":field.kind,"description":field.description,"default":represent(default),"value":represent(effective),"source":source,"valid":valid,"sensitive":field.sensitive,"activation":if field.restart {"restart_required"} else {"unknown"}}));
    }
    Ok(json!({"framework":framework,"adapterSha256":pin,"editMode":"text","fields":fields}))
}

fn typed_value(kind: &str, value: &Yaml) -> Option<Value> {
    match (kind, value) {
        ("log_level", Yaml::String(level))
            if matches!(
                level.as_str(),
                "trace" | "debug" | "info" | "warn" | "fatal" | "mark" | "error" | "off"
            ) =>
        {
            Some(json!(level))
        }
        ("boolean", Yaml::Boolean(value)) => Some(json!(value)),
        ("port", Yaml::Integer(value)) if (1..=65535).contains(value) => Some(json!(value)),
        ("nullable_integer" | "integer", Yaml::Integer(value))
            if (0..=9_007_199_254_740_991).contains(value) =>
        {
            Some(json!(value))
        }
        ("nullable_string", Yaml::String(value)) if value.len() <= 2048 => Some(json!(value)),
        ("nullable_string" | "nullable_integer", Yaml::Null) => Some(Value::Null),
        _ => None,
    }
}

fn yaml_key<'document>(document: &'document Yaml, key: &str) -> Option<&'document Yaml> {
    let mut current = document;
    for component in key.split('.') {
        current = current.as_hash()?.get(&Yaml::String(component.into()))?;
    }
    Some(current)
}

fn read_yaml(root: &ProjectRoot, path: &str) -> Result<Yaml> {
    let file = root.read(path, MAX_CONFIG_BYTES)?;
    parse_yaml(text_without_bom(&file.content))
}

fn optional_yaml(root: &ProjectRoot, path: &str) -> Result<Option<Yaml>> {
    match read_yaml(root, path) {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.code == "NOT_FOUND" => Ok(None),
        Err(error) => Err(error),
    }
}

fn profile_unsupported() -> CoreError {
    CoreError::new(
        "CONFIG_PROFILE_UNSUPPORTED",
        "The framework configuration implementation is not a reviewed profile; use authorized offline text editing",
        422,
    )
}
