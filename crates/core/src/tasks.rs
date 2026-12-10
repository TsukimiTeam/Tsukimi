use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Row, Sqlite, Transaction};

use crate::{CoreError, Engine, Result, hex, model::ProbeSpec, now, record};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Pending,
    Running,
    Paused,
    CancelRequested,
    Succeeded,
    Failed,
    Cancelled,
    Interrupted,
}

impl TaskState {
    pub fn allows(self, next: Self) -> bool {
        matches!(
            (self, next),
            (
                Self::Pending,
                Self::Running | Self::CancelRequested | Self::Interrupted
            ) | (
                Self::Running,
                Self::Paused
                    | Self::CancelRequested
                    | Self::Succeeded
                    | Self::Failed
                    | Self::Interrupted
            ) | (
                Self::Paused,
                Self::Running | Self::CancelRequested | Self::Interrupted
            ) | (Self::CancelRequested, Self::Cancelled | Self::Interrupted)
        )
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::CancelRequested => "cancel_requested",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Interrupted => "interrupted",
        }
    }

    fn parse(value: &str) -> Result<Self> {
        match value {
            "pending" => Ok(Self::Pending),
            "running" => Ok(Self::Running),
            "paused" => Ok(Self::Paused),
            "cancel_requested" => Ok(Self::CancelRequested),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            "interrupted" => Ok(Self::Interrupted),
            _ => Err(CoreError::internal()),
        }
    }
}

pub(crate) struct Work {
    pub id: String,
    pub actor: String,
    pub kind: String,
    pub spec: Value,
}

impl Engine {
    pub(crate) fn start_scheduler(&self) {
        let weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            loop {
                let Some(inner) = weak.upgrade() else { break };
                let engine = Engine { inner };
                if engine.inner.stopping.load(Ordering::Acquire) {
                    engine
                        .inner
                        .scheduler_stopped
                        .store(true, Ordering::Release);
                    break;
                }
                match engine.claim().await {
                    Ok(Some(work)) => {
                        let worker = engine.clone();
                        tokio::spawn(async move {
                            let outcome = if work.kind == "probe.sha256" {
                                worker.execute_probe(&work).await
                            } else if work.kind.starts_with("instance.") {
                                worker.execute_instance(&work).await
                            } else {
                                worker.execute_runtime(&work).await
                            };
                            if matches!(
                                work.kind.as_str(),
                                "instance.configEdit" | "instance.guobaSave"
                            ) {
                                worker.inner.config_queue.lock().await.remove(&work.id);
                            }
                            if let Err(error) = outcome {
                                tracing::error!(code = error.code, task_id = %work.id, "Task failed");
                                if let Err(error) = worker.fail(&work, &error).await {
                                    tracing::error!(code = error.code, task_id = %work.id, "Could not persist task failure");
                                }
                            }
                            worker.inner.active.fetch_sub(1, Ordering::AcqRel);
                            worker.inner.wake.notify_one();
                        });
                        continue;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        tracing::error!(code = error.code, "Task scheduler could not claim work")
                    }
                }
                let wake = engine.inner.wake.notified();
                tokio::select! {
                    _ = wake => {}
                    _ = tokio::time::sleep(Duration::from_millis(20)) => {}
                }
                drop(engine);
            }
        });
    }

    pub(crate) async fn recover(&self) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let rows = sqlx::query("SELECT id, actor FROM tasks WHERE state IN ('pending','running','paused','cancel_requested') ORDER BY position")
            .fetch_all(&mut *transaction).await?;
        for row in rows {
            let id: String = row.try_get("id")?;
            let actor: String = row.try_get("actor")?;
            change_state(&mut transaction, &id, &actor, TaskState::Interrupted, None,
                Some(json!({"code":"OWNER_INTERRUPTED","message":"The task lost its execution owner; retry explicitly"}))).await?;
        }
        sqlx::query("DELETE FROM task_locks")
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(())
    }

    async fn claim(&self) -> Result<Option<Work>> {
        let _guard = self.inner.writer.lock().await;
        if self.inner.stopping.load(Ordering::Acquire) {
            return Ok(None);
        }
        let mut transaction = self.pool().begin().await?;
        let cancellations = sqlx::query("SELECT id, actor FROM tasks WHERE state='cancel_requested' AND id NOT IN (SELECT task_id FROM task_locks)")
            .fetch_all(&mut *transaction).await?;
        for row in cancellations {
            let id: String = row.try_get("id")?;
            self.inner.config_queue.lock().await.remove(&id);
            change_state(
                &mut transaction,
                &id,
                &row.try_get::<String, _>("actor")?,
                TaskState::Cancelled,
                None,
                None,
            )
            .await?;
        }
        let active: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM task_locks")
            .fetch_one(&mut *transaction)
            .await?;
        if active >= 2 {
            transaction.commit().await?;
            return Ok(None);
        }
        let selected = sqlx::query("SELECT id, actor, spec, resource, kind FROM tasks WHERE state='pending' AND resource NOT IN (SELECT resource FROM task_locks) ORDER BY position LIMIT 1")
            .fetch_optional(&mut *transaction).await?;
        let Some(row) = selected else {
            transaction.commit().await?;
            return Ok(None);
        };
        let work = Work {
            id: row.try_get("id")?,
            actor: row.try_get("actor")?,
            kind: row.try_get("kind")?,
            spec: serde_json::from_str(&row.try_get::<String, _>("spec")?)?,
        };
        if work.kind == "probe.sha256" {
            serde_json::from_value::<ProbeSpec>(work.spec.clone())?.validate()?;
        }
        sqlx::query("INSERT INTO task_locks(resource, task_id) VALUES (?, ?)")
            .bind(row.try_get::<String, _>("resource")?)
            .bind(&work.id)
            .execute(&mut *transaction)
            .await?;
        change_state(
            &mut transaction,
            &work.id,
            &work.actor,
            TaskState::Running,
            None,
            None,
        )
        .await?;
        transaction.commit().await?;
        self.inner.active.fetch_add(1, Ordering::AcqRel);
        Ok(Some(work))
    }

    async fn execute_probe(&self, work: &Work) -> Result<()> {
        let spec: ProbeSpec = serde_json::from_value(work.spec.clone())?;
        let mut hasher = Sha256::new();
        let mut block = [0_u8; 65_536];
        for (index, byte) in block.iter_mut().enumerate() {
            *byte = (index % 251) as u8;
        }
        for completed in 0..spec.blocks {
            if self.should_stop(work).await? {
                return Ok(());
            }
            hasher.update(block);
            if (completed + 1) % 16 == 0 || completed + 1 == spec.blocks {
                self.progress(work, completed + 1, spec.blocks).await?;
            }
            if spec.delay_ms > 0 {
                tokio::select! {
                    _ = self.inner.wake.notified() => {}
                    _ = tokio::time::sleep(Duration::from_millis(spec.delay_ms)) => {}
                }
            } else {
                tokio::task::yield_now().await;
            }
        }
        let digest = hex(&hasher.finalize());
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let state: String = sqlx::query_scalar("SELECT state FROM tasks WHERE id = ?")
            .bind(&work.id)
            .fetch_one(&mut *transaction)
            .await?;
        if state == "cancel_requested" {
            change_state(
                &mut transaction,
                &work.id,
                &work.actor,
                TaskState::Cancelled,
                None,
                None,
            )
            .await?;
        } else if self.inner.stopping.load(Ordering::Acquire) {
            change_state(
                &mut transaction,
                &work.id,
                &work.actor,
                TaskState::Interrupted,
                None,
                Some(
                    json!({"code":"OWNER_INTERRUPTED","message":"The execution owner is stopping"}),
                ),
            )
            .await?;
        } else {
            change_state(
                &mut transaction,
                &work.id,
                &work.actor,
                TaskState::Succeeded,
                Some(json!({"sha256":digest})),
                None,
            )
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub(crate) async fn should_stop(&self, work: &Work) -> Result<bool> {
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let state: String = sqlx::query_scalar("SELECT state FROM tasks WHERE id = ?")
            .bind(&work.id)
            .fetch_one(&mut *transaction)
            .await?;
        if state == "cancel_requested" {
            change_state(
                &mut transaction,
                &work.id,
                &work.actor,
                TaskState::Cancelled,
                None,
                None,
            )
            .await?;
        } else if self.inner.stopping.load(Ordering::Acquire) {
            change_state(
                &mut transaction,
                &work.id,
                &work.actor,
                TaskState::Interrupted,
                None,
                Some(
                    json!({"code":"OWNER_INTERRUPTED","message":"The execution owner is stopping"}),
                ),
            )
            .await?;
        } else if state == "running" {
            return Ok(false);
        } else {
            return Err(CoreError::conflict(
                "INVALID_TASK_STATE",
                "The task no longer owns its running state",
            ));
        }
        transaction.commit().await?;
        Ok(true)
    }

    async fn progress(&self, work: &Work, completed: u32, total: u32) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let affected = sqlx::query(
            "UPDATE tasks SET completed=?, updated_at=? WHERE id=? AND state='running'",
        )
        .bind(i64::from(completed))
        .bind(now())
        .bind(&work.id)
        .execute(&mut *transaction)
        .await?
        .rows_affected();
        if affected != 0 {
            record(
                &mut transaction,
                &work.actor,
                "task.progress",
                None,
                Some(&work.id),
                json!({"completed":completed,"total":total,"unit":"blocks"}),
            )
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    async fn fail(&self, work: &Work, error: &CoreError) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let state: String = sqlx::query_scalar("SELECT state FROM tasks WHERE id=?")
            .bind(&work.id)
            .fetch_one(&mut *transaction)
            .await?;
        if state == "cancel_requested" {
            change_state(
                &mut transaction,
                &work.id,
                &work.actor,
                TaskState::Cancelled,
                None,
                None,
            )
            .await?;
        } else if state == "running" {
            change_state(&mut transaction, &work.id, &work.actor, TaskState::Failed, None,
                Some(json!({"code":error.code,"message":error.message,"detail":error.detail,"retryable":error.retryable}))).await?;
        }
        transaction.commit().await?;
        Ok(())
    }
}

pub(crate) async fn change_state(
    transaction: &mut Transaction<'_, Sqlite>,
    id: &str,
    actor: &str,
    next: TaskState,
    result: Option<Value>,
    error: Option<Value>,
) -> Result<()> {
    let state: String = sqlx::query_scalar("SELECT state FROM tasks WHERE id=?")
        .bind(id)
        .fetch_one(&mut **transaction)
        .await?;
    if !TaskState::parse(&state)?.allows(next) {
        return Err(CoreError::conflict(
            "INVALID_TASK_STATE",
            "The requested task transition is not legal",
        ));
    }
    sqlx::query(
        "UPDATE tasks SET state=?, updated_at=?, result=COALESCE(?,result), error=? WHERE id=?",
    )
    .bind(next.as_str())
    .bind(now())
    .bind(result.map(|value| value.to_string()))
    .bind(error.map(|value| value.to_string()))
    .bind(id)
    .execute(&mut **transaction)
    .await?;
    if matches!(
        next,
        TaskState::Succeeded | TaskState::Cancelled | TaskState::Failed | TaskState::Interrupted
    ) {
        sqlx::query("DELETE FROM task_locks WHERE task_id=?")
            .bind(id)
            .execute(&mut **transaction)
            .await?;
        sqlx::query("DELETE FROM project_runtime_leases WHERE task_id=?")
            .bind(id)
            .execute(&mut **transaction)
            .await?;
    }
    record(
        transaction,
        actor,
        &format!("task.{}", next.as_str()),
        None,
        Some(id),
        json!({"state":next.as_str()}),
    )
    .await?;
    Ok(())
}
