use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{Row, Sqlite, SqliteConnection, Transaction, sqlite::SqliteRow};
use tokio::time::{Instant, sleep};
use tsukimi_runtime::CancellationToken;

use crate::{
    CoreError, Engine, Result, identifier,
    instances::{authorize_local, detail, ensure_work_active, input, require_confirmation},
    model::page_query,
    now,
    reads::valid_id,
    record,
    sqlite_data::{authorize_sensitive, require_platform, validate_database_path},
    tasks::Work,
    writes::create_work,
};

const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;
const GRACE_MS: i64 = 90_000;
const RUN_RETENTION_MS: i64 = 30 * DAY_MS;
const ACTION_RESTART: &str = "instance.scheduledRestart";
const ACTION_BACKUP: &str = "instance.scheduledSqliteBackup";

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Recurrence {
    Interval {
        interval_seconds: u32,
    },
    Daily {
        hour: u8,
        minute: u8,
        utc_offset_minutes: i16,
    },
}

impl Recurrence {
    fn validate(self) -> Result<()> {
        match self {
            Self::Interval { interval_seconds } if (300..=604_800).contains(&interval_seconds) => {
                Ok(())
            }
            Self::Daily {
                hour,
                minute,
                utc_offset_minutes,
            } if hour < 24 && minute < 60 && (-840..=840).contains(&utc_offset_minutes) => Ok(()),
            _ => Err(CoreError::invalid(
                "Schedule recurrence exceeds the supported time bounds",
            )),
        }
    }

    fn period(self) -> i64 {
        match self {
            Self::Interval { interval_seconds } => i64::from(interval_seconds) * 1000,
            Self::Daily { .. } => DAY_MS,
        }
    }

    fn next_after(self, timestamp: i64) -> i64 {
        match self {
            Self::Interval { .. } => timestamp.saturating_add(self.period()),
            Self::Daily {
                hour,
                minute,
                utc_offset_minutes,
            } => {
                let phase = ((i64::from(hour) * 60 + i64::from(minute)
                    - i64::from(utc_offset_minutes))
                    * MINUTE_MS)
                    .rem_euclid(DAY_MS);
                let elapsed = (timestamp.rem_euclid(DAY_MS) - phase).rem_euclid(DAY_MS);
                timestamp.saturating_add(DAY_MS - elapsed)
            }
        }
    }

    fn coalesce(self, due_at: i64, timestamp: i64) -> Result<(i64, i64, i64)> {
        let period = self.period();
        let elapsed = timestamp
            .checked_sub(due_at)
            .ok_or_else(CoreError::internal)?;
        if period <= 0 || elapsed < 0 {
            return Err(CoreError::internal());
        }
        let latest = timestamp - elapsed % period;
        Ok((latest, latest.saturating_add(period), elapsed / period))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ScheduleInput {
    confirmed: bool,
    revision: Option<i64>,
    action: String,
    sqlite_path: Option<String>,
    #[serde(default)]
    confirmed_sensitive: bool,
    recurrence: Recurrence,
    missed_policy: MissedPolicy,
    enabled: bool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MissedPolicy {
    Skip,
    RunOnce,
}

impl MissedPolicy {
    fn as_str(self) -> &'static str {
        match self {
            Self::Skip => "skip",
            Self::RunOnce => "run_once",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ScheduledRestart {
    instance_id: String,
    schedule_id: String,
    revision: i64,
    session_id: String,
    intent_generation: i64,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ScheduledBackup {
    instance_id: String,
    schedule_id: String,
    revision: i64,
    sqlite_path: String,
}

impl Engine {
    pub(crate) fn start_schedules(&self) {
        let weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            let mut prune_at = Instant::now();
            loop {
                sleep(Duration::from_secs(1)).await;
                let Some(inner) = weak.upgrade() else { break };
                let engine = Engine { inner };
                if engine.inner.stopping.load(Ordering::Acquire) {
                    break;
                }
                let at = now();
                let prune = Instant::now() >= prune_at;
                let result = if prune {
                    let result = engine.prune_schedule_runs(at).await;
                    prune_at = Instant::now() + Duration::from_secs(60);
                    result
                } else {
                    Ok(())
                };
                if let Err(error) = result {
                    tracing::warn!(code = error.code, "Schedule retention could not run");
                }
                if let Err(error) = engine.poll_schedules_at(at).await {
                    tracing::warn!(code = error.code, "Owner could not process due schedules");
                }
            }
        });
    }

    async fn prune_schedule_runs(&self, at: i64) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        if self.inner.stopping.load(Ordering::Acquire) {
            return Ok(());
        }
        sqlx::query("DELETE FROM schedule_runs WHERE seq IN (SELECT r.seq FROM schedule_runs r LEFT JOIN tasks t ON t.id=r.task_id WHERE r.observed_at<? AND (t.id IS NULL OR t.state IN ('succeeded','failed','cancelled','interrupted')) ORDER BY r.observed_at LIMIT 512)")
            .bind(at.saturating_sub(RUN_RETENTION_MS))
            .execute(self.pool())
            .await?;
        Ok(())
    }

    async fn poll_schedules_at(&self, at: i64) -> Result<()> {
        let due: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM schedules WHERE enabled=1 AND next_run_at<=?)",
        )
        .bind(at)
        .fetch_one(self.pool())
        .await?;
        if !due {
            return Ok(());
        }
        let _guard = self.inner.writer.lock().await;
        if self.inner.stopping.load(Ordering::Acquire) {
            return Ok(());
        }
        let mut transaction = self.pool().begin().await?;
        let rows = sqlx::query("SELECT id,instance_id,action,sqlite_path,revision,recurrence,missed_policy,next_run_at FROM schedules WHERE enabled=1 AND next_run_at<=? ORDER BY next_run_at,position LIMIT 8")
            .bind(at).fetch_all(&mut *transaction).await?;
        for row in rows {
            let schedule_id: String = row.try_get("id")?;
            let instance_id: String = row.try_get("instance_id")?;
            let revision: i64 = row.try_get("revision")?;
            let recurrence: Recurrence = serde_json::from_str(row.try_get("recurrence")?)?;
            recurrence.validate()?;
            let (scheduled_for, next, missed) =
                recurrence.coalesce(row.try_get("next_run_at")?, at)?;
            sqlx::query("UPDATE schedules SET next_run_at=? WHERE id=?")
                .bind(next)
                .bind(&schedule_id)
                .execute(&mut *transaction)
                .await?;
            let duplicate: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM schedule_runs WHERE schedule_id=? AND scheduled_for=?)")
                .bind(&schedule_id).bind(scheduled_for).fetch_one(&mut *transaction).await?;
            if duplicate {
                continue;
            }
            let policy: &str = row.try_get("missed_policy")?;
            let (task, skip_reason) = if policy == "skip" && at - scheduled_for > GRACE_MS {
                (None, Some("missed_window"))
            } else if policy == "run_once" && at - scheduled_for > DAY_MS {
                (None, Some("catch_up_expired"))
            } else {
                self.queue_scheduled_action(
                    &mut transaction,
                    &instance_id,
                    &schedule_id,
                    revision,
                    &row,
                )
                .await?
            };
            sqlx::query("INSERT INTO schedule_runs(id,schedule_id,revision,scheduled_for,observed_at,missed_occurrences,task_id,skip_reason) VALUES (?,?,?,?,?,?,?,?)")
                .bind(identifier()).bind(&schedule_id).bind(revision).bind(scheduled_for).bind(at).bind(missed).bind(task).bind(skip_reason)
                .execute(&mut *transaction).await?;
        }
        transaction.commit().await?;
        self.inner.wake.notify_one();
        Ok(())
    }

    async fn queue_scheduled_action(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        instance_id: &str,
        schedule_id: &str,
        revision: i64,
        row: &SqliteRow,
    ) -> Result<(Option<String>, Option<&'static str>)> {
        let resource = format!("instance:{instance_id}");
        let occupied: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM tasks WHERE resource=? AND state IN ('pending','running','paused','cancel_requested')) OR EXISTS(SELECT 1 FROM task_locks WHERE resource=?)")
            .bind(&resource).bind(&resource).fetch_one(&mut **transaction).await?;
        if occupied {
            return Ok((None, Some("instance_busy")));
        }
        let registered: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM instance_details WHERE instance_id=? AND forgotten=0)",
        )
        .bind(instance_id)
        .fetch_one(&mut **transaction)
        .await?;
        if !registered {
            sqlx::query("UPDATE schedules SET enabled=0,next_run_at=NULL,revision=revision+1,updated_at=? WHERE id=?")
                .bind(now()).bind(schedule_id).execute(&mut **transaction).await?;
            return Ok((None, Some("instance_forgotten")));
        }
        let (kind, spec) = match row.try_get::<&str, _>("action")? {
            "restart" => {
                let Some(target) =
                    current_target(transaction, instance_id, &self.inner.owner_generation).await?
                else {
                    return Ok((None, Some("instance_not_owned_running")));
                };
                (
                    ACTION_RESTART,
                    serde_json::to_value(ScheduledRestart {
                        instance_id: instance_id.to_owned(),
                        schedule_id: schedule_id.to_owned(),
                        revision,
                        session_id: target.try_get("session_id")?,
                        intent_generation: target.try_get("operation_generation")?,
                    })?,
                )
            }
            "sqlite_backup" => {
                if require_platform().is_err() {
                    return Ok((None, Some("platform_unsupported")));
                }
                (
                    ACTION_BACKUP,
                    serde_json::to_value(ScheduledBackup {
                        instance_id: instance_id.to_owned(),
                        schedule_id: schedule_id.to_owned(),
                        revision,
                        sqlite_path: row.try_get("sqlite_path")?,
                    })?,
                )
            }
            _ => return Err(CoreError::internal()),
        };
        match create_work(transaction, kind, &resource, &spec, "local", 1, None).await {
            Ok(task) => Ok((Some(task), None)),
            Err(error) if error.code == "TASK_QUEUE_FULL" => Ok((None, Some("task_queue_full"))),
            Err(error) => Err(error),
        }
    }

    pub(crate) async fn execute_scheduled_restart(
        &self,
        work: &Work,
        cancellation: CancellationToken,
    ) -> Result<Value> {
        let scheduled: ScheduledRestart = input(work.spec.clone())?;
        {
            let _guard = self.inner.writer.lock().await;
            self.ensure_accepting()?;
            let mut transaction = self.pool().begin().await?;
            let target = current_target(
                &mut transaction,
                &scheduled.instance_id,
                &self.inner.owner_generation,
            )
            .await?;
            let same_session = target.as_ref().is_some_and(|target| {
                target.get::<&str, _>("session_id") == scheduled.session_id
                    && target.get::<i64, _>("operation_generation") == scheduled.intent_generation
            });
            if !same_session {
                return Err(scheduled_target_changed());
            }
            ensure_dispatch(
                &mut transaction,
                work,
                &scheduled.instance_id,
                &scheduled.schedule_id,
                scheduled.revision,
            )
            .await?;
            transaction.commit().await?;
        }
        let restart = Work {
            id: work.id.clone(),
            kind: "instance.restart".into(),
            actor: work.actor.clone(),
            spec: json!({"instanceId":scheduled.instance_id,"intentGeneration":scheduled.intent_generation,"expectedSessionId":scheduled.session_id}),
        };
        self.execute_lifecycle(&restart, cancellation).await
    }

    pub(crate) async fn execute_scheduled_backup(
        &self,
        work: &Work,
        cancellation: CancellationToken,
    ) -> Result<Value> {
        let scheduled: ScheduledBackup = input(work.spec.clone())?;
        {
            let _guard = self.inner.writer.lock().await;
            self.ensure_accepting()?;
            let mut transaction = self.pool().begin().await?;
            ensure_dispatch(
                &mut transaction,
                work,
                &scheduled.instance_id,
                &scheduled.schedule_id,
                scheduled.revision,
            )
            .await?;
            detail(&mut transaction, &scheduled.instance_id).await?;
            transaction.commit().await?;
        }
        let backup = Work {
            id: work.id.clone(),
            kind: "instance.sqliteBackup".into(),
            actor: work.actor.clone(),
            spec: json!({"instanceId":scheduled.instance_id,"request":{"path":scheduled.sqlite_path,"confirmed":true,"confirmedSensitive":true}}),
        };
        self.execute_sqlite_backup(&backup, cancellation).await
    }

    pub(crate) async fn read_schedules(&self, id: &str, query: &str) -> Result<Value> {
        let mut connection = self.pool().acquire().await?;
        detail(&mut connection, id).await?;
        let (after, limit) = page_query(query)?;
        let rows = sqlx::query(
            "SELECT * FROM schedules WHERE instance_id=? AND position>? ORDER BY position LIMIT ?",
        )
        .bind(id)
        .bind(after)
        .bind(limit + 1)
        .fetch_all(&mut *connection)
        .await?;
        page(rows, after, limit, "position", schedule_json)
    }

    pub(crate) async fn read_schedule_runs(
        &self,
        id: &str,
        schedule_id: &str,
        query: &str,
    ) -> Result<Value> {
        let mut connection = self.pool().acquire().await?;
        detail(&mut connection, id).await?;
        schedule_row(&mut connection, id, schedule_id).await?;
        let (after, limit) = page_query(query)?;
        let rows = sqlx::query("SELECT r.*,t.state,t.updated_at,json_extract(t.error,'$.code') AS error_code FROM schedule_runs r LEFT JOIN tasks t ON r.task_id=t.id WHERE r.schedule_id=? AND r.seq>? AND r.observed_at>=? ORDER BY r.seq LIMIT ?")
            .bind(schedule_id).bind(after).bind(now().saturating_sub(RUN_RETENTION_MS)).bind(limit + 1)
            .fetch_all(&mut *connection).await?;
        page(rows, after, limit, "seq", |row| {
            let state: Option<&str> = row.try_get("state")?;
            let final_state = matches!(
                state,
                Some("succeeded" | "failed" | "cancelled" | "interrupted")
            );
            Ok(json!({
                "seq":row.try_get::<i64,_>("seq")?,"id":row.try_get::<&str,_>("id")?,
                "scheduleId":schedule_id,"revision":row.try_get::<i64,_>("revision")?,
                "scheduledFor":row.try_get::<i64,_>("scheduled_for")?,"observedAt":row.try_get::<i64,_>("observed_at")?,
                "missedOccurrences":row.try_get::<i64,_>("missed_occurrences")?,"state":state.unwrap_or("skipped"),
                "taskId":row.try_get::<Option<&str>,_>("task_id")?,"skipReason":row.try_get::<Option<&str>,_>("skip_reason")?,
                "errorCode":row.try_get::<Option<&str>,_>("error_code")?,"dispatchedAt":row.try_get::<Option<i64>,_>("dispatched_at")?,
                "finishedAt":if final_state { row.try_get::<Option<i64>,_>("updated_at")? } else { None },
            }))
        })
    }

    pub(crate) async fn mutate_schedule(
        &self,
        transaction: &mut Transaction<'_, Sqlite>,
        id: &str,
        schedule_id: Option<&str>,
        body: Value,
        actor: &str,
    ) -> Result<Value> {
        authorize_local(actor)?;
        detail(transaction, id).await?;
        let request: ScheduleInput = input(body)?;
        require_confirmation(request.confirmed)?;
        request.recurrence.validate()?;
        match request.action.as_str() {
            "restart" if request.sqlite_path.is_none() && !request.confirmed_sensitive => {}
            "restart" => {
                return Err(CoreError::invalid(
                    "Restart does not accept a database path or sensitive-data approval",
                ));
            }
            "sqlite_backup" => {
                require_platform()?;
                authorize_sensitive(request.confirmed_sensitive)?;
                validate_database_path(request.sqlite_path.as_deref().ok_or_else(|| {
                    CoreError::invalid("SQLite backup requires a scoped sqlitePath")
                })?)?;
            }
            _ => {
                return Err(CoreError::new(
                    "SCHEDULE_ACTION_UNSUPPORTED",
                    "Only owned restart and authorized SQLite backup schedules are available",
                    422,
                ));
            }
        }
        let timestamp = now();
        let next = request
            .enabled
            .then(|| request.recurrence.next_after(timestamp));
        let recurrence = serde_json::to_string(&request.recurrence)?;
        let (target, revision) = if let Some(schedule_id) = schedule_id {
            let row = schedule_row(transaction, id, schedule_id).await?;
            let existing: i64 = row.try_get("revision")?;
            if request.revision != Some(existing) {
                return Err(CoreError::conflict(
                    "REVISION_CONFLICT",
                    "Reload the schedule before changing it",
                ));
            }
            let revision = existing.checked_add(1).ok_or_else(CoreError::internal)?;
            sqlx::query("UPDATE schedules SET action=?,sqlite_path=?,recurrence=?,missed_policy=?,enabled=?,revision=?,next_run_at=?,updated_at=? WHERE id=?")
                .bind(&request.action).bind(&request.sqlite_path).bind(recurrence).bind(request.missed_policy.as_str()).bind(request.enabled).bind(revision).bind(next).bind(timestamp).bind(schedule_id)
                .execute(&mut **transaction).await?;
            (schedule_id.to_owned(), revision)
        } else {
            if request.revision.is_some() {
                return Err(CoreError::invalid(
                    "A new schedule does not accept a revision",
                ));
            }
            let full: bool = sqlx::query_scalar("SELECT (SELECT COUNT(*) FROM schedules WHERE instance_id=?)>=32 OR (SELECT COUNT(*) FROM schedules)>=256")
                .bind(id).fetch_one(&mut **transaction).await?;
            if full {
                return Err(CoreError::new(
                    "SCHEDULE_LIMIT",
                    "The configured schedule limit is reached; edit an existing schedule",
                    409,
                ));
            }
            let schedule_id = identifier();
            sqlx::query("INSERT INTO schedules(id,instance_id,action,sqlite_path,recurrence,missed_policy,enabled,revision,next_run_at,created_at,updated_at) VALUES (?,?,?,?,?,?,?,1,?,?,?)")
                .bind(&schedule_id).bind(id).bind(request.action).bind(request.sqlite_path).bind(recurrence).bind(request.missed_policy.as_str()).bind(request.enabled).bind(next).bind(timestamp).bind(timestamp)
                .execute(&mut **transaction).await?;
            (schedule_id, 1)
        };
        record(
            transaction,
            actor,
            "instance.scheduleConfigured",
            Some(id),
            None,
            json!({"scheduleId":target,"revision":revision,"enabled":request.enabled}),
        )
        .await?;
        schedule_json(&schedule_row(transaction, id, &target).await?)
    }
}

pub(crate) fn scheduled_target_changed() -> CoreError {
    CoreError::conflict(
        "SCHEDULE_INSTANCE_CHANGED",
        "The originally scheduled owned session is no longer running",
    )
}

async fn ensure_dispatch(
    connection: &mut SqliteConnection,
    work: &Work,
    instance: &str,
    schedule: &str,
    revision: i64,
) -> Result<()> {
    ensure_work_active(connection, &work.id).await?;
    let affected = sqlx::query("UPDATE schedule_runs SET dispatched_at=? WHERE task_id=? AND dispatched_at IS NULL AND EXISTS(SELECT 1 FROM schedules s WHERE s.id=schedule_runs.schedule_id AND s.id=? AND s.instance_id=? AND s.revision=? AND s.enabled=1 AND s.revision=schedule_runs.revision)")
        .bind(now()).bind(&work.id).bind(schedule).bind(instance).bind(revision).execute(connection).await?.rows_affected();
    if affected != 1 {
        return Err(CoreError::conflict(
            "SCHEDULE_CHANGED",
            "The schedule was disabled, edited, or has no dispatch receipt",
        ));
    }
    Ok(())
}

async fn current_target(
    connection: &mut SqliteConnection,
    id: &str,
    owner: &str,
) -> Result<Option<SqliteRow>> {
    Ok(sqlx::query("SELECT p.session_id,d.operation_generation FROM instance_details d JOIN instances i ON i.id=d.instance_id JOIN instance_processes p ON p.instance_id=i.id AND p.ended_at IS NULL WHERE i.id=? AND d.forgotten=0 AND i.desired_state='running' AND i.observed_state='running' AND p.owner_generation=? AND p.process IS NOT NULL AND p.generation=d.operation_generation")
        .bind(id).bind(owner).fetch_optional(connection).await?)
}

async fn schedule_row(
    connection: &mut SqliteConnection,
    instance: &str,
    schedule: &str,
) -> Result<SqliteRow> {
    if !valid_id(schedule) {
        return Err(CoreError::not_found());
    }
    sqlx::query("SELECT * FROM schedules WHERE instance_id=? AND id=?")
        .bind(instance)
        .bind(schedule)
        .fetch_optional(connection)
        .await?
        .ok_or_else(CoreError::not_found)
}

fn schedule_json(row: &SqliteRow) -> Result<Value> {
    let recurrence: Recurrence = serde_json::from_str(row.try_get("recurrence")?)?;
    Ok(json!({
        "id":row.try_get::<&str,_>("id")?,"index":row.try_get::<i64,_>("position")?,"instanceId":row.try_get::<&str,_>("instance_id")?,
        "action":row.try_get::<&str,_>("action")?,"sqlitePath":row.try_get::<Option<&str>,_>("sqlite_path")?,"recurrence":recurrence,"missedPolicy":row.try_get::<&str,_>("missed_policy")?,
        "enabled":row.try_get::<bool,_>("enabled")?,"revision":row.try_get::<i64,_>("revision")?,
        "nextRunAt":row.try_get::<Option<i64>,_>("next_run_at")?,"createdAt":row.try_get::<i64,_>("created_at")?,"updatedAt":row.try_get::<i64,_>("updated_at")?,
    }))
}

pub(crate) fn page(
    mut rows: Vec<SqliteRow>,
    after: i64,
    limit: i64,
    column: &str,
    map: impl Fn(&SqliteRow) -> Result<Value>,
) -> Result<Value> {
    let has_more = rows.len() > limit as usize;
    rows.truncate(limit as usize);
    let cursor = rows
        .last()
        .map(|row| row.try_get::<i64, _>(column))
        .transpose()?
        .unwrap_or(after);
    let items = rows.iter().map(map).collect::<Result<Vec<_>>>()?;
    Ok(json!({"items":items,"cursor":cursor,"hasMore":has_more}))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) async fn instance_fixture(engine: &Engine, id: &str) {
        sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES (?,'Control-plane fixture','trss',?,'{}','stopped','stopped','unavailable',0)")
            .bind(id).bind(format!("unused:{id}")).execute(engine.pool()).await.unwrap();
        sqlx::query("INSERT INTO instance_details(instance_id,canonical_key,inspection,configuration,updated_at) VALUES (?,?,'{}','{}',0)")
            .bind(id).bind(id).execute(engine.pool()).await.unwrap();
    }

    async fn save(engine: &Engine, id: &str, body: Value) -> Value {
        let _guard = engine.inner.writer.lock().await;
        let mut transaction = engine.pool().begin().await.unwrap();
        let saved = engine
            .mutate_schedule(&mut transaction, id, None, body, "local")
            .await
            .unwrap();
        transaction.commit().await.unwrap();
        saved
    }

    #[test]
    fn fixed_offset_days_remain_exact_unlike_implicit_local_dst() {
        let offset = Recurrence::Daily {
            hour: 0,
            minute: 0,
            utc_offset_minutes: 480,
        };
        assert_eq!(offset.next_after(0), 16 * 60 * MINUTE_MS);
        assert_eq!(
            offset.next_after(16 * 60 * MINUTE_MS),
            16 * 60 * MINUTE_MS + DAY_MS
        );
        let encoded = serde_json::to_value(offset).unwrap();
        assert_eq!(
            encoded,
            json!({"kind":"daily","hour":0,"minute":0,"utcOffsetMinutes":480})
        );
        assert!(serde_json::from_value::<Recurrence>(json!({"kind":"daily","hour":0,"minute":0,"utcOffsetMinutes":480,"timeZone":"Asia/Shanghai"})).is_err());
        assert_eq!(
            offset.coalesce(DAY_MS, 4 * DAY_MS + 1).unwrap(),
            (4 * DAY_MS, 5 * DAY_MS, 3)
        );
    }

    #[tokio::test]
    async fn missed_windows_and_pending_instance_work_are_not_replayed_after_reopen() {
        let directory = tempfile::tempdir().unwrap();
        let engine = Engine::open(directory.path()).await.unwrap();
        let instance = identifier();
        instance_fixture(&engine, &instance).await;
        let request = json!({"confirmed":true,"action":"restart","enabled":true,"recurrence":{"kind":"interval","intervalSeconds":3600},"missedPolicy":"skip"});
        let skipped = save(&engine, &instance, request.clone()).await;
        let mut catch_up_request = request;
        catch_up_request["missedPolicy"] = "run_once".into();
        let catch_up = save(&engine, &instance, catch_up_request).await;
        let blocked = identifier();
        sqlx::query("INSERT INTO tasks(id,kind,state,attempt,resource,actor,spec,completed,total,created_at,updated_at) VALUES (?,'instance.sqliteBackup','paused',1,?,'local','{}',0,1,0,0)")
            .bind(&blocked).bind(format!("instance:{instance}")).execute(engine.pool()).await.unwrap();
        let after_time = skipped["nextRunAt"]
            .as_i64()
            .unwrap()
            .max(catch_up["nextRunAt"].as_i64().unwrap())
            + 3 * 60 * MINUTE_MS
            + GRACE_MS
            + 1;
        let (first, second) = tokio::join!(
            engine.poll_schedules_at(after_time),
            engine.poll_schedules_at(after_time)
        );
        first.unwrap();
        second.unwrap();
        let skip_id = skipped["id"].as_str().unwrap();
        let catch_up_id = catch_up["id"].as_str().unwrap();
        let skip_page = engine
            .read_schedule_runs(&instance, skip_id, "limit=1")
            .await
            .unwrap();
        let busy_page = engine
            .read_schedule_runs(&instance, catch_up_id, "limit=1")
            .await
            .unwrap();
        assert_eq!(skip_page["items"][0]["skipReason"], "missed_window");
        assert_eq!(skip_page["items"][0]["missedOccurrences"], 3);
        assert_eq!(busy_page["items"][0]["skipReason"], "instance_busy");
        assert!(busy_page["items"][0]["taskId"].is_null());
        assert_eq!(busy_page["hasMore"], false);
        engine.shutdown().await.unwrap();
        let reopened = Engine::open(directory.path()).await.unwrap();
        reopened.poll_schedules_at(after_time).await.unwrap();
        assert_eq!(
            reopened
                .read_schedule_runs(&instance, skip_id, "limit=1")
                .await
                .unwrap(),
            skip_page
        );
        assert_eq!(
            reopened
                .read_schedule_runs(&instance, catch_up_id, "limit=1")
                .await
                .unwrap(),
            busy_page
        );
        reopened.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn dispatch_receipt_is_one_time_and_edited_revision_cannot_dispatch() {
        let directory = tempfile::tempdir().unwrap();
        let engine = Engine::open(directory.path()).await.unwrap();
        let instance = identifier();
        instance_fixture(&engine, &instance).await;
        let request = json!({"confirmed":true,"action":"restart","enabled":true,"recurrence":{"kind":"interval","intervalSeconds":3600},"missedPolicy":"run_once"});
        let schedule = save(&engine, &instance, request.clone()).await;
        let schedule_id = schedule["id"].as_str().unwrap();
        {
            let _guard = engine.inner.writer.lock().await;
            let mut transaction = engine.pool().begin().await.unwrap();
            let task = identifier();
            sqlx::query("INSERT INTO tasks(id,kind,state,attempt,resource,actor,spec,completed,total,created_at,updated_at) VALUES (?,'instance.scheduledRestart','running',1,?,'local','{}',0,1,0,0)")
                .bind(&task).bind(format!("instance:{instance}")).execute(&mut *transaction).await.unwrap();
            sqlx::query("INSERT INTO schedule_runs(id,schedule_id,revision,scheduled_for,observed_at,missed_occurrences,task_id) VALUES (?,?,1,?,?,0,?)")
                .bind(identifier()).bind(schedule_id).bind(now()).bind(now()).bind(&task).execute(&mut *transaction).await.unwrap();
            let work = Work {
                id: task,
                kind: ACTION_RESTART.to_owned(),
                actor: "local".into(),
                spec: Value::Null,
            };
            let mut edit = request;
            edit["enabled"] = false.into();
            edit["revision"] = 2.into();
            assert_eq!(
                engine
                    .mutate_schedule(
                        &mut transaction,
                        &instance,
                        Some(schedule_id),
                        edit.clone(),
                        "local"
                    )
                    .await
                    .unwrap_err()
                    .code,
                "REVISION_CONFLICT"
            );
            ensure_dispatch(&mut transaction, &work, &instance, schedule_id, 1)
                .await
                .unwrap();
            assert_eq!(
                ensure_dispatch(&mut transaction, &work, &instance, schedule_id, 1)
                    .await
                    .unwrap_err()
                    .code,
                "SCHEDULE_CHANGED"
            );
            edit["revision"] = 1.into();
            let disabled = engine
                .mutate_schedule(
                    &mut transaction,
                    &instance,
                    Some(schedule_id),
                    edit,
                    "local",
                )
                .await
                .unwrap();
            assert_eq!(disabled["revision"], 2);
            assert!(disabled["nextRunAt"].is_null());
            sqlx::query("UPDATE schedule_runs SET dispatched_at=NULL WHERE task_id=?")
                .bind(&work.id)
                .execute(&mut *transaction)
                .await
                .unwrap();
            assert_eq!(
                ensure_dispatch(&mut transaction, &work, &instance, schedule_id, 1)
                    .await
                    .unwrap_err()
                    .code,
                "SCHEDULE_CHANGED"
            );
            transaction.rollback().await.unwrap();
        }
        engine.shutdown().await.unwrap();
    }
}
