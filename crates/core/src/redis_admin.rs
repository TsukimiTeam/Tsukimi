use std::{future::Future, pin::Pin, time::Duration};

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::Sha256;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::timeout,
};
use tsukimi_runtime::DatabaseStorage;

use crate::{CoreError, Result, hex, instance_database::OwnedDatabase, now};

#[path = "redis_write.rs"]
pub(crate) mod write;

const MAX_REPLY_BYTES: usize = 512 * 1024;
const MAX_REPLY_NODES: usize = 4096;
const MAX_KEY_BYTES: usize = 1024;
const MAX_VALUE_BYTES: usize = 4096;
const MAX_LIMIT: usize = 16;
const DEFAULT_LIMIT: usize = 8;
const SCAN_COUNT: &[u8] = b"16";
const OPERATION_TIMEOUT: Duration = Duration::from_secs(3);
const LOGICAL_DATABASES: u8 = DatabaseStorage::LOGICAL_DATABASES;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ScanInput {
    #[serde(default)]
    database: u8,
    cursor: Option<String>,
    #[serde(default = "default_limit")]
    limit: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReadInput {
    #[serde(default)]
    database: u8,
    key_hex: String,
    cursor: Option<String>,
    #[serde(default = "default_limit")]
    limit: usize,
}

fn default_limit() -> usize {
    DEFAULT_LIMIT
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    provider: &'static str,
    ownership: &'static str,
    state: &'static str,
    reason: Option<Unavailable>,
    observed_at: i64,
    info: Option<Info>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Unavailable {
    NotRunning,
    HealthFailed,
    PlatformNotVerified,
    ExternalOwnership,
    DatabaseDisabled,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    version: String,
    port: u16,
    pid: u32,
    uptime_seconds: u64,
    memory: Memory,
    clients: Clients,
    persistence: Persistence,
    databases: Vec<LogicalDatabase>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Memory {
    used_bytes: u64,
    peak_bytes: u64,
    resident_bytes: u64,
    limit_bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Clients {
    connected: u64,
    blocked: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Persistence {
    loading: bool,
    rdb_save_in_progress: bool,
    rdb_last_save_ok: bool,
    rdb_last_save_at_seconds: u64,
    rdb_changes_since_last_save: u64,
    aof_enabled: bool,
    aof_rewrite_in_progress: bool,
    aof_last_write_ok: Option<bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LogicalDatabase {
    index: u8,
    keys: u64,
    expiring_keys: u64,
}

#[derive(Clone, Copy, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum KeyType {
    None,
    String,
    Hash,
    List,
    Set,
    ZSet,
    Unsupported,
}

impl KeyType {
    fn from_reply(reply: Reply) -> Result<Self> {
        let Reply::Simple(kind) = reply else {
            return Err(protocol());
        };
        Ok(match kind.as_slice() {
            b"none" => Self::None,
            b"string" => Self::String,
            b"hash" => Self::Hash,
            b"list" => Self::List,
            b"set" => Self::Set,
            b"zset" => Self::ZSet,
            _ => Self::Unsupported,
        })
    }

    fn cursor_scope(self) -> u8 {
        match self {
            Self::None => 1,
            Self::String => 2,
            Self::Hash => 3,
            Self::List => 4,
            Self::Set => 5,
            Self::ZSet => 6,
            Self::Unsupported => 7,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Key {
    key_hex: String,
    key_type: KeyType,
    ttl_milliseconds: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct KeyPage {
    database: u8,
    keys: Vec<Key>,
    omitted_entries: usize,
    next_cursor: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    field_hex: Option<String>,
    value_hex: String,
    score: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ValuePage {
    database: u8,
    key: Key,
    entries: Vec<Entry>,
    omitted_entries: usize,
    next_cursor: Option<String>,
}

pub(crate) fn unavailable_status(reason: Unavailable) -> Result<Value> {
    let (ownership, state) = match reason {
        Unavailable::NotRunning => ("managed", "offline"),
        Unavailable::HealthFailed => ("managed", "unreachable"),
        Unavailable::PlatformNotVerified => ("managed", "unsupported"),
        Unavailable::ExternalOwnership => ("external", "unsupported"),
        Unavailable::DatabaseDisabled => ("disabled", "disabled"),
    };
    Ok(serde_json::to_value(Status {
        provider: "redis",
        ownership,
        state,
        reason: Some(reason),
        observed_at: now(),
        info: None,
    })?)
}

pub(crate) async fn run(database: &OwnedDatabase, action: &str, body: Value) -> Result<Value> {
    let operation = async {
        match action {
            "status" => {
                let mut connection = Connection::open(database).await?;
                let info = read_info(&mut connection, database).await?;
                Ok(serde_json::to_value(Status {
                    provider: "redis",
                    ownership: "managed",
                    state: "online",
                    reason: None,
                    observed_at: now(),
                    info: Some(info),
                })?)
            }
            "scan" => {
                let input: ScanInput = decode(body)?;
                Ok(serde_json::to_value(scan(database, input).await?)?)
            }
            "read" => {
                let input: ReadInput = decode(body)?;
                Ok(serde_json::to_value(read(database, input).await?)?)
            }
            _ => Err(CoreError::not_found()),
        }
    };
    let result = timeout(OPERATION_TIMEOUT, operation)
        .await
        .unwrap_or_else(|_| {
            Err(CoreError::new(
                "REDIS_REQUEST_TIMEOUT",
                "The bounded Redis operation did not complete in time",
                503,
            ))
        });
    if action == "status"
        && result
            .as_ref()
            .is_err_and(|fault| fault.code != "STORAGE_ERROR")
    {
        return unavailable_status(Unavailable::HealthFailed);
    }
    result
}

fn decode<T: serde::de::DeserializeOwned>(body: Value) -> Result<T> {
    serde_json::from_value(body).map_err(|_| CoreError::invalid("Invalid Redis request"))
}

fn page_limits(database: u8, limit: usize) -> Result<()> {
    if database >= LOGICAL_DATABASES || !(1..=MAX_LIMIT).contains(&limit) {
        return Err(CoreError::invalid(
            "Redis database index must be 0–15 and page limit must be 1–16",
        ));
    }
    Ok(())
}

fn from_hex(value: &str, max_bytes: usize) -> Option<Vec<u8>> {
    let (pairs, remainder) = value.as_bytes().as_chunks::<2>();
    if !remainder.is_empty() || pairs.len() > max_bytes {
        return None;
    }
    let digit = |byte| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    pairs
        .iter()
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect()
}

#[derive(Clone, Copy, Default)]
struct Position {
    index: u64,
    offset: u16,
}

struct CursorScope<'a> {
    owner: &'a OwnedDatabase,
    database: u8,
    kind: u8,
    key: &'a [u8],
}

impl CursorScope<'_> {
    fn mac(&self, position: &[u8]) -> Hmac<Sha256> {
        let mut mac = Hmac::<Sha256>::new_from_slice(self.owner.cursor_key())
            .expect("HMAC accepts the 32-byte process-local cursor key");
        mac.update(b"tsukimi:redis:page:v1:");
        mac.update(&self.owner.identity().pid.to_be_bytes());
        mac.update(self.owner.identity().creation_token.as_bytes());
        mac.update(&[self.database, self.kind]);
        mac.update(position);
        mac.update(self.key);
        mac
    }

    fn read(&self, cursor: Option<&str>) -> Result<Position> {
        let Some(cursor) = cursor else {
            return Ok(Position::default());
        };
        let invalid = || {
            CoreError::conflict(
                "REDIS_CURSOR_INVALID",
                "The Redis cursor is invalid for this database session and key; start a new scan",
            )
        };
        let decoded = from_hex(cursor, 42)
            .filter(|bytes| bytes.len() == 42)
            .ok_or_else(invalid)?;
        self.mac(&decoded[..10])
            .verify_slice(&decoded[10..])
            .map_err(|_| invalid())?;
        Ok(Position {
            index: u64::from_be_bytes(decoded[..8].try_into().map_err(|_| invalid())?),
            offset: u16::from_be_bytes(decoded[8..10].try_into().map_err(|_| invalid())?),
        })
    }

    fn next(&self, position: Position) -> String {
        let mut bytes = Vec::with_capacity(42);
        bytes.extend_from_slice(&position.index.to_be_bytes());
        bytes.extend_from_slice(&position.offset.to_be_bytes());
        let seal = self.mac(&bytes).finalize().into_bytes();
        bytes.extend_from_slice(&seal);
        hex(&bytes)
    }
}

async fn scan(owner: &OwnedDatabase, input: ScanInput) -> Result<KeyPage> {
    page_limits(input.database, input.limit)?;
    let scope = CursorScope {
        owner,
        database: input.database,
        kind: 0,
        key: &[],
    };
    let position = scope.read(input.cursor.as_deref())?;
    let mut connection = Connection::open(owner).await?;
    connection.select(input.database).await?;
    let index = position.index.to_string();
    let reply = connection
        .command(&[b"SCAN", index.as_bytes(), b"COUNT", SCAN_COUNT])
        .await?;
    let (replies, next) = scan_rows(reply, position, input.limit, 1)?;
    let mut keys = Vec::with_capacity(replies.len());
    let mut omitted_entries = 0;
    for reply in replies {
        let bytes = reply.bulk()?;
        if bytes.len() > MAX_KEY_BYTES {
            omitted_entries += 1;
            continue;
        }
        keys.push(connection.key(&bytes).await?);
    }
    Ok(KeyPage {
        database: input.database,
        keys,
        omitted_entries,
        next_cursor: next.map(|position| scope.next(position)),
    })
}

async fn read(owner: &OwnedDatabase, input: ReadInput) -> Result<ValuePage> {
    page_limits(input.database, input.limit)?;
    let bytes = from_hex(&input.key_hex, MAX_KEY_BYTES).ok_or_else(|| {
        CoreError::invalid("The Redis key must be lowercase hexadecimal and at most 1024 bytes")
    })?;
    let mut connection = Connection::open(owner).await?;
    connection.select(input.database).await?;
    let key = connection.key(&bytes).await?;
    let scope = CursorScope {
        owner,
        database: input.database,
        kind: key.key_type.cursor_scope(),
        key: &bytes,
    };
    let position = scope.read(input.cursor.as_deref())?;
    let (data, next) = match key.key_type {
        KeyType::None | KeyType::Unsupported => (vec![], None),
        KeyType::String => {
            let (chunk, next) =
                range(&mut connection, &bytes, position, MAX_VALUE_BYTES, true).await?;
            (chunk, next)
        }
        KeyType::List => range(&mut connection, &bytes, position, input.limit, false).await?,
        kind => {
            let command: &[u8] = match kind {
                KeyType::Hash => b"HSCAN",
                KeyType::Set => b"SSCAN",
                KeyType::ZSet => b"ZSCAN",
                _ => return Err(protocol()),
            };
            let index = position.index.to_string();
            let response = connection
                .command(&[command, &bytes, index.as_bytes(), b"COUNT", SCAN_COUNT])
                .await?;
            let width = if kind == KeyType::Set { 1 } else { 2 };
            scan_rows(response, position, input.limit, width)?
        }
    };
    let paired = matches!(key.key_type, KeyType::Hash | KeyType::ZSet);
    let mut entries = Vec::new();
    let mut omitted_entries = 0;
    let mut replies = data.into_iter();
    while let Some(reply) = replies.next() {
        let value = reply.bulk()?;
        let pair = if paired {
            replies.next().ok_or_else(protocol)?.bulk()?
        } else {
            Vec::new()
        };
        if value.len() > MAX_VALUE_BYTES || pair.len() > MAX_VALUE_BYTES {
            omitted_entries += 1;
            continue;
        }
        let entry = match key.key_type {
            KeyType::Hash => Entry {
                field_hex: Some(hex(&value)),
                value_hex: hex(&pair),
                score: None,
            },
            KeyType::ZSet => Entry {
                field_hex: None,
                value_hex: hex(&value),
                score: Some(score(pair)?),
            },
            _ => Entry {
                field_hex: None,
                value_hex: hex(&value),
                score: None,
            },
        };
        entries.push(entry);
    }
    Ok(ValuePage {
        database: input.database,
        key,
        entries,
        omitted_entries,
        next_cursor: next.map(|position| scope.next(position)),
    })
}

fn score(bytes: Vec<u8>) -> Result<String> {
    let score = String::from_utf8(bytes).map_err(|_| protocol())?;
    if score.len() > 48 || !score.parse::<f64>().is_ok_and(|value| !value.is_nan()) {
        return Err(protocol());
    }
    Ok(score)
}

async fn range(
    connection: &mut Connection,
    key: &[u8],
    position: Position,
    limit: usize,
    string: bool,
) -> Result<(Vec<Reply>, Option<Position>)> {
    let end = position
        .index
        .checked_add(limit as u64)
        .filter(|index| *index <= i64::MAX as u64)
        .ok_or_else(protocol)?;
    let first = position.index.to_string();
    let last = end.to_string();
    let command: &[u8] = if string { b"GETRANGE" } else { b"LRANGE" };
    let reply = connection
        .command(&[command, key, first.as_bytes(), last.as_bytes()])
        .await?;
    let (rows, has_more) = if string {
        let mut bytes = reply.bulk()?;
        let has_more = bytes.len() > limit;
        bytes.truncate(limit);
        (vec![Reply::Bulk(bytes)], has_more)
    } else {
        let mut rows = reply.array()?;
        let has_more = rows.len() > limit;
        rows.truncate(limit);
        (rows, has_more)
    };
    Ok((
        rows,
        has_more.then_some(Position {
            index: end,
            offset: 0,
        }),
    ))
}

fn scan_rows(
    reply: Reply,
    position: Position,
    limit: usize,
    width: usize,
) -> Result<(Vec<Reply>, Option<Position>)> {
    let mut envelope = reply.array()?.into_iter();
    let raw = envelope.next().ok_or_else(protocol)?.bulk()?;
    let native_cursor = std::str::from_utf8(&raw)
        .ok()
        .and_then(|text| text.parse::<u64>().ok())
        .ok_or_else(protocol)?;
    let rows = envelope.next().ok_or_else(protocol)?.array()?;
    if envelope.next().is_some() || rows.len() % width != 0 {
        return Err(protocol());
    }
    let offset = usize::from(position.offset);
    let end = offset + limit;
    let next = if end < rows.len() / width {
        Some(Position {
            index: position.index,
            offset: u16::try_from(end).map_err(|_| protocol())?,
        })
    } else if native_cursor != 0 {
        Some(Position {
            index: native_cursor,
            offset: 0,
        })
    } else {
        None
    };
    Ok((
        rows.into_iter()
            .skip(offset * width)
            .take(limit * width)
            .collect(),
        next,
    ))
}

async fn read_info(connection: &mut Connection, owner: &OwnedDatabase) -> Result<Info> {
    let raw = connection
        .command(&[
            b"INFO",
            b"server",
            b"clients",
            b"memory",
            b"persistence",
            b"keyspace",
        ])
        .await?
        .bulk()?;
    let text = std::str::from_utf8(&raw).map_err(|_| protocol())?;
    let field = |name: &str| {
        text.lines()
            .filter_map(|line| line.split_once(':'))
            .find_map(|(key, value)| (key == name).then_some(value))
    };
    let numeric = |name| {
        field(name)
            .and_then(|value| value.parse::<u64>().ok())
            .ok_or_else(protocol)
    };
    let flag = |name| match numeric(name)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(protocol()),
    };
    let well_known_status = |name| match field(name) {
        Some("ok") => Some(true),
        Some("err") => Some(false),
        _ => None,
    };
    let version = field("redis_version")
        .filter(|value| {
            value.len() <= 40
                && value.as_bytes().first().is_some_and(u8::is_ascii_digit)
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b".-+".contains(&byte))
        })
        .ok_or_else(protocol)?;
    let databases = (0..LOGICAL_DATABASES)
        .map(|index| {
            let mut database = LogicalDatabase {
                index,
                keys: 0,
                expiring_keys: 0,
            };
            let name = format!("db{index}");
            if let Some(value) = field(&name) {
                let count = |name| {
                    value
                        .split(',')
                        .filter_map(|segment| segment.split_once('='))
                        .find_map(|(key, value)| (key == name).then_some(value))
                        .and_then(|count| count.parse::<u64>().ok())
                        .ok_or_else(protocol)
                };
                database.keys = count("keys")?;
                database.expiring_keys = count("expires")?;
            }
            Ok(database)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Info {
        version: version.to_owned(),
        port: owner.port(),
        pid: owner.identity().pid,
        uptime_seconds: numeric("uptime_in_seconds")?,
        memory: Memory {
            used_bytes: numeric("used_memory")?,
            peak_bytes: numeric("used_memory_peak")?,
            resident_bytes: numeric("used_memory_rss")?,
            limit_bytes: numeric("maxmemory")?,
        },
        clients: Clients {
            connected: numeric("connected_clients")?,
            blocked: numeric("blocked_clients")?,
        },
        persistence: Persistence {
            loading: flag("loading")?,
            rdb_save_in_progress: flag("rdb_bgsave_in_progress")?,
            rdb_last_save_ok: well_known_status("rdb_last_bgsave_status").ok_or_else(protocol)?,
            rdb_last_save_at_seconds: numeric("rdb_last_save_time")?,
            rdb_changes_since_last_save: numeric("rdb_changes_since_last_save")?,
            aof_enabled: flag("aof_enabled")?,
            aof_rewrite_in_progress: flag("aof_rewrite_in_progress")?,
            aof_last_write_ok: well_known_status("aof_last_write_status"),
        },
        databases,
    })
}

struct Connection(BufReader<TcpStream>);

enum Reply {
    Simple(Vec<u8>),
    Bulk(Vec<u8>),
    Integer(i64),
    Array(Vec<Reply>),
    Nil,
}

impl Reply {
    fn bulk(self) -> Result<Vec<u8>> {
        match self {
            Self::Bulk(bytes) => Ok(bytes),
            _ => Err(protocol()),
        }
    }

    fn array(self) -> Result<Vec<Reply>> {
        match self {
            Self::Array(replies) => Ok(replies),
            _ => Err(protocol()),
        }
    }

    fn integer(self) -> Result<i64> {
        match self {
            Self::Integer(value) => Ok(value),
            _ => Err(protocol()),
        }
    }

    fn expect_ok(self) -> Result<()> {
        match self {
            Self::Simple(ref value) if value == b"OK" => Ok(()),
            _ => Err(protocol()),
        }
    }
}

fn command_bytes(parts: &[&[u8]]) -> Vec<u8> {
    let mut result = format!("*{}\r\n", parts.len()).into_bytes();
    for part in parts {
        result.extend_from_slice(format!("${}\r\n", part.len()).as_bytes());
        result.extend_from_slice(part);
        result.extend_from_slice(b"\r\n");
    }
    result
}

impl Connection {
    async fn open(owner: &OwnedDatabase) -> Result<Self> {
        Ok(Self(owner.authenticated_connection().await?))
    }

    async fn select(&mut self, database: u8) -> Result<()> {
        let database = database.to_string();
        self.command(&[b"SELECT", database.as_bytes()])
            .await?
            .expect_ok()
    }

    async fn key(&mut self, key: &[u8]) -> Result<Key> {
        let mut payload = command_bytes(&[b"MULTI"]);
        payload.extend_from_slice(&command_bytes(&[b"TYPE", key]));
        payload.extend_from_slice(&command_bytes(&[b"PTTL", key]));
        payload.extend_from_slice(&command_bytes(&[b"EXEC"]));
        self.send(&payload).await?;
        self.reply().await?.expect_ok()?;
        for _ in 0..2 {
            if !matches!(self.reply().await?, Reply::Simple(reply) if reply == b"QUEUED") {
                return Err(protocol());
            }
        }
        let mut replies = self.reply().await?.array()?.into_iter();
        let key_type = KeyType::from_reply(replies.next().ok_or_else(protocol)?)?;
        let ttl = replies.next().ok_or_else(protocol)?.integer()?;
        if replies.next().is_some() || ttl < -2 {
            return Err(protocol());
        }
        Ok(Key {
            key_hex: hex(key),
            key_type: if ttl == -2 { KeyType::None } else { key_type },
            ttl_milliseconds: ttl.to_string(),
        })
    }

    async fn command(&mut self, parts: &[&[u8]]) -> Result<Reply> {
        self.send(&command_bytes(parts)).await?;
        self.reply().await
    }

    async fn send(&mut self, payload: &[u8]) -> Result<()> {
        self.0
            .get_mut()
            .write_all(payload)
            .await
            .map_err(|_| transport())
    }

    async fn reply(&mut self) -> Result<Reply> {
        parse_reply(&mut self.0, &mut ReplyBudget::default(), 0).await
    }
}

struct ReplyBudget {
    bytes: usize,
    nodes: usize,
}

impl Default for ReplyBudget {
    fn default() -> Self {
        Self {
            bytes: MAX_REPLY_BYTES,
            nodes: MAX_REPLY_NODES,
        }
    }
}

impl ReplyBudget {
    fn charge(&mut self, bytes: usize, nodes: usize) -> Result<()> {
        self.bytes = self.bytes.checked_sub(bytes).ok_or_else(too_large)?;
        self.nodes = self.nodes.checked_sub(nodes).ok_or_else(too_large)?;
        Ok(())
    }
}

fn parse_reply<'a, Reader: AsyncRead + Unpin + Send + 'a>(
    stream: &'a mut Reader,
    budget: &'a mut ReplyBudget,
    depth: usize,
) -> Pin<Box<dyn Future<Output = Result<Reply>> + Send + 'a>> {
    Box::pin(async move {
        if depth > 3 {
            return Err(too_large());
        }
        budget.charge(1, 1)?;
        let tag = stream.read_u8().await.map_err(|_| transport())?;
        let mut header = Vec::new();
        loop {
            budget.charge(1, 0)?;
            header.push(stream.read_u8().await.map_err(|_| transport())?);
            if header.ends_with(b"\r\n") {
                header.truncate(header.len() - 2);
                break;
            }
            if header.len() >= 128 {
                return Err(too_large());
            }
        }
        let number = || {
            std::str::from_utf8(&header)
                .ok()
                .and_then(|text| text.parse::<i64>().ok())
                .ok_or_else(protocol)
        };
        let length = || usize::try_from(number()?).map_err(|_| protocol());
        match tag {
            b'+' => Ok(Reply::Simple(header)),
            b'-' if header.starts_with(b"WRONGTYPE ") => Err(CoreError::conflict(
                "REDIS_KEY_CHANGED",
                "The Redis key changed type during the operation; reload it",
            )),
            b'-' => Err(CoreError::new(
                "REDIS_COMMAND_REJECTED",
                "The bounded Redis operation was not accepted",
                422,
            )),
            b':' => Ok(Reply::Integer(number()?)),
            b'$' | b'*' if header == b"-1" => Ok(Reply::Nil),
            b'$' => {
                let length = length()?;
                budget.charge(length.checked_add(2).ok_or_else(too_large)?, 0)?;
                let mut bytes = vec![0; length];
                stream
                    .read_exact(&mut bytes)
                    .await
                    .map_err(|_| transport())?;
                let mut tail = [0; 2];
                stream
                    .read_exact(&mut tail)
                    .await
                    .map_err(|_| transport())?;
                if &tail != b"\r\n" {
                    return Err(protocol());
                }
                Ok(Reply::Bulk(bytes))
            }
            b'*' => {
                let length = length()?;
                if length > budget.nodes {
                    return Err(too_large());
                }
                let mut nodes = Vec::with_capacity(length);
                for _ in 0..length {
                    nodes.push(parse_reply(stream, budget, depth + 1).await?);
                }
                Ok(Reply::Array(nodes))
            }
            _ => Err(protocol()),
        }
    })
}

fn transport() -> CoreError {
    CoreError::new(
        "REDIS_CONNECTION_FAILED",
        "The verified Redis connection was interrupted",
        503,
    )
}

fn protocol() -> CoreError {
    CoreError::new(
        "REDIS_INVALID_RESPONSE",
        "Redis returned an unexpected response to a bounded operation",
        502,
    )
}

fn too_large() -> CoreError {
    CoreError::new(
        "REDIS_RESPONSE_TOO_LARGE",
        "The Redis page exceeded the bounded wire response budget",
        422,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn redis_parser_preserves_binary_and_rejects_oversized_lies() {
        let mut binary = &b"$6\r\n\x00\xffa\r\nb\r\n"[..];
        let data = parse_reply(&mut binary, &mut ReplyBudget::default(), 0)
            .await
            .unwrap()
            .bulk()
            .unwrap();
        assert_eq!(data, b"\x00\xffa\r\nb");
        for mut message in [&b"$9223372036854775807\r\n"[..], &b"*4097\r\n"[..]] {
            let error = parse_reply(&mut message, &mut ReplyBudget::default(), 0)
                .await
                .err()
                .unwrap();
            assert_eq!(error.code, "REDIS_RESPONSE_TOO_LARGE");
        }
        let mut error_reply = &b"-ERR Do not include the raw error in diagnostics\r\n"[..];
        let error = parse_reply(&mut error_reply, &mut ReplyBudget::default(), 0)
            .await
            .err()
            .unwrap();
        assert_eq!(error.code, "REDIS_COMMAND_REJECTED");
        assert!(!error.to_string().contains("raw error"));
    }

    #[test]
    fn redis_scans_split_count_hint_without_skipping_unmodified_rows() {
        let reply = || {
            Reply::Array(vec![
                Reply::Bulk(b"9".to_vec()),
                Reply::Array((0..3).map(Reply::Integer).collect()),
            ])
        };
        let (first, next) = scan_rows(reply(), Position::default(), 2, 1).unwrap();
        let next = next.unwrap();
        assert_eq!(next.index, 0);
        assert_eq!(next.offset, 2);
        assert_eq!(first.len(), 2);
        let (second, next) = scan_rows(reply(), next, 2, 1).unwrap();
        assert!(matches!(second.as_slice(), [Reply::Integer(2)]));
        let next = next.unwrap();
        assert_eq!(next.index, 9);
        assert_eq!(next.offset, 0);
    }

    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "Requires the reviewed native Redis 8.12.1 archive and an isolated loopback fixture"]
    async fn real_windows_redis_admin_scan_types_ttl_and_rdb_restart() {
        use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

        use serde_json::json;
        use tsukimi_runtime::{CancellationToken, Provider, RuntimeManager, bundled_catalog};

        let cache = PathBuf::from(
            std::env::var_os("TSUKIMI_RUNTIME_ARCHIVES")
                .expect("Set TSUKIMI_RUNTIME_ARCHIVES to the reviewed Windows archive cache"),
        );
        let scratch = tempfile::Builder::new()
            .prefix("月见 phase06 redis ")
            .tempdir()
            .unwrap();
        let owner_root = scratch.path().canonicalize().unwrap().join("private");
        let owner_lock = tsukimi_local::LocalOwner::acquire(&owner_root).unwrap();
        let root = owner_lock.root().to_owned();
        let manager = RuntimeManager::open(&root).unwrap();
        let manifest = bundled_catalog()
            .unwrap()
            .into_iter()
            .find(|manifest| manifest.provider == Provider::RedisWindows)
            .unwrap();
        let source = cache.join(manifest.source.rsplit('/').next().unwrap());
        let inbox = root
            .join("inbox")
            .join(format!("{}.archive", manifest.integrity.sha256));
        std::fs::copy(source, &inbox).unwrap();
        let cancellation = CancellationToken::new();
        let installed = manager
            .install_archive(
                &manifest,
                &inbox,
                None,
                cancellation.clone(),
                Arc::new(|_| {}),
            )
            .await
            .unwrap();
        let exe = manager
            .resolve_entry(&installed, "redis_server", cancellation.clone())
            .unwrap();
        let id = crate::identifier();
        let owner = OwnedDatabase::start(root.clone(), id.clone(), exe.clone(), 0, &cancellation)
            .await
            .unwrap_or_else(|failure| panic!("Managed Redis start failed: {}", failure.error));
        let mut fixture = Connection::open(&owner).await.unwrap();
        fixture.select(1).await.unwrap();
        let binary_key = b"binary\x00\xff\r\n";
        let binary_value = b"value\x00\xff\r\n";
        let seeds: &[&[&[u8]]] = &[
            &[b"RPUSH", b"list", b"first", binary_value, b"third"],
            &[b"SADD", b"set", b"one", binary_value],
            &[b"ZADD", b"zset", b"1.25", binary_value, b"-inf", b"first"],
            &[
                b"HSET",
                b"hash",
                b"field\xff",
                binary_value,
                b"other",
                b"two",
            ],
        ];
        for parts in seeds {
            fixture.command(parts).await.unwrap().integer().unwrap();
        }
        fixture
            .command(&[b"SET", binary_key, binary_value, b"PX", b"120000"])
            .await
            .unwrap()
            .expect_ok()
            .unwrap();
        let large_key = vec![b'k'; MAX_KEY_BYTES + 1];
        let large_value = vec![b'v'; MAX_VALUE_BYTES + 1];
        for (key, value) in [
            (&large_key[..], &b"unused"[..]),
            (b"large", &large_value[..]),
        ] {
            fixture
                .command(&[b"SET", key, value])
                .await
                .unwrap()
                .expect_ok()
                .unwrap();
        }
        drop(fixture);

        let status = run(&owner, "status", Value::Null).await.unwrap();
        assert_eq!(status["info"]["version"], manifest.version);
        assert!(status["info"]["memory"]["usedBytes"].as_u64().unwrap() > 0);
        assert_eq!(status["info"]["databases"].as_array().unwrap().len(), 16);
        assert_eq!(status["info"]["databases"][1]["keys"], 7);
        assert_eq!(status["info"]["databases"][0]["keys"], 0);
        assert_eq!(status["info"]["persistence"]["aofEnabled"], false);

        let mut cursor = Value::Null;
        let mut first_cursor = None;
        let mut key_names = BTreeSet::new();
        let mut omissions = 0;
        for _ in 0..20 {
            let page = run(
                &owner,
                "scan",
                json!({"database":1,"cursor":cursor,"limit":1}),
            )
            .await
            .unwrap();
            let keys = page["keys"].as_array().unwrap();
            assert!(keys.len() <= 1);
            for key in keys {
                key_names.insert(key["keyHex"].as_str().unwrap().to_owned());
            }
            omissions += page["omittedEntries"].as_u64().unwrap();
            cursor = page["nextCursor"].clone();
            if cursor.is_null() {
                break;
            }
            first_cursor.get_or_insert_with(|| cursor.clone());
        }
        assert_eq!(key_names.len(), 6);
        assert_eq!(omissions, 1);
        assert!(cursor.is_null());
        assert!(key_names.contains(&hex(binary_key)));
        let first_cursor = first_cursor.unwrap();
        let wrong_db = run(&owner, "scan", json!({"database":0,"cursor":first_cursor}))
            .await
            .unwrap_err();
        assert_eq!(wrong_db.code, "REDIS_CURSOR_INVALID");

        for (key, kind, count) in [
            (&binary_key[..], "string", 1),
            (&b"hash"[..], "hash", 2),
            (&b"list"[..], "list", 3),
            (&b"set"[..], "set", 2),
            (&b"zset"[..], "zset", 2),
            (&b"large"[..], "string", 2),
            (&b"missing"[..], "none", 0),
        ] {
            let mut entries = Vec::new();
            let mut cursor = Value::Null;
            for _ in 0..6 {
                let page = run(
                    &owner,
                    "read",
                    json!({"database":1,"keyHex":hex(key),"cursor":cursor,"limit":1}),
                )
                .await
                .unwrap();
                assert_eq!(page["key"]["keyType"], kind);
                assert_eq!(page["omittedEntries"], 0);
                if key == binary_key {
                    let ttl = page["key"]["ttlMilliseconds"]
                        .as_str()
                        .unwrap()
                        .parse::<u64>()
                        .unwrap();
                    assert!((1..=120_000).contains(&ttl));
                }
                let page_entries = page["entries"].as_array().unwrap();
                assert!(page_entries.len() <= 1);
                entries.extend(page_entries.iter().cloned());
                cursor = page["nextCursor"].clone();
                if cursor.is_null() {
                    break;
                }
            }
            assert_eq!(entries.len(), count);
            assert!(cursor.is_null());
            if matches!(kind, "hash" | "list" | "set" | "zset") || key == binary_key {
                assert!(
                    entries
                        .iter()
                        .any(|entry| entry["valueHex"] == hex(binary_value))
                );
            }
            if kind == "hash" {
                assert!(
                    entries
                        .iter()
                        .any(|entry| entry["fieldHex"] == hex(b"field\xff"))
                );
            }
            if kind == "zset" {
                assert!(entries.iter().any(|entry| entry["score"] == "1.25"));
            }
            if key == b"large" {
                assert_eq!(
                    entries[0]["valueHex"].as_str().unwrap().len(),
                    MAX_VALUE_BYTES * 2
                );
                assert_eq!(entries[1]["valueHex"], "76");
            }
        }

        write::native_regression(&root, &owner, &id).await;
        let stopped = owner.stop(Duration::from_secs(5)).await;
        assert!(stopped.saved && stopped.cleanup.tree_cleaned);
        let owner = OwnedDatabase::start(root, id, exe, 0, &cancellation)
            .await
            .unwrap_or_else(|failure| panic!("Managed Redis restart failed: {}", failure.error));
        let stale = run(&owner, "scan", json!({"database":1,"cursor":first_cursor}))
            .await
            .unwrap_err();
        assert_eq!(stale.code, "REDIS_CURSOR_INVALID");
        let page = run(
            &owner,
            "read",
            json!({"database":1,"keyHex":hex(binary_key)}),
        )
        .await
        .unwrap();
        assert_eq!(page["entries"][0]["valueHex"], hex(binary_value));
        let stopped = owner.stop(Duration::from_secs(5)).await;
        assert!(stopped.saved && stopped.cleanup.tree_cleaned);
        drop(manager);
        drop(owner_lock);
        scratch.close().unwrap();
        println!(
            "Verified native Redis {}: bounded SCAN, binary String/Hash/List/Set/ZSet, TTL, cursor scope, clean shutdown and RDB restart",
            manifest.version
        );
    }
}
