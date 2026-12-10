use crate::{
    CoreError, Engine, Result, identifier,
    instances::{authorize_local, input, require_confirmation},
    now,
    tasks::Work,
    writes::create_work,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Row, Sqlite, Transaction};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::Ordering,
    time::Duration,
};
use tsukimi_market::{Category, Coordinate, Item, Link, coordinate, stable_id};
use tsukimi_network::{
    MetadataValidators, NetworkSettings, SourceCategory, SourcePolicy, read_metadata_once,
};
use tsukimi_runtime::CancellationToken;
use url::Url;

const COMMUNITY: &str = "https://github.com/yhArcadia/Yunzai-Bot-plugins-index";
const MIRROR: &str = "https://gitee.com/yhArcadia/Yunzai-Bot-plugins-index";
const ACTIVE: &str = "SELECT id FROM tasks WHERE resource=? AND state IN ('pending','running','cancel_requested') ORDER BY position DESC LIMIT 1";
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SourceInput {
    id: Option<String>,
    kind: String,
    location: String,
    branch: String,
    channel: String,
    enabled: bool,
    ttl_seconds: i64,
    confirmed: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SourceAction {
    source_id: String,
    confirmed: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Preference {
    id: String,
    favorite: bool,
    personal_trust: bool,
    note: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Personal {
    name: String,
    url: String,
    javascript: bool,
    description: String,
    categories: Vec<String>,
    confirmed: bool,
}

fn invalid() -> CoreError {
    CoreError::invalid("Invalid plugin market request")
}
fn valid_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}
fn text(value: &str, max: usize) -> bool {
    value.len() <= max && !value.chars().any(char::is_control)
}
fn simple_ref(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-./".contains(&byte))
        && value
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.') && !part.ends_with('.'))
        && !value.contains("..")
}
fn json_endpoint(location: &str) -> Result<Url> {
    let url = Url::parse(location).map_err(|_| invalid())?;
    if url.scheme() != "https"
        || url.domain().is_none()
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || location.len() > 2048
    {
        return Err(invalid());
    }
    Ok(url)
}

impl Engine {
    pub(crate) async fn market_read(
        &self,
        parts: &[&str],
        query: &str,
        actor: &str,
    ) -> Result<Value> {
        let local = actor == "local";
        if parts == ["protection"] {
            authorize_local(actor)?;
            return self.protection_status(query).await;
        }
        if parts == ["sources"] && query.is_empty() {
            let rows=sqlx::query("SELECT s.*, (SELECT count(DISTINCT id) FROM market_rows r WHERE r.source=s.id) AS count FROM market_sources s WHERE ? OR id IN ('community','maintainer') ORDER BY id").bind(local).fetch_all(self.pool()).await?;
            let mut sources = Vec::new();
            for row in rows {
                let id: String = row.try_get("id")?;
                let files=sqlx::query("SELECT file,revision,digest,validators,synced,diagnostics FROM market_documents WHERE source=? ORDER BY file").bind(&id).fetch_all(self.pool()).await?;
                sources.push(json!({"id":id,"kind":row.get::<String,_>("kind"),"location":row.get::<String,_>("location"),"branch":row.get::<String,_>("branch"),"channel":row.get::<String,_>("channel"),"enabled":row.get::<bool,_>("enabled"),"ttlSeconds":row.get::<i64,_>("ttl"),"count":row.get::<i64,_>("count"),"lastAttempt":row.get::<Option<i64>,_>("attempted"),"lastSuccess":row.get::<Option<i64>,_>("succeeded"),"error":row.get::<Option<String>,_>("error"),"documents":files.iter().map(|file|json!({"file":file.get::<String,_>("file"),"revision":file.get::<String,_>("revision"),"sha256":file.get::<String,_>("digest"),"url":serde_json::from_str::<MetadataValidators>(file.get("validators")).ok().map(|entry|entry.url),"syncedAt":file.get::<i64,_>("synced"),"diagnostics":serde_json::from_str::<Value>(file.get("diagnostics")).ok()})).collect::<Vec<_>>() }));
            }
            return Ok(
                json!({"items":sources,"registryConfigured":self.registry_policy()?.is_some()}),
            );
        }
        if let ["items", id] = parts
            && valid_id(id)
            && query.is_empty()
        {
            return self.market_item(id, local).await;
        }
        if !parts.is_empty() {
            return Err(CoreError::not_found());
        }
        let mut params = BTreeMap::new();
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            if !matches!(
                key.as_ref(),
                "after"
                    | "limit"
                    | "search"
                    | "category"
                    | "source"
                    | "type"
                    | "verified"
                    | "trustMode"
                    | "installed"
                    | "favorite"
                    | "framework"
            ) || params
                .insert(key.into_owned(), value.into_owned())
                .is_some()
            {
                return Err(invalid());
            }
        }
        let number = |key: &str, default: i64| {
            params
                .get(key)
                .map_or(Ok(default), |val| val.parse::<i64>().map_err(|_| invalid()))
        };
        let after = number("after", 0)?;
        let limit = number("limit", 24)?;
        if after < 0 || !(1..=50).contains(&limit) {
            return Err(invalid());
        }
        let param = |key: &str| params.get(key).map_or("", String::as_str);
        let search = param("search").to_lowercase();
        let category = param("category");
        let source = param("source");
        let kind = param("type");
        if !matches!(kind, "" | "git" | "javascript") {
            return Err(invalid());
        }
        let verified = param("verified");
        let mode = param("trustMode");
        let installed = param("installed");
        let favorite = param("favorite");
        let framework = param("framework");
        if search.len() > 128
            || !matches!(verified, "" | "true" | "false")
            || !matches!(installed, "" | "true" | "false")
            || !matches!(favorite, "" | "true" | "false")
            || !matches!(mode, "" | "repository" | "branch" | "commit" | "file_hash")
            || !matches!(framework, "" | "miao" | "trss" | "unknown")
            || !local && (!installed.is_empty() || !favorite.is_empty())
        {
            return Err(invalid());
        }
        let filtering = ![verified, mode, installed, favorite, framework]
            .iter()
            .all(|value| value.is_empty());
        let ids=sqlx::query_scalar::<_,String>("SELECT DISTINCT r.id FROM market_rows r JOIN market_sources s ON s.id=r.source AND s.enabled=1 WHERE (? OR s.id IN ('community','maintainer')) AND (?='' OR r.category=?) AND (?='' OR r.source=?) AND (?='' OR json_extract(r.body,'$.javascript')=?) AND instr(r.search,?)>0 ORDER BY r.id LIMIT ? OFFSET ?").bind(local).bind(category).bind(category).bind(source).bind(source).bind(kind).bind(kind=="javascript").bind(search).bind(if filtering{10000}else{limit+1}).bind(if filtering{0}else{after}).fetch_all(self.pool()).await?;
        let mut items = Vec::new();
        let mut matched = 0;
        for id in ids {
            let item = self.market_item(&id, local).await?;
            let current_installed = item["installations"].as_array().is_some_and(|list| {
                list.iter()
                    .any(|entry| entry["receipt"]["state"] != "uninstalled")
            });
            if !verified.is_empty()
                && (item["trust"]["state"] == "verified") != (verified == "true")
                || !installed.is_empty() && current_installed != (installed == "true")
                || !favorite.is_empty() && (item["favorite"] == true) != (favorite == "true")
                || !mode.is_empty()
                    && item["trust"]["mode"] != mode
                    && !item["trust"]["records"]
                        .as_array()
                        .is_some_and(|records| records.iter().any(|record| record["mode"] == mode))
                || !framework.is_empty()
                    && !item["metadata"]["environment"]
                        .as_array()
                        .is_some_and(|scopes| {
                            scopes.iter().any(|scope| scope["framework"] == framework)
                        })
                    && (framework != "unknown"
                        || item["metadata"]["environment"]
                            .as_array()
                            .is_some_and(|scopes| !scopes.is_empty()))
            {
                continue;
            }
            if !filtering || matched >= after {
                items.push(item)
            }
            matched += 1;
            if items.len() > limit as usize {
                break;
            }
        }
        let more = items.len() > limit as usize;
        items.truncate(limit as usize);
        Ok(json!({"cursor":after+items.len() as i64,"hasMore":more,"items":items}))
    }

    async fn market_item(&self, id: &str, local: bool) -> Result<Value> {
        let canonical = sqlx::query_scalar::<_, String>(
            "SELECT canonical_id FROM market_aliases WHERE alias=?",
        )
        .bind(id)
        .fetch_optional(self.pool())
        .await?;
        let id = canonical.as_deref().unwrap_or(id);
        let rows=sqlx::query("SELECT r.source,r.file,r.category,r.body,d.revision FROM market_rows r JOIN market_sources s ON s.id=r.source AND enabled=1 LEFT JOIN market_documents d ON d.source=r.source AND d.file=r.file WHERE r.id=? AND (? OR r.source IN ('community','maintainer')) ORDER BY CASE r.source WHEN 'maintainer' THEN 0 WHEN 'community' THEN 1 ELSE 2 END,r.source,r.file").bind(id).bind(local).fetch_all(self.pool()).await?;
        let primary = rows.first().ok_or_else(CoreError::not_found)?;
        let item: Item = serde_json::from_str(primary.get("body"))?;
        let mut origins = Vec::new();
        let mut categories = BTreeSet::new();
        let mut authors = BTreeSet::new();
        let mut targets = BTreeSet::new();
        let mut conflicts = Vec::new();
        for row in rows.iter() {
            let metadata: Item = serde_json::from_str(row.get("body"))?;
            categories.insert(row.get::<String, _>("category"));
            authors.extend(metadata.authors.clone());
            targets.extend(metadata.targets.clone());
            origins.push(json!({"source":row.get::<String,_>("source"),"file":row.get::<String,_>("file"),"revision":row.get::<Option<String>,_>("revision")}));
            if metadata.name != item.name
                || metadata.description != item.description
                || metadata.coordinate != item.coordinate
            {
                conflicts.push(json!({"source":row.get::<String,_>("source"),"name":metadata.name,"description":metadata.description,"coordinate":metadata.coordinate}));
            }
        }
        let pref = if local {
            sqlx::query("SELECT * FROM market_preferences WHERE id=?")
                .bind(id)
                .fetch_optional(self.pool())
                .await?
        } else {
            None
        };
        let bundled = item
            .coordinate
            .as_ref()
            .filter(|entry| entry.path.is_none() && entry.reference.is_none())
            .and_then(|coord| {
                tsukimi_framework::plugins::catalog()
                    .ok()?
                    .into_iter()
                    .find(|entry| {
                        tsukimi_market::repository(&entry.repository).as_ref()
                            == Some(&coord.repository)
                            && entry.checkout_available
                    })
                    .map(|entry| entry.id)
            });
        let installations = if local {
            sqlx::query("SELECT instance_id,receipt,installed FROM market_installations WHERE id=? OR id IN (SELECT alias FROM market_aliases WHERE canonical_id=?)").bind(id).bind(id).fetch_all(self.pool()).await?.iter().map(|row|json!({"instanceId":row.get::<String,_>("instance_id"),"receipt":serde_json::from_str::<Value>(row.get("receipt")).ok(),"recordedAt":row.get::<i64,_>("installed")})).collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        Ok(
            json!({"pluginSources":self.plugin_sources(id,item.coordinate.as_ref()).await?,"id":id,"name":item.name,"description":item.description,"authors":authors,"homepage":item.homepage,"targets":targets,"coordinate":item.coordinate,"type":if item.javascript{"javascript"}else{"git"},"categories":categories,"origins":origins,"discontinued":item.discontinued,"fieldSource":primary.get::<String,_>("source"),"fieldSources":{"name":primary.get::<String,_>("source"),"description":primary.get::<String,_>("source"),"coordinate":primary.get::<String,_>("source"),"metadata":primary.get::<String,_>("source"),"authors":rows.iter().map(|row|row.get::<String,_>("source")).collect::<BTreeSet<_>>()},"catalogId":bundled,"metadata":item.metadata.clone().unwrap_or_default(),"installable":item.coordinate.as_ref().is_some_and(|coordinate|coordinate.path.is_none() || coordinate.file_url(None).is_some()),"installReason":if item.coordinate.is_none(){Some("source_not_identified")}else if item.coordinate.as_ref().is_some_and(|coordinate|coordinate.path.is_some() && coordinate.file_url(None).is_none()){Some("file_provider_unverified")}else{None},"conflicts":conflicts,"installations":installations,"favorite":pref.as_ref().is_some_and(|row|row.get::<bool,_>("favorite")),"personalTrust":pref.as_ref().is_some_and(|row|row.get::<bool,_>("personal_trust")),"note":pref.as_ref().map(|row|row.get::<String,_>("note")),"trust":self.market_trust(id).await?}),
        )
    }

    pub(crate) async fn market_write(
        &self,
        tx: &mut Transaction<'_, Sqlite>,
        method: &str,
        parts: &[&str],
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        if method == "POST" && parts == ["resolve"] {
            let request: TargetInput = input(body.clone())?;
            request.validate()?;
            let resource = format!(
                "market-target:{}:{}",
                if actor == "local" { "local" } else { "web" },
                request.id
            );
            if let Some(row)=sqlx::query("SELECT id,spec FROM tasks WHERE resource=? AND state IN ('pending','running','cancel_requested') LIMIT 1").bind(&resource).fetch_optional(&mut **tx).await? {
                if serde_json::from_str::<Value>(row.get("spec"))? != body {return Err(CoreError::conflict("MARKET_TARGET_BUSY","Another target for this plugin is being resolved"))}
                return Ok(json!({"taskId":row.get::<String,_>("id")}));
            }
            let task = create_work(tx, "market.resolve", &resource, &body, actor, 1, None).await?;
            return Ok(json!({"taskId":task}));
        }
        if method == "POST" && parts == ["sync"] {
            let action: SourceAction = input(body)?;
            require_confirmation(action.confirmed)?;
            if action.source_id != "community" {
                authorize_local(actor)?
            }
            return enqueue(tx, &action.source_id, actor).await;
        }
        authorize_local(actor)?;
        if parts.first() == Some(&"protection") {
            return self.protection_write(tx, method, &parts[1..], body).await;
        }
        match (method, parts) {
            ("PUT", ["sources"]) => {
                let request: SourceInput = input(body)?;
                require_confirmation(request.confirmed)?;
                if !(900..=604800).contains(&request.ttl_seconds)
                    || !matches!(request.channel.as_str(), "auto" | "github" | "gitee")
                {
                    return Err(invalid());
                }
                if request.id.as_deref() == Some("community") {
                    ensure_source_idle(tx, "community").await?;
                    if request.kind != "guoba"
                        || request.location != COMMUNITY
                        || request.branch != "main"
                    {
                        return Err(invalid());
                    }
                    sqlx::query(
                        "UPDATE market_sources SET enabled=?,channel=?,ttl=? WHERE id='community'",
                    )
                    .bind(request.enabled)
                    .bind(request.channel)
                    .bind(request.ttl_seconds)
                    .execute(&mut **tx)
                    .await?;
                    return Ok(json!({"id":"community"}));
                }
                if !matches!(request.kind.as_str(), "guoba" | "json")
                    || !simple_ref(&request.branch)
                    || request.channel != "auto"
                {
                    return Err(invalid());
                }
                let url = json_endpoint(&request.location)?;
                if request.kind == "guoba"
                    && tsukimi_market::repository(url.as_str()).is_none()
                    && !url.path().ends_with('/')
                {
                    return Err(invalid());
                }
                let id = request.id.clone().unwrap_or_else(identifier);
                if !crate::reads::valid_id(&id) {
                    return Err(invalid());
                }
                if request.id.is_some() {
                    ensure_source_idle(tx, &id).await?;
                    let result=sqlx::query("UPDATE market_sources SET enabled=?,ttl=?,attempted=NULL,kind=?,location=?,branch=? WHERE id=?").bind(request.enabled).bind(request.ttl_seconds).bind(request.kind).bind(request.location).bind(request.branch).bind(&id).execute(&mut **tx).await?;
                    if result.rows_affected() != 1 {
                        return Err(CoreError::conflict(
                            "MARKET_SOURCE_CHANGED",
                            "The selected source no longer exists",
                        ));
                    }
                } else {
                    if sqlx::query_scalar::<_, i64>("SELECT count(*) FROM market_sources")
                        .fetch_one(&mut **tx)
                        .await?
                        >= 24
                    {
                        return Err(invalid());
                    }
                    sqlx::query("INSERT INTO market_sources(id,kind,location,branch,enabled,ttl) VALUES(?,?,?,?,?,?)").bind(&id).bind(request.kind).bind(request.location).bind(request.branch).bind(request.enabled).bind(request.ttl_seconds).execute(&mut **tx).await?;
                }
                Ok(json!({"id":id}))
            }
            ("POST", [op @ ("remove-source" | "clear-cache")]) => {
                let request: SourceAction = input(body)?;
                require_confirmation(request.confirmed)?;
                let id = request.source_id;
                ensure_source_idle(tx, &id).await?;
                if *op == "remove-source" {
                    if !crate::reads::valid_id(&id) {
                        return Err(invalid());
                    }
                    sqlx::query("DELETE FROM market_sources WHERE id=?")
                        .bind(&id)
                        .execute(&mut **tx)
                        .await?;
                } else {
                    if matches!(id.as_str(), "personal" | "installed") {
                        return Err(invalid());
                    }
                    sqlx::query("DELETE FROM market_documents WHERE source=?")
                        .bind(&id)
                        .execute(&mut **tx)
                        .await?;
                    sqlx::query("DELETE FROM market_rows WHERE source=?")
                        .bind(&id)
                        .execute(&mut **tx)
                        .await?;
                    sqlx::query("UPDATE market_sources SET succeeded=NULL,attempted=NULL,error=NULL WHERE id=?").bind(&id).execute(&mut **tx).await?;
                }
                Ok(json!({"id":id}))
            }
            ("PUT", ["personal"]) => {
                let request: Personal = input(body)?;
                require_confirmation(request.confirmed)?;
                let coord = coordinate(&request.url, request.javascript).ok_or_else(invalid)?;
                let raw_id = stable_id(&coord.identity());
                let id = sqlx::query_scalar::<_, String>(
                    "SELECT canonical_id FROM market_aliases WHERE alias=?",
                )
                .bind(&raw_id)
                .fetch_optional(&mut **tx)
                .await?
                .unwrap_or(raw_id);
                let items = declared(
                    &request.name,
                    &request.description,
                    &request.categories,
                    &coord,
                    &request.url,
                )?;
                sqlx::query("DELETE FROM market_rows WHERE source='personal' AND id=?")
                    .bind(&id)
                    .execute(&mut **tx)
                    .await?;
                for item in items {
                    save_row(tx, "personal", "personal", &item).await?
                }
                Ok(json!({"id":id}))
            }
            ("PUT", ["preferences"]) => {
                let mut request: Preference = input(body)?;
                if !valid_id(&request.id) || !text(&request.note, 1024) {
                    return Err(invalid());
                }
                request.id = sqlx::query_scalar::<_, String>(
                    "SELECT canonical_id FROM market_aliases WHERE alias=?",
                )
                .bind(&request.id)
                .fetch_optional(&mut **tx)
                .await?
                .unwrap_or(request.id);
                sqlx::query("INSERT INTO market_preferences VALUES(?,?,?,?) ON CONFLICT(id) DO UPDATE SET favorite=excluded.favorite,personal_trust=excluded.personal_trust,note=excluded.note").bind(&request.id).bind(request.favorite).bind(request.personal_trust).bind(request.note).execute(&mut **tx).await?;
                Ok(json!({"id":request.id}))
            }
            _ => Err(CoreError::not_found()),
        }
    }

    pub(crate) fn start_market_refresh(&self) {
        let weak = std::sync::Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let Some(inner) = weak.upgrade() else { break };
                if inner.stopping.load(Ordering::Acquire) {
                    break;
                }
                let engine = Engine { inner };
                if let Err(error) = engine.market_due().await {
                    tracing::warn!(code=%error.code,"Market refresh could not be scheduled");
                }
            }
        });
    }
    async fn market_due(&self) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let mut tx = self.pool().begin().await?;
        let rows=sqlx::query_scalar::<_,String>("SELECT id FROM market_sources WHERE enabled=1 AND kind!='personal' AND (attempted IS NULL OR attempted+1000*CASE WHEN error IS NOT NULL THEN min(ttl,900) ELSE ttl END<=?) LIMIT 2").bind(now()).fetch_all(&mut *tx).await?;
        for id in rows {
            enqueue(&mut tx, &id, "local").await?;
        }
        tx.commit().await?;
        self.inner.wake.notify_one();
        Ok(())
    }
}

async fn enqueue(tx: &mut Transaction<'_, Sqlite>, id: &str, actor: &str) -> Result<Value> {
    let valid: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM market_sources WHERE id=? AND enabled=1 AND kind!='personal')",
    )
    .bind(id)
    .fetch_one(&mut **tx)
    .await?;
    if !valid {
        return Err(invalid());
    }
    let resource = format!("market:{id}");
    let existing: Option<String> = sqlx::query_scalar(ACTIVE)
        .bind(&resource)
        .fetch_optional(&mut **tx)
        .await?;
    let task = if let Some(task) = existing {
        task
    } else {
        create_work(
            tx,
            "market.sync",
            &resource,
            &json!({"sourceId":id}),
            actor,
            1,
            None,
        )
        .await?
    };
    Ok(json!({"taskId":task}))
}

fn declared(
    name: &str,
    description: &str,
    categories: &[String],
    coord: &Coordinate,
    location: &str,
) -> Result<Vec<Item>> {
    if name.trim().is_empty()
        || !text(name, 256)
        || !text(description, 4096)
        || categories.len() > 12
        || categories
            .iter()
            .any(|category| category.is_empty() || !text(category, 48))
    {
        return Err(invalid());
    }
    let mut result = Vec::new();
    for category in if categories.is_empty() {
        vec!["other".into()]
    } else {
        categories.to_vec()
    } {
        result.push(Item {
            id: stable_id(&coord.identity()),
            name: name.into(),
            description: description.into(),
            authors: Vec::new(),
            homepage: Some(coord.repository.clone()),
            targets: vec![Link {
                text: name.into(),
                url: location.into(),
            }],
            coordinate: Some(coord.clone()),
            category,
            javascript: coord.path.is_some(),
            discontinued: false,
            metadata: None,
        })
    }
    Ok(result)
}

pub(crate) async fn save_row(
    tx: &mut Transaction<'_, Sqlite>,
    source: &str,
    file: &str,
    item: &Item,
) -> Result<()> {
    let id =
        sqlx::query_scalar::<_, String>("SELECT canonical_id FROM market_aliases WHERE alias=?")
            .bind(&item.id)
            .fetch_optional(&mut **tx)
            .await?
            .unwrap_or_else(|| item.id.clone());
    let mut item = item.clone();
    if let Some(old) = sqlx::query_scalar::<_, String>(
        "SELECT body FROM market_rows WHERE source=? AND file=? AND id=? AND category=?",
    )
    .bind(source)
    .bind(file)
    .bind(&id)
    .bind(&item.category)
    .fetch_optional(&mut **tx)
    .await?
    {
        let old: Item = serde_json::from_str(&old)?;
        item.targets.extend(old.targets);
        item.targets.sort();
        item.targets.dedup();
        item.authors.extend(old.authors);
        item.authors.sort();
        item.authors.dedup();
    }
    let search = format!(
        "{} {} {} {}",
        item.name,
        item.description,
        item.coordinate
            .as_ref()
            .map_or("", |coord| coord.repository.as_str()),
        item.authors
            .iter()
            .map(|author| author.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    )
    .to_lowercase();
    sqlx::query("INSERT OR REPLACE INTO market_rows(source,file,id,category,search,body) VALUES(?,?,?,?,?,?)").bind(source).bind(file).bind(&id).bind(&item.category).bind(search).bind(serde_json::to_string(&item)?).execute(&mut **tx).await?;
    Ok(())
}

mod sources;
mod sync;
mod targets;
mod trust;
pub(crate) use targets::TargetInput;

#[cfg(test)]
mod tests;

async fn ensure_source_idle(tx: &mut Transaction<'_, Sqlite>, id: &str) -> Result<()> {
    if sqlx::query_scalar::<_, String>(ACTIVE)
        .bind(format!("market:{id}"))
        .fetch_optional(&mut **tx)
        .await?
        .is_some()
    {
        return Err(CoreError::conflict(
            "MARKET_SOURCE_BUSY",
            "Wait for or cancel the active source sync before changing its settings or cache",
        ));
    }
    Ok(())
}
