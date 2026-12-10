use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[cfg(windows)]
use std::io;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{ConnectOptions, Connection, Row, SqliteConnection, sqlite::SqliteConnectOptions};
use tokio::sync::{Semaphore, SemaphorePermit};
use tsukimi_framework::ProjectRoot;

use crate::{
    CoreError, Engine, Result, hex,
    instance_types::validate_relative,
    instances::{blocking, detail, input, open_registered},
};

pub(crate) const MAX_DATABASE_BYTES: u64 = 64 * 1024 * 1024;
pub(crate) const DATABASE_DIRECTORY: &str = "data/db";
const MAX_RESPONSE: usize = 256 * 1024;
const MAX_SCAN: usize = 256;
const MAX_TABLES: usize = 24;
const MAX_INDEXES: usize = 16;
const MAX_COLUMNS: usize = 32;
const MAX_CELL: usize = 512;
const QUERY_DEADLINE: Duration = Duration::from_secs(3);
static READERS: Semaphore = Semaphore::const_new(2);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ScanInput {
    confirmed_sensitive: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SchemaInput {
    path: String,
    confirmed_sensitive: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct QueryInput {
    path: String,
    table: String,
    limit: u32,
    offset: u32,
    confirmed_sensitive: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExportInput {
    path: String,
    table: String,
    limit: u32,
    offset: u32,
    confirmed_sensitive: bool,
    format: ExportFormat,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum ExportFormat {
    Csv,
    Json,
}

impl From<ExportInput> for QueryInput {
    fn from(value: ExportInput) -> Self {
        Self {
            path: value.path,
            table: value.table,
            limit: value.limit,
            offset: value.offset,
            confirmed_sensitive: value.confirmed_sensitive,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum JournalMode {
    Wal,
    Rollback,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DatabaseFile {
    path: String,
    bytes: u64,
    journal_mode: JournalMode,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Column {
    name: String,
    declared_type: String,
    not_null: bool,
    primary_key_position: i64,
}

struct Table {
    name: String,
    without_rowid: bool,
}

struct TableColumns {
    names: Vec<String>,
    visible: Vec<Column>,
}

#[derive(Serialize)]
struct Cell {
    kind: &'static str,
    value: Option<String>,
    truncated: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    path: String,
    table: String,
    columns: Vec<String>,
    rows: Vec<Vec<Cell>>,
    next_offset: Option<u32>,
}

pub(crate) struct SqliteSource {
    path: PathBuf,
    immutable: bool,
    _directory: ProjectRoot,
    _files: Vec<File>,
}

pub(crate) const fn sqlite_platform_available() -> bool {
    cfg!(windows)
}

impl Engine {
    pub(crate) async fn read_instance_sqlite(
        &self,
        id: &str,
        action: &str,
        body: Value,
    ) -> Result<Value> {
        require_platform()?;
        let _permit = sqlite_read_permit()?;
        match action {
            "scan" => {
                let request: ScanInput = input(body)?;
                authorize_sensitive(request.confirmed_sensitive)?;
                let project = self.sqlite_project(id).await?;
                blocking(move || scan(&project)).await
            }
            "schema" => {
                let request: SchemaInput = input(body)?;
                authorize_sensitive(request.confirmed_sensitive)?;
                let project = self.sqlite_project(id).await?;
                let relative = request.path;
                let source = blocking({
                    let relative = relative.clone();
                    move || SqliteSource::open(&project, &relative)
                })
                .await?;
                let mut connection = source.connect().await?;
                let outcome = schema(&mut connection, &relative).await;
                finish_read(connection, outcome).await
            }
            "query" | "export" => {
                let (request, format) = if action == "export" {
                    let request: ExportInput = input(body)?;
                    let format = Some(request.format);
                    (request.into(), format)
                } else {
                    (input::<QueryInput>(body)?, None)
                };
                authorize_sensitive(request.confirmed_sensitive)?;
                validate_query(&request)?;
                let project = self.sqlite_project(id).await?;
                let source = blocking({
                    let path = request.path.clone();
                    move || SqliteSource::open(&project, &path)
                })
                .await?;
                let mut connection = source.connect().await?;
                let outcome = page(&mut connection, request).await;
                let result = finish_read(connection, outcome).await?;
                match format {
                    None => bounded(serde_json::to_value(result)?),
                    Some(format) => export(result, format),
                }
            }
            _ => Err(CoreError::not_found()),
        }
    }

    pub(crate) async fn sqlite_project(&self, id: &str) -> Result<ProjectRoot> {
        let mut connection = self.pool().acquire().await?;
        let row = detail(&mut connection, id).await?;
        let owner = self.inner.root.clone();
        drop(connection);
        blocking(move || scoped_project(open_registered(&row)?, &owner)).await
    }
}

pub(crate) fn sqlite_read_permit() -> Result<SemaphorePermit<'static>> {
    READERS.try_acquire().map_err(|_| {
        CoreError::new(
            "SQLITE_BUSY",
            "Another bounded SQLite read is in progress",
            429,
        )
    })
}

pub(crate) fn scoped_project(project: ProjectRoot, owner: &Path) -> Result<ProjectRoot> {
    let owner = ProjectRoot::open(owner)?;
    let project_path = project.path().to_string_lossy().to_lowercase();
    let owner_path = owner.path().to_string_lossy().to_lowercase();
    let project_path = Path::new(&project_path);
    let owner_path = Path::new(&owner_path);
    let managed_projects = owner_path.join("instances");
    if owner_path.starts_with(project_path)
        || (project_path.starts_with(owner_path)
            && (project_path == managed_projects || !project_path.starts_with(managed_projects)))
    {
        return Err(path_restricted());
    }
    Ok(project)
}

pub(crate) fn authorize_sensitive(confirmed: bool) -> Result<()> {
    if !confirmed {
        return Err(CoreError::new(
            "SQLITE_SENSITIVE_AUTHORIZATION_REQUIRED",
            "Authorize this exact database action; SQLite rows and metadata can contain credentials",
            403,
        ));
    }
    Ok(())
}

pub(crate) fn require_platform() -> Result<()> {
    if !sqlite_platform_available() {
        return Err(CoreError::new(
            "SQLITE_PLATFORM_UNVERIFIED",
            "Project SQLite ownership and file leases are only enabled on Windows",
            422,
        ));
    }
    Ok(())
}

pub(crate) fn validate_database_path(relative: &str) -> Result<()> {
    validate_relative(relative)?;
    let contents = relative
        .strip_prefix("data/db/")
        .ok_or_else(path_restricted)?;
    if relative.len() > 256
        || contents.split('/').count() > 5
        || !contents.split('/').all(allowed_component)
    {
        return Err(path_restricted());
    }
    Ok(())
}

fn allowed_component(name: &str) -> bool {
    let name = name.to_lowercase();
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    !name.starts_with('.')
        && !name.ends_with([' ', '.'])
        && !name.contains(['<', '>', '"', '|', '?', '*'])
        && !matches!(stem, "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
        && !["com", "lpt"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|suffix| {
                matches!(
                    suffix,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        })
        && !["-wal", "-shm", "-journal"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
        && ![
            "credential",
            "account",
            "token",
            "cookie",
            "secret",
            "session",
            "private",
            "node_modules",
            "manager.sqlite",
            "cache",
            "backup",
        ]
        .iter()
        .any(|part| name.contains(part))
}

pub(crate) fn database_parent(
    project: &ProjectRoot,
    relative: &str,
) -> Result<(ProjectRoot, String)> {
    validate_database_path(relative)?;
    let (relative_parent, leaf) = relative.rsplit_once('/').ok_or_else(path_restricted)?;
    Ok((project.subdirectory(relative_parent)?, leaf.into()))
}

fn scan(project: &ProjectRoot) -> Result<Value> {
    let mut pending = vec![(DATABASE_DIRECTORY.to_owned(), 0usize)];
    let mut items = Vec::new();
    let mut count = 0usize;
    let mut limited = false;
    'scan: while let Some((relative, depth)) = pending.pop() {
        let directory = match project.subdirectory(&relative) {
            Ok(directory) => directory,
            Err(error) if error.code == "NOT_FOUND" && depth == 0 => continue,
            Err(error) => return Err(error.into()),
        };
        for entry in directory.list("", 4096)? {
            count += 1;
            if count > MAX_SCAN {
                limited = true;
                break 'scan;
            }
            let child = format!("{relative}/{}", entry.name);
            if validate_database_path(&child).is_err() {
                continue;
            }
            match entry.kind.as_str() {
                "directory" if depth < 4 => pending.push((child, depth + 1)),
                "file" => {
                    if let Ok(mut file) = pin_regular(&directory.path().join(&entry.name), true)
                        && let Ok((journal_mode, bytes)) = header(&mut file)
                        && bytes <= MAX_DATABASE_BYTES
                    {
                        items.push(DatabaseFile {
                            path: child,
                            bytes,
                            journal_mode,
                        });
                    }
                }
                _ => {}
            }
        }
    }
    items.sort_unstable_by(|left, right| left.path.cmp(&right.path));
    project.ensure_current()?;
    bounded(json!({"items":items,"limited":limited}))
}

impl SqliteSource {
    pub(crate) fn open(project: &ProjectRoot, relative: &str) -> Result<Self> {
        let (directory, name) = database_parent(project, relative)?;
        let path = directory.path().join(&name);
        let mut main = pin_regular(&path, true)?;
        let (mode, size) = header(&mut main)?;
        if size > MAX_DATABASE_BYTES {
            return Err(database_limit());
        }
        let sidecar = |suffix: &str| directory.path().join(format!("{name}{suffix}"));
        let wal = optional_pin(&sidecar("-wal"))?;
        let shared = optional_pin(&sidecar("-shm"))?;
        if optional_pin(&sidecar("-journal"))?.is_some() {
            return Err(storage_busy());
        }
        let (immutable, files) = match (mode, wal, shared) {
            (JournalMode::Wal, Some(wal), Some(shared)) => {
                if wal.metadata()?.len() > 2 * MAX_DATABASE_BYTES
                    || shared.metadata()?.len() > 1024 * 1024
                {
                    return Err(database_limit());
                }
                (false, vec![main, wal, shared])
            }
            (_, None, None) => {
                let mut stable = pin_regular(&path, false)?;
                let (_, size) = header(&mut stable)?;
                if size > MAX_DATABASE_BYTES {
                    return Err(database_limit());
                }
                for suffix in ["-wal", "-shm", "-journal"] {
                    if optional_pin(&sidecar(suffix))?.is_some() {
                        return Err(storage_busy());
                    }
                }
                (true, vec![stable])
            }
            _ => return Err(storage_busy()),
        };
        project.ensure_current()?;
        Ok(Self {
            path,
            immutable,
            _directory: directory,
            _files: files,
        })
    }

    pub(crate) async fn connect(&self) -> Result<SqliteConnection> {
        let options = options(&self.path)
            .read_only(true)
            .immutable(self.immutable)
            .pragma("query_only", "ON");
        #[cfg(windows)]
        let options = options.vfs(source_vfs::register()?);
        let mut connection = options.connect().await.map_err(sqlite_error)?;
        if let Err(error) = set_limits(&mut connection, QUERY_DEADLINE).await {
            let _ = connection.close().await;
            return Err(error);
        }
        Ok(connection)
    }
}

fn header(file: &mut File) -> Result<(JournalMode, u64)> {
    let mut header = [0; 100];
    file.read_exact(&mut header).map_err(|_| not_sqlite())?;
    let bytes = file.metadata()?.len();
    let page_size = match u16::from_be_bytes([header[16], header[17]]) {
        1 => 65_536,
        value if (512..=32_768).contains(&value) && value.is_power_of_two() => u64::from(value),
        _ => return Err(not_sqlite()),
    };
    if &header[..16] != b"SQLite format 3\0"
        || header[21..24] != [64, 32, 32]
        || header[56..60] != [0, 0, 0, 1]
        || bytes < page_size
        || !bytes.is_multiple_of(page_size)
    {
        return Err(not_sqlite());
    }
    match header[18..20] {
        [2, 2] => Ok((JournalMode::Wal, bytes)),
        [1, 1] => Ok((JournalMode::Rollback, bytes)),
        _ => Err(not_sqlite()),
    }
}

fn optional_pin(path: &Path) -> Result<Option<File>> {
    match pin_regular(path, true) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.code == "NOT_FOUND" => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(windows)]
pub(crate) fn pin_regular(path: &Path, share_write: bool) -> Result<File> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | if share_write { FILE_SHARE_WRITE } else { 0 })
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(sqlite_io)?;
    let mut information = BY_HANDLE_FILE_INFORMATION::default();
    let handle = file.as_raw_handle();
    if unsafe { GetFileInformationByHandle(handle, &mut information) } == 0 {
        return Err(sqlite_io(io::Error::last_os_error()));
    }
    if unsafe { GetFileType(handle) } != FILE_TYPE_DISK
        || information.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY)
            != 0
        || information.nNumberOfLinks != 1
    {
        return Err(path_restricted());
    }
    Ok(file)
}

#[cfg(not(windows))]
pub(crate) fn pin_regular(_path: &Path, _share_write: bool) -> Result<File> {
    require_platform()?;
    Err(path_restricted())
}

#[cfg(windows)]
pub(crate) fn sqlite_io(error: io::Error) -> CoreError {
    match error.raw_os_error() {
        Some(32 | 33) => storage_busy(),
        _ if error.kind() == io::ErrorKind::PermissionDenied => path_restricted(),
        _ if error.kind() == io::ErrorKind::NotFound => CoreError::not_found(),
        _ => CoreError::new(
            "SQLITE_IO",
            "The selected SQLite file could not be opened safely",
            422,
        ),
    }
}

pub(crate) fn options(path: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(false)
        .foreign_keys(false)
        .busy_timeout(Duration::from_millis(250))
        .statement_cache_capacity(0)
        .pragma("trusted_schema", "OFF")
        .pragma("temp_store", "MEMORY")
        .pragma("mmap_size", "0")
        .pragma("cache_size", "-1024")
        .disable_statement_logging()
}

pub(crate) async fn set_limits(
    connection: &mut SqliteConnection,
    deadline: Duration,
) -> Result<()> {
    use libsqlite3_sys::*;

    let mut handle = connection.lock_handle().await.map_err(sqlite_error)?;
    let raw = handle.as_raw_handle().as_ptr();
    unsafe {
        sqlite3_limit(raw, SQLITE_LIMIT_LENGTH, 2 * 1024 * 1024);
        sqlite3_limit(raw, SQLITE_LIMIT_COLUMN, 128);
        sqlite3_limit(raw, SQLITE_LIMIT_ATTACHED, 0);
        sqlite3_limit(raw, SQLITE_LIMIT_WORKER_THREADS, 0);
        for (setting, value) in [
            (SQLITE_DBCONFIG_DEFENSIVE, 1),
            (SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, 1),
            (SQLITE_DBCONFIG_ENABLE_LOAD_EXTENSION, 0),
        ] {
            if sqlite3_db_config(raw, setting, value, std::ptr::null_mut::<i32>()) != SQLITE_OK {
                return Err(CoreError::internal());
            }
        }
    }
    let finish = Instant::now() + deadline;
    let mut remaining = 500u32;
    handle.set_progress_handler(10_000, move || {
        remaining = remaining.saturating_sub(1);
        remaining > 0 && Instant::now() < finish
    });
    Ok(())
}

async fn finish_read<Output>(
    connection: SqliteConnection,
    outcome: Result<Output>,
) -> Result<Output> {
    let closed = connection.close().await.map_err(sqlite_error);
    let result = outcome?;
    closed?;
    Ok(result)
}

async fn read_transaction(connection: &mut SqliteConnection) -> Result<()> {
    sqlx::query("BEGIN")
        .execute(connection)
        .await
        .map_err(sqlite_error)?;
    Ok(())
}

async fn tables(connection: &mut SqliteConnection) -> Result<(Vec<Table>, bool)> {
    let rows = sqlx::query("SELECT name,wr FROM pragma_table_list() WHERE schema='main' AND type='table' AND substr(name,1,7)<>'sqlite_' ORDER BY name LIMIT ?")
        .bind((MAX_TABLES + 1) as i64).fetch_all(connection).await.map_err(sqlite_error)?;
    let limited = rows.len() > MAX_TABLES;
    let tables = rows
        .into_iter()
        .take(MAX_TABLES)
        .map(|row| -> Result<Table> {
            let name: String = row.try_get("name").map_err(sqlite_error)?;
            if !metadata_name(&name) {
                return Err(unsupported_schema());
            }
            Ok(Table {
                name,
                without_rowid: row.try_get::<i64, _>("wr").map_err(sqlite_error)? != 0,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((tables, limited))
}

async fn columns(connection: &mut SqliteConnection, table: &Table) -> Result<TableColumns> {
    let rows = sqlx::query("SELECT name,type,\"notnull\",pk,hidden FROM pragma_table_xinfo(?,'main') ORDER BY cid LIMIT ?")
        .bind(&table.name).bind((MAX_COLUMNS + 1) as i64).fetch_all(connection).await.map_err(sqlite_error)?;
    if rows.is_empty() || rows.len() > MAX_COLUMNS {
        return Err(unsupported_schema());
    }
    let mut visible = Vec::new();
    let mut names = Vec::new();
    for row in rows {
        let name: String = row.try_get("name").map_err(sqlite_error)?;
        if !metadata_name(&name) {
            return Err(unsupported_schema());
        }
        names.push(name.clone());
        if row.try_get::<i64, _>("hidden").map_err(sqlite_error)? != 0 {
            continue;
        }
        let declared_type: String = row.try_get("type").map_err(sqlite_error)?;
        if declared_type.len() > 128 || declared_type.chars().any(char::is_control) {
            return Err(unsupported_schema());
        }
        visible.push(Column {
            name,
            declared_type,
            not_null: row.try_get::<i64, _>("notnull").map_err(sqlite_error)? != 0,
            primary_key_position: row.try_get("pk").map_err(sqlite_error)?,
        });
    }
    if visible.is_empty() {
        return Err(unsupported_schema());
    }
    Ok(TableColumns { names, visible })
}

async fn schema(connection: &mut SqliteConnection, path: &str) -> Result<Value> {
    read_transaction(connection).await?;
    let (tables, mut limited) = tables(connection).await?;
    let mut metadata = Vec::with_capacity(tables.len());
    for table in tables {
        let columns = columns(connection, &table).await?.visible;
        let indexes = sqlx::query(
            "SELECT name,\"unique\",partial FROM pragma_index_list(?,'main') ORDER BY seq LIMIT ?",
        )
        .bind(&table.name)
        .bind((MAX_INDEXES + 1) as i64)
        .fetch_all(&mut *connection)
        .await
        .map_err(sqlite_error)?;
        limited |= indexes.len() > MAX_INDEXES;
        let mut details = Vec::new();
        for index in indexes.into_iter().take(MAX_INDEXES) {
            let name: String = index.try_get("name").map_err(sqlite_error)?;
            if !metadata_name(&name) {
                return Err(unsupported_schema());
            }
            let names: Vec<Option<String>> = sqlx::query_scalar(
                "SELECT name FROM pragma_index_info(?,'main') ORDER BY seqno LIMIT ?",
            )
            .bind(&name)
            .bind((MAX_COLUMNS + 1) as i64)
            .fetch_all(&mut *connection)
            .await
            .map_err(sqlite_error)?;
            if names.len() > MAX_COLUMNS || names.iter().flatten().any(|name| !metadata_name(name))
            {
                return Err(unsupported_schema());
            }
            details.push(json!({"name":name,"unique":index.try_get::<i64,_>("unique").map_err(sqlite_error)? != 0,
                "partial":index.try_get::<i64,_>("partial").map_err(sqlite_error)? != 0,"columns":names}));
        }
        metadata.push(json!({"name":table.name,"columns":columns,"indexes":details}));
    }
    bounded(json!({"path":path,"tables":metadata,"limited":limited}))
}

fn validate_query(request: &QueryInput) -> Result<()> {
    validate_database_path(&request.path)?;
    if !metadata_name(&request.table)
        || !(1..=100).contains(&request.limit)
        || request.offset > 10_000
    {
        return Err(CoreError::invalid(
            "Select a bounded table name, limit 1–100 and offset 0–10000",
        ));
    }
    Ok(())
}

async fn page(connection: &mut SqliteConnection, request: QueryInput) -> Result<Page> {
    read_transaction(connection).await?;
    let row = sqlx::query("SELECT name,wr FROM pragma_table_list() WHERE schema='main' AND type='table' AND name=? AND substr(name,1,7)<>'sqlite_' LIMIT 1")
        .bind(&request.table).fetch_optional(&mut *connection).await.map_err(sqlite_error)?.ok_or_else(|| {
            CoreError::new("SQLITE_TABLE_UNSUPPORTED", "Select an ordinary table, not a view, virtual or internal table", 422)
        })?;
    let table = Table {
        name: row.try_get("name").map_err(sqlite_error)?,
        without_rowid: row.try_get::<i64, _>("wr").map_err(sqlite_error)? != 0,
    };
    let table_columns = columns(connection, &table).await?;
    let ordering = if table.without_rowid {
        let mut key: Vec<_> = table_columns
            .visible
            .iter()
            .filter(|column| column.primary_key_position > 0)
            .collect();
        key.sort_unstable_by_key(|column| column.primary_key_position);
        if key.is_empty() {
            return Err(unsupported_schema());
        }
        key.into_iter()
            .map(|column| quote(&column.name))
            .collect::<Vec<_>>()
            .join(",")
    } else {
        ["rowid", "_rowid_", "oid"]
            .into_iter()
            .find(|alias| {
                !table_columns
                    .names
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(alias))
            })
            .ok_or_else(unsupported_schema)?
            .to_owned()
    };
    let selected = table_columns
        .visible
        .into_iter()
        .map(|column| column.name)
        .collect::<Vec<_>>();
    let expressions = selected.iter().map(|name| {
        let column = quote(name);
        format!("typeof({column}),CASE typeof({column}) WHEN 'real' THEN CAST(printf('%!.17g',{column}) AS BLOB) WHEN 'null' THEN NULL ELSE substr(CAST({column} AS BLOB),1,{}) END", MAX_CELL + 1)
    }).collect::<Vec<_>>().join(",");
    let sql = format!(
        "SELECT {expressions} FROM main.{} ORDER BY {ordering} LIMIT ? OFFSET ?",
        quote(&table.name)
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(i64::from(request.limit) + 1)
        .bind(i64::from(request.offset))
        .fetch_all(connection)
        .await
        .map_err(sqlite_error)?;
    let next_offset = (rows.len() > request.limit as usize
        && request.offset + request.limit <= 10_000)
        .then_some(request.offset + request.limit);
    let rows = rows
        .into_iter()
        .take(request.limit as usize)
        .map(|row| {
            (0..selected.len())
                .map(|column| {
                    let storage: String = row.try_get(column * 2).map_err(sqlite_error)?;
                    let bytes: Option<Vec<u8>> =
                        row.try_get(column * 2 + 1).map_err(sqlite_error)?;
                    decode_cell(&storage, bytes)
                })
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Page {
        path: request.path,
        table: table.name,
        columns: selected,
        rows,
        next_offset,
    })
}

fn decode_cell(kind: &str, bytes: Option<Vec<u8>>) -> Result<Cell> {
    let Some(mut bytes) = bytes else {
        return Ok(Cell {
            kind: "null",
            value: None,
            truncated: false,
        });
    };
    let truncated = bytes.len() > MAX_CELL;
    bytes.truncate(MAX_CELL);
    let (kind, value) = match kind {
        "integer" => (
            "integer",
            String::from_utf8(bytes).map_err(|_| not_sqlite())?,
        ),
        "real" => ("real", String::from_utf8(bytes).map_err(|_| not_sqlite())?),
        "blob" => ("blob", hex(&bytes)),
        "text" => match String::from_utf8(bytes) {
            Ok(value) => ("text", value),
            Err(error) => ("text_bytes", hex(error.as_bytes())),
        },
        _ => return Err(not_sqlite()),
    };
    Ok(Cell {
        kind,
        value: Some(value),
        truncated,
    })
}

fn export(page: Page, format: ExportFormat) -> Result<Value> {
    if page.rows.iter().flatten().any(|cell| cell.truncated) {
        return Err(CoreError::new(
            "SQLITE_EXPORT_CELL_LIMIT",
            "The page contains an oversized cell and cannot be exported without truncation",
            422,
        ));
    }
    let content = match format {
        ExportFormat::Json => serde_json::to_string(&page)?,
        ExportFormat::Csv => {
            let mut text = String::new();
            text.push_str(
                &page
                    .columns
                    .iter()
                    .map(|value| csv(value, true))
                    .collect::<Vec<_>>()
                    .join(","),
            );
            text.push_str("\r\n");
            for row in &page.rows {
                for (index, cell) in row.iter().enumerate() {
                    if index != 0 {
                        text.push(',');
                    }
                    let value = cell.value.as_deref().unwrap_or_default();
                    if matches!(cell.kind, "blob" | "text_bytes") {
                        text.push_str(&csv(&format!("{}:hex:{value}", cell.kind), false));
                    } else {
                        text.push_str(&csv(value, cell.kind == "text"));
                    }
                }
                text.push_str("\r\n");
            }
            text
        }
    };
    bounded(
        json!({"format":format,"content":content,"rows":page.rows.len(),"nextOffset":page.next_offset}),
    )
}

fn csv(value: &str, textual: bool) -> String {
    let neutralize = textual
        && (value.starts_with(['\t', '\r', '\n'])
            || value
                .trim_start_matches(|character: char| {
                    character.is_whitespace() || character.is_control() || character == '\u{feff}'
                })
                .starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠']));
    let prefix = if neutralize { "'" } else { "" };
    format!("\"{prefix}{}\"", value.replace('"', "\"\""))
}

fn metadata_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control)
}

fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn bounded(value: Value) -> Result<Value> {
    if serde_json::to_vec(&value)?.len() > MAX_RESPONSE {
        return Err(CoreError::new(
            "SQLITE_RESPONSE_LIMIT",
            "Reduce the selected page size; query responses are bounded",
            422,
        ));
    }
    Ok(value)
}

pub(crate) fn sqlite_error(error: sqlx::Error) -> CoreError {
    let code = error
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .and_then(|code| code.parse::<i32>().ok())
        .map(|code| code & 0xff);
    match code {
        Some(libsqlite3_sys::SQLITE_LOCKED | libsqlite3_sys::SQLITE_BUSY) => storage_busy(),
        Some(libsqlite3_sys::SQLITE_CORRUPT | libsqlite3_sys::SQLITE_NOTADB) => not_sqlite(),
        Some(
            libsqlite3_sys::SQLITE_INTERRUPT
            | libsqlite3_sys::SQLITE_TOOBIG
            | libsqlite3_sys::SQLITE_NOMEM,
        ) => database_limit(),
        _ => CoreError::new(
            "SQLITE_READ_FAILED",
            "SQLite could not complete the bounded operation",
            422,
        ),
    }
}

fn unsupported_schema() -> CoreError {
    CoreError::new(
        "SQLITE_SCHEMA_UNSUPPORTED",
        "This table or index exceeds the reviewed schema limits",
        422,
    )
}

fn not_sqlite() -> CoreError {
    CoreError::new(
        "SQLITE_FORMAT_UNSUPPORTED",
        "The selected file is not a supported SQLite database",
        422,
    )
}

pub(crate) fn database_limit() -> CoreError {
    CoreError::new(
        "SQLITE_RESOURCE_LIMIT",
        "The SQLite operation exceeded the permitted size, work or time",
        422,
    )
}

pub(crate) fn storage_busy() -> CoreError {
    CoreError::conflict(
        "SQLITE_STORAGE_BUSY",
        "The SQLite files are changing, busy, or need external recovery; no data was modified",
    )
}

pub(crate) fn path_restricted() -> CoreError {
    CoreError::new(
        "SQLITE_PATH_RESTRICTED",
        "Choose a safe regular file in the registered project's data/db directory",
        403,
    )
}

#[cfg(windows)]
mod source_vfs {
    use std::{
        ffi::{CStr, c_char, c_int},
        ptr,
        sync::{
            OnceLock,
            atomic::{AtomicPtr, Ordering},
        },
    };

    use libsqlite3_sys::*;

    use super::{CoreError, Result};

    const NAME: &CStr = c"tsukimi-instance-readonly";
    static ORIGINAL: AtomicPtr<sqlite3_vfs> = AtomicPtr::new(ptr::null_mut());
    static REGISTERED: OnceLock<bool> = OnceLock::new();

    pub(super) fn register() -> Result<&'static str> {
        let registered = REGISTERED.get_or_init(|| unsafe {
            let original = sqlite3_vfs_find(ptr::null());
            if original.is_null() {
                return false;
            }
            ORIGINAL.store(original, Ordering::Release);
            let mut restricted = Box::new(original.read());
            restricted.zName = NAME.as_ptr();
            restricted.pNext = ptr::null_mut();
            restricted.xOpen = Some(open);
            restricted.xAccess = Some(access);
            restricted.xDelete = Some(delete);
            let registered = sqlite3_vfs_register(&mut *restricted, 0) == SQLITE_OK;
            if registered {
                Box::leak(restricted);
            }
            registered
        });
        if *registered {
            NAME.to_str().map_err(|_| CoreError::internal())
        } else {
            Err(CoreError::internal())
        }
    }

    unsafe extern "C" fn open(
        _vfs: *mut sqlite3_vfs,
        name: *const c_char,
        file: *mut sqlite3_file,
        flags: c_int,
        output_flags: *mut c_int,
    ) -> c_int {
        if name.is_null() {
            return SQLITE_CANTOPEN;
        }
        let restricted_flags = if flags & SQLITE_OPEN_WAL != 0 {
            (flags & !(SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_DELETEONCLOSE))
                | SQLITE_OPEN_READONLY
        } else if flags & SQLITE_OPEN_MAIN_DB != 0
            && flags & SQLITE_OPEN_READONLY != 0
            && flags & (SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_DELETEONCLOSE) == 0
        {
            flags
        } else {
            return SQLITE_CANTOPEN;
        };
        let original = ORIGINAL.load(Ordering::Acquire);
        match unsafe { (*original).xOpen } {
            Some(delegate) => unsafe {
                delegate(original, name, file, restricted_flags, output_flags)
            },
            None => SQLITE_CANTOPEN,
        }
    }

    unsafe extern "C" fn access(
        _vfs: *mut sqlite3_vfs,
        name: *const c_char,
        flags: c_int,
        result: *mut c_int,
    ) -> c_int {
        if !name.is_null()
            && unsafe { CStr::from_ptr(name) }
                .to_bytes()
                .ends_with(b"-journal")
        {
            unsafe {
                *result = 0;
            }
            return SQLITE_OK;
        }
        let original = ORIGINAL.load(Ordering::Acquire);
        match unsafe { (*original).xAccess } {
            Some(delegate) => unsafe { delegate(original, name, flags, result) },
            None => SQLITE_IOERR_ACCESS,
        }
    }

    unsafe extern "C" fn delete(
        _vfs: *mut sqlite3_vfs,
        _name: *const c_char,
        _sync: c_int,
    ) -> c_int {
        SQLITE_IOERR_DELETE
    }
}
