use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Digest;
use sqlx::{Row, SqliteConnection};
use tokio::time::{Instant, timeout_at};

use super::{
    Connection, CoreError, Hmac, KeyType, MAX_KEY_BYTES, MAX_VALUE_BYTES, Mac, OPERATION_TIMEOUT,
    OwnedDatabase, Reply, Result, Sha256, decode, from_hex, hex, now, page_limits, protocol,
};
use crate::{Engine, identifier, instances::require_confirmation, reads::valid_id, record};

const PLAN_LIFETIME_MS: i64 = 60_000;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum Action {
    ReplaceString,
    DeleteString,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ChangeInput {
    #[serde(default)]
    database: u8,
    key_hex: String,
    action: Action,
    value_hex: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CommitInput {
    change: ChangeInput,
    token: String,
    expires_at: i64,
    confirmed: bool,
}

struct Change {
    database: u8,
    key: Vec<u8>,
    action: Action,
    replacement: Option<Vec<u8>>,
}

impl TryFrom<ChangeInput> for Change {
    type Error = CoreError;

    fn try_from(input: ChangeInput) -> Result<Self> {
        page_limits(input.database, 1)?;
        let key = from_hex(&input.key_hex, MAX_KEY_BYTES).ok_or_else(|| {
            CoreError::invalid("The Redis key must be lowercase hexadecimal and at most 1024 bytes")
        })?;
        let replacement = match (input.action, input.value_hex) {
            (Action::ReplaceString, Some(value)) => {
                Some(from_hex(&value, MAX_VALUE_BYTES).ok_or_else(|| {
                    CoreError::invalid(
                        "The Redis value must be lowercase hexadecimal and at most 4096 bytes",
                    )
                })?)
            }
            (Action::DeleteString, None) => None,
            _ => {
                return Err(CoreError::invalid(
                    "Replacement data must match the Redis action",
                ));
            }
        };
        Ok(Self {
            database: input.database,
            key,
            action: input.action,
            replacement,
        })
    }
}

struct View {
    length: usize,
    digest: [u8; 32],
    expiry: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Preview {
    database: u8,
    key_hex: String,
    action: Action,
    previous_bytes: usize,
    planned_bytes: Option<usize>,
    ttl_preserved: bool,
    expires_at: i64,
    token: String,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum Outcome {
    Unknown,
    Applied,
    Conflict,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Receipt {
    receipt_id: String,
    outcome: Outcome,
}

struct Identity {
    scope: String,
    key: String,
    fingerprint: String,
}

impl Identity {
    fn new(instance: &str, body: &Value, key: &str) -> Result<Self> {
        if !valid_id(instance) {
            return Err(CoreError::not_found());
        }
        Ok(Self {
            scope: format!("POST /api/v1/instances/{instance}/database/redis/write"),
            key: hex(&Sha256::digest(key.as_bytes())),
            fingerprint: hex(&Sha256::digest(serde_json::to_vec(body)?)),
        })
    }
}

struct Session<'a> {
    owner: &'a OwnedDatabase,
    instance: &'a str,
    session: &'a str,
}

impl Session<'_> {
    fn seal(&self, change: &Change, view: &View, expires_at: i64, nonce: &[u8]) -> Hmac<Sha256> {
        let mut mac = Hmac::<Sha256>::new_from_slice(self.owner.cursor_key())
            .expect("HMAC accepts the 32-byte process-local key");
        mac.update(b"tsukimi:redis:write:v1:");
        for identity in [self.instance.as_bytes(), self.session.as_bytes()] {
            mac.update(&(identity.len() as u64).to_be_bytes());
            mac.update(identity);
        }
        let action = match change.action {
            Action::ReplaceString => 1,
            Action::DeleteString => 2,
        };
        mac.update(&[change.database, action]);
        mac.update(&expires_at.to_be_bytes());
        mac.update(nonce);
        mac.update(&view.expiry.to_be_bytes());
        mac.update(&view.digest);
        mac.update(&(change.key.len() as u64).to_be_bytes());
        mac.update(&change.key);
        if let Some(replacement) = &change.replacement {
            mac.update(&Sha256::digest(replacement));
        }
        mac
    }
}

pub(crate) async fn preview(
    owner: &OwnedDatabase,
    instance: &str,
    session: &str,
    body: Value,
) -> Result<Value> {
    let change = Change::try_from(decode::<ChangeInput>(body)?)?;
    let view = bounded(
        Instant::now() + OPERATION_TIMEOUT,
        preview_view(owner, &change),
    )
    .await?;
    if change
        .replacement
        .as_ref()
        .is_some_and(|value| Sha256::digest(value)[..] == view.digest)
    {
        return Err(CoreError::invalid("The proposed Redis string is unchanged"));
    }
    let expires_at = now().saturating_add(PLAN_LIFETIME_MS);
    let mut token = from_hex(&identifier(), 16).ok_or_else(CoreError::internal)?;
    let seal = Session {
        owner,
        instance,
        session,
    }
    .seal(&change, &view, expires_at, &token)
    .finalize()
    .into_bytes();
    token.extend_from_slice(&seal);
    Ok(serde_json::to_value(Preview {
        database: change.database,
        key_hex: hex(&change.key),
        action: change.action,
        previous_bytes: view.length,
        planned_bytes: change.replacement.as_ref().map(Vec::len),
        ttl_preserved: matches!(change.action, Action::ReplaceString),
        expires_at,
        token: hex(&token),
    })?)
}

pub(crate) async fn replay(
    engine: &Engine,
    instance: &str,
    body: &Value,
    idempotency_key: &str,
) -> Result<Option<Value>> {
    let identity = Identity::new(instance, body, idempotency_key)?;
    bounded(Instant::now() + OPERATION_TIMEOUT, async {
        let mut connection = engine.pool().acquire().await?;
        receipt(&mut connection, &identity)
            .await?
            .map(serde_json::to_value)
            .transpose()
            .map_err(CoreError::from)
    })
    .await
}

pub(crate) async fn apply(
    engine: &Engine,
    owner: &OwnedDatabase,
    instance: &str,
    session: &str,
    body: Value,
    idempotency_key: &str,
) -> Result<Value> {
    let deadline = Instant::now() + OPERATION_TIMEOUT;
    let identity = Identity::new(instance, &body, idempotency_key)?;
    if let Some(receipt) = bounded(deadline, async {
        let mut connection = engine.pool().acquire().await?;
        receipt(&mut connection, &identity).await
    })
    .await?
    {
        return Ok(serde_json::to_value(receipt)?);
    }
    let input: CommitInput = decode(body)?;
    require_confirmation(input.confirmed)?;
    if !usable(input.expires_at) {
        return Err(stale());
    }
    let token = from_hex(&input.token, 48)
        .filter(|token| token.len() == 48)
        .ok_or_else(stale)?;
    let change = Change::try_from(input.change)?;
    let session = Session {
        owner,
        instance,
        session,
    };
    let (mut connection, view) = bounded(deadline, watched_view(owner, &change))
        .await
        .map_err(|error| {
            if matches!(
                error.code.as_str(),
                "REDIS_NOT_EDITABLE" | "REDIS_KEY_CHANGED"
            ) {
                stale()
            } else {
                error
            }
        })?;
    session
        .seal(&change, &view, input.expires_at, &token[..16])
        .verify_slice(&token[16..])
        .map_err(|_| stale())?;
    let plan_key = hex(&Sha256::digest(&token));
    let mut receipt = match bounded(
        deadline,
        claim(
            engine,
            &session,
            &identity,
            &plan_key,
            &change,
            input.expires_at,
        ),
    )
    .await?
    {
        Claim::Accepted(receipt) => receipt,
        Claim::Existing(receipt) => return Ok(serde_json::to_value(receipt)?),
    };
    let observed = if !usable(input.expires_at) || engine.ensure_accepting().is_err() {
        Outcome::Conflict
    } else {
        bounded(deadline, execute(&mut connection, &change))
            .await
            .unwrap_or(Outcome::Unknown)
    };
    if !matches!(observed, Outcome::Unknown) {
        receipt.outcome = observed;
        if bounded(deadline, finish(engine, &identity, &receipt))
            .await
            .is_err()
        {
            receipt.outcome = Outcome::Unknown;
        }
    }
    Ok(serde_json::to_value(receipt)?)
}

async fn bounded<T>(
    deadline: Instant,
    operation: impl std::future::Future<Output = Result<T>>,
) -> Result<T> {
    timeout_at(deadline, operation).await.unwrap_or_else(|_| {
        Err(CoreError::new(
            "REDIS_REQUEST_TIMEOUT",
            "The bounded Redis operation did not complete in time",
            503,
        ))
    })
}

async fn preview_view(owner: &OwnedDatabase, change: &Change) -> Result<View> {
    let (mut connection, view) = watched_view(owner, change).await?;
    connection.command(&[b"MULTI"]).await?.expect_ok()?;
    if !matches!(connection.command(&[b"PING"]).await?, Reply::Simple(answer) if answer == b"QUEUED")
    {
        return Err(protocol());
    }
    match connection.command(&[b"EXEC"]).await? {
        Reply::Nil => Err(stale()),
        Reply::Array(replies) if matches!(replies.as_slice(), [Reply::Simple(answer)] if answer == b"PONG") => {
            Ok(view)
        }
        _ => Err(protocol()),
    }
}

async fn watched_view(owner: &OwnedDatabase, change: &Change) -> Result<(Connection, View)> {
    let mut connection = Connection::open(owner).await?;
    connection.select(change.database).await?;
    connection
        .command(&[b"WATCH", &change.key])
        .await?
        .expect_ok()?;
    let key_type = KeyType::from_reply(connection.command(&[b"TYPE", &change.key]).await?)?;
    if key_type != KeyType::String {
        return Err(not_editable());
    }
    let length = usize::try_from(
        connection
            .command(&[b"STRLEN", &change.key])
            .await?
            .integer()?,
    )
    .ok()
    .filter(|length| *length <= MAX_VALUE_BYTES)
    .ok_or_else(not_editable)?;
    let last = MAX_VALUE_BYTES.to_string();
    let value = connection
        .command(&[b"GETRANGE", &change.key, b"0", last.as_bytes()])
        .await?
        .bulk()?;
    if length != value.len() {
        return Err(not_editable());
    }
    let expiry = connection
        .command(&[b"PEXPIRETIME", &change.key])
        .await?
        .integer()?;
    if expiry < -1 {
        return Err(not_editable());
    }
    Ok((
        connection,
        View {
            length,
            digest: Sha256::digest(value).into(),
            expiry,
        },
    ))
}

async fn execute(connection: &mut Connection, change: &Change) -> Result<Outcome> {
    connection.command(&[b"MULTI"]).await?.expect_ok()?;
    let queued = match &change.replacement {
        Some(bytes) => {
            connection
                .command(&[b"SET", &change.key, bytes, b"XX", b"KEEPTTL"])
                .await?
        }
        None => connection.command(&[b"DEL", &change.key]).await?,
    };
    if !matches!(queued, Reply::Simple(answer) if answer == b"QUEUED") {
        return Err(protocol());
    }
    match connection.command(&[b"EXEC"]).await? {
        Reply::Nil => Ok(Outcome::Conflict),
        Reply::Array(replies) => match (change.action, replies.as_slice()) {
            (Action::ReplaceString, [Reply::Simple(answer)]) if answer == b"OK" => {
                Ok(Outcome::Applied)
            }
            (Action::DeleteString, [Reply::Integer(1)]) => Ok(Outcome::Applied),
            (Action::DeleteString, [Reply::Integer(0)]) | (Action::ReplaceString, [Reply::Nil]) => {
                Ok(Outcome::Conflict)
            }
            _ => Err(protocol()),
        },
        _ => Err(protocol()),
    }
}

fn usable(expires_at: i64) -> bool {
    (1..=PLAN_LIFETIME_MS).contains(&expires_at.saturating_sub(now()))
}

fn not_editable() -> CoreError {
    CoreError::conflict(
        "REDIS_NOT_EDITABLE",
        "Only an existing Redis string of at most 4096 bytes can be changed",
    )
}

fn stale() -> CoreError {
    CoreError::conflict(
        "REDIS_PREVIEW_STALE",
        "The Redis review is invalid, expired, or the key changed; preview it again",
    )
}

async fn receipt(
    connection: &mut SqliteConnection,
    identity: &Identity,
) -> Result<Option<Receipt>> {
    let row = sqlx::query("SELECT fingerprint, response FROM idempotency WHERE actor = 'local' AND scope = ? AND key = ?")
        .bind(&identity.scope).bind(&identity.key).fetch_optional(connection).await?;
    row.map(|row| {
        if row.try_get::<&str, _>("fingerprint")? != identity.fingerprint {
            return Err(CoreError::conflict(
                "IDEMPOTENCY_CONFLICT",
                "The idempotency key was used with different Redis write input",
            ));
        }
        Ok(serde_json::from_str(row.try_get::<&str, _>("response")?)?)
    })
    .transpose()
}

enum Claim {
    Existing(Receipt),
    Accepted(Receipt),
}

async fn claim(
    engine: &Engine,
    session: &Session<'_>,
    identity: &Identity,
    plan_key: &str,
    change: &Change,
    expires_at: i64,
) -> Result<Claim> {
    let _writer = engine.inner.writer.lock().await;
    engine.ensure_accepting()?;
    let mut transaction = engine.pool().begin().await?;
    if let Some(receipt) = receipt(&mut transaction, identity).await? {
        return Ok(Claim::Existing(receipt));
    }
    if !usable(expires_at) {
        return Err(stale());
    }
    let current: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM instances i JOIN instance_processes p ON p.instance_id=i.id JOIN instance_details d ON d.instance_id=i.id WHERE i.id=? AND i.desired_state='running' AND i.observed_state='running' AND p.session_id=? AND p.owner_generation=? AND p.ended_at IS NULL AND d.forgotten=0 AND NOT EXISTS(SELECT 1 FROM tasks WHERE resource='instance:'||i.id AND state IN ('pending','running','cancel_requested','paused')))")
        .bind(session.instance).bind(session.session).bind(&engine.inner.owner_generation)
        .fetch_one(&mut *transaction).await?;
    if !current {
        return Err(CoreError::conflict(
            "REDIS_SESSION_CHANGED",
            "The owned Redis session is no longer accepting writes",
        ));
    }
    let receipt = Receipt {
        receipt_id: identifier(),
        outcome: Outcome::Unknown,
    };
    let response = serde_json::to_string(&receipt)?;
    let changed = sqlx::query("INSERT INTO idempotency (actor,scope,key,fingerprint,response,created_at) VALUES ('local',?,?,?,?,?) ON CONFLICT(actor,scope,key) DO NOTHING")
        .bind(format!("redis:write-plan:{}", session.instance)).bind(plan_key)
        .bind(&identity.fingerprint).bind(&response).bind(now()).execute(&mut *transaction).await?.rows_affected();
    if changed == 0 {
        return Err(CoreError::conflict(
            "REDIS_PREVIEW_USED",
            "This Redis review already authorized one attempt; use the original receipt or review again",
        ));
    }
    sqlx::query("INSERT INTO idempotency (actor,scope,key,fingerprint,response,created_at) VALUES ('local',?,?,?,?,?)")
        .bind(&identity.scope).bind(&identity.key).bind(&identity.fingerprint).bind(&response).bind(now())
        .execute(&mut *transaction).await?;
    record(&mut transaction, "local", "instance.redisWriteReserved", Some(session.instance), None,
        json!({"receiptId":receipt.receipt_id,"database":change.database,"action":change.action,"outcome":"unknown"})).await?;
    transaction.commit().await?;
    Ok(Claim::Accepted(receipt))
}

async fn finish(engine: &Engine, identity: &Identity, receipt: &Receipt) -> Result<()> {
    let _writer = engine.inner.writer.lock().await;
    let changed = sqlx::query("UPDATE idempotency SET response = ? WHERE actor = 'local' AND scope = ? AND key = ? AND fingerprint = ?")
        .bind(serde_json::to_string(receipt)?).bind(&identity.scope).bind(&identity.key).bind(&identity.fingerprint)
        .execute(engine.pool()).await?.rows_affected();
    if changed != 1 {
        return Err(CoreError::internal());
    }
    Ok(())
}

#[cfg(all(test, windows))]
pub(super) async fn native_regression(root: &std::path::Path, owner: &OwnedDatabase, id: &str) {
    let engine = Engine::open(root).await.unwrap();
    let journal: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(engine.pool())
        .await
        .unwrap();
    assert_eq!(journal, "wal");
    let session = identifier();
    sqlx::query("INSERT INTO instances (id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES (?,'Redis admin fixture','fixture',?,'{}','running','running','unavailable',?)")
        .bind(id).bind(root.to_str().unwrap()).bind(now()).execute(engine.pool()).await.unwrap();
    sqlx::query("INSERT INTO instance_details (instance_id,canonical_key,inspection,configuration,updated_at) VALUES (?,?,'{}','{}',?)")
        .bind(id).bind(id).bind(now()).execute(engine.pool()).await.unwrap();
    sqlx::query("INSERT INTO instance_processes (session_id,instance_id,generation,runtime_ids,started_at,reason,owner_generation) VALUES (?,?,1,'[]',?,'running',?)")
        .bind(&session).bind(id).bind(now()).bind(&engine.inner.owner_generation).execute(engine.pool()).await.unwrap();

    let mut fixture = Connection::open(owner).await.unwrap();
    fixture.select(1).await.unwrap();
    let key = b"phase06-private-edit\xff\x00";
    let before = b"phase06-private-previous\xff";
    let after = b"phase06-private-replacement\x00";
    fixture
        .command(&[b"SET", key, before, b"PX", b"120000"])
        .await
        .unwrap()
        .expect_ok()
        .unwrap();
    let expiry = fixture
        .command(&[b"PEXPIRETIME", key])
        .await
        .unwrap()
        .integer()
        .unwrap();
    let change =
        json!({"database":1,"keyHex":hex(key),"action":"replaceString","valueHex":hex(after)});
    let prepared = preview(owner, id, &session, change.clone()).await.unwrap();
    assert_eq!(prepared["previousBytes"], before.len());
    assert_eq!(prepared["plannedBytes"], after.len());
    assert_eq!(prepared["ttlPreserved"], true);
    let confirmed = |change: Value, review: &Value| json!({"change":change,"token":review["token"],"expiresAt":review["expiresAt"],"confirmed":true});
    let body = confirmed(change.clone(), &prepared);
    let header = "FixtureIdempotencyMarker";
    let mut not_confirmed = body.clone();
    not_confirmed["confirmed"] = Value::Bool(false);
    assert_eq!(
        apply(&engine, owner, id, &session, not_confirmed, header)
            .await
            .unwrap_err()
            .code,
        "VALIDATION_ERROR"
    );
    let mut changed_bytes = body.clone();
    changed_bytes["change"]["valueHex"] = json!(hex(b"unreviewed"));
    assert_eq!(
        apply(&engine, owner, id, &session, changed_bytes, header)
            .await
            .unwrap_err()
            .code,
        "REDIS_PREVIEW_STALE"
    );
    assert_eq!(
        apply(&engine, owner, id, &identifier(), body.clone(), header)
            .await
            .unwrap_err()
            .code,
        "REDIS_PREVIEW_STALE"
    );
    let mut expired = body.clone();
    expired["expiresAt"] = json!(now() - 1);
    assert_eq!(
        apply(&engine, owner, id, &session, expired, header)
            .await
            .unwrap_err()
            .code,
        "REDIS_PREVIEW_STALE"
    );
    sqlx::query("CREATE TRIGGER phase06_fail_redis_audit BEFORE INSERT ON audit WHEN NEW.action = 'instance.redisWriteReserved' BEGIN SELECT RAISE(ABORT, 'fixture pre-dispatch audit failure'); END")
        .execute(engine.pool()).await.unwrap();
    assert_eq!(
        apply(&engine, owner, id, &session, body.clone(), header)
            .await
            .unwrap_err()
            .code,
        "STORAGE_ERROR"
    );
    assert!(replay(&engine, id, &body, header).await.unwrap().is_none());
    assert_eq!(
        fixture
            .command(&[b"GET", key])
            .await
            .unwrap()
            .bulk()
            .unwrap(),
        before
    );
    sqlx::query("DROP TRIGGER phase06_fail_redis_audit")
        .execute(engine.pool())
        .await
        .unwrap();
    let request_id = identifier();
    let applied = crate::with_request_id(
        &request_id,
        apply(&engine, owner, id, &session, body.clone(), header),
    )
    .await
    .unwrap();
    assert_eq!(applied["outcome"], "applied");
    assert_eq!(
        fixture
            .command(&[b"GET", key])
            .await
            .unwrap()
            .bulk()
            .unwrap(),
        after
    );
    assert_eq!(
        fixture
            .command(&[b"PEXPIRETIME", key])
            .await
            .unwrap()
            .integer()
            .unwrap(),
        expiry
    );
    assert_eq!(
        replay(&engine, id, &body, header).await.unwrap(),
        Some(applied)
    );

    fixture
        .command(&[b"SET", key, before, b"XX", b"KEEPTTL"])
        .await
        .unwrap()
        .expect_ok()
        .unwrap();
    assert_eq!(
        apply(
            &engine,
            owner,
            id,
            &session,
            body.clone(),
            "redis-different-header"
        )
        .await
        .unwrap_err()
        .code,
        "REDIS_PREVIEW_USED"
    );
    assert_eq!(
        fixture
            .command(&[b"GET", key])
            .await
            .unwrap()
            .bulk()
            .unwrap(),
        before
    );
    let parsed = Change::try_from(decode::<ChangeInput>(change).unwrap()).unwrap();
    let (mut watched, _) = watched_view(owner, &parsed).await.unwrap();
    fixture
        .command(&[
            b"SET",
            key,
            b"unrelated concurrent bytes",
            b"XX",
            b"KEEPTTL",
        ])
        .await
        .unwrap()
        .expect_ok()
        .unwrap();
    assert!(matches!(
        execute(&mut watched, &parsed).await.unwrap(),
        Outcome::Conflict
    ));
    assert_eq!(
        fixture
            .command(&[b"GET", key])
            .await
            .unwrap()
            .bulk()
            .unwrap(),
        b"unrelated concurrent bytes"
    );

    for denied in [&b"missing"[..], b"large", b"list"] {
        let change = json!({"database":1,"keyHex":hex(denied),"action":"deleteString"});
        assert_eq!(
            preview(owner, id, &session, change).await.unwrap_err().code,
            "REDIS_NOT_EDITABLE"
        );
    }
    let unknown_key = b"phase06-private-removal\x00";
    fixture
        .command(&[b"SET", unknown_key, before])
        .await
        .unwrap()
        .expect_ok()
        .unwrap();
    let removal = json!({"database":1,"keyHex":hex(unknown_key),"action":"deleteString"});
    let reviewed_removal = preview(owner, id, &session, removal.clone()).await.unwrap();
    assert_eq!(reviewed_removal["ttlPreserved"], false);
    assert!(reviewed_removal["plannedBytes"].is_null());
    let removal_body = confirmed(removal.clone(), &reviewed_removal);
    sqlx::query("CREATE TRIGGER phase06_ignore_known_redis_receipt BEFORE UPDATE OF response ON idempotency WHEN NEW.scope LIKE '%/database/redis/write' BEGIN SELECT RAISE(ABORT, 'fixture receipt write failure'); END")
        .execute(engine.pool()).await.unwrap();
    let unknown = apply(
        &engine,
        owner,
        id,
        &session,
        removal_body.clone(),
        "redis-unknown",
    )
    .await
    .unwrap();
    assert_eq!(unknown["outcome"], "unknown");
    assert!(matches!(
        fixture.command(&[b"GET", unknown_key]).await.unwrap(),
        Reply::Nil
    ));
    sqlx::query("DROP TRIGGER phase06_ignore_known_redis_receipt")
        .execute(engine.pool())
        .await
        .unwrap();
    fixture
        .command(&[b"SET", unknown_key, before])
        .await
        .unwrap()
        .expect_ok()
        .unwrap();
    assert_eq!(
        apply(
            &engine,
            owner,
            id,
            &session,
            removal_body.clone(),
            "redis-unknown"
        )
        .await
        .unwrap(),
        unknown
    );
    assert_eq!(
        apply(
            &engine,
            owner,
            id,
            &session,
            removal_body,
            "redis-second-key-after-unknown"
        )
        .await
        .unwrap_err()
        .code,
        "REDIS_PREVIEW_USED"
    );
    assert_eq!(
        fixture
            .command(&[b"GET", unknown_key])
            .await
            .unwrap()
            .bulk()
            .unwrap(),
        before
    );
    let reviewed = preview(owner, id, &session, removal.clone()).await.unwrap();
    let removed = apply(
        &engine,
        owner,
        id,
        &session,
        confirmed(removal, &reviewed),
        "redis-fresh-delete",
    )
    .await
    .unwrap();
    assert_eq!(removed["outcome"], "applied");
    assert!(matches!(
        fixture.command(&[b"GET", unknown_key]).await.unwrap(),
        Reply::Nil
    ));

    let receipts: Vec<String> = sqlx::query_scalar(
        "SELECT scope||':'||key||':'||fingerprint||':'||response FROM idempotency",
    )
    .fetch_all(engine.pool())
    .await
    .unwrap();
    let events: Vec<String> = sqlx::query_scalar(
        "SELECT data FROM events WHERE event_type='instance.redisWriteReserved'",
    )
    .fetch_all(engine.pool())
    .await
    .unwrap();
    let audit: Vec<String> = sqlx::query_scalar(
        "SELECT action||':'||resource||':'||COALESCE(request_id, '') FROM audit WHERE action='instance.redisWriteReserved'",
    )
    .fetch_all(engine.pool())
    .await
    .unwrap();
    assert_eq!((receipts.len(), events.len(), audit.len()), (6, 3, 3));
    assert_eq!(
        audit
            .iter()
            .filter(|entry| entry.ends_with(&request_id))
            .count(),
        1
    );
    let exported = [receipts, events, audit].concat().join("\n");
    for secret in [
        hex(key),
        hex(before),
        hex(after),
        hex(unknown_key),
        header.to_owned(),
        body["token"].as_str().unwrap().to_owned(),
        reviewed_removal["token"].as_str().unwrap().to_owned(),
    ] {
        assert!(!exported.contains(&secret));
    }
    sqlx::query("UPDATE instance_processes SET ended_at=? WHERE session_id=?")
        .bind(now())
        .bind(&session)
        .execute(engine.pool())
        .await
        .unwrap();
    engine.shutdown().await.unwrap();
    println!(
        "Native Redis bounded replacement and deletion passed: confirmation binding, exact TTL preservation, WATCH conflict, SQLite WAL/audit rollback before dispatch, opaque audit request ID, redacted receipts and no replay after outcome persistence failure"
    );
}
