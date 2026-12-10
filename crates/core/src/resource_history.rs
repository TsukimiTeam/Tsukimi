use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{Row, SqliteConnection, sqlite::SqliteRow};
use tokio::time::{Instant, sleep, timeout};

use crate::{
    CoreError, Engine, Result,
    bridge::{AccountState, BridgeState, BridgeStatus, PluginState, RuntimeMetrics},
    instances::{blocking, detail, open_registered},
    model::page_query,
    now,
    schedules::page,
};

const SAMPLE_INTERVAL_MS: i64 = 30_000;
const HOUR_MS: i64 = 3_600_000;
const RAW_RETENTION_MS: i64 = 24 * HOUR_MS;
const HOURLY_RETENTION_MS: i64 = 30 * RAW_RETENTION_MS;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sample {
    session_id: String,
    timestamp: i64,
    process_count: usize,
    resident_bytes: Option<i64>,
    cpu_time_ms: Option<i64>,
    cpu_cores: Option<f64>,
    process_uptime_ms: i64,
    complete: bool,
    limitations: Vec<String>,
    bridge_state: &'static str,
    bridge_sample_at: Option<i64>,
    node: Option<RuntimeMetrics>,
    accounts: Option<AccountCounts>,
    plugins: Option<PluginCounts>,
    ready: Option<bool>,
    project_available_bytes: Option<u64>,
    redis_memory_bytes: Option<u64>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountCounts {
    online: usize,
    offline: usize,
    connecting: usize,
    unknown: usize,
    longest_observed_online_ms: Option<i64>,
}

#[derive(Default, Serialize)]
struct PluginCounts {
    loaded: usize,
    failed: usize,
    unknown: usize,
}

impl Sample {
    fn observe_bridge(&mut self, status: BridgeStatus) {
        if status.session_id != self.session_id {
            return;
        }
        self.bridge_sample_at = status.last_snapshot_at;
        self.bridge_state = match status.state {
            BridgeState::Connecting => "connecting",
            BridgeState::Ready if status.fresh => "fresh",
            BridgeState::Ready | BridgeState::Stale => "stale",
            BridgeState::Revoked => "unavailable",
            BridgeState::Incompatible => "incompatible",
        };
        if self.bridge_state != "fresh" {
            return;
        }
        let Some(snapshot) = status.snapshot else {
            return;
        };
        self.ready = snapshot.ready;
        self.node = snapshot.metrics;
        let mut plugins = PluginCounts::default();
        for plugin in snapshot.plugins {
            match plugin.status {
                PluginState::Loaded => plugins.loaded += 1,
                PluginState::Failed => plugins.failed += 1,
                PluginState::Unknown => plugins.unknown += 1,
            }
        }
        self.plugins = Some(plugins);
        if status
            .capabilities
            .iter()
            .any(|capability| capability == "accounts.observe")
        {
            let mut accounts = AccountCounts::default();
            for account in &snapshot.accounts {
                match account.state {
                    AccountState::Online => accounts.online += 1,
                    AccountState::Offline => accounts.offline += 1,
                    AccountState::Connecting => accounts.connecting += 1,
                    AccountState::Unknown => accounts.unknown += 1,
                }
            }
            accounts.longest_observed_online_ms = status
                .accounts_observed_since
                .iter()
                .filter_map(|start| {
                    snapshot
                        .accounts
                        .iter()
                        .any(|account| {
                            account.adapter == start.adapter
                                && account.account_id == start.account_id
                                && account.state == AccountState::Online
                        })
                        .then(|| self.timestamp.checked_sub(start.observed_since))
                        .flatten()
                        .filter(|elapsed| *elapsed >= 0)
                })
                .max();
            self.accounts = Some(accounts);
        }
    }

    fn derive_cpu_rate(&mut self, previous: &Value) {
        let elapsed = previous["processUptimeMs"]
            .as_i64()
            .and_then(|uptime| self.process_uptime_ms.checked_sub(uptime));
        let cpu = self.cpu_time_ms.zip(previous["cpuTimeMs"].as_i64());
        if self.complete
            && previous["complete"] == true
            && let Some(elapsed) =
                elapsed.filter(|elapsed| (1..=4 * SAMPLE_INTERVAL_MS).contains(elapsed))
            && let Some((current, prior)) = cpu
            && current >= prior
        {
            self.cpu_cores = Some((current - prior) as f64 / elapsed as f64);
        }
    }
}

impl Engine {
    pub(crate) fn start_resource_history(&self) {
        let weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            let mut after = 0;
            let mut prune_at = Instant::now();
            loop {
                sleep(Duration::from_secs(5)).await;
                let Some(inner) = weak.upgrade() else { break };
                let engine = Engine { inner };
                if engine.inner.stopping.load(Ordering::Acquire) {
                    break;
                }
                let at = now();
                if Instant::now() >= prune_at {
                    if let Err(error) = engine.prune_resource_history(at).await {
                        tracing::warn!(
                            code = error.code,
                            "Resource history retention could not run"
                        );
                    }
                    prune_at = Instant::now() + Duration::from_secs(60);
                }
                match engine.sample_resources_after(at, after).await {
                    Ok(cursor) => after = cursor,
                    Err(error) => {
                        tracing::warn!(code = error.code, "Resource sample could not be persisted")
                    }
                }
            }
        });
    }

    async fn prune_resource_history(&self, at: i64) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        if self.inner.stopping.load(Ordering::Acquire) {
            return Ok(());
        }
        let mut transaction = self.pool().begin().await?;
        sqlx::query("DELETE FROM resource_samples WHERE seq IN (SELECT seq FROM resource_samples WHERE sampled_at<? ORDER BY sampled_at LIMIT 4096)")
            .bind(at.saturating_sub(RAW_RETENTION_MS)).execute(&mut *transaction).await?;
        sqlx::query("DELETE FROM resource_rollups WHERE seq IN (SELECT seq FROM resource_rollups WHERE hour<? ORDER BY hour LIMIT 1024)")
            .bind(at.saturating_sub(HOURLY_RETENTION_MS)).execute(&mut *transaction).await?;
        transaction.commit().await?;
        Ok(())
    }

    async fn sample_resources_after(&self, at: i64, after: i64) -> Result<i64> {
        let rows = sqlx::query("SELECT i.id,i.position,i.project_path,d.canonical_key,p.session_id FROM instance_processes p JOIN instances i ON i.id=p.instance_id JOIN instance_details d ON d.instance_id=i.id WHERE i.position>? AND d.forgotten=0 AND p.ended_at IS NULL AND p.process IS NOT NULL AND i.observed_state='running' AND p.owner_generation=? AND NOT EXISTS(SELECT 1 FROM resource_samples s WHERE s.session_id=p.session_id AND s.slot=?) ORDER BY i.position LIMIT 4")
            .bind(after).bind(&self.inner.owner_generation).bind(at.div_euclid(SAMPLE_INTERVAL_MS))
            .fetch_all(self.pool()).await?;
        let mut cursor = 0;
        for row in rows {
            cursor = row.try_get("position")?;
            if self.inner.stopping.load(Ordering::Acquire) {
                break;
            }
            if let Err(error) = self.capture_resource_sample(row).await {
                tracing::warn!(code = error.code, "Could not record one resource sample");
            }
        }
        Ok(cursor)
    }

    async fn capture_resource_sample(&self, row: SqliteRow) -> Result<()> {
        let id: String = row.try_get("id")?;
        let session_id: String = row.try_get("session_id")?;
        let Ok(stats) = self.read_instance_metrics(&id).await else {
            return Ok(());
        };
        if stats["sessionId"].as_str() != Some(session_id.as_str()) {
            return Ok(());
        }
        let process_count = stats["processes"]
            .as_array()
            .ok_or_else(CoreError::internal)?
            .len();
        if process_count == 0 {
            return Ok(());
        }
        let mut sample = Sample {
            session_id,
            timestamp: stats["sampleAt"].as_i64().ok_or_else(CoreError::internal)?,
            process_count,
            resident_bytes: stats["residentBytes"].as_i64(),
            cpu_time_ms: stats["cpuTimeMs"].as_i64(),
            cpu_cores: None,
            process_uptime_ms: stats["uptimeMs"].as_i64().ok_or_else(CoreError::internal)?,
            complete: stats["complete"] == true,
            limitations: serde_json::from_value(stats["limitations"].clone())?,
            bridge_state: "unavailable",
            bridge_sample_at: None,
            node: None,
            accounts: None,
            plugins: None,
            ready: None,
            project_available_bytes: None,
            redis_memory_bytes: None,
        };
        if let Some(status) = self
            .inner
            .bridge
            .as_ref()
            .and_then(|bridge| bridge.status(&id))
        {
            sample.observe_bridge(status);
        }
        if let Ok(Ok(status)) = timeout(
            Duration::from_millis(400),
            self.read_instance_redis(&id, "status", Value::Null),
        )
        .await
        {
            sample.redis_memory_bytes = status["info"]["memory"]["usedBytes"].as_u64();
        }
        sample.project_available_bytes = blocking(move || {
            Ok(open_registered(&row).ok().and_then(|root| {
                tsukimi_runtime::inspect_host_read_only(root.path()).available_bytes
            }))
        })
        .await?;
        let _guard = self.inner.writer.lock().await;
        if self.inner.stopping.load(Ordering::Acquire) {
            return Ok(());
        }
        let mut transaction = self.pool().begin().await?;
        let matching: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM instance_processes p JOIN instances i ON i.id=p.instance_id WHERE p.session_id=? AND p.instance_id=? AND p.owner_generation=? AND p.ended_at IS NULL AND i.observed_state='running')")
            .bind(&sample.session_id).bind(&id).bind(&self.inner.owner_generation).fetch_one(&mut *transaction).await?;
        if matching {
            persist_sample(&mut transaction, &id, sample).await?;
            transaction.commit().await?;
        }
        Ok(())
    }

    pub(crate) async fn read_resource_history(&self, id: &str, query: &str) -> Result<Value> {
        let mut connection = self.pool().acquire().await?;
        detail(&mut connection, id).await?;
        let (resolution, after, limit) = history_query(query)?;
        let at = now();
        let mut result = if resolution == "raw" {
            let rows = sqlx::query("SELECT seq,payload FROM resource_samples WHERE instance_id=? AND seq>? AND sampled_at>=? ORDER BY seq LIMIT ?")
                .bind(id).bind(after).bind(at.saturating_sub(RAW_RETENTION_MS)).bind(limit + 1)
                .fetch_all(&mut *connection).await?;
            page(rows, after, limit, "seq", |row| {
                let mut result: Value = serde_json::from_str(row.try_get("payload")?)?;
                result["seq"] = row.try_get::<i64, _>("seq")?.into();
                Ok(result)
            })?
        } else {
            let rows = sqlx::query("SELECT seq,hour,samples,complete_samples,resident_samples,resident_sum/NULLIF(resident_samples,0) AS resident_average,resident_max,cpu_samples,cpu_sum/NULLIF(cpu_samples,0) AS cpu_average,cpu_max FROM resource_rollups WHERE instance_id=? AND seq>? AND hour>=? AND hour<? ORDER BY seq LIMIT ?")
                .bind(id).bind(after).bind(at.saturating_sub(HOURLY_RETENTION_MS))
                .bind(at.div_euclid(HOUR_MS) * HOUR_MS).bind(limit + 1).fetch_all(&mut *connection).await?;
            page(rows, after, limit, "seq", hourly_json)?
        };
        result["resolution"] = resolution.into();
        result["sampleIntervalSeconds"] = (SAMPLE_INTERVAL_MS / 1000).into();
        result["rawRetentionSeconds"] = (RAW_RETENTION_MS / 1000).into();
        result["hourlyRetentionSeconds"] = (HOURLY_RETENTION_MS / 1000).into();
        Ok(result)
    }

    pub(crate) async fn read_run_history(&self, id: &str, query: &str) -> Result<Value> {
        let mut connection = self.pool().acquire().await?;
        detail(&mut connection, id).await?;
        let (after, limit) = page_query(query)?;
        let rows = sqlx::query("SELECT e.seq,e.timestamp,e.event_type,e.task_id,e.data,t.kind FROM events e LEFT JOIN tasks t ON e.task_id=t.id WHERE e.instance_id=? AND e.seq>? AND e.event_type IN ('instance.started','instance.stopped','instance.exited','instance.startFailed','instance.ownerInterrupted') ORDER BY e.seq LIMIT ?")
            .bind(id).bind(after).bind(limit + 1).fetch_all(&mut *connection).await?;
        page(rows, after, limit, "seq", run_json)
    }
}

async fn persist_sample(
    connection: &mut SqliteConnection,
    id: &str,
    mut sample: Sample,
) -> Result<()> {
    let previous: Option<String> = sqlx::query_scalar(
        "SELECT payload FROM resource_samples WHERE session_id=? ORDER BY seq DESC LIMIT 1",
    )
    .bind(&sample.session_id)
    .fetch_optional(&mut *connection)
    .await?;
    if let Some(previous) = previous {
        sample.derive_cpu_rate(&serde_json::from_str(&previous)?);
    }
    let inserted = sqlx::query("INSERT INTO resource_samples(instance_id,session_id,slot,sampled_at,payload) VALUES (?,?,?,?,?) ON CONFLICT(session_id,slot) DO NOTHING")
        .bind(id).bind(&sample.session_id).bind(sample.timestamp.div_euclid(SAMPLE_INTERVAL_MS)).bind(sample.timestamp)
        .bind(serde_json::to_string(&sample)?).execute(&mut *connection).await?.rows_affected();
    if inserted == 0 {
        return Ok(());
    }
    sqlx::query("INSERT INTO resource_rollups(instance_id,hour,samples,complete_samples,resident_samples,resident_sum,resident_max,cpu_samples,cpu_sum,cpu_max) VALUES (?,?,1,?,?,?,?,?,?,?) ON CONFLICT(instance_id,hour) DO UPDATE SET samples=samples+1,complete_samples=complete_samples+excluded.complete_samples,resident_samples=resident_samples+excluded.resident_samples,resident_sum=resident_sum+excluded.resident_sum,resident_max=CASE WHEN resident_max IS NULL THEN excluded.resident_max WHEN excluded.resident_max IS NULL THEN resident_max ELSE MAX(resident_max,excluded.resident_max) END,cpu_samples=cpu_samples+excluded.cpu_samples,cpu_sum=cpu_sum+excluded.cpu_sum,cpu_max=CASE WHEN cpu_max IS NULL THEN excluded.cpu_max WHEN excluded.cpu_max IS NULL THEN cpu_max ELSE MAX(cpu_max,excluded.cpu_max) END")
        .bind(id).bind(sample.timestamp.div_euclid(HOUR_MS) * HOUR_MS).bind(sample.complete)
        .bind(sample.resident_bytes.is_some()).bind(sample.resident_bytes.unwrap_or(0) as f64).bind(sample.resident_bytes)
        .bind(sample.cpu_cores.is_some()).bind(sample.cpu_cores.unwrap_or(0.0)).bind(sample.cpu_cores)
        .execute(&mut *connection).await?;
    Ok(())
}

fn hourly_json(row: &SqliteRow) -> Result<Value> {
    let hour: i64 = row.try_get("hour")?;
    Ok(json!({
        "seq":row.try_get::<i64,_>("seq")?,"startAt":hour,"endAt":hour + HOUR_MS,
        "samples":row.try_get::<i64,_>("samples")?,"completeSamples":row.try_get::<i64,_>("complete_samples")?,
        "residentSamples":row.try_get::<i64,_>("resident_samples")?,"residentBytesAverage":row.try_get::<Option<f64>,_>("resident_average")?,
        "residentBytesMax":row.try_get::<Option<i64>,_>("resident_max")?,"cpuSamples":row.try_get::<i64,_>("cpu_samples")?,
        "cpuCoresAverage":row.try_get::<Option<f64>,_>("cpu_average")?,"cpuCoresMax":row.try_get::<Option<f64>,_>("cpu_max")?,
    }))
}

fn history_query(query: &str) -> Result<(&str, i64, i64)> {
    let mut resolution = None;
    let mut pagination = Vec::new();
    for component in query.split('&') {
        if let Some(value) = component.strip_prefix("resolution=") {
            if resolution.is_some() || !matches!(value, "raw" | "hourly") {
                return Err(CoreError::invalid(
                    "Resource resolution must be raw or hourly",
                ));
            }
            resolution = Some(value);
        } else {
            pagination.push(component);
        }
    }
    let (after, limit) = page_query(&pagination.join("&"))?;
    Ok((resolution.unwrap_or("raw"), after, limit))
}

fn run_json(row: &SqliteRow) -> Result<Value> {
    let data: Value = serde_json::from_str(row.try_get("data")?)?;
    let event: &str = row.try_get("event_type")?;
    let task_kind: Option<&str> = row.try_get("kind")?;
    let reason = data["reason"].as_str();
    let classification = match (event, reason, task_kind) {
        ("instance.started", Some("framework_restart_intent"), Some("instance.autoStart")) => {
            "started"
        }
        ("instance.started", _, Some("instance.autoStart")) => "automatic_recovery",
        ("instance.started", _, Some("instance.scheduledRestart")) => "scheduled_restart_started",
        ("instance.started", _, Some("instance.restart")) => "manual_restart_started",
        ("instance.started", _, _) => "started",
        ("instance.startFailed", Some("tree_cleanup_unconfirmed"), _) => "unknown_cleanup",
        ("instance.startFailed", _, _) => "start_failed",
        ("instance.ownerInterrupted", _, _) => "unknown_exit",
        (_, Some("tree_cleanup_unconfirmed"), _) => "unknown_cleanup",
        (_, Some("restart" | "restart_forced"), Some("instance.scheduledRestart")) => {
            "scheduled_restart_stop"
        }
        (_, Some("restart" | "restart_forced"), _) => "manual_restart_stop",
        (_, Some("framework_restart_intent"), _) => "framework_restart_intent",
        (_, Some("framework_shutdown_intent"), _) => "framework_shutdown_intent",
        (_, Some("manual_stop" | "manual_stop_forced"), _) => "manual_stop",
        (_, Some("owner_stopped" | "owner_stopped_forced"), _) => "owner_stop",
        (_, Some("database_exited" | "crash_loop"), _) => "abnormal_exit",
        ("instance.exited", Some("unknown_exit"), _)
            if data["exitCode"].as_i64().is_some_and(|code| code != 0) =>
        {
            "abnormal_exit"
        }
        _ => "unknown_exit",
    };
    Ok(json!({
        "seq":row.try_get::<i64,_>("seq")?,"timestamp":row.try_get::<i64,_>("timestamp")?,"type":event,"classification":classification,
        "taskId":row.try_get::<Option<&str>,_>("task_id")?,"sessionId":data["sessionId"].as_str(),
        "reason":reason,"exitCode":data["exitCode"].as_i64(),"restartAt":data["restartAt"].as_i64(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{identifier, schedules::tests::instance_fixture};

    fn sample(
        session: &str,
        timestamp: i64,
        resident_bytes: i64,
        cpu_time_ms: i64,
        uptime_ms: i64,
    ) -> Sample {
        Sample {
            session_id: session.to_owned(),
            timestamp,
            process_count: 1,
            resident_bytes: Some(resident_bytes),
            cpu_time_ms: Some(cpu_time_ms),
            cpu_cores: None,
            process_uptime_ms: uptime_ms,
            complete: true,
            limitations: Vec::new(),
            bridge_state: "unavailable",
            bridge_sample_at: None,
            node: None,
            accounts: None,
            plugins: None,
            ready: None,
            project_available_bytes: None,
            redis_memory_bytes: None,
        }
    }

    #[tokio::test]
    async fn persisted_slots_are_unique_and_hourly_aggregates_exclude_missing_cpu() {
        let directory = tempfile::tempdir().unwrap();
        let engine = Engine::open(directory.path()).await.unwrap();
        let instance = identifier();
        instance_fixture(&engine, &instance).await;
        let session = identifier();
        let timestamp = (now().div_euclid(HOUR_MS) - 2) * HOUR_MS;
        {
            let _guard = engine.inner.writer.lock().await;
            let mut transaction = engine.pool().begin().await.unwrap();
            sqlx::query("INSERT INTO instance_processes(session_id,instance_id,generation,runtime_ids,started_at,ended_at,reason,owner_generation) VALUES (?,?,1,'[]',?,?,'manual_stop',?)")
                .bind(&session).bind(&instance).bind(timestamp).bind(now()).bind(&engine.inner.owner_generation).execute(&mut *transaction).await.unwrap();
            persist_sample(
                &mut transaction,
                &instance,
                sample(&session, timestamp, 8_000_000, 1_000, 10_000),
            )
            .await
            .unwrap();
            persist_sample(
                &mut transaction,
                &instance,
                sample(&session, timestamp + 10, 1_000_000, 0, 0),
            )
            .await
            .unwrap();
            persist_sample(
                &mut transaction,
                &instance,
                sample(
                    &session,
                    timestamp + SAMPLE_INTERVAL_MS,
                    12_000_000,
                    16_000,
                    40_000,
                ),
            )
            .await
            .unwrap();
            let mut partial = sample(
                &session,
                timestamp + 2 * SAMPLE_INTERVAL_MS,
                16_000_000,
                25_000,
                70_000,
            );
            partial.complete = false;
            persist_sample(&mut transaction, &instance, partial)
                .await
                .unwrap();
            transaction.commit().await.unwrap();
        }
        let page = engine
            .read_resource_history(&instance, "resolution=raw&limit=2")
            .await
            .unwrap();
        let items = page["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(page["hasMore"], true);
        assert!(items[0]["cpuCores"].is_null());
        assert_eq!(items[1]["cpuCores"], 0.5);
        assert!(items[1]["node"].is_null());
        let last = engine
            .read_resource_history(&instance, &format!("after={}", page["cursor"]))
            .await
            .unwrap();
        assert_eq!(last["items"].as_array().unwrap().len(), 1);
        assert_eq!(last["items"][0]["complete"], false);
        assert!(last["items"][0]["cpuCores"].is_null());
        let hourly = engine
            .read_resource_history(&instance, "resolution=hourly")
            .await
            .unwrap();
        assert_eq!(hourly["items"][0]["samples"], 3);
        assert_eq!(hourly["items"][0]["completeSamples"], 2);
        assert_eq!(hourly["items"][0]["cpuSamples"], 1);
        assert_eq!(hourly["items"][0]["residentBytesAverage"], 12_000_000.0);
        assert_eq!(hourly["items"][0]["residentBytesMax"], 16_000_000);
        assert_eq!(hourly["items"][0]["cpuCoresAverage"], 0.5);
        engine
            .prune_resource_history(timestamp + RAW_RETENTION_MS + HOUR_MS)
            .await
            .unwrap();
        assert!(
            engine.read_resource_history(&instance, "").await.unwrap()["items"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            engine
                .read_resource_history(&instance, "resolution=hourly")
                .await
                .unwrap(),
            hourly
        );
        engine.shutdown().await.unwrap();
    }

    #[test]
    fn stale_bridge_never_projects_a_cached_ready_or_node_metric() {
        let mut sample = sample("prior-session", now(), 1, 1, 1);
        let snapshot = crate::bridge::RuntimeSnapshot {
            ready: Some(true),
            plugins: Vec::new(),
            redis: crate::bridge::ConnectionState::Connected,
            metrics: Some(RuntimeMetrics {
                uptime_seconds: 3.0,
                rss_bytes: 4,
                heap_used_bytes: 5,
                heap_total_bytes: 6,
                cpu_user_micros: 7,
                cpu_system_micros: 8,
                event_loop_delay_ms: None,
            }),
            accounts: Vec::new(),
        };
        let mut status = BridgeStatus {
            state: BridgeState::Ready,
            session_id: "other-session".into(),
            runtime_id: None,
            connected_at: None,
            last_seen_at: Some(sample.timestamp),
            last_snapshot_at: Some(sample.timestamp),
            seq: Some(1),
            revision: 1,
            fresh: true,
            reason: None,
            capabilities: vec!["accounts.observe".into()],
            snapshot: Some(snapshot),
            accounts_observed_since: Vec::new(),
        };
        sample.observe_bridge(status.clone());
        assert_eq!(sample.bridge_state, "unavailable");
        assert!(sample.bridge_sample_at.is_none());
        status.session_id = sample.session_id.clone();
        status.state = BridgeState::Stale;
        status.fresh = false;
        sample.observe_bridge(status);
        assert_eq!(sample.bridge_state, "stale");
        assert!(sample.bridge_sample_at.is_some());
        assert!(
            sample.node.is_none()
                && sample.ready.is_none()
                && sample.accounts.is_none()
                && sample.plugins.is_none()
        );
    }
}
