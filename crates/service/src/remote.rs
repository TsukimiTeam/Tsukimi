use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{Row, SqliteConnection, SqlitePool, sqlite::SqliteRow};
use tokio::sync::{RwLock, Semaphore};
use tsukimi_local::LocalResponse;

use crate::{
    Fault,
    auth::{Session, digest, hash_password, random_hex},
    epoch,
};

const ACCOUNT_LIMIT: i64 = 64;
const SNAPSHOT_LIMIT: i64 = 256;
const AUDIT_LIMIT: i64 = 20_000;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Role {
    Admin,
    Operator,
    Viewer,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Operator => "operator",
            Self::Viewer => "viewer",
        }
    }

    fn parse(value: &str) -> Result<Self, Fault> {
        match value {
            "admin" => Ok(Self::Admin),
            "operator" => Ok(Self::Operator),
            "viewer" => Ok(Self::Viewer),
            _ => Err(Fault::internal()),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub(crate) enum Module {
    #[serde(rename = "instances.read")]
    Instances,
    #[serde(rename = "events.read")]
    Events,
    #[serde(rename = "files.list")]
    Files,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Grant {
    instance_id: String,
    modules: Vec<Module>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Account {
    username: String,
    pub subject: String,
    pub role: Role,
    pub enabled: bool,
    grants: Vec<Grant>,
    revision: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct AccountChange {
    role: Role,
    enabled: bool,
    grants: Vec<Grant>,
    revision: Option<i64>,
    password: Option<String>,
    confirmed: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ProjectDirectory {
    path: String,
}

pub(crate) struct Remote {
    pub host_id: String,
    pub access: RwLock<()>,
    pool: SqlitePool,
    changes: Semaphore,
}

impl Remote {
    pub async fn open(pool: SqlitePool) -> anyhow::Result<Self> {
        let host_id: String = sqlx::query_scalar("SELECT id FROM remote_host WHERE singleton=1")
            .fetch_one(&pool)
            .await?;
        anyhow::ensure!(valid_id(&host_id), "invalid remote host identity");
        Ok(Self {
            host_id,
            pool,
            access: RwLock::new(()),
            changes: Semaphore::new(1),
        })
    }

    pub async fn credential(&self, username: &str) -> Result<Option<(Account, String)>, Fault> {
        if !valid_username(username) {
            return Ok(None);
        }
        let row = sqlx::query("SELECT username,subject,verifier,role,enabled,grants,revision FROM remote_accounts WHERE username=?")
            .bind(username).fetch_optional(&self.pool).await.map_err(storage)?;
        row.map(|row| Ok((account(&row)?, row.try_get("verifier").map_err(storage)?)))
            .transpose()
    }

    pub async fn current(&self, session: &Session) -> Result<bool, Fault> {
        let Some(account) = &session.account else {
            return Ok(true);
        };
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM remote_accounts WHERE subject=? AND revision=? AND enabled=1)")
            .bind(&account.subject).bind(account.revision).fetch_one(&self.pool).await.map_err(storage)
    }

    pub async fn audit(
        &self,
        subject: &str,
        instance: Option<&str>,
        action: &'static str,
        outcome: &'static str,
        request_id: &str,
    ) -> Result<(), Fault> {
        let mut transaction = self.pool.begin().await.map_err(storage)?;
        self.record(
            &mut transaction,
            subject,
            instance,
            action,
            outcome,
            request_id,
        )
        .await?;
        transaction.commit().await.map_err(storage)
    }

    async fn record(
        &self,
        connection: &mut SqliteConnection,
        subject: &str,
        instance: Option<&str>,
        action: &'static str,
        outcome: &'static str,
        request_id: &str,
    ) -> Result<(), Fault> {
        let seq: i64 = sqlx::query_scalar("INSERT INTO remote_audit(timestamp,host_id,subject,instance_id,action,outcome,request_id) VALUES (?,?,?,?,?,?,?) RETURNING seq")
            .bind(epoch() as i64 * 1000).bind(&self.host_id).bind(subject).bind(instance).bind(action).bind(outcome).bind(request_id)
            .fetch_one(&mut *connection).await.map_err(storage)?;
        if seq > AUDIT_LIMIT {
            sqlx::query("DELETE FROM remote_audit WHERE seq <= ?")
                .bind(seq - AUDIT_LIMIT)
                .execute(&mut *connection)
                .await
                .map_err(storage)?;
        }
        Ok(())
    }

    pub async fn local(
        &self,
        method: &str,
        resource: &str,
        query: &str,
        body: Option<Value>,
        key: Option<&str>,
        request_id: &str,
    ) -> Result<LocalResponse, Fault> {
        match (method, resource) {
            ("GET", "remote/accounts") if query.is_empty() => {
                let rows = sqlx::query("SELECT username,subject,role,enabled,grants,revision FROM remote_accounts ORDER BY username LIMIT 64")
                    .fetch_all(&self.pool).await.map_err(storage)?;
                let items = rows.iter().map(account).collect::<Result<Vec<_>, _>>()?;
                Ok(reply(200, json!({"items":items})))
            }
            ("GET", "remote/audit") => Ok(reply(200, self.audit_page(query).await?)),
            ("POST" | "PUT", resource)
                if query.is_empty() && resource.starts_with("remote/accounts/") =>
            {
                let username = &resource["remote/accounts/".len()..];
                let form = serde_json::from_value::<AccountChange>(body.unwrap_or(Value::Null))
                    .map_err(|_| invalid())?;
                let item = self
                    .change(username, method == "POST", form, key, request_id)
                    .await?;
                Ok(reply(if method == "POST" { 201 } else { 200 }, json!(item)))
            }
            _ => Err(Fault::new(
                404,
                "not_found",
                "Unknown local remote-management operation.",
            )),
        }
    }

    async fn change(
        &self,
        username: &str,
        create: bool,
        mut change: AccountChange,
        key: Option<&str>,
        request_id: &str,
    ) -> Result<Account, Fault> {
        let mut granted = HashSet::new();
        let key = key
            .filter(|key| {
                !key.is_empty()
                    && key.len() <= 128
                    && key.bytes().all(|byte| byte.is_ascii_graphic())
            })
            .ok_or_else(invalid)?;
        if !valid_username(username)
            || !change.confirmed
            || create != change.revision.is_none()
            || create && change.password.is_none()
            || change.grants.len() > 64
            || change.role == Role::Admin && !change.grants.is_empty()
            || change.grants.iter().any(|grant| {
                !valid_id(&grant.instance_id)
                    || !granted.insert(&grant.instance_id)
                    || grant.modules.is_empty()
                    || grant.modules.iter().collect::<BTreeSet<_>>().len() != grant.modules.len()
                    || change.role == Role::Viewer && grant.modules.contains(&Module::Files)
            })
        {
            return Err(invalid());
        }
        let _permit = self
            .changes
            .try_acquire()
            .map_err(|_| Fault::new(429, "auth_limit", "Account changes are busy."))?;
        let replacement = match change.password.take() {
            Some(secret) => Some(hash_password(secret).await?),
            None => None,
        };
        let _changes = self.access.write().await;
        let mut transaction = self.pool.begin().await.map_err(storage)?;
        let inserted = sqlx::query(
            "INSERT INTO remote_account_keys(fingerprint) VALUES (?) ON CONFLICT DO NOTHING",
        )
        .bind(hex::encode(digest(key)))
        .execute(&mut *transaction)
        .await
        .map_err(storage)?
        .rows_affected();
        if inserted == 0 {
            return Err(Fault::new(
                409,
                "REMOTE_ACCOUNT_KEY_USED",
                "This operation key was already used; read the account before a new change.",
            ));
        }
        for grant in &change.grants {
            let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM instances i LEFT JOIN instance_details d ON d.instance_id=i.id WHERE i.id=? AND COALESCE(d.forgotten,0)=0)")
                .bind(&grant.instance_id).fetch_one(&mut *transaction).await.map_err(storage)?;
            if !exists {
                return Err(Fault::new(
                    404,
                    "not_found",
                    "An approved instance is not registered on this host.",
                ));
            }
        }
        let grants = serde_json::to_string(&change.grants).map_err(|_| Fault::internal())?;
        let row = if create {
            let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM remote_accounts")
                .fetch_one(&mut *transaction)
                .await
                .map_err(storage)?;
            if count >= ACCOUNT_LIMIT {
                return Err(Fault::new(
                    409,
                    "REMOTE_ACCOUNT_LIMIT",
                    "The named account limit has been reached.",
                ));
            }
            sqlx::query("INSERT INTO remote_accounts(username,subject,verifier,role,enabled,grants,revision) VALUES (?,?,?,?,?,?,1) ON CONFLICT DO NOTHING RETURNING username,subject,role,enabled,grants,revision")
                .bind(username).bind(random_hex::<16>()?).bind(replacement).bind(change.role.as_str()).bind(change.enabled).bind(grants)
                .fetch_optional(&mut *transaction).await.map_err(storage)?
        } else {
            sqlx::query("UPDATE remote_accounts SET verifier=COALESCE(?,verifier),role=?,enabled=?,grants=?,revision=revision+1 WHERE username=? AND revision=? RETURNING username,subject,role,enabled,grants,revision")
                .bind(replacement).bind(change.role.as_str()).bind(change.enabled).bind(grants).bind(username).bind(change.revision)
                .fetch_optional(&mut *transaction).await.map_err(storage)?
        };
        let row = row.ok_or_else(|| {
            Fault::new(
                409,
                "REMOTE_ACCOUNT_CHANGED",
                "Read the current account revision before making a change.",
            )
        })?;
        let result = account(&row)?;
        self.record(
            &mut transaction,
            "local-owner",
            None,
            if create {
                "account.create"
            } else {
                "account.change"
            },
            "accepted",
            request_id,
        )
        .await?;
        transaction.commit().await.map_err(storage)?;
        Ok(result)
    }

    async fn audit_page(&self, query: &str) -> Result<Value, Fault> {
        let (after, limit) = page_query(query)?;
        let rows = sqlx::query("SELECT * FROM remote_audit WHERE seq>? ORDER BY seq LIMIT ?")
            .bind(after)
            .bind(limit + 1)
            .fetch_all(&self.pool)
            .await
            .map_err(storage)?;
        let has_more = rows.len() as i64 > limit;
        let mut cursor = after;
        let mut items = Vec::new();
        for row in rows.iter().take(limit as usize) {
            cursor = row.try_get("seq").map_err(storage)?;
            items.push(json!({"seq":cursor,"timestamp":row.try_get::<i64,_>("timestamp").map_err(storage)?,
                "hostId":row.try_get::<&str,_>("host_id").map_err(storage)?,"subject":row.try_get::<&str,_>("subject").map_err(storage)?,
                "instanceId":row.try_get::<Option<&str>,_>("instance_id").map_err(storage)?,"action":row.try_get::<&str,_>("action").map_err(storage)?,
                "outcome":row.try_get::<&str,_>("outcome").map_err(storage)?,"requestId":row.try_get::<&str,_>("request_id").map_err(storage)?}));
        }
        Ok(json!({"items":items,"cursor":cursor,"hasMore":has_more}))
    }

    pub fn host(&self, session: &Session) -> Value {
        let capabilities = [
            ("remote.instances", Module::Instances),
            ("remote.events", Module::Events),
            ("remote.files", Module::Files),
        ]
        .map(|(id, module)| {
            if supports(session, module, None) {
                json!({"id":id,"status":"available"})
            } else {
                json!({"id":id,"status":"unsupported","reason":"remote_scope_required"})
            }
        });
        json!({"hostId":self.host_id,"protocolVersion":1,"version":env!("CARGO_PKG_VERSION"),"role":session.role,"capabilities":capabilities})
    }

    pub async fn snapshot(&self, session: &Session) -> Result<Value, Fault> {
        if !supports(session, Module::Instances, None) {
            return Err(forbidden());
        }
        let mut transaction = self.pool.begin().await.map_err(storage)?;
        let cursor: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(seq),0) FROM events")
            .fetch_one(&mut *transaction)
            .await
            .map_err(storage)?;
        let bound_instances = instance_scope(session, Module::Instances);
        let rows = sqlx::query("SELECT i.position,i.id,i.name,i.framework,i.desired_state,i.observed_state,i.bridge_connectivity,i.created_at FROM instances i LEFT JOIN instance_details d ON i.id=d.instance_id WHERE COALESCE(d.forgotten,0)=0 AND (? IS NULL OR i.id IN (SELECT value FROM json_each(?))) ORDER BY i.position LIMIT ?")
            .bind(&bound_instances).bind(&bound_instances).bind(SNAPSHOT_LIMIT + 1).fetch_all(&mut *transaction).await.map_err(storage)?;
        if rows.len() as i64 > SNAPSHOT_LIMIT {
            return Err(Fault::new(
                409,
                "REMOTE_SNAPSHOT_LIMIT",
                "The snapshot exceeds this host's bounded remote projection.",
            ));
        }
        let mut items = Vec::new();
        for row in rows {
            items.push(json!({"index":row.try_get::<i64,_>("position").map_err(storage)?,"id":row.try_get::<&str,_>("id").map_err(storage)?,
                "name":row.try_get::<&str,_>("name").map_err(storage)?,"framework":row.try_get::<&str,_>("framework").map_err(storage)?,
                "desiredState":row.try_get::<&str,_>("desired_state").map_err(storage)?,"observedState":row.try_get::<&str,_>("observed_state").map_err(storage)?,
                "bridgeConnectivity":row.try_get::<&str,_>("bridge_connectivity").map_err(storage)?,"createdAt":row.try_get::<i64,_>("created_at").map_err(storage)?}));
        }
        transaction.commit().await.map_err(storage)?;
        Ok(json!({"hostId":self.host_id,"items":items,"cursor":cursor}))
    }

    pub async fn events(&self, session: &Session, query: &str) -> Result<Value, Fault> {
        if !supports(session, Module::Events, None) {
            return Err(forbidden());
        }
        let (after, limit) = page_query(query)?;
        let mut transaction = self.pool.begin().await.map_err(storage)?;
        let high: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(seq),0) FROM events")
            .fetch_one(&mut *transaction)
            .await
            .map_err(storage)?;
        if after > high {
            return Err(Fault::new(
                409,
                "RESYNC_REQUIRED",
                "Read a fresh snapshot for this host.",
            ));
        }
        let rows = sqlx::query("SELECT seq,timestamp,event_type,instance_id FROM events WHERE seq > ? ORDER BY seq LIMIT ?")
            .bind(after).bind(limit + 1).fetch_all(&mut *transaction).await.map_err(storage)?;
        transaction.commit().await.map_err(storage)?;
        let has_more = rows.len() as i64 > limit;
        let mut items = Vec::new();
        let mut cursor = after;
        for row in rows.iter().take(limit as usize) {
            cursor = row.try_get("seq").map_err(storage)?;
            let instance: Option<&str> = row.try_get("instance_id").map_err(storage)?;
            let kind: &str = row.try_get("event_type").map_err(storage)?;
            if let Some(instance) = instance
                && supports(session, Module::Events, Some(instance))
                && matches!(
                    kind,
                    "instance.registered"
                        | "instance.imported"
                        | "instance.forgotten"
                        | "instance.starting"
                        | "instance.started"
                        | "instance.startFailed"
                        | "instance.exited"
                        | "instance.stopped"
                        | "instance.ownerInterrupted"
                        | "instance.stopRequested"
                        | "instance.bridgeConnectivity"
                )
            {
                items.push(json!({"seq":cursor,"timestamp":row.try_get::<i64,_>("timestamp").map_err(storage)?,
                    "hostId":self.host_id,"instanceId":instance,"taskId":null,"type":kind,"data":{}}));
            }
        }
        Ok(json!({"hostId":self.host_id,"items":items,"cursor":cursor,"hasMore":has_more}))
    }

    pub async fn file_list(
        &self,
        engine: &tsukimi_core::Engine,
        session: &Session,
        instance: &str,
        body: Value,
        request_id: &str,
    ) -> Result<Value, Fault> {
        if !valid_id(instance) {
            return Err(forbidden());
        }
        if !supports(session, Module::Files, Some(instance)) {
            self.audit(
                session.subject(),
                Some(instance),
                "files.list",
                "denied",
                request_id,
            )
            .await?;
            return Err(forbidden());
        }
        let result = match serde_json::from_value::<ProjectDirectory>(body) {
            Ok(directory) => engine
                .remote_project_directory(instance, directory.path)
                .await
                .map_err(|error| {
                    Fault(
                        error.status,
                        error.code,
                        "The remote directory could not be listed.".into(),
                    )
                }),
            Err(_) => Err(invalid()),
        };
        self.audit(
            session.subject(),
            Some(instance),
            "files.list",
            if result.is_ok() { "accepted" } else { "denied" },
            request_id,
        )
        .await?;
        result.map(|listing| json!({"hostId":self.host_id,"instanceId":instance,"listing":listing}))
    }
}

fn instance_scope(session: &Session, module: Module) -> Option<String> {
    let account = session
        .account
        .as_ref()
        .filter(|account| account.role != Role::Admin)?;
    Some(
        json!(
            account
                .grants
                .iter()
                .filter(|grant| grant.modules.contains(&module))
                .map(|grant| &grant.instance_id)
                .collect::<Vec<_>>()
        )
        .to_string(),
    )
}

pub(crate) fn supports(session: &Session, module: Module, instance: Option<&str>) -> bool {
    if session.role == "viewer" && module == Module::Files {
        return false;
    }
    let Some(account) = session
        .account
        .as_ref()
        .filter(|account| account.role != Role::Admin)
    else {
        return true;
    };
    account.grants.iter().any(|grant| {
        instance.is_none_or(|id| grant.instance_id == id) && grant.modules.contains(&module)
    })
}

fn account(row: &SqliteRow) -> Result<Account, Fault> {
    Ok(Account {
        username: row.try_get("username").map_err(storage)?,
        subject: row.try_get("subject").map_err(storage)?,
        role: Role::parse(row.try_get("role").map_err(storage)?)?,
        enabled: row.try_get("enabled").map_err(storage)?,
        grants: serde_json::from_str(row.try_get("grants").map_err(storage)?)
            .map_err(|_| Fault::internal())?,
        revision: row.try_get("revision").map_err(storage)?,
    })
}

fn valid_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn valid_username(value: &str) -> bool {
    value != "admin"
        && (3..=48).contains(&value.len())
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
        })
}

fn reply(status: u16, body: Value) -> LocalResponse {
    LocalResponse { status, body }
}

fn page_query(query: &str) -> Result<(i64, i64), Fault> {
    let mut after = None;
    let mut limit = None;
    if !query.is_empty() {
        for pair in query.split('&') {
            let (name, raw) = pair.split_once('=').ok_or_else(invalid)?;
            let value: i64 = raw.parse().map_err(|_| invalid())?;
            if !raw.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(invalid());
            }
            match name {
                "after" if after.is_none() && (0..=9_007_199_254_740_991).contains(&value) => {
                    after = Some(value)
                }
                "limit" if limit.is_none() && (1..=100).contains(&value) => limit = Some(value),
                _ => return Err(invalid()),
            }
        }
    }
    Ok((after.unwrap_or(0), limit.unwrap_or(50)))
}

fn invalid() -> Fault {
    Fault::new(
        400,
        "VALIDATION_ERROR",
        "Invalid remote operation parameters.",
    )
}
pub(crate) fn forbidden() -> Fault {
    Fault::new(
        403,
        "REMOTE_SCOPE_REQUIRED",
        "The current remote session does not permit this operation.",
    )
}
fn storage(_: sqlx::Error) -> Fault {
    Fault::new(
        503,
        "storage_unavailable",
        "Remote authorization storage is not ready.",
    )
}
