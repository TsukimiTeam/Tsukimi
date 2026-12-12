use std::{
    collections::{BTreeMap, HashMap},
    io,
    sync::{Arc, Mutex as SyncMutex, atomic::Ordering},
    time::Duration,
};

use serde_json::{Value, json};
use sqlx::{Row, SqliteConnection, sqlite::SqliteRow};
use tokio::{
    sync::Mutex,
    task::JoinHandle,
    time::{Instant, sleep, timeout},
};
use tsukimi_framework::{FrameworkProvider, ProjectRoot, verified_execution_profile};
use tsukimi_runtime::{CancellationToken, Installed};
use tsukimi_supervisor::{
    ExitStatus, LaunchSpec, ManagedProcess, ProcessIdentity, TerminalSize, matches_identity,
};

use crate::{
    CoreError, Engine, Result, identifier,
    instance_database::{DatabaseStartFailure, DatabaseStop, OwnedDatabase, check_external},
    instance_types::{InstanceConfiguration, RestartPolicy},
    instances::{
        blocking, cancelled, configuration, detail, ensure_work_active, managed_runtime,
        open_registered, work_instance_id,
    },
    now,
    reads::valid_id,
    record,
    selected_runtime::{SelectedRuntime, bound_selected},
    tasks::Work,
    writes::create_work,
};

type Live = Arc<Mutex<Session>>;

#[derive(Default)]
pub(crate) struct Lifecycle {
    sessions: SyncMutex<HashMap<String, Live>>,
}

impl Lifecycle {
    fn get(&self, id: &str) -> Result<Option<Live>> {
        Ok(self
            .sessions
            .lock()
            .map_err(|_| CoreError::internal())?
            .get(id)
            .cloned())
    }

    fn insert(&self, id: &str, session: Session) -> Result<()> {
        let mut sessions = self.sessions.lock().map_err(|_| CoreError::internal())?;
        if sessions.contains_key(id) {
            return Err(active());
        }
        sessions.insert(id.to_owned(), Arc::new(Mutex::new(session)));
        Ok(())
    }

    fn remove(&self, id: &str, expected: &Live) -> Result<()> {
        let mut sessions = self.sessions.lock().map_err(|_| CoreError::internal())?;
        if sessions
            .get(id)
            .is_some_and(|current| Arc::ptr_eq(current, expected))
        {
            sessions.remove(id);
        }
        Ok(())
    }

    fn entries(&self) -> Result<Vec<(String, Live)>> {
        Ok(self
            .sessions
            .lock()
            .map_err(|_| CoreError::internal())?
            .iter()
            .map(|(id, live)| (id.clone(), live.clone()))
            .collect())
    }
}

struct Session {
    managed_launch: Option<crate::managed_launch::ManagedLaunch>,
    _bridge: Option<crate::bridge_manager::ActiveBridge>,
    id: String,
    process: Option<ManagedProcess>,
    database: Option<OwnedDatabase>,
    output: Option<JoinHandle<()>>,
    configuration: InstanceConfiguration,
    exit: Option<ExitStatus>,
    end_reason: Option<&'static str>,
    identity: Option<ProcessIdentity>,
    database_identity: Option<ProcessIdentity>,
    database_port: Option<u16>,
    log_tail_lost: bool,
    database_save_unconfirmed: bool,
    process_cleanup: Option<ProcessCleanup>,
    database_cleanup: Option<DatabaseStop>,
    _project: Option<ProjectRoot>,
}

enum ProcessClosing {
    Ready(ManagedProcess),
    Waiting(JoinHandle<(ManagedProcess, bool, Option<ExitStatus>)>),
}

pub(crate) struct ProcessCleanup {
    pub(crate) identity: ProcessIdentity,
    pub(crate) exit: Option<ExitStatus>,
    pub(crate) tree_cleaned: bool,
    pub(crate) output_complete: bool,
    closing: Option<ProcessClosing>,
}

struct StartFailure {
    error: CoreError,
    cleanup: Box<StartCleanup>,
}

struct StartCleanup {
    process: Option<ProcessIdentity>,
    database_process: Option<ProcessIdentity>,
    database_port: Option<u16>,
    tree_cleaned: bool,
    log_tail_lost: bool,
    session: Option<Session>,
    database_cleanup: Option<DatabaseStop>,
}

impl From<CoreError> for StartFailure {
    fn from(error: CoreError) -> Self {
        Self {
            error,
            cleanup: Box::new(StartCleanup {
                process: None,
                database_process: None,
                database_port: None,
                tree_cleaned: true,
                log_tail_lost: false,
                session: None,
                database_cleanup: None,
            }),
        }
    }
}

impl From<DatabaseStartFailure> for StartFailure {
    fn from(failure: DatabaseStartFailure) -> Self {
        match failure.stopped {
            Some(stopped) => Self::with_database(failure.error, *stopped),
            None => failure.error.into(),
        }
    }
}

impl StartFailure {
    fn with_database(error: CoreError, stopped: DatabaseStop) -> Self {
        Self {
            error,
            cleanup: Box::new(StartCleanup {
                process: None,
                database_process: Some(stopped.cleanup.identity.clone()),
                database_port: Some(stopped.port),
                tree_cleaned: stopped.cleanup.tree_cleaned,
                log_tail_lost: !stopped.cleanup.output_complete,
                session: None,
                database_cleanup: (!stopped.cleanup.tree_cleaned).then_some(stopped),
            }),
        }
    }

    fn with_session(error: CoreError, session: Session) -> Self {
        Self {
            error,
            cleanup: Box::new(StartCleanup {
                process: session.identity.clone(),
                database_process: session.database_identity.clone(),
                database_port: session.database_port,
                tree_cleaned: session.end_reason != Some("tree_cleanup_unconfirmed"),
                log_tail_lost: session.log_tail_lost,
                database_cleanup: None,
                session: (session.end_reason == Some("tree_cleanup_unconfirmed"))
                    .then_some(session),
            }),
        }
    }
}

struct StartReservation {
    row: Arc<SqliteRow>,
    configuration: InstanceConfiguration,
    node: SelectedRuntime,
    database: Option<Installed>,
    browser: Option<SelectedRuntime>,
    tools: Vec<Installed>,
    session_id: String,
    generation: i64,
}

impl Engine {
    pub(crate) async fn recover_instances(&self) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let lost = sqlx::query("SELECT id FROM instances WHERE EXISTS (SELECT 1 FROM instance_processes WHERE instance_id=instances.id AND ended_at IS NULL) OR observed_state='backoff'")
            .fetch_all(&mut *transaction).await?;
        for row in lost {
            let id: String = row.try_get("id")?;
            sqlx::query("UPDATE instance_processes SET ended_at=?,reason='owner_interrupted' WHERE instance_id=? AND ended_at IS NULL").bind(now()).bind(&id).execute(&mut *transaction).await?;
            if verify_previous_owner(&mut transaction, &id).await.is_ok() {
                sqlx::query("DELETE FROM runtime_leases WHERE instance_id=?")
                    .bind(&id)
                    .execute(&mut *transaction)
                    .await?;
            }
            sqlx::query(
                "UPDATE instances SET observed_state='unknown',desired_state='stopped' WHERE id=?",
            )
            .bind(&id)
            .execute(&mut *transaction)
            .await?;
            sqlx::query("UPDATE instance_details SET restart_at=NULL,operation_generation=operation_generation+1 WHERE instance_id=?").bind(&id).execute(&mut *transaction).await?;
            record(
                &mut transaction,
                "local",
                "instance.ownerInterrupted",
                Some(&id),
                None,
                json!({"automaticAttach":false}),
            )
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub(crate) fn start_instance_monitor(&self) {
        let weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            loop {
                sleep(Duration::from_millis(150)).await;
                let Some(inner) = weak.upgrade() else {
                    break;
                };
                if inner.stopping.load(Ordering::Acquire) {
                    break;
                }
                let engine = Engine { inner };
                if let Err(error) = engine.poll_instances().await {
                    tracing::error!(code = %error.code, "Instance monitor could not reconcile owned processes");
                }
            }
        });
    }

    async fn poll_instances(&self) -> Result<()> {
        let mut first_error = None;
        for (id, live) in self.inner.lifecycle.entries()? {
            if let Err(error) = self.poll_owned_session(&id, &live).await {
                first_error.get_or_insert(error);
            }
        }
        let _guard = self.inner.writer.lock().await;
        if self.inner.stopping.load(Ordering::Acquire) {
            return first_error.map_or(Ok(()), Err);
        }
        let mut transaction = self.pool().begin().await?;
        crate::protection::schedule(&mut transaction).await?;
        let due = sqlx::query("SELECT d.instance_id, d.operation_generation, (SELECT reason FROM instance_processes WHERE instance_id=d.instance_id ORDER BY generation DESC LIMIT 1) AS reason FROM instance_details d JOIN instances i ON i.id=d.instance_id WHERE d.restart_at<=? AND d.forgotten=0 AND i.desired_state='running' AND i.observed_state='backoff' AND NOT EXISTS(SELECT 1 FROM tasks WHERE resource='instance:'||d.instance_id AND state IN ('pending','running','cancel_requested','paused')) LIMIT 8")
            .bind(now()).fetch_all(&mut *transaction).await?;
        for row in due {
            let id: String = row.try_get("instance_id")?;
            let generation: i64 = row.try_get("operation_generation")?;
            let framework_restart =
                row.try_get::<Option<&str>, _>("reason")? == Some("framework_restart_intent");
            create_work(
                &mut transaction,
                "instance.autoStart",
                &format!("instance:{id}"),
                &json!({"instanceId":id,"intentGeneration":generation,"frameworkRestart":framework_restart}),
                "local",
                1,
                None,
            )
            .await?;
        }
        transaction.commit().await?;
        self.inner.wake.notify_one();
        first_error.map_or(Ok(()), Err)
    }

    async fn poll_owned_session(&self, id: &str, live: &Live) -> Result<()> {
        let Ok(mut session) = live.try_lock() else {
            return Ok(());
        };
        if session.end_reason.is_none() {
            let Some(process) = session.process.as_mut() else {
                return Ok(());
            };
            let exited = process.try_wait().map_err(process_fault)?;
            let database_exited = match session.database.as_mut() {
                Some(database) => database.exited()?,
                None => false,
            };
            if exited.is_none() && !database_exited {
                return Ok(());
            }
            session.exit = exited;
            session.end_reason = Some(if database_exited {
                "database_exited"
            } else {
                "unknown_exit"
            });
        }
        end_owned(&mut session).await;
        self.finish_session(id, &session, None, true).await?;
        if session.end_reason != Some("tree_cleanup_unconfirmed") {
            self.inner.lifecycle.remove(id, live)?;
        }
        Ok(())
    }

    pub(crate) async fn shutdown_instances(&self) -> Result<()> {
        let mut work = tokio::task::JoinSet::new();
        for (id, live) in self.inner.lifecycle.entries()? {
            let engine = self.clone();
            work.spawn(async move {
                let mut session = live.lock().await;
                if engine.inner.lifecycle.get(&id)?.is_none() {
                    return Ok(());
                }
                stop_owned(&mut session, "owner_stopped", "owner_stopped_forced").await;
                engine.finish_session(&id, &session, None, false).await?;
                if session.end_reason != Some("tree_cleanup_unconfirmed") {
                    engine.inner.lifecycle.remove(&id, &live)?;
                }
                stop_result(&session)
            });
        }
        let mut result = Ok(());
        while let Some(completed) = work.join_next().await {
            if let Err(error) = completed
                .map_err(|_| CoreError::internal())
                .and_then(|inner| inner)
            {
                result = Err(error);
            }
        }
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        sqlx::query("UPDATE instances SET desired_state='stopped',observed_state='stopped' WHERE observed_state='backoff'").execute(&mut *transaction).await?;
        sqlx::query("UPDATE instance_details SET restart_at=NULL WHERE restart_at IS NOT NULL")
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        result
    }

    pub(crate) async fn execute_lifecycle(
        &self,
        work: &Work,
        cancellation: CancellationToken,
    ) -> Result<Value> {
        let id = work_instance_id(work)?;
        let intent = work.spec["intentGeneration"]
            .as_i64()
            .ok_or_else(CoreError::internal)?;
        match work.kind.as_str() {
            "instance.start" | "instance.autoStart" => {
                self.launch_instance(id, intent, work, cancellation).await
            }
            "instance.stop" | "instance.restart" => {
                self.instance_stage(work, "stopping_owned_processes")
                    .await?;
                self.stop_instance(id, intent, work).await?;
                if work.kind == "instance.restart" {
                    self.launch_instance(id, intent, work, cancellation).await
                } else {
                    Ok(json!({"instanceId":id,"state":"stopped"}))
                }
            }
            _ => Err(CoreError::not_found()),
        }
    }

    async fn stop_instance(&self, id: &str, intent: i64, work: &Work) -> Result<()> {
        let expected = work.spec["expectedSessionId"].as_str();
        let scheduled_live = if expected.is_some() {
            Some(
                self.inner
                    .lifecycle
                    .get(id)?
                    .ok_or_else(crate::schedules::scheduled_target_changed)?,
            )
        } else {
            None
        };
        let mut scheduled_session = match &scheduled_live {
            Some(live) => Some(live.lock().await),
            None => None,
        };
        {
            let _guard = self.inner.writer.lock().await;
            let mut transaction = self.pool().begin().await?;
            let row = detail(&mut transaction, id).await?;
            check_intent(&row, intent)?;
            ensure_work_active(&mut transaction, &work.id).await?;
            if let (Some(expected), Some(session)) = (expected, scheduled_session.as_deref_mut()) {
                self.ensure_accepting()?;
                let matches: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM instance_processes WHERE session_id=? AND instance_id=? AND owner_generation=? AND generation=? AND ended_at IS NULL AND process IS NOT NULL)")
                    .bind(expected).bind(id).bind(&self.inner.owner_generation).bind(intent)
                    .fetch_one(&mut *transaction).await?;
                if !matches
                    || session.id != expected
                    || session.end_reason.is_some()
                    || row.try_get::<&str, _>("observed_state")? != "running"
                    || row.try_get::<&str, _>("desired_state")? != "running"
                {
                    return Err(crate::schedules::scheduled_target_changed());
                }
                let process = session
                    .process
                    .as_mut()
                    .ok_or_else(crate::schedules::scheduled_target_changed)?;
                if process.try_wait().map_err(process_fault)?.is_some()
                    || match session.database.as_mut() {
                        Some(database) => database.exited()?,
                        None => false,
                    }
                {
                    return Err(crate::schedules::scheduled_target_changed());
                }
            }
            let live = scheduled_session.is_some() || self.inner.lifecycle.get(id)?.is_some();
            if !live {
                let unclosed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM instance_processes WHERE instance_id=? AND ended_at IS NULL").bind(id).fetch_one(&mut *transaction).await?;
                if unclosed != 0 {
                    return Err(CoreError::conflict(
                        "OWNER_RECONCILIATION_REQUIRED",
                        "No live handle is available; reconnect to the owner or restart it to reconcile",
                    ));
                }
                verify_previous_owner(&mut transaction, id).await?;
                sqlx::query("DELETE FROM runtime_leases WHERE instance_id=?")
                    .bind(id)
                    .execute(&mut *transaction)
                    .await?;
            }
            sqlx::query("UPDATE instances SET observed_state=? WHERE id=?")
                .bind(if live { "stopping" } else { "stopped" })
                .bind(id)
                .execute(&mut *transaction)
                .await?;
            record(
                &mut transaction,
                "local",
                "instance.stopRequested",
                Some(id),
                Some(&work.id),
                json!({"ownsProcess":live}),
            )
            .await?;
            transaction.commit().await?;
        }
        if let (Some(live), Some(mut session)) = (&scheduled_live, scheduled_session) {
            self.finish_requested_stop(id, work, live, &mut session)
                .await?;
        } else if let Some(live) = self.inner.lifecycle.get(id)? {
            let mut session = live.lock().await;
            self.finish_requested_stop(id, work, &live, &mut session)
                .await?;
        }
        Ok(())
    }

    async fn finish_requested_stop(
        &self,
        id: &str,
        work: &Work,
        live: &Live,
        session: &mut Session,
    ) -> Result<()> {
        let (reason, forced) = if work.kind == "instance.restart" {
            ("restart", "restart_forced")
        } else {
            ("manual_stop", "manual_stop_forced")
        };
        stop_owned(session, reason, forced).await;
        self.finish_session(id, session, Some(&work.id), false)
            .await?;
        if session.end_reason != Some("tree_cleanup_unconfirmed") {
            self.inner.lifecycle.remove(id, live)?;
        }
        stop_result(session)
    }

    async fn reserve_start(&self, id: &str, intent: i64, work: &Work) -> Result<StartReservation> {
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let row = detail(&mut transaction, id).await?;
        crate::instance_backup::migration::require_start_allowed(&mut transaction, id).await?;
        check_intent(&row, intent)?;
        ensure_work_active(&mut transaction, &work.id).await?;
        let automatic = work.kind == "instance.autoStart";
        let observed: &str = row.try_get("observed_state")?;
        if self.inner.lifecycle.get(id)?.is_some()
            || matches!(observed, "running" | "starting" | "stopping")
            || (observed == "backoff" && !automatic)
        {
            return Err(active());
        }
        if automatic
            && (observed != "backoff" || row.try_get::<&str, _>("desired_state")? != "running")
        {
            return Err(stale());
        }
        verify_previous_owner(&mut transaction, id).await?;
        sqlx::query("DELETE FROM runtime_leases WHERE instance_id=? AND session_id IN (SELECT session_id FROM instance_processes WHERE ended_at IS NOT NULL)")
            .bind(id).execute(&mut *transaction).await?;
        let runtime_busy: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM task_locks WHERE resource='runtime-store' AND task_id IN (SELECT id FROM tasks WHERE kind IN ('runtime.uninstall','runtime.repair'))")
            .fetch_one(&mut *transaction).await?;
        if runtime_busy != 0 {
            return Err(CoreError::conflict(
                "RUNTIME_BUSY",
                "A runtime modification is in progress; retry after it finishes",
            ));
        }
        let configuration = configuration(&row)?;
        let node = bound_selected(&mut transaction, id, "node", true)
            .await?
            .ok_or_else(CoreError::internal)?;
        let database = if configuration.database.mode == "managed" {
            let provider = if cfg!(windows) {
                "redis_windows"
            } else {
                "valkey"
            };
            bound(&mut transaction, id, provider, true).await?
        } else {
            None
        };
        crate::instance_backup::migration::require_redis_version(
            &mut transaction,
            id,
            database.as_ref().map(|runtime| runtime.version.as_str()),
        )
        .await?;
        let browser = bound_selected(&mut transaction, id, "browser", false).await?;
        let mut tools = Vec::new();
        if cfg!(windows) && configuration.entrypoint.is_none() {
            for provider in ["git", "pnpm"] {
                match bound(&mut transaction, id, provider, false).await {
                    Ok(Some(tool)) => tools.push(tool),
                    Ok(None) => {}
                    Err(error)
                        if matches!(
                            error.code.as_str(),
                            "RUNTIME_BINDING_REQUIRED" | "RUNTIME_NOT_HEALTHY"
                        ) =>
                    {
                        tracing::warn!(provider, code=%error.code, "Optional managed command unavailable");
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        let runtime_ids = std::iter::once(node.id.as_str())
            .chain(database.iter().map(|runtime| runtime.id.as_str()))
            .chain(browser.iter().map(|runtime| runtime.id.as_str()))
            .chain(tools.iter().map(|runtime| runtime.id.as_str()))
            .collect::<Vec<_>>();
        let generation = intent.checked_add(1).ok_or_else(CoreError::internal)?;
        let session_id = identifier();
        sqlx::query("UPDATE instance_details SET operation_generation=?,restart_at=NULL WHERE instance_id=?").bind(generation).bind(id).execute(&mut *transaction).await?;
        sqlx::query(
            "UPDATE instances SET desired_state='running',observed_state='starting' WHERE id=?",
        )
        .bind(id)
        .execute(&mut *transaction)
        .await?;
        sqlx::query("INSERT INTO instance_processes(session_id,instance_id,generation,runtime_ids,started_at,reason,owner_generation) VALUES (?,?,?,?,?,'starting',?)")
            .bind(&session_id).bind(id).bind(generation).bind(serde_json::to_string(&runtime_ids)?).bind(now()).bind(&self.inner.owner_generation).execute(&mut *transaction).await?;
        for runtime in runtime_ids {
            sqlx::query(
                "INSERT INTO runtime_leases(instance_id,session_id,runtime_id) VALUES (?,?,?)",
            )
            .bind(id)
            .bind(&session_id)
            .bind(runtime)
            .execute(&mut *transaction)
            .await?;
        }
        if !automatic {
            sqlx::query("DELETE FROM instance_restart_history WHERE instance_id=?")
                .bind(id)
                .execute(&mut *transaction)
                .await?;
        }
        record(
            &mut transaction,
            "local",
            "instance.starting",
            Some(id),
            Some(&work.id),
            json!({"sessionId":session_id,"automatic":automatic}),
        )
        .await?;
        transaction.commit().await?;
        Ok(StartReservation {
            row: Arc::new(row),
            configuration,
            node,
            database,
            browser,
            tools,
            session_id,
            generation,
        })
    }

    async fn launch_instance(
        &self,
        id: &str,
        intent: i64,
        work: &Work,
        cancellation: CancellationToken,
    ) -> Result<Value> {
        self.instance_stage(work, "resolving_runtime_and_starting_database")
            .await?;
        let _protection = self.inner.protection_gate.read().await;
        let reservation = match async {
            self.require_instance_execution(id).await?;
            self.guard_launch(id, work, &cancellation).await?;
            self.reserve_start(id, intent, work).await
        }
        .await
        {
            Ok(reservation) => reservation,
            Err(error) => {
                if work.kind == "instance.autoStart" && error.code != "STALE_INSTANCE_ACTION" {
                    let _guard = self.inner.writer.lock().await;
                    let mut transaction = self.pool().begin().await?;
                    let changed = sqlx::query("UPDATE instance_details SET restart_at=NULL WHERE instance_id=? AND operation_generation=?").bind(id).bind(intent).execute(&mut *transaction).await?.rows_affected();
                    if changed != 0 {
                        sqlx::query("UPDATE instances SET desired_state='stopped',observed_state='failed' WHERE id=? AND observed_state='backoff'").bind(id).execute(&mut *transaction).await?;
                    }
                    transaction.commit().await?;
                }
                return Err(error);
            }
        };
        let mut session = match self.spawn_reserved(id, &reservation, &cancellation).await {
            Ok(session) => session,
            Err(mut failure) => {
                self.abort_start(id, &reservation.session_id, work, &mut failure)
                    .await?;
                return Err(failure.error);
            }
        };
        let startup = self.confirm_started(id, &reservation, &session, work).await;
        if let Err(error) = startup {
            stop_owned(
                &mut session,
                "startup_cancelled",
                "startup_cancelled_forced",
            )
            .await;
            let mut failure = StartFailure::with_session(error, session);
            self.abort_start(id, &reservation.session_id, work, &mut failure)
                .await?;
            return Err(failure.error);
        }
        let output = json!({"instanceId":id,"sessionId":session.id,"process":session.process.as_ref().map(ManagedProcess::identity),"databasePort":session.database.as_ref().map(OwnedDatabase::port).or_else(|| (session.configuration.database.mode == "external").then_some(session.configuration.database.port))});
        self.inner.lifecycle.insert(id, session)?;
        Ok(output)
    }

    async fn spawn_reserved(
        &self,
        id: &str,
        reservation: &StartReservation,
        cancellation: &CancellationToken,
    ) -> std::result::Result<Session, StartFailure> {
        let resolved_node = self
            .resolve_selected(reservation.node.clone(), "node", cancellation.clone())
            .await?;
        let node = resolved_node.path.clone();
        let allow_windows_executable_hardlinks = !reservation.node.is_managed();
        let config = reservation.configuration.clone();
        let default_launch = config.entrypoint.is_none();
        if default_launch
            && (!reservation.node.is_managed()
                || reservation.node.version != "24.14.1"
                || reservation.browser.is_none()
                || reservation
                    .browser
                    .as_ref()
                    .is_some_and(|browser| !browser.is_managed())
                || config.database.mode != "managed"
                || config.cwd != "."
                || !config.arguments.is_empty())
        {
            return Err(CoreError::new("FRAMEWORK_MANAGED_BINDINGS_REQUIRED", "The reviewed default launch requires Node 24.14.1, a managed browser, a private managed database, the project working directory and no custom arguments", 422).into());
        }
        let row = reservation.row.clone();
        let (project, cwd, file, mut launch, launch_pins) = blocking(move || {
            let project = open_registered(&row)?;
            let cwd = if config.cwd == "." {
                ProjectRoot::open(project.path())?
            } else {
                project.subdirectory(&config.cwd)?
            };
            let (entrypoint, arguments, removed, fixed, pins) = if let Some(entrypoint) =
                &config.entrypoint
            {
                let mut arguments = config.arguments.clone();
                arguments.insert(
                    0,
                    project
                        .path()
                        .join(entrypoint)
                        .to_str()
                        .ok_or_else(|| CoreError::invalid("The entrypoint path must be Unicode"))?
                        .to_owned(),
                );
                (
                    entrypoint.clone(),
                    arguments,
                    Vec::new(),
                    BTreeMap::new(),
                    None,
                )
            } else {
                let framework: FrameworkProvider =
                    serde_json::from_value(Value::String(row.try_get("framework")?))?;
                let profile = verified_execution_profile(framework, &project, node.clone())?;
                (
                    "app.js".to_owned(),
                    profile.arguments,
                    profile.remove_environment,
                    profile.environment,
                    Some(profile.source_pins),
                )
            };
            let file = project.hold_file(&entrypoint)?;
            let mut environment = inherited(config.inherit_environment);
            for name in removed {
                environment.remove(&name.to_ascii_uppercase());
            }
            environment.extend(
                config
                    .environment
                    .into_iter()
                    .map(|(key, value)| (key.to_ascii_uppercase(), value)),
            );
            environment.extend(fixed);
            let launch = LaunchSpec {
                executable: node,
                allow_windows_executable_hardlinks,
                arguments,
                cwd: cwd.path().to_owned(),
                environment,
                inherit_environment: false,
                terminal_size: TerminalSize {
                    columns: config.terminal.columns,
                    rows: config.terminal.rows,
                },
            };
            Ok((project, cwd, file, launch, pins))
        })
        .await?;
        let resolved_browser = if let Some(browser) = reservation.browser.clone() {
            Some(
                self.resolve_selected(browser, "browser", cancellation.clone())
                    .await?,
            )
        } else {
            None
        };
        if let Some(browser) = &resolved_browser {
            launch.environment.insert(
                "PUPPETEER_EXECUTABLE_PATH".into(),
                browser
                    .path
                    .to_str()
                    .ok_or_else(|| CoreError::invalid("The browser path must be Unicode"))?
                    .into(),
            );
        }
        let managed_launch = if default_launch {
            let root = self.inner.root.clone();
            let instance = id.to_owned();
            let session = reservation.session_id.clone();
            let storage = blocking(move || {
                Ok(tsukimi_runtime::ManagedLaunchStorage::prepare(
                    &root,
                    &instance,
                    &session,
                    tsukimi_framework::MANAGED_BOOTSTRAP,
                )?)
            })
            .await?;
            Some(crate::managed_launch::ManagedLaunch::new(
                storage,
                id.into(),
                reservation.session_id.clone(),
            ))
        } else {
            None
        };
        let mut tool_directories = Vec::new();
        if let Some(managed) = &managed_launch {
            for tool in &reservation.tools {
                let entry = tool.provider.id();
                let path = self
                    .resolve_managed(tool.clone(), entry, cancellation.clone())
                    .await?;
                match entry {
                    "git" => tool_directories
                        .push(path.parent().ok_or_else(CoreError::internal)?.to_owned()),
                    "pnpm" => tool_directories.push(
                        managed
                            .storage
                            .prepare_pnpm_command(
                                &launch.executable,
                                &path,
                                &mut launch.environment,
                            )
                            .map_err(CoreError::from)?,
                    ),
                    _ => return Err(CoreError::internal().into()),
                }
            }
        }
        set_search_path(
            &launch.executable,
            tool_directories,
            &mut launch.environment,
        )?;
        let http_reservation = if default_launch {
            Some(
                std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).map_err(|_| {
                    CoreError::conflict(
                        "FRAMEWORK_PORT_UNAVAILABLE",
                        "No private loopback framework port is available",
                    )
                })?,
            )
        } else {
            None
        };
        if let Some(managed) = &managed_launch {
            let framework_name: String = reservation
                .row
                .try_get("framework")
                .map_err(CoreError::from)?;
            launch
                .environment
                .extend(managed.storage.environment().clone());
            launch
                .environment
                .insert("TSUKIMI_LAUNCH_FRAMEWORK".into(), framework_name);
            launch.environment.insert(
                "TSUKIMI_LAUNCH_PINS".into(),
                serde_json::to_string(&launch_pins.ok_or_else(CoreError::internal)?)
                    .map_err(CoreError::from)?,
            );
            launch.environment.insert(
                "TSUKIMI_FRAMEWORK_HTTP_PORT".into(),
                http_reservation
                    .as_ref()
                    .ok_or_else(CoreError::internal)?
                    .local_addr()
                    .map_err(CoreError::from)?
                    .port()
                    .to_string(),
            );
            launch.arguments.splice(
                0..0,
                ["--import".into(), managed.storage.module_url().into()],
            );
        }
        let bridge = match self
            .prepare_bridge(
                id,
                &reservation.session_id,
                &reservation.node.version,
                &mut launch,
            )
            .await
        {
            Ok(bridge) => bridge,
            Err(error) => {
                tracing::warn!(code=%error.code, instance_id=id, "Bridge injection unavailable; starting the independently authorized base process");
                if let Err(storage) = self.bridge_unavailable(id, &error.code).await {
                    tracing::warn!(code=%storage.code, "Bridge failure status could not be persisted");
                }
                None
            }
        };
        let selected = &reservation.configuration.database;
        let database = if let Some(database) = reservation.database.clone() {
            let binary = self
                .resolve_managed(database, "redis_server", cancellation.clone())
                .await?;
            Some(
                OwnedDatabase::start(
                    self.inner.root.clone(),
                    id.to_owned(),
                    binary,
                    selected.port,
                    cancellation,
                )
                .await?,
            )
        } else if selected.mode == "external" {
            check_external(selected.port).await?;
            None
        } else {
            None
        };
        let port = database
            .as_ref()
            .map(OwnedDatabase::port)
            .or_else(|| (selected.mode == "external").then_some(selected.port));
        if let Some(port) = port {
            launch
                .environment
                .insert("TSUKIMI_DATABASE_HOST".into(), "127.0.0.1".into());
            launch
                .environment
                .insert("TSUKIMI_DATABASE_PORT".into(), port.to_string());
        }
        let credential = database
            .as_ref()
            .map(OwnedDatabase::credential)
            .unwrap_or_default()
            .to_owned();
        if !credential.is_empty() {
            launch
                .environment
                .insert("TSUKIMI_DATABASE_PASSWORD".into(), credential.clone());
        }
        if let Err(error) = self
            .check_start_intent(id, reservation.generation, cancellation)
            .await
        {
            if let Some(database) = database {
                return Err(StartFailure::with_database(
                    error,
                    database.stop(Duration::from_secs(2)).await,
                ));
            }
            return Err(error.into());
        }
        let process = blocking(move || {
            project.ensure_current()?;
            cwd.ensure_current()?;
            drop(http_reservation);
            let process = ManagedProcess::spawn(launch).map_err(process_fault)?;
            Ok((project, cwd, file, process))
        })
        .await;
        let (project, _cwd, _file, mut process) = match process {
            Ok(process) => process,
            Err(error) => {
                if let Some(database) = database {
                    return Err(StartFailure::with_database(
                        error,
                        database.stop(Duration::from_secs(2)).await,
                    ));
                }
                return Err(error.into());
            }
        };
        let identity = process.identity().clone();
        let database_identity = database
            .as_ref()
            .map(|database| database.identity().clone());
        let output = process.take_output().map(|output| {
            let mut credentials = vec![credential];
            if let Some(bridge) = &bridge {
                credentials.push(bridge.launch.token.clone());
            }
            if let Some(managed) = &managed_launch {
                credentials.push(managed.storage.token().into());
            }
            self.consume_logs(
                id.to_owned(),
                reservation.session_id.clone(),
                reservation.configuration.logs.clone(),
                credentials,
                output,
            )
        });
        let mut session = Session {
            managed_launch,
            _bridge: bridge,
            id: reservation.session_id.clone(),
            process: Some(process),
            database,
            output,
            configuration: reservation.configuration.clone(),
            exit: None,
            end_reason: None,
            identity: Some(identity),
            database_identity,
            database_port: port,
            log_tail_lost: false,
            database_save_unconfirmed: false,
            process_cleanup: None,
            database_cleanup: None,
            _project: Some(project),
        };
        if session.output.is_none() {
            stop_owned(
                &mut session,
                "startup_cancelled",
                "startup_cancelled_forced",
            )
            .await;
            return Err(StartFailure::with_session(CoreError::internal(), session));
        }
        if session.managed_launch.is_some() {
            let initialized = async {
                loop {
                    if session
                        .process
                        .as_mut()
                        .ok_or_else(CoreError::internal)?
                        .try_wait()
                        .map_err(process_fault)?
                        .is_some()
                    {
                        return Err(CoreError::new(
                            "FRAMEWORK_INITIALIZATION_FAILED",
                            "The real framework exited before initialization or its account prompt; inspect the persisted instance logs",
                            422,
                        ));
                    }
                    if matches!(
                        session
                            .managed_launch
                            .as_ref()
                            .ok_or_else(CoreError::internal)?
                            .notice(false)?
                            .as_deref(),
                        Some("initialized" | "initialized_without_account" | "awaiting_account")
                    ) {
                        return Ok(());
                    }
                    sleep(Duration::from_millis(50)).await;
                }
            };
            let result = tokio::select! {
                _ = cancellation.cancelled() => Err(cancelled()),
                result = timeout(Duration::from_secs(120), initialized) => result.unwrap_or_else(|_| Err(CoreError::new("FRAMEWORK_INITIALIZATION_TIMEOUT", "The real framework did not complete initialization or reach its account prompt within two minutes", 422))),
            };
            if let Err(error) = result {
                stop_owned(
                    &mut session,
                    "startup_cancelled",
                    "startup_cancelled_forced",
                )
                .await;
                return Err(StartFailure::with_session(error, session));
            }
        }
        Ok(session)
    }

    async fn check_start_intent(
        &self,
        id: &str,
        generation: i64,
        cancellation: &CancellationToken,
    ) -> Result<()> {
        if cancellation.is_cancelled() || self.inner.stopping.load(Ordering::Acquire) {
            return Err(cancelled());
        }
        let mut connection = self.pool().acquire().await?;
        check_intent(&detail(&mut connection, id).await?, generation)
    }

    async fn confirm_started(
        &self,
        id: &str,
        reservation: &StartReservation,
        session: &Session,
        work: &Work,
    ) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        check_intent(&detail(&mut transaction, id).await?, reservation.generation)?;
        ensure_work_active(&mut transaction, &work.id).await?;
        if self.inner.stopping.load(Ordering::Acquire) {
            return Err(cancelled());
        }
        let process = session
            .process
            .as_ref()
            .map(ManagedProcess::identity)
            .ok_or_else(CoreError::internal)?;
        let database = session.database.as_ref();
        let database_json = database
            .map(|database| serde_json::to_string(database.identity()))
            .transpose()?;
        let port = database.map(OwnedDatabase::port).or_else(|| {
            (session.configuration.database.mode == "external")
                .then_some(session.configuration.database.port)
        });
        sqlx::query("UPDATE instance_processes SET process=?,database_process=?,database_port=?,reason='running' WHERE session_id=? AND ended_at IS NULL")
            .bind(serde_json::to_string(process)?).bind(database_json).bind(port.map(i64::from)).bind(&session.id).execute(&mut *transaction).await?;
        sqlx::query("UPDATE instances SET observed_state='running' WHERE id=?")
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        let mut started = json!({"sessionId":session.id,"databaseReady":port.is_some()});
        if work.kind == "instance.autoStart" && work.spec["frameworkRestart"] == true {
            started["reason"] = json!("framework_restart_intent");
        }
        record(
            &mut transaction,
            "local",
            "instance.started",
            Some(id),
            Some(&work.id),
            started,
        )
        .await?;
        sqlx::query("UPDATE tasks SET result=? WHERE id=?").bind(json!({"instanceId":id,"sessionId":session.id,"process":process,"databasePort":port}).to_string()).bind(&work.id).execute(&mut *transaction).await?;
        transaction.commit().await?;
        Ok(())
    }

    async fn abort_start(
        &self,
        id: &str,
        session_id: &str,
        work: &Work,
        failure: &mut StartFailure,
    ) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let cleanup = &mut failure.cleanup;
        if let Some(bridge) = &self.inner.bridge {
            bridge.revoke(id, session_id);
        }
        if !cleanup.tree_cleaned && self.inner.lifecycle.get(id)?.is_none() {
            let retained = cleanup.session.take().unwrap_or_else(|| Session {
                managed_launch: None,
                _bridge: None,
                id: session_id.to_owned(),
                process: None,
                database: None,
                output: None,
                configuration: InstanceConfiguration::default(),
                exit: None,
                end_reason: Some("tree_cleanup_unconfirmed"),
                identity: cleanup.process.clone(),
                database_identity: cleanup.database_process.clone(),
                database_port: cleanup.database_port,
                log_tail_lost: cleanup.log_tail_lost,
                database_save_unconfirmed: cleanup
                    .database_cleanup
                    .as_ref()
                    .is_some_and(|stopped| !stopped.saved),
                process_cleanup: None,
                database_cleanup: cleanup.database_cleanup.take(),
                _project: None,
            });
            self.inner.lifecycle.insert(id, retained)?;
        }
        let mut transaction = self.pool().begin().await?;
        let reason = if cleanup.tree_cleaned {
            "start_failed"
        } else {
            "tree_cleanup_unconfirmed"
        };
        let ended = sqlx::query("UPDATE instance_processes SET ended_at=?,reason=?,process=COALESCE(?,process),database_process=COALESCE(?,database_process),database_port=COALESCE(?,database_port) WHERE session_id=? AND ended_at IS NULL")
            .bind(now()).bind(reason).bind(cleanup.process.as_ref().map(serde_json::to_string).transpose()?)
            .bind(cleanup.database_process.as_ref().map(serde_json::to_string).transpose()?).bind(cleanup.database_port.map(i64::from))
            .bind(session_id).execute(&mut *transaction).await?.rows_affected();
        if ended == 0 {
            return Ok(());
        }
        if cleanup.tree_cleaned {
            sqlx::query("DELETE FROM runtime_leases WHERE session_id=?")
                .bind(session_id)
                .execute(&mut *transaction)
                .await?;
        }
        sqlx::query("UPDATE instances SET observed_state=?,desired_state='stopped' WHERE id=?")
            .bind(if cleanup.tree_cleaned {
                "failed"
            } else {
                "unknown"
            })
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        if cleanup.log_tail_lost {
            record(
                &mut transaction,
                "local",
                "instance.logTailLost",
                Some(id),
                Some(&work.id),
                json!({"sessionId":session_id}),
            )
            .await?;
        }
        record(
            &mut transaction,
            "local",
            "instance.startFailed",
            Some(id),
            Some(&work.id),
            json!({"sessionId":session_id,"reason":reason,"treeCleanupConfirmed":cleanup.tree_cleaned,"logTailLost":cleanup.log_tail_lost}),
        )
        .await?;
        transaction.commit().await?;
        Ok(())
    }

    async fn finish_session(
        &self,
        id: &str,
        session: &Session,
        task: Option<&str>,
        unexpected: bool,
    ) -> Result<()> {
        let at = now();
        let exit = session
            .exit
            .as_ref()
            .and_then(|exit| exit.code)
            .map(i64::from);
        let mut reason = session.end_reason.unwrap_or("unknown_exit");
        if unexpected && reason == "unknown_exit" {
            reason = if let Some(managed) = &session.managed_launch {
                match (managed.notice(true), exit) {
                    (Ok(Some(intent)), Some(0)) if intent == "restart" => {
                        "framework_restart_intent"
                    }
                    (Ok(Some(intent)), Some(255)) if intent == "shutdown" => {
                        "framework_shutdown_intent"
                    }
                    (Err(error), _) => {
                        tracing::warn!(code=%error.code, instance_id=id, "Managed restart notice failed authentication");
                        reason
                    }
                    _ => reason,
                }
            } else {
                self.inner
                    .bridge
                    .as_ref()
                    .and_then(|bridge| {
                        let runtime = bridge.status(id)?.runtime_id?;
                        bridge.history(id, 0).into_iter().rev().find(|notice| {
                            notice.session_id == session.id
                                && notice.runtime_id.as_deref() == Some(&runtime)
                                && (0..=10_000).contains(&at.saturating_sub(notice.timestamp))
                                && matches!(
                                    notice.kind.as_str(),
                                    "restart_intent" | "shutdown_intent"
                                )
                        })
                    })
                    .map_or(reason, |notice| {
                        if notice.kind == "restart_intent" {
                            "framework_restart_intent"
                        } else {
                            "framework_shutdown_intent"
                        }
                    })
            };
        }
        if let Some(bridge) = &self.inner.bridge {
            bridge.revoke(id, &session.id);
        }
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let row = detail(&mut transaction, id).await?;
        let ended = sqlx::query("UPDATE instance_processes SET ended_at=?,exit_code=?,reason=?,process=?,database_process=?,database_port=? WHERE session_id=? AND (ended_at IS NULL OR (reason='tree_cleanup_unconfirmed' AND ?!='tree_cleanup_unconfirmed'))")
            .bind(at).bind(exit).bind(reason).bind(session.identity.as_ref().map(serde_json::to_string).transpose()?)
            .bind(session.database_identity.as_ref().map(serde_json::to_string).transpose()?)
            .bind(session.database_port.map(i64::from)).bind(&session.id).bind(reason).execute(&mut *transaction).await?.rows_affected();
        if ended == 0 {
            if reason == "tree_cleanup_unconfirmed" {
                let restored = sqlx::query("UPDATE instances SET observed_state='unknown',desired_state='stopped' WHERE id=? AND (observed_state!='unknown' OR desired_state!='stopped') AND EXISTS(SELECT 1 FROM instance_processes pending WHERE pending.instance_id=instances.id AND pending.session_id=? AND pending.reason='tree_cleanup_unconfirmed' AND pending.ended_at IS NOT NULL AND NOT EXISTS(SELECT 1 FROM instance_processes newer WHERE newer.instance_id=pending.instance_id AND newer.generation>pending.generation))")
                    .bind(id).bind(&session.id).execute(&mut *transaction).await?.rows_affected();
                if restored != 0 {
                    sqlx::query("UPDATE instance_details SET restart_at=NULL WHERE instance_id=?")
                        .bind(id)
                        .execute(&mut *transaction)
                        .await?;
                    transaction.commit().await?;
                }
            }
            return Ok(());
        }
        if session.log_tail_lost {
            record(
                &mut transaction,
                "local",
                "instance.logTailLost",
                Some(id),
                task,
                json!({"sessionId":session.id}),
            )
            .await?;
        }
        if reason != "tree_cleanup_unconfirmed" {
            sqlx::query("DELETE FROM runtime_leases WHERE session_id=?")
                .bind(&session.id)
                .execute(&mut *transaction)
                .await?;
        }
        let wants_running = row.try_get::<&str, _>("desired_state")? == "running";
        let mut next = if unexpected && wants_running && reason != "framework_shutdown_intent" {
            "failed"
        } else {
            "stopped"
        };
        let mut restart_at = None;
        let policy = &session.configuration.restart;
        if reason == "tree_cleanup_unconfirmed" {
            next = "unknown";
        }
        if reason != "tree_cleanup_unconfirmed"
            && unexpected
            && reason != "framework_shutdown_intent"
            && (policy.enabled || reason == "framework_restart_intent")
            && wants_running
            && !self.inner.stopping.load(Ordering::Acquire)
        {
            sqlx::query(
                "DELETE FROM instance_restart_history WHERE instance_id=? AND timestamp<=?",
            )
            .bind(id)
            .bind(at - (policy.window_seconds as i64 * 1000))
            .execute(&mut *transaction)
            .await?;
            let attempts: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM instance_restart_history WHERE instance_id=?",
            )
            .bind(id)
            .fetch_one(&mut *transaction)
            .await?;
            if let Some(delay) = restart_delay(policy, attempts as u32) {
                next = "backoff";
                restart_at = Some(at + delay as i64);
                sqlx::query(
                    "INSERT INTO instance_restart_history(instance_id,timestamp) VALUES (?,?)",
                )
                .bind(id)
                .bind(at)
                .execute(&mut *transaction)
                .await?;
            } else {
                sqlx::query("UPDATE instance_processes SET reason='crash_loop' WHERE session_id=?")
                    .bind(&session.id)
                    .execute(&mut *transaction)
                    .await?;
                reason = "crash_loop";
            }
        }
        sqlx::query("UPDATE instance_details SET restart_at=? WHERE instance_id=?")
            .bind(restart_at)
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        sqlx::query("UPDATE instances SET observed_state=?,desired_state=? WHERE id=?")
            .bind(next)
            .bind(if restart_at.is_some() {
                "running"
            } else {
                "stopped"
            })
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        record(
            &mut transaction,
            "local",
            if unexpected {
                "instance.exited"
            } else {
                "instance.stopped"
            },
            Some(id),
            task,
            json!({"sessionId":session.id,"reason":reason,"exitCode":exit,"restartAt":restart_at}),
        )
        .await?;
        crate::protection::queue_one(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(())
    }

    pub(crate) async fn read_instance_redis(
        &self,
        id: &str,
        action: &str,
        body: Value,
    ) -> Result<Value> {
        self.instance_redis_action(id, action, body, None).await
    }

    pub(crate) async fn write_instance_redis(
        &self,
        id: &str,
        body: Value,
        key: &str,
    ) -> Result<Value> {
        use crate::instance_database::redis_admin::write;
        if let Some(receipt) = write::replay(self, id, &body, key).await? {
            return Ok(receipt);
        }
        self.instance_redis_action(id, "write", body, Some(key))
            .await
    }

    async fn instance_redis_action(
        &self,
        id: &str,
        action: &str,
        body: Value,
        key: Option<&str>,
    ) -> Result<Value> {
        use crate::instance_database::redis_admin::{Unavailable, run, unavailable_status, write};

        let unavailable = |reason| {
            if action == "status" {
                unavailable_status(reason)
            } else {
                Err(CoreError::conflict(
                    "REDIS_PRIVATE_DATABASE_REQUIRED",
                    "This operation requires the running Redis server exclusively owned by this instance",
                ))
            }
        };
        let mut connection = self.pool().acquire().await?;
        let row = detail(&mut connection, id).await?;
        drop(connection);
        let settings = configuration(&row)?;
        match settings.database.mode.as_str() {
            "disabled" => return unavailable(Unavailable::DatabaseDisabled),
            "external" => return unavailable(Unavailable::ExternalOwnership),
            "managed" if !cfg!(windows) => return unavailable(Unavailable::PlatformNotVerified),
            "managed" => {}
            _ => return Err(CoreError::internal()),
        }
        if row.try_get::<&str, _>("observed_state")? != "running" {
            return unavailable(Unavailable::NotRunning);
        }
        let Some(live) = self.inner.lifecycle.get(id)? else {
            return unavailable(Unavailable::NotRunning);
        };
        let session = live.try_lock().map_err(|_| {
            CoreError::new(
                "INSTANCE_BUSY",
                "The active session is being inspected or stopped",
                429,
            )
        })?;
        let Some(database) = session
            .database
            .as_ref()
            .filter(|_| session.end_reason.is_none())
        else {
            return unavailable(Unavailable::NotRunning);
        };
        match action {
            "write-preview" => write::preview(database, id, &session.id, body).await,
            "write" => {
                write::apply(
                    self,
                    database,
                    id,
                    &session.id,
                    body,
                    key.ok_or_else(CoreError::internal)?,
                )
                .await
            }
            _ => run(database, action, body).await,
        }
    }

    pub(crate) async fn read_process(&self, id: &str) -> Result<Value> {
        let mut transaction = self.pool().begin().await?;
        let row = detail(&mut transaction, id).await?;
        let process = sqlx::query(
            "SELECT * FROM instance_processes WHERE instance_id=? ORDER BY generation DESC LIMIT 1",
        )
        .bind(id)
        .fetch_optional(&mut *transaction)
        .await?;
        transaction.commit().await?;
        let mut value = json!({"state":row.try_get::<String,_>("observed_state")?,"desiredState":row.try_get::<String,_>("desired_state")?,"sessionId":null,"generation":row.try_get::<i64,_>("operation_generation")?,"process":null,"databaseProcess":null,"databasePort":null,"runtimeIds":[],"startedAt":null,"endedAt":null,"exitCode":null,"reason":null,"restartAt":row.try_get::<Option<i64>,_>("restart_at")?});
        if let Some(process) = process {
            value["sessionId"] = process.try_get::<String, _>("session_id")?.into();
            value["process"] = json_column(&process, "process")?;
            value["databaseProcess"] = json_column(&process, "database_process")?;
            value["databasePort"] = json!(process.try_get::<Option<i64>, _>("database_port")?);
            value["runtimeIds"] = json_column(&process, "runtime_ids")?;
            value["startedAt"] = json!(process.try_get::<i64, _>("started_at")?);
            value["endedAt"] = json!(process.try_get::<Option<i64>, _>("ended_at")?);
            value["exitCode"] = json!(process.try_get::<Option<i64>, _>("exit_code")?);
            value["reason"] = process.try_get::<String, _>("reason")?.into();
        }
        if let Some(live) = self.inner.lifecycle.get(id)?
            && let Ok(session) = live.try_lock()
            && session.end_reason.is_none()
            && value["sessionId"] == session.id
            && let Some(launch) = &session.managed_launch
            && let Ok(Some(phase)) = launch.notice(false)
        {
            value["frameworkPhase"] = phase.into();
        }
        Ok(value)
    }

    pub(crate) async fn read_instance_metrics(&self, id: &str) -> Result<Value> {
        let mut connection = self.pool().acquire().await?;
        detail(&mut connection, id).await?;
        drop(connection);
        let live = self.inner.lifecycle.get(id)?.ok_or_else(no_session)?;
        let session = live.try_lock().map_err(|_| no_session())?;
        let mut stats = session
            .process
            .as_ref()
            .ok_or_else(no_session)?
            .stats()
            .map_err(process_fault)?;
        if stats.processes.len() > 256 {
            stats.complete = false;
            stats.processes.truncate(256);
            stats
                .limitations
                .push("Process identity list was truncated to 256 entries".into());
        }
        let mut result = serde_json::to_value(stats)?;
        result["sessionId"] = session.id.clone().into();
        result["sampleAt"] = now().into();
        Ok(result)
    }

    pub(crate) fn terminal_input(&self, id: &str, session_id: &str, bytes: &[u8]) -> Result<()> {
        self.with_terminal(id, session_id, |process| process.write_input(bytes))
    }

    pub(crate) fn terminal_resize(
        &self,
        id: &str,
        session_id: &str,
        columns: u16,
        rows: u16,
    ) -> Result<()> {
        self.with_terminal(id, session_id, |process| {
            process.resize(TerminalSize { columns, rows })
        })
    }

    fn with_terminal(
        &self,
        id: &str,
        session_id: &str,
        operation: impl FnOnce(&mut ManagedProcess) -> io::Result<()>,
    ) -> Result<()> {
        if !valid_id(id) || !valid_id(session_id) {
            return Err(CoreError::invalid("Invalid terminal identity"));
        }
        let live = self.inner.lifecycle.get(id)?.ok_or_else(no_session)?;
        let mut session = live.try_lock().map_err(|_| no_session())?;
        if session.id != session_id || session.end_reason.is_some() {
            return Err(no_session());
        }
        let process = session.process.as_mut().ok_or_else(no_session)?;
        if process.try_wait().map_err(process_fault)?.is_some() {
            return Err(no_session());
        }
        operation(process).map_err(process_fault)
    }
}

pub(crate) async fn verify_previous_owner(
    connection: &mut SqliteConnection,
    id: &str,
) -> Result<()> {
    let previous = sqlx::query("SELECT process,database_process,reason FROM instance_processes WHERE instance_id=? ORDER BY generation DESC LIMIT 1").bind(id).fetch_optional(connection).await?;
    if let Some(previous) = previous
        && matches!(
            previous.try_get::<&str, _>("reason")?,
            "owner_interrupted" | "tree_cleanup_unconfirmed"
        )
    {
        if previous.try_get::<&str, _>("reason")? == "tree_cleanup_unconfirmed"
            || previous.try_get::<Option<String>, _>("process")?.is_none()
        {
            return Err(orphan());
        }
        if !cfg!(windows) {
            return Err(orphan());
        }
        for column in ["process", "database_process"] {
            if let Some(encoded) = previous.try_get::<Option<String>, _>(column)? {
                let identity: ProcessIdentity = serde_json::from_str(&encoded)?;
                if matches_identity(&identity).unwrap_or(true) {
                    return Err(orphan());
                }
            }
        }
    }
    Ok(())
}

pub(crate) async fn bound(
    connection: &mut SqliteConnection,
    id: &str,
    provider: &str,
    required: bool,
) -> Result<Option<Installed>> {
    let runtime = sqlx::query_scalar::<_, String>("SELECT runtime_id FROM runtime_bindings WHERE provider=? AND scope IN (?, '') ORDER BY scope='' LIMIT 1")
        .bind(provider).bind(id).fetch_optional(&mut *connection).await?;
    match runtime {
        Some(runtime) => Ok(Some(managed_runtime(connection, &runtime, provider).await?)),
        None if required => Err(CoreError::new(
            "RUNTIME_BINDING_REQUIRED",
            "Select a healthy managed runtime before starting the instance",
            422,
        )),
        None => Ok(None),
    }
}

fn set_search_path(
    node: &std::path::Path,
    tools: Vec<std::path::PathBuf>,
    environment: &mut BTreeMap<String, String>,
) -> Result<()> {
    let mut paths = vec![node.parent().ok_or_else(CoreError::internal)?.to_owned()];
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
        let mut buffer = [0u16; 32768];
        // SAFETY: the writable buffer has the indicated number of UTF-16 units.
        let length =
            unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
        if length == 0 || length >= buffer.len() {
            return Err(CoreError::internal());
        }
        let system = String::from_utf16(&buffer[..length]).map_err(|_| CoreError::internal())?;
        environment.insert("COMSPEC".into(), format!(r"{system}\cmd.exe"));
        environment.insert("PATHEXT".into(), ".COM;.EXE;.BAT;.CMD".into());
        paths.push(system.into());
    }
    paths.extend(tools);
    #[cfg(windows)]
    for path in &mut paths {
        if let Some(ordinary) = path.to_str().and_then(|value| value.strip_prefix(r"\\?\")) {
            *path = ordinary.into();
        }
    }
    // inherited(false) never includes PATH. Do not import the owner's search path here.
    if let Some(existing) = environment.get("PATH") {
        paths.extend(std::env::split_paths(existing));
    }
    let path = std::env::join_paths(paths)
        .map_err(|_| CoreError::invalid("The runtime search path is invalid"))?;
    environment.insert("PATH".into(), path.to_string_lossy().into_owned());
    Ok(())
}

fn inherited(enabled: bool) -> BTreeMap<String, String> {
    let mut values = operating_environment();
    if enabled {
        values.extend(
            [
                "LANG",
                "LC_ALL",
                "LC_CTYPE",
                "TZ",
                "TERM",
                "COLORTERM",
                "PATH",
                "HOME",
                "USERPROFILE",
                "APPDATA",
                "LOCALAPPDATA",
            ]
            .into_iter()
            .filter_map(|name| {
                std::env::var(name)
                    .ok()
                    .filter(|value| value.len() <= 32767)
                    .map(|value| (name.to_owned(), value))
            }),
        );
    }
    values
}

pub(crate) fn operating_environment() -> BTreeMap<String, String> {
    ["SYSTEMROOT", "WINDIR", "TMP", "TEMP", "TMPDIR"]
        .into_iter()
        .filter_map(|name| {
            std::env::var(name)
                .ok()
                .filter(|value| value.len() <= 4096)
                .map(|value| (name.to_owned(), value))
        })
        .collect()
}

async fn stop_owned(session: &mut Session, normal: &'static str, forced: &'static str) {
    let mut cooperative = false;
    let had_process = session.process.is_some();
    if let Some(process) = session.process.as_mut() {
        let grace = Duration::from_millis(session.configuration.restart.stop_timeout_ms);
        let deadline = Instant::now() + grace;
        let _ = process.request_interrupt();
        loop {
            match process.try_wait() {
                Ok(Some(exit)) => {
                    session.exit = Some(exit);
                    cooperative = true;
                    break;
                }
                Err(_) => break,
                Ok(None) if Instant::now() >= deadline => break,
                Ok(None) => sleep(Duration::from_millis(30)).await,
            }
        }
    }
    if had_process && session.end_reason != Some("tree_cleanup_unconfirmed") {
        session.end_reason = Some(if cooperative { normal } else { forced });
    }
    end_owned(session).await;
}

fn stop_result(session: &Session) -> Result<()> {
    match session.end_reason {
        Some("tree_cleanup_unconfirmed") => Err(orphan()),
        Some("database_shutdown_unconfirmed") => Err(CoreError::new(
            "DATABASE_SHUTDOWN_UNCONFIRMED",
            "The owned process trees exited but the private database save could not be confirmed",
            422,
        )),
        _ => Ok(()),
    }
}

async fn end_owned(session: &mut Session) {
    let recovering = session.end_reason == Some("tree_cleanup_unconfirmed");
    let mut attempted = false;
    let cleanup = if let Some(process) = session.process.take() {
        Some(cleanup_process(process, session.output.take(), Duration::from_secs(8)).await)
    } else if let Some(cleanup) = session.process_cleanup.take() {
        Some(retry_cleanup(cleanup, Duration::from_secs(8)).await)
    } else {
        None
    };
    if let Some(cleanup) = cleanup {
        attempted = true;
        if session.exit.is_none() {
            session.exit = cleanup.exit.clone();
        }
        session.log_tail_lost |= !cleanup.output_complete;
        if !cleanup.tree_cleaned {
            tracing::error!("Owned process tree cleanup could not be confirmed");
            session.end_reason = Some("tree_cleanup_unconfirmed");
            session.process_cleanup = Some(cleanup);
        }
    }
    let stopped = if let Some(database) = session.database.take() {
        Some(database.stop(Duration::from_secs(5)).await)
    } else if let Some(stopped) = session.database_cleanup.take() {
        Some(stopped.retry().await)
    } else {
        None
    };
    if let Some(stopped) = stopped {
        attempted = true;
        session.log_tail_lost |= !stopped.cleanup.output_complete;
        session.database_save_unconfirmed |= !stopped.saved;
        if !stopped.cleanup.tree_cleaned {
            tracing::error!("Owned database process tree cleanup could not be confirmed");
            session.end_reason = Some("tree_cleanup_unconfirmed");
            session.database_cleanup = Some(stopped);
        }
    }
    if recovering
        && attempted
        && session.process_cleanup.is_none()
        && session.database_cleanup.is_none()
        && session.end_reason == Some("tree_cleanup_unconfirmed")
    {
        session.end_reason = Some("cleanup_recovered");
    }
    if session.database_save_unconfirmed
        && !matches!(
            session.end_reason,
            Some("tree_cleanup_unconfirmed" | "database_exited")
        )
    {
        tracing::warn!("Private database cooperative save could not be confirmed");
        session.end_reason = Some("database_shutdown_unconfirmed");
    }
    if let Some(output) = session.output.take() {
        session.log_tail_lost |= !drain_output(output, Duration::from_secs(8)).await;
    }
}

async fn drain_output(mut output: JoinHandle<()>, deadline: Duration) -> bool {
    match timeout(deadline, &mut output).await {
        Ok(Ok(())) => true,
        Ok(Err(_)) => false,
        Err(_) => {
            output.abort();
            let _ = output.await;
            false
        }
    }
}

pub(crate) async fn cleanup_process(
    mut process: ManagedProcess,
    output: Option<JoinHandle<()>>,
    drain_deadline: Duration,
) -> ProcessCleanup {
    let identity = process.identity().clone();
    let mut closing = tokio::task::spawn_blocking(move || {
        let tree_cleaned = process.terminate_tree().is_ok();
        let exit = process.try_wait().ok().flatten();
        process.close_terminal();
        (process, tree_cleaned, exit)
    });
    let draining = async {
        match output {
            Some(output) => drain_output(output, drain_deadline).await,
            None => false,
        }
    };
    let (closed, mut output_complete) = tokio::join!(
        timeout(drain_deadline + Duration::from_secs(6), &mut closing),
        draining
    );
    match closed {
        Ok(Ok((process, tree_cleaned, exit))) => {
            output_complete &= process.output_error().is_none();
            if !output_complete {
                tracing::warn!("Owned process terminal tail could not be delivered completely");
            }
            let closing = retain_or_drop(process, tree_cleaned).await;
            ProcessCleanup {
                identity,
                exit,
                tree_cleaned,
                output_complete,
                closing,
            }
        }
        Err(_) => {
            tracing::error!(
                "Owned process terminal closure could not be confirmed before its deadline"
            );
            ProcessCleanup {
                identity,
                exit: None,
                tree_cleaned: false,
                output_complete,
                closing: Some(ProcessClosing::Waiting(closing)),
            }
        }
        Ok(Err(_)) => ProcessCleanup {
            identity,
            exit: None,
            tree_cleaned: false,
            output_complete: false,
            closing: None,
        },
    }
}

async fn retain_or_drop(process: ManagedProcess, tree_cleaned: bool) -> Option<ProcessClosing> {
    if tree_cleaned {
        let _ = tokio::task::spawn_blocking(move || drop(process)).await;
        None
    } else {
        Some(ProcessClosing::Ready(process))
    }
}

pub(crate) async fn retry_cleanup(
    mut cleanup: ProcessCleanup,
    deadline: Duration,
) -> ProcessCleanup {
    let Some(closing) = cleanup.closing.take() else {
        return cleanup;
    };
    let mut pending = match closing {
        ProcessClosing::Waiting(pending) => pending,
        ProcessClosing::Ready(mut process) => tokio::task::spawn_blocking(move || {
            let tree_cleaned = process.terminate_tree().is_ok();
            let exit = process.try_wait().ok().flatten();
            process.close_terminal();
            (process, tree_cleaned, exit)
        }),
    };
    match timeout(deadline, &mut pending).await {
        Ok(Ok((process, tree_cleaned, exit))) => {
            cleanup.tree_cleaned = tree_cleaned;
            cleanup.exit = cleanup.exit.or(exit);
            cleanup.output_complete &= process.output_error().is_none();
            cleanup.closing = retain_or_drop(process, tree_cleaned).await;
        }
        Err(_) => cleanup.closing = Some(ProcessClosing::Waiting(pending)),
        Ok(Err(_)) => cleanup.output_complete = false,
    }
    cleanup
}

fn json_column(row: &SqliteRow, column: &str) -> Result<Value> {
    Ok(row
        .try_get::<Option<String>, _>(column)?
        .map(|text| serde_json::from_str(&text))
        .transpose()?
        .unwrap_or(Value::Null))
}

fn check_intent(row: &SqliteRow, expected: i64) -> Result<()> {
    if row.try_get::<i64, _>("operation_generation")? != expected {
        return Err(stale());
    }
    Ok(())
}

fn restart_delay(policy: &RestartPolicy, attempts: u32) -> Option<u64> {
    (attempts < policy.max_attempts).then(|| {
        policy
            .base_delay_ms
            .saturating_mul(1u64 << attempts.min(32))
            .min(policy.max_delay_ms)
    })
}

fn active() -> CoreError {
    CoreError::conflict(
        "INSTANCE_ACTIVE",
        "This instance already owns or awaits a process session",
    )
}
fn stale() -> CoreError {
    CoreError::conflict(
        "STALE_INSTANCE_ACTION",
        "A later instance intent superseded this action",
    )
}
fn no_session() -> CoreError {
    CoreError::conflict(
        "SESSION_NOT_ACTIVE",
        "The requested instance terminal or metrics session is not active",
    )
}
fn orphan() -> CoreError {
    CoreError::conflict(
        "OWNER_RECONCILIATION_REQUIRED",
        "The former owner's process exit cannot be confirmed; do not start another copy",
    )
}

pub(crate) fn process_fault(error: io::Error) -> CoreError {
    match error.kind() {
        io::ErrorKind::WouldBlock => CoreError::new(
            "TERMINAL_BACKPRESSURE",
            "The owned terminal input queue is full; retry later",
            429,
        ),
        io::ErrorKind::Unsupported => CoreError::new(
            "PROCESS_OPERATION_UNSUPPORTED",
            "The platform does not provide this process operation",
            422,
        ),
        _ => CoreError::new(
            "PROCESS_OPERATION_FAILED",
            "The operating system could not complete the owned process operation",
            422,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, path::Path};

    const INSTANCE_FIXTURE: &str = "b3000000000000000000000000000001";
    const SESSION_FIXTURE: &str = "b3000000000000000000000000000002";
    const RUNTIME_FIXTURE: &str = "b3000000000000000000000000000003";
    const TASK_FIXTURE: &str = "b3000000000000000000000000000004";

    #[cfg(windows)]
    #[test]
    fn private_search_path_contains_windows_shell_without_inheriting_user_path() {
        let mut env = inherited(false);
        assert!(!env.contains_key("PATH"));
        set_search_path(Path::new(r"C:\月见 Node\node.exe"), vec![], &mut env).unwrap();
        let paths = std::env::split_paths(&env["PATH"]).collect::<Vec<_>>();
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[0], Path::new(r"C:\月见 Node"));
        assert_eq!(paths[1].join("cmd.exe"), Path::new(&env["COMSPEC"]));
        assert!(paths[1].join("cmd.exe").is_file());
        assert!(env["PATHEXT"].contains(".CMD"));
    }

    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "Runs the selected Node, Git and pnpm commands inside a private Windows launch"]
    async fn private_launch_can_resolve_framework_plugin_commands() {
        let temporary = tempfile::tempdir().unwrap();
        let owner =
            tsukimi_local::LocalOwner::acquire(&temporary.path().join("月见 private")).unwrap();
        let storage = tsukimi_runtime::ManagedLaunchStorage::prepare(
            owner.root(),
            INSTANCE_FIXTURE,
            SESSION_FIXTURE,
            b"export {};",
        )
        .unwrap();
        let node = std::path::PathBuf::from(std::env::var_os("TSUKIMI_RUNTIME_NODE").unwrap());
        let git = std::path::PathBuf::from(std::env::var_os("TSUKIMI_RUNTIME_GIT").unwrap());
        let script = std::path::PathBuf::from(std::env::var_os("TSUKIMI_RUNTIME_PNPM").unwrap());
        let mut env = inherited(false);
        env.extend(storage.environment().clone());
        let bin = storage
            .prepare_pnpm_command(&node, &script, &mut env)
            .unwrap();
        set_search_path(&node, vec![git.parent().unwrap().to_owned(), bin], &mut env).unwrap();
        let result = std::process::Command::new(&node)
            .env_clear().envs(env).current_dir(temporary.path())
            .args(["-e", r#"const exec = require('node:child_process').execSync;
for (const cmd of ['git --version', 'pnpm --version']) console.log(exec(cmd, {encoding:'utf8'}).trim());"#])
            .output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let stdout = String::from_utf8_lossy(&result.stdout);
        assert!(
            stdout.contains("git version") && stdout.contains("10.32.1"),
            "{stdout}"
        );
    }

    async fn cleanup_state_fixture(engine: &Engine, project: &Path) -> ProjectRoot {
        std::fs::create_dir(project).unwrap();
        let project = ProjectRoot::open(project).unwrap();
        sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES (?,'Cleanup report fixture','custom',?,'{}','running','starting','unavailable',0)")
            .bind(INSTANCE_FIXTURE).bind(project.path().to_str().unwrap()).execute(engine.pool()).await.unwrap();
        sqlx::query("INSERT INTO instance_details(instance_id,canonical_key,inspection,configuration,operation_generation,updated_at) VALUES (?,?,'{}',?,1,0)")
            .bind(INSTANCE_FIXTURE).bind(project.identity()).bind(serde_json::to_string(&InstanceConfiguration::default()).unwrap()).execute(engine.pool()).await.unwrap();
        sqlx::query("INSERT INTO runtime_inventory(id,provider,version,target,location,ownership,created_at) VALUES (?,'node','fixture','fixture','fixture-runtime-never-executed','custom',0)")
            .bind(RUNTIME_FIXTURE).execute(engine.pool()).await.unwrap();
        sqlx::query("INSERT INTO instance_processes(session_id,instance_id,generation,runtime_ids,started_at,reason,owner_generation) VALUES (?,?,1,'[]',0,'starting','fixture-owner')")
            .bind(SESSION_FIXTURE).bind(INSTANCE_FIXTURE).execute(engine.pool()).await.unwrap();
        sqlx::query("INSERT INTO runtime_leases(instance_id,session_id,runtime_id) VALUES (?,?,?)")
            .bind(INSTANCE_FIXTURE)
            .bind(SESSION_FIXTURE)
            .bind(RUNTIME_FIXTURE)
            .execute(engine.pool())
            .await
            .unwrap();
        sqlx::query("INSERT INTO tasks(id,kind,state,attempt,resource,actor,spec,completed,total,created_at,updated_at) VALUES (?,'instance.start','running',1,?,'local','{}',0,1,0,0)")
            .bind(TASK_FIXTURE).bind(format!("instance:{INSTANCE_FIXTURE}")).execute(engine.pool()).await.unwrap();
        project
    }

    fn cleanup_work_fixture() -> Work {
        Work {
            id: TASK_FIXTURE.into(),
            actor: "local".into(),
            kind: "instance.start".into(),
            spec: json!({}),
        }
    }

    fn cleanup_process_fixture(directory: &Path, mode: &str) -> ManagedProcess {
        let mut environment = operating_environment();
        environment.insert("TSUKIMI_CLEANUP_FIXTURE".into(), mode.into());
        ManagedProcess::spawn_piped(LaunchSpec {
            executable: std::env::current_exe().unwrap(),
            allow_windows_executable_hardlinks: false,
            arguments: vec![
                "--exact".into(),
                "lifecycle::tests::cleanup_child_entry".into(),
                "--ignored".into(),
                "--nocapture".into(),
            ],
            cwd: directory.canonicalize().unwrap(),
            environment,
            inherit_environment: false,
            terminal_size: TerminalSize::default(),
        })
        .unwrap()
    }

    async fn wait_fixture_exit(process: &mut ManagedProcess) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = process.try_wait().unwrap() {
                assert!(status.success());
                return;
            }
            assert!(Instant::now() < deadline, "Cleanup fixture did not exit");
            sleep(Duration::from_millis(10)).await;
        }
    }

    #[tokio::test]
    async fn failed_exit_commit_does_not_skip_other_owned_sessions() {
        let temporary = tempfile::tempdir().unwrap();
        let engine = Engine::open(temporary.path()).await.unwrap();
        engine.inner.stopping.store(true, Ordering::Release);
        let config = serde_json::to_string(&InstanceConfiguration::default()).unwrap();
        sqlx::query("INSERT INTO runtime_inventory(id,provider,version,target,location,ownership,created_at) VALUES (?,'node','fixture','fixture','monitor-runtime-never-executed','custom',0)")
            .bind(RUNTIME_FIXTURE).execute(engine.pool()).await.unwrap();
        for name in ["first-monitor-child", "second-monitor-child"] {
            let instance = identifier();
            let session = identifier();
            let project_path = temporary.path().join(name);
            std::fs::create_dir(&project_path).unwrap();
            let project = ProjectRoot::open(&project_path).unwrap();
            let mut process = cleanup_process_fixture(project.path(), "small");
            wait_fixture_exit(&mut process).await;
            let identity = process.identity().clone();
            sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES (?,?,'custom',?,'{}','stopped','running','unavailable',0)")
                .bind(&instance).bind(name).bind(project.path().to_str().unwrap()).execute(engine.pool()).await.unwrap();
            sqlx::query("INSERT INTO instance_details(instance_id,canonical_key,inspection,configuration,operation_generation,updated_at) VALUES (?,?,'{}',?,1,0)")
                .bind(&instance).bind(project.identity()).bind(&config).execute(engine.pool()).await.unwrap();
            sqlx::query("INSERT INTO instance_processes(session_id,instance_id,generation,runtime_ids,started_at,reason,owner_generation,process) VALUES (?,?,1,'[]',0,'running',?,?)")
                .bind(&session).bind(&instance).bind(&engine.inner.owner_generation).bind(serde_json::to_string(&identity).unwrap()).execute(engine.pool()).await.unwrap();
            sqlx::query(
                "INSERT INTO runtime_leases(instance_id,session_id,runtime_id) VALUES (?,?,?)",
            )
            .bind(&instance)
            .bind(&session)
            .bind(RUNTIME_FIXTURE)
            .execute(engine.pool())
            .await
            .unwrap();
            engine
                .inner
                .lifecycle
                .insert(
                    &instance,
                    Session {
                        managed_launch: None,
                        _bridge: None,
                        id: session,
                        process: Some(process),
                        database: None,
                        output: None,
                        configuration: InstanceConfiguration::default(),
                        exit: None,
                        end_reason: None,
                        identity: Some(identity),
                        database_identity: None,
                        database_port: None,
                        log_tail_lost: false,
                        database_save_unconfirmed: false,
                        process_cleanup: None,
                        database_cleanup: None,
                        _project: Some(project),
                    },
                )
                .unwrap();
        }
        let entries = engine.inner.lifecycle.entries().unwrap();
        let blocked = &entries[0].0;
        let independent = &entries[1].0;
        sqlx::query("CREATE TABLE phase08_exit_block(instance_id TEXT PRIMARY KEY)")
            .execute(engine.pool())
            .await
            .unwrap();
        sqlx::query("INSERT INTO phase08_exit_block VALUES (?)")
            .bind(blocked)
            .execute(engine.pool())
            .await
            .unwrap();
        sqlx::query("CREATE TRIGGER phase08_fail_one_exit BEFORE UPDATE OF ended_at ON instance_processes WHEN NEW.instance_id IN (SELECT instance_id FROM phase08_exit_block) BEGIN SELECT RAISE(ABORT,'isolated test exit commit fault'); END")
            .execute(engine.pool()).await.unwrap();
        assert!(engine.poll_instances().await.is_err());
        assert!(engine.inner.lifecycle.get(blocked).unwrap().is_some());
        assert!(engine.inner.lifecycle.get(independent).unwrap().is_none());
        let remaining: Vec<String> = sqlx::query_scalar("SELECT instance_id FROM runtime_leases")
            .fetch_all(engine.pool())
            .await
            .unwrap();
        assert_eq!(&remaining, std::slice::from_ref(blocked));
        sqlx::query("DROP TRIGGER phase08_fail_one_exit")
            .execute(engine.pool())
            .await
            .unwrap();
        engine.poll_instances().await.unwrap();
        assert!(engine.inner.lifecycle.entries().unwrap().is_empty());
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runtime_leases")
                .fetch_one(engine.pool())
                .await
                .unwrap(),
            0
        );
        engine.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn scheduled_restart_does_not_publish_a_stop_for_an_exited_root() {
        let temporary = tempfile::tempdir().unwrap();
        let engine = Engine::open(temporary.path()).await.unwrap();
        let project = cleanup_state_fixture(&engine, &temporary.path().join("调度夹具")).await;
        let mut process = cleanup_process_fixture(project.path(), "small");
        wait_fixture_exit(&mut process).await;
        let identity = process.identity().clone();
        sqlx::query("UPDATE instance_processes SET reason='running',owner_generation=?,process=? WHERE session_id=?")
            .bind(&engine.inner.owner_generation).bind(serde_json::to_string(&identity).unwrap()).bind(SESSION_FIXTURE)
            .execute(engine.pool()).await.unwrap();
        sqlx::query("UPDATE instances SET observed_state='running' WHERE id=?")
            .bind(INSTANCE_FIXTURE)
            .execute(engine.pool())
            .await
            .unwrap();
        engine
            .inner
            .lifecycle
            .insert(
                INSTANCE_FIXTURE,
                Session {
                    managed_launch: None,
                    _bridge: None,
                    id: SESSION_FIXTURE.into(),
                    process: Some(process),
                    database: None,
                    output: None,
                    configuration: InstanceConfiguration::default(),
                    exit: None,
                    end_reason: None,
                    identity: Some(identity),
                    database_identity: None,
                    database_port: None,
                    log_tail_lost: false,
                    database_save_unconfirmed: false,
                    process_cleanup: None,
                    database_cleanup: None,
                    _project: Some(project),
                },
            )
            .unwrap();
        let work = Work {
            kind: "instance.restart".into(),
            spec: json!({"instanceId":INSTANCE_FIXTURE,"expectedSessionId":SESSION_FIXTURE,"intentGeneration":1}),
            ..cleanup_work_fixture()
        };
        let rejection = engine
            .stop_instance(INSTANCE_FIXTURE, 1, &work)
            .await
            .unwrap_err();
        assert_eq!(rejection.code, "SCHEDULE_INSTANCE_CHANGED");
        let stale_stop: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM events WHERE instance_id=? AND event_type='instance.stopRequested') OR EXISTS(SELECT 1 FROM instances WHERE id=? AND observed_state='stopping')")
            .bind(INSTANCE_FIXTURE).bind(INSTANCE_FIXTURE).fetch_one(engine.pool()).await.unwrap();
        assert!(!stale_stop);
        engine.shutdown().await.unwrap();
    }

    #[test]
    #[ignore = "Explicit native cleanup child; only invoked by its owning tests"]
    fn cleanup_child_entry() {
        let mode = std::env::var("TSUKIMI_CLEANUP_FIXTURE").expect("explicit cleanup fixture mode");
        let mut output = std::io::stdout().lock();
        match mode.as_str() {
            "burst" => output.write_all("月见".repeat(200000).as_bytes()).unwrap(),
            "small" => output.write_all("月见未消费尾部".as_bytes()).unwrap(),
            _ => panic!("Unknown cleanup fixture mode"),
        }
        output.write_all(b"\nCLEANUP_FIXTURE_COMPLETE\n").unwrap();
        output.flush().unwrap();
    }

    #[tokio::test]
    async fn actual_cleanup_keeps_process_until_slow_output_consumer_reaches_eof() {
        let temporary = tempfile::Builder::new()
            .prefix("月见 tail cleanup ")
            .tempdir()
            .unwrap();
        let mut process = cleanup_process_fixture(temporary.path(), "burst");
        let mut receiver = process.take_output().unwrap();
        let captured = Arc::new(SyncMutex::new(Vec::new()));
        let observed = captured.clone();
        let output = tokio::spawn(async move {
            while let Some(chunk) = receiver.recv().await {
                observed.lock().unwrap().extend(chunk);
                sleep(Duration::from_millis(3)).await;
            }
        });
        wait_fixture_exit(&mut process).await;
        let report = cleanup_process(process, Some(output), Duration::from_secs(5)).await;
        assert!(report.tree_cleaned && report.output_complete);
        assert!(!matches_identity(&report.identity).unwrap());
        let bytes = captured.lock().unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        assert_eq!(text.matches("月见").count(), 200000);
        assert!(text.contains("CLEANUP_FIXTURE_COMPLETE"));
    }

    #[tokio::test]
    async fn actual_stalled_output_is_cancelled_and_tail_loss_is_persisted() {
        let temporary = tempfile::Builder::new()
            .prefix("月见 lost tail ")
            .tempdir()
            .unwrap();
        let engine = Engine::open(temporary.path()).await.unwrap();
        let project = cleanup_state_fixture(&engine, &temporary.path().join("project")).await;
        let mut process = cleanup_process_fixture(project.path(), "small");
        let mut receiver = process.take_output().unwrap();
        let output = tokio::spawn(async move {
            sleep(Duration::from_secs(60)).await;
            while receiver.recv().await.is_some() {}
        });
        wait_fixture_exit(&mut process).await;
        let began = Instant::now();
        let report = cleanup_process(process, Some(output), Duration::from_millis(50)).await;
        assert!(began.elapsed() < Duration::from_secs(3));
        assert!(report.tree_cleaned && !report.output_complete);
        assert!(!matches_identity(&report.identity).unwrap());
        let session = Session {
            managed_launch: None,
            _bridge: None,
            id: SESSION_FIXTURE.into(),
            process: None,
            database: None,
            output: None,
            configuration: InstanceConfiguration::default(),
            exit: report.exit,
            end_reason: Some("manual_stop"),
            identity: Some(report.identity),
            database_identity: None,
            database_port: None,
            log_tail_lost: !report.output_complete,
            database_save_unconfirmed: false,
            process_cleanup: None,
            database_cleanup: None,
            _project: Some(project),
        };
        engine
            .finish_session(INSTANCE_FIXTURE, &session, Some(TASK_FIXTURE), false)
            .await
            .unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM events WHERE event_type='instance.logTailLost'"
            )
            .fetch_one(engine.pool())
            .await
            .unwrap(),
            1
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runtime_leases")
                .fetch_one(engine.pool())
                .await
                .unwrap(),
            0
        );
        engine.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn uncertain_database_cleanup_report_fixture_retains_identity_and_lease() {
        let temporary = tempfile::tempdir().unwrap();
        let engine = Engine::open(temporary.path()).await.unwrap();
        let project = cleanup_state_fixture(&engine, &temporary.path().join("project")).await;
        let identity = ProcessIdentity {
            pid: u32::MAX,
            creation_token: "explicit-unknown-report-fixture".into(),
        };
        let mut failure = StartFailure::with_database(
            CoreError::internal(),
            DatabaseStop {
                saved: false,
                port: 24680,
                storage: None,
                cleanup: ProcessCleanup {
                    identity: identity.clone(),
                    exit: None,
                    tree_cleaned: false,
                    output_complete: false,
                    closing: None,
                },
            },
        );
        engine
            .abort_start(
                INSTANCE_FIXTURE,
                SESSION_FIXTURE,
                &cleanup_work_fixture(),
                &mut failure,
            )
            .await
            .unwrap();
        let row = sqlx::query("SELECT reason,database_process,database_port FROM instance_processes WHERE session_id=?").bind(SESSION_FIXTURE).fetch_one(engine.pool()).await.unwrap();
        assert_eq!(row.get::<String, _>("reason"), "tree_cleanup_unconfirmed");
        assert_eq!(
            serde_json::from_str::<ProcessIdentity>(row.get("database_process")).unwrap(),
            identity
        );
        assert_eq!(row.get::<i64, _>("database_port"), 24680);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runtime_leases")
                .fetch_one(engine.pool())
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT observed_state FROM instances WHERE id=?")
                .bind(INSTANCE_FIXTURE)
                .fetch_one(engine.pool())
                .await
                .unwrap(),
            "unknown"
        );
        assert_eq!(
            verify_previous_owner(
                &mut engine.pool().acquire().await.unwrap(),
                INSTANCE_FIXTURE
            )
            .await
            .unwrap_err()
            .code,
            "OWNER_RECONCILIATION_REQUIRED"
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM events WHERE event_type='instance.logTailLost'"
            )
            .fetch_one(engine.pool())
            .await
            .unwrap(),
            1
        );
        drop(project);
        assert!(
            engine
                .inner
                .lifecycle
                .get(INSTANCE_FIXTURE)
                .unwrap()
                .is_some()
        );
        assert_eq!(
            engine.shutdown().await.unwrap_err().code,
            "OWNER_RECONCILIATION_REQUIRED"
        );
        let reopened = Engine::open(temporary.path()).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runtime_leases")
                .fetch_one(reopened.pool())
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            verify_previous_owner(
                &mut reopened.pool().acquire().await.unwrap(),
                INSTANCE_FIXTURE
            )
            .await
            .unwrap_err()
            .code,
            "OWNER_RECONCILIATION_REQUIRED"
        );
        reopened.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn confirmed_database_cleanup_report_fixture_releases_lease_despite_save_failure() {
        let temporary = tempfile::tempdir().unwrap();
        let engine = Engine::open(temporary.path()).await.unwrap();
        let project = cleanup_state_fixture(&engine, &temporary.path().join("project")).await;
        let mut failure = StartFailure::with_database(
            CoreError::internal(),
            DatabaseStop {
                saved: false,
                port: 24680,
                storage: None,
                cleanup: ProcessCleanup {
                    identity: ProcessIdentity {
                        pid: u32::MAX,
                        creation_token: "explicit-cleaned-report-fixture".into(),
                    },
                    exit: None,
                    tree_cleaned: true,
                    output_complete: true,
                    closing: None,
                },
            },
        );
        engine
            .abort_start(
                INSTANCE_FIXTURE,
                SESSION_FIXTURE,
                &cleanup_work_fixture(),
                &mut failure,
            )
            .await
            .unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, String>(
                "SELECT reason FROM instance_processes WHERE session_id=?"
            )
            .bind(SESSION_FIXTURE)
            .fetch_one(engine.pool())
            .await
            .unwrap(),
            "start_failed"
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runtime_leases")
                .fetch_one(engine.pool())
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT observed_state FROM instances WHERE id=?")
                .bind(INSTANCE_FIXTURE)
                .fetch_one(engine.pool())
                .await
                .unwrap(),
            "failed"
        );
        drop(project);
        engine.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn repeated_stop_of_unknown_cleanup_report_fixture_restores_unknown_state() {
        let temporary = tempfile::tempdir().unwrap();
        let engine = Engine::open(temporary.path()).await.unwrap();
        engine.inner.stopping.store(true, Ordering::Release);
        let project =
            cleanup_state_fixture(&engine, &temporary.path().join("月见 unknown retry")).await;
        let identity = ProcessIdentity {
            pid: u32::MAX,
            creation_token: "explicit-unknown-cleanup-repeat-fixture".into(),
        };
        let mut failure = StartFailure::with_database(
            CoreError::internal(),
            DatabaseStop {
                saved: false,
                port: 24680,
                storage: None,
                cleanup: ProcessCleanup {
                    identity: identity.clone(),
                    exit: None,
                    tree_cleaned: false,
                    output_complete: false,
                    closing: None,
                },
            },
        );
        engine
            .abort_start(
                INSTANCE_FIXTURE,
                SESSION_FIXTURE,
                &cleanup_work_fixture(),
                &mut failure,
            )
            .await
            .unwrap();
        let retained = engine
            .inner
            .lifecycle
            .get(INSTANCE_FIXTURE)
            .unwrap()
            .unwrap();
        let ended_before: i64 =
            sqlx::query_scalar("SELECT ended_at FROM instance_processes WHERE session_id=?")
                .bind(SESSION_FIXTURE)
                .fetch_one(engine.pool())
                .await
                .unwrap();
        let work = Work {
            kind: "instance.stop".into(),
            ..cleanup_work_fixture()
        };
        for _attempt in 0..2 {
            assert_eq!(
                engine
                    .stop_instance(INSTANCE_FIXTURE, 1, &work)
                    .await
                    .unwrap_err()
                    .code,
                "OWNER_RECONCILIATION_REQUIRED"
            );
            let process = engine.read_process(INSTANCE_FIXTURE).await.unwrap();
            assert_eq!(process["state"], "unknown");
            assert_eq!(process["desiredState"], "stopped");
            assert!(Arc::ptr_eq(
                &retained,
                &engine
                    .inner
                    .lifecycle
                    .get(INSTANCE_FIXTURE)
                    .unwrap()
                    .unwrap()
            ));
            let row = sqlx::query("SELECT ended_at,reason,database_process FROM instance_processes WHERE session_id=?").bind(SESSION_FIXTURE).fetch_one(engine.pool()).await.unwrap();
            assert_eq!(row.get::<i64, _>("ended_at"), ended_before);
            assert_eq!(row.get::<String, _>("reason"), "tree_cleanup_unconfirmed");
            assert_eq!(
                serde_json::from_str::<ProcessIdentity>(row.get("database_process")).unwrap(),
                identity
            );
            assert_eq!(
                sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM runtime_leases WHERE session_id=?"
                )
                .bind(SESSION_FIXTURE)
                .fetch_one(engine.pool())
                .await
                .unwrap(),
                1
            );
            assert!(
                sqlx::query_scalar::<_, Option<i64>>(
                    "SELECT restart_at FROM instance_details WHERE instance_id=?"
                )
                .bind(INSTANCE_FIXTURE)
                .fetch_one(engine.pool())
                .await
                .unwrap()
                .is_none()
            );
        }
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM events WHERE event_type IN ('instance.stopped','instance.exited')").fetch_one(engine.pool()).await.unwrap(), 0);
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM events WHERE event_type='instance.logTailLost'"
            )
            .fetch_one(engine.pool())
            .await
            .unwrap(),
            1
        );
        drop(project);
        assert_eq!(
            engine.shutdown().await.unwrap_err().code,
            "OWNER_RECONCILIATION_REQUIRED"
        );
    }

    #[tokio::test]
    async fn actual_process_cleanup_report_fixture_retains_handles_until_explicit_retry() {
        let temporary = tempfile::tempdir().unwrap();
        let engine = Engine::open(temporary.path()).await.unwrap();
        engine.inner.stopping.store(true, Ordering::Release);
        let project = cleanup_state_fixture(&engine, &temporary.path().join("月见 retry")).await;
        let mut process = cleanup_process_fixture(project.path(), "small");
        let identity = process.identity().clone();
        let mut receiver = process.take_output().unwrap();
        let output = tokio::spawn(async move {
            let mut captured = Vec::new();
            while let Some(bytes) = receiver.recv().await {
                captured.extend(bytes);
            }
            captured
        });
        wait_fixture_exit(&mut process).await;
        let captured = timeout(Duration::from_secs(5), output)
            .await
            .unwrap()
            .unwrap();
        assert!(
            std::str::from_utf8(&captured)
                .unwrap()
                .contains("CLEANUP_FIXTURE_COMPLETE")
        );
        let session = Session {
            managed_launch: None,
            _bridge: None,
            id: SESSION_FIXTURE.into(),
            process: None,
            database: None,
            output: None,
            configuration: InstanceConfiguration::default(),
            exit: None,
            end_reason: Some("tree_cleanup_unconfirmed"),
            identity: Some(identity.clone()),
            database_identity: None,
            database_port: None,
            log_tail_lost: false,
            database_save_unconfirmed: false,
            process_cleanup: Some(ProcessCleanup {
                identity: identity.clone(),
                exit: None,
                tree_cleaned: false,
                output_complete: true,
                closing: Some(ProcessClosing::Ready(process)),
            }),
            database_cleanup: None,
            _project: Some(project),
        };
        let mut failure = StartFailure::with_session(CoreError::internal(), session);
        engine
            .abort_start(
                INSTANCE_FIXTURE,
                SESSION_FIXTURE,
                &cleanup_work_fixture(),
                &mut failure,
            )
            .await
            .unwrap();
        let retained = engine
            .inner
            .lifecycle
            .get(INSTANCE_FIXTURE)
            .unwrap()
            .unwrap();
        assert!(retained.lock().await.process_cleanup.is_some());
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runtime_leases")
                .fetch_one(engine.pool())
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            verify_previous_owner(
                &mut engine.pool().acquire().await.unwrap(),
                INSTANCE_FIXTURE
            )
            .await
            .unwrap_err()
            .code,
            "OWNER_RECONCILIATION_REQUIRED"
        );
        let work = Work {
            kind: "instance.stop".into(),
            ..cleanup_work_fixture()
        };
        engine
            .stop_instance(INSTANCE_FIXTURE, 1, &work)
            .await
            .unwrap();
        assert!(
            engine
                .inner
                .lifecycle
                .get(INSTANCE_FIXTURE)
                .unwrap()
                .is_none()
        );
        assert!(retained.lock().await.process_cleanup.is_none());
        let row = sqlx::query("SELECT process,reason FROM instance_processes WHERE session_id=?")
            .bind(SESSION_FIXTURE)
            .fetch_one(engine.pool())
            .await
            .unwrap();
        assert_eq!(
            serde_json::from_str::<ProcessIdentity>(row.get("process")).unwrap(),
            identity
        );
        assert_eq!(row.get::<String, _>("reason"), "cleanup_recovered");
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runtime_leases")
                .fetch_one(engine.pool())
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT observed_state FROM instances WHERE id=?")
                .bind(INSTANCE_FIXTURE)
                .fetch_one(engine.pool())
                .await
                .unwrap(),
            "stopped"
        );
        engine
            .stop_instance(INSTANCE_FIXTURE, 1, &work)
            .await
            .unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM events WHERE event_type='instance.stopped'"
            )
            .fetch_one(engine.pool())
            .await
            .unwrap(),
            1
        );
        engine.shutdown().await.unwrap();
    }

    #[test]
    fn exponential_backoff_respects_time_and_attempt_ceiling() {
        let policy = RestartPolicy {
            enabled: true,
            max_attempts: 4,
            window_seconds: 60,
            base_delay_ms: 100,
            max_delay_ms: 250,
            stop_timeout_ms: 5000,
        };
        assert_eq!(
            (0..5)
                .map(|attempts| restart_delay(&policy, attempts))
                .collect::<Vec<_>>(),
            [Some(100), Some(200), Some(250), Some(250), None]
        );
    }
}
