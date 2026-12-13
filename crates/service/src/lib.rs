use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::SystemTime;

use anyhow::{Context, bail};
use serde_json::{Value, json};
use tsukimi_core::Engine;
use tsukimi_local::{LocalOwner, LocalRequest, LocalResponse, resolve_root};

#[cfg(feature = "headless")]
mod auth;
#[cfg(feature = "headless")]
mod remote;
#[cfg(feature = "headless")]
mod setup_console;
#[cfg(feature = "headless")]
mod tls;
#[cfg(feature = "headless")]
mod web;

static SERIAL: AtomicU64 = AtomicU64::new(1);

fn epoch() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn request_id() -> String {
    format!(
        "{:x}-{:x}-{:x}",
        std::process::id(),
        epoch(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    )
}

#[derive(Debug)]
pub(crate) struct Fault(u16, String, String);

impl Fault {
    fn new(status: u16, code: &'static str, message: &str) -> Self {
        Self(status, code.into(), message.into())
    }

    #[cfg(feature = "headless")]
    fn internal() -> Self {
        Self::new(
            500,
            "internal_error",
            "The operation could not be completed.",
        )
    }

    fn response(self, id: &str) -> LocalResponse {
        LocalResponse {
            status: self.0,
            body: json!({"code":self.1,"message":self.2,"detail":null,
            "retryable":matches!(self.0, 429 | 503),"suggestedActions":[],"requestId":id}),
        }
    }

    fn core_response(error: tsukimi_core::CoreError, id: &str) -> LocalResponse {
        let expose_kind = matches!(error.code.as_str(), "RUNTIME_IO" | "NETWORK_ERROR");
        let mut response = Self(error.status, error.code, error.message).response(id);
        if expose_kind && let Some(kind) = error.detail["kind"].as_str() {
            response.body["detail"] = json!({"kind":kind});
        }
        response
    }
}

#[test]
fn runtime_fault_response_preserves_only_the_error_kind() {
    let mut error = tsukimi_core::CoreError::new("RUNTIME_IO", "Runtime operation failed", 422);
    error.detail = json!({"kind":"NotFound","osCode":2,"path":"private"});
    let response = Fault::core_response(error, "runtime-error-test");
    assert_eq!(response.status, 422);
    assert_eq!(response.body["code"], "RUNTIME_IO");
    assert_eq!(response.body["detail"], json!({"kind":"NotFound"}));
    assert_eq!(response.body["requestId"], "runtime-error-test");

    let mut error = tsukimi_core::CoreError::invalid("Invalid request");
    error.detail = json!({"kind":"private"});
    assert!(Fault::core_response(error, "invalid-request-test").body["detail"].is_null());
}

struct Options {
    root: PathBuf,
    probes: bool,
    port: u16,
    #[cfg(feature = "headless")]
    host: std::net::IpAddr,
    #[cfg(feature = "headless")]
    https: Option<tls::Endpoint>,
}

impl Options {
    fn parse(is_web: bool) -> anyhow::Result<Self> {
        Self::from_args(is_web, std::env::args_os().skip(1))
    }

    fn from_args(
        is_web: bool,
        mut args: impl Iterator<Item = std::ffi::OsString>,
    ) -> anyhow::Result<Self> {
        let mut root = None;
        let mut probes = false;
        let mut port = 17321;
        #[cfg(feature = "headless")]
        let mut host: std::net::IpAddr = std::net::Ipv4Addr::LOCALHOST.into();
        #[cfg(feature = "headless")]
        let mut origin = None;
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--data-dir") => {
                    root = Some(PathBuf::from(
                        args.next().context("--data-dir needs an absolute path")?,
                    ))
                }
                Some("--enable-test-tasks") if cfg!(feature = "dev-probes") => probes = true,
                Some("--port") if is_web => {
                    port = args
                        .next()
                        .and_then(|val| val.to_str()?.parse::<u16>().ok())
                        .context("--port needs an integer from 0 to 65535")?
                }
                #[cfg(feature = "headless")]
                Some("--host") if is_web => {
                    host = args
                        .next()
                        .and_then(|raw| raw.to_str()?.parse().ok())
                        .context("--host needs a numeric bind IP")?;
                }
                #[cfg(feature = "headless")]
                Some("--https-origin") if is_web && origin.is_none() => {
                    origin = Some(
                        args.next()
                            .and_then(|raw| raw.into_string().ok())
                            .context("--https-origin needs an exact HTTPS origin")?,
                    );
                }
                _ => bail!(
                    "unknown or unavailable option; use --data-dir PATH, --host IP, --port N, --https-origin HTTPS_ORIGIN (server), or --enable-test-tasks (dev-probes build only)"
                ),
            }
        }
        #[cfg(feature = "headless")]
        let https = origin
            .as_deref()
            .map(|raw| tls::Endpoint::parse(raw, port))
            .transpose()?;
        #[cfg(feature = "headless")]
        if is_web {
            anyhow::ensure!(
                host.is_loopback() || https.is_some(),
                "a non-loopback listener requires explicit HTTPS configuration"
            );
            anyhow::ensure!(
                !probes || https.is_none(),
                "HTTPS cannot enable development probe tasks"
            );
        }
        Ok(Self {
            root: resolve_root(root.as_deref())?,
            port,
            probes,
            #[cfg(feature = "headless")]
            host,
            #[cfg(feature = "headless")]
            https,
        })
    }
}

#[cfg(all(test, feature = "headless"))]
#[test]
fn nonloopback_configuration_requires_https_before_opening_state() {
    let arguments = ["--host", "0.0.0.0", "--port", "17321"];
    let error = Options::from_args(true, arguments.into_iter().map(Into::into))
        .err()
        .expect("non-loopback HTTP must not start");
    assert!(error.to_string().contains("requires explicit HTTPS"));
}

#[derive(Clone)]
struct Service {
    engine: Engine,
    probes: bool,
    shutdown_requested: tokio::sync::watch::Sender<bool>,
    #[cfg(feature = "headless")]
    live: tokio::sync::broadcast::Sender<web::Live>,
    #[cfg(feature = "headless")]
    remote: Option<Arc<remote::Remote>>,
}

impl Service {
    async fn call(&self, req: LocalRequest, actor: &str, id: &str) -> LocalResponse {
        match self.dispatch(req, actor, id).await {
            Ok(response) => response,
            Err(error) => error.response(id),
        }
    }

    async fn dispatch(
        &self,
        req: LocalRequest,
        actor: &str,
        id: &str,
    ) -> Result<LocalResponse, Fault> {
        let (path, query) = req.path.split_once('?').unwrap_or((&req.path, ""));
        if req.path.len() > 2048
            || !path.starts_with("/api/v1/")
            || path.contains('%')
            || path.contains("..")
        {
            return Err(Fault::new(404, "not_found", "Unknown v1 resource."));
        }
        let method = req.method.as_str();
        let write = matches!(method, "POST" | "PUT");
        #[cfg(feature = "headless")]
        if path.starts_with("/api/v1/remote/") {
            if actor != "local" {
                return Err(Fault::new(
                    403,
                    "LOCAL_AUTHORIZATION_REQUIRED",
                    "Remote account management requires current-user IPC.",
                ));
            }
            return self
                .remote
                .as_ref()
                .ok_or_else(|| {
                    Fault::new(
                        409,
                        "REMOTE_HTTPS_REQUIRED",
                        "This owner has not enabled HTTPS.",
                    )
                })?
                .local(
                    method,
                    &path[8..],
                    query,
                    req.body,
                    req.idempotency_key.as_deref(),
                    id,
                )
                .await;
        }
        if actor == "viewer" && (write || path == "/api/v1/settings") {
            return Err(Fault::new(
                403,
                "forbidden",
                "This session lacks the required permission.",
            ));
        }
        let resource = &path[8..];
        if !query.is_empty()
            && !(method == "GET"
                && (matches!(
                    resource,
                    "instances"
                        | "tasks"
                        | "events"
                        | "runtimes"
                        | "plugins/market"
                        | "plugins/market/protection"
                ) || matches!(
                    resource.split('/').collect::<Vec<_>>().as_slice(),
                    [
                        "instances",
                        _,
                        "logs" | "resource-history" | "run-history" | "schedules"
                    ] | ["instances", _, "bridge", "history"]
                        | ["instances", _, "schedules", _, "runs"]
                )))
        {
            return Err(Fault::new(
                400,
                "invalid_query",
                "Unexpected query parameters.",
            ));
        }
        let mut status = 200;
        let body = match (method, resource) {
            ("POST", "owner/shutdown") => {
                if actor != "local" {
                    return Err(Fault::new(
                        403,
                        "LOCAL_AUTHORIZATION_REQUIRED",
                        "Owner shutdown requires authenticated current-user IPC.",
                    ));
                }
                let idle_update =
                    req.body.as_ref() == Some(&json!({"confirmed":true,"onlyIfIdle":true}));
                if (!idle_update && req.body.as_ref() != Some(&json!({"confirmed":true})))
                    || !req.idempotency_key.as_deref().is_some_and(|key| {
                        !key.is_empty()
                            && key.len() <= 128
                            && key.bytes().all(|byte| byte.is_ascii_graphic())
                    })
                {
                    return Err(Fault::new(
                        400,
                        "VALIDATION_ERROR",
                        "Confirm owner shutdown and supply a bounded idempotency key.",
                    ));
                }
                if idle_update {
                    self.engine
                        .prepare_desktop_update()
                        .await
                        .map_err(|error| Fault(error.status, error.code, error.message))?;
                }
                self.shutdown_requested.send_replace(true);
                json!({"stopping":true})
            }
            ("GET", "owner/state") => {
                if actor != "local" {
                    return Err(Fault::new(
                        403,
                        "LOCAL_AUTHORIZATION_REQUIRED",
                        "Owner status requires authenticated current-user IPC.",
                    ));
                }
                json!({"stopping":*self.shutdown_requested.borrow()})
            }
            ("GET", "health") => {
                sqlx::query("SELECT 1")
                    .execute(self.engine.pool())
                    .await
                    .map_err(|_| Fault::new(503, "storage_unavailable", "Storage is not ready."))?;
                json!({"status":"ok","protocolVersion":1,"version":env!("CARGO_PKG_VERSION")})
            }
            ("GET", "capabilities") => {
                let mut items = Vec::new();
                #[cfg(feature = "headless")]
                items.push(if actor == "local" && self.remote.is_some() {
                    json!({"id":"remote.accounts","status":"available"})
                } else {
                    json!({"id":"remote.accounts","status":"unsupported","reason":"requires_https_server_and_local_ipc"})
                });
                for capability in [
                    "service.health",
                    "instances.read",
                    "tasks.read",
                    "events.read",
                    "events.snapshot",
                    "plugins.catalog",
                    "plugins.market",
                ] {
                    items.push(json!({"id":capability,"status":"available"}));
                }
                for capability in [
                    "settings",
                    "instances.register",
                    "tasks.cancel",
                    "tasks.retry",
                    "runtime.inventory",
                    "runtime.detect",
                    "runtime.install",
                    "runtime.bindings",
                    "network.sources",
                    "network.probe",
                ] {
                    items.push(if actor == "viewer" {
                        json!({"id":capability,"status":"unsupported","reason":"permission_denied"})
                    } else {
                        json!({"id":capability,"status":"available"})
                    });
                }
                items.push(if self.probes && actor != "viewer" { json!({"id":"tasks.probe","status":"available"}) }
                    else {json!({"id":"tasks.probe","status":"unsupported","reason":"requires_development_mode_and_write_permission"})});
                items.push(if actor == "local" {
                    json!({"id":"runtime.register","status":"available"})
                } else {
                    json!({"id":"runtime.register","status":"unsupported","reason":"requires_authenticated_current_user_ipc"})
                });
                items.push(if actor == "local" && cfg!(all(windows, target_arch = "x86_64")) {
                    json!({"id":"backups.instance","status":"available"})
                } else {
                    json!({"id":"backups.instance","status":"unsupported","reason":"requires_windows_x64_local_ipc"})
                });
                items.push(if actor == "local" && cfg!(all(windows, target_arch = "x86_64", target_env = "msvc")) {
                    json!({"id":"backups.migration","status":"available"})
                } else {
                    json!({"id":"backups.migration","status":"unsupported","reason":"requires_windows_x64_local_ipc"})
                });
                for (capability, reason) in [
                    (
                        "runtime.systemInstall",
                        "system_package_installation_requires_separate_authorization_and_is_not_implemented",
                    ),
                    ("runtime.customRoot", "private_default_runtime_root_only"),
                    (
                        "runtime.fonts",
                        "managed_font_catalog_and_fontconfig_not_verified",
                    ),
                    (
                        "runtime.unixManaged",
                        "native_linux_macos_archives_and_health_not_verified",
                    ),
                    (
                        "network.credentials",
                        "persistent_proxy_secret_store_not_integrated",
                    ),
                    (
                        "tasks.pause",
                        "cancel_and_retry_can_resume_verified_partial_downloads",
                    ),
                    (
                        "dependencies.scripts",
                        "lifecycle_scripts_and_native_addon_builds_not_authorized",
                    ),
                    (
                        "dependencies.relock",
                        "existing_module_replacement_and_lockfile_mutations_are_not_supported",
                    ),
                    (
                        "dependencies.proxy",
                        "only_direct_official_registry_or_verified_offline_cache",
                    ),
                ] {
                    items.push(json!({"id":capability,"status":"unsupported","reason":reason}));
                }
                for capability in [
                    "plugins.customSources",
                    "plugins.thirdPartyIndexes",
                    "plugins.personalTrust",
                    "plugins.sourceManagement",
                    "network.installRelay",
                    "plugins.protection",
                ] {
                    items.push(if actor=="local" {json!({"id":capability,"status":"available"})}else{json!({"id":capability,"status":"unsupported","reason":"requires_authenticated_current_user_ipc"})});
                }
                items.push(json!({"id":"instance.secureExecution","status":"unsupported","reason":"isolation_backend_not_implemented"}));
                items.push(if actor != "viewer" {
                    json!({"id":"plugins.sync","status":"available"})
                } else {
                    json!({"id":"plugins.sync","status":"unsupported","reason":"permission_denied"})
                });
                for capability in [
                    "owner.shutdown",
                    "instance.inspect",
                    "instance.import",
                    "instance.plan",
                    "instance.checkout",
                    "instance.configuration",
                    "instance.isolationPolicy",
                    "instance.lifecycle",
                    "instance.logs",
                    "instance.metrics",
                    "instance.files",
                    "diagnostics.inspect",
                    "diagnostics.export",
                    "database.leveldbInspect",
                    "monitor.history",
                    "monitor.runHistory",
                    "schedules.restart",
                    "config.offline",
                    "config.profile",
                    "plugins.scan",
                    "terminal.input",
                    "terminal.resize",
                    "bridge.configure",
                    "bridge.history",
                ] {
                    items.push(if actor == "local" {
                        json!({"id":capability,"status":"available"})
                    } else {
                        json!({"id":capability,"status":"unsupported","reason":"requires_authenticated_current_user_ipc"})
                    });
                }
                items.push(if actor == "local" && cfg!(windows) {
                    json!({"id":"instance.managedDatabase","status":"available"})
                } else {
                    json!({"id":"instance.managedDatabase","status":"unsupported","reason":"requires_windows_and_authenticated_current_user_ipc"})
                });
                items.push(if actor == "local" && cfg!(windows) {
                    json!({"id":"diagnostics.repair","status":"available"})
                } else {
                    json!({"id":"diagnostics.repair","status":"unsupported","reason":"requires_windows_and_authenticated_current_user_ipc"})
                });
                for capability in [
                    "instance.prepareDependencies",
                    "instance.prepareNativeAddons",
                    "instance.frameworkStart",
                ] {
                    items.push(if actor == "local" && cfg!(all(windows, target_arch = "x86_64")) {
                        json!({"id":capability,"status":"available"})
                    } else {
                        json!({"id":capability,"status":"unsupported","reason":"requires_windows_x64_and_authenticated_current_user_ipc"})
                    });
                }
                items.push(if actor == "local" && cfg!(all(windows, target_arch = "x86_64")) && self.engine.bridge_listener_available() {
                    json!({"id":"instance.prepareBridge","status":"available"})
                } else {
                    json!({"id":"instance.prepareBridge","status":"unsupported","reason":"requires_windows_x64_local_ipc_and_bridge_listener"})
                });
                for capability in [
                    "plugins.lifecycle",
                    "dependencies.plan",
                    "dependencies.apply",
                    "database.sqlite",
                    "backups.sqlite",
                    "schedules.sqliteBackup",
                    "database.redisRead",
                    "database.redisWrite",
                ] {
                    items.push(if actor == "local" && cfg!(windows) {
                        json!({"id":capability,"status":"available"})
                    } else {
                        json!({"id":capability,"status":"unsupported","reason":"requires_windows_and_authenticated_current_user_ipc"})
                    });
                }
                for (capability, reason) in [
                    (
                        "instance.install",
                        "framework_configuration_native_addons_and_health_require_review",
                    ),
                    (
                        "instance.update",
                        "reviewed_update_with_backup_not_available",
                    ),
                    (
                        "instance.externalAttach",
                        "unowned_process_stdio_and_lifecycle_are_unavailable",
                    ),
                    (
                        "instance.resourceLimits",
                        "instance_priority_and_limits_are_not_configurable",
                    ),
                    (
                        "instance.autoStart",
                        "system_service_registration_is_not_available",
                    ),
                    (
                        "database.leveldb",
                        "lock_and_manifest_inspection_only_no_approved_bridge_handle_or_snapshot_writer",
                    ),
                    ("database.sqliteWrite", "sqlite_provider_is_read_only"),
                    (
                        "backups.encryption",
                        "no_authenticated_backup_encryption_provider",
                    ),
                    ("schedules.checkUpdates", "no_reviewed_update_check_source"),
                    (
                        "schedules.ianaTimeZone",
                        "fixed_utc_offsets_only_no_automatic_dst",
                    ),
                    (
                        "database.redisExternal",
                        "external_services_are_not_owned;keyspace_and_lifecycle_are_not_available",
                    ),
                    (
                        "database.redisTls",
                        "managed_redis_uses_authenticated_ipv4_loopback_only",
                    ),
                    (
                        "database.valkey",
                        "native_owned_valkey_data_operations_not_verified",
                    ),
                ] {
                    items.push(json!({"id":capability,"status":"unsupported","reason":reason}));
                }
                items.push(json!({"id":"accounts.login","status":"unsupported","reason":"use_separately_authorized_upstream_terminal_interaction;no_verified_remote_credential_adapter"}));
                items.push(if actor != "local" {
                    json!({"id":"bridge.session","status":"unsupported","reason":"requires_authenticated_current_user_ipc"})
                } else if self.engine.bridge_listener_available() {
                    json!({"id":"bridge.session","status":"available"})
                } else {
                    json!({"id":"bridge.session","status":"unsupported","reason":"local_bridge_listener_unavailable"})
                });
                items.push(if actor != "local" {
                    json!({"id":"config.guoba","status":"unsupported","reason":"requires_authenticated_current_user_ipc"})
                } else if self.engine.bridge_listener_available() {
                    json!({"id":"config.guoba","status":"available"})
                } else {
                    json!({"id":"config.guoba","status":"unsupported","reason":"local_bridge_listener_unavailable"})
                });
                json!({"items":items,"frameworkRequirements":tsukimi_core::framework_requirements()})
            }
            _ => {
                let parts: Vec<_> = resource.split('/').collect();
                match (method, parts.as_slice()) {
                    (
                        "GET",
                        ["settings" | "instances" | "tasks" | "events" | "snapshot"]
                        | ["instances" | "tasks", _],
                    ) => (),
                    (
                        "GET",
                        ["runtimes" | "runtime-bindings"]
                        | ["runtimes", _]
                        | ["network", "settings"]
                        | ["instances", _, "bindings"],
                    ) => (),
                    (
                        "PUT",
                        ["runtime-bindings"]
                        | ["network", "settings"]
                        | ["instances", _, "bindings"],
                    ) => (),
                    ("POST", ["runtimes", "plan"]) => (),
                    ("GET", ["plugins", "catalog"] | ["isolation", "capabilities"]) => (),
                    (
                        "GET",
                        ["plugins", "market"]
                        | ["plugins", "market", "sources" | "protection"]
                        | ["plugins", "market", "items", _],
                    ) => (),
                    ("POST", ["plugins", "market", "sync" | "resolve"]) => status = 202,
                    ("PUT", ["plugins", "market", "protection"])
                    | ("POST", ["plugins", "market", "protection", "action"]) => (),
                    ("PUT", ["plugins", "market", "sources" | "personal" | "preferences"])
                    | ("POST", ["plugins", "market", "remove-source" | "clear-cache"]) => (),
                    (
                        "GET",
                        [
                            "instances",
                            _,
                            "configuration" | "isolation" | "process" | "logs" | "metrics"
                            | "bridge",
                        ],
                    )
                    | ("GET", ["instances", _, "bridge", "history"])
                    | ("GET", ["instances", _, "diagnostics"])
                    | ("GET", ["instances", _, "diagnostics", "export"])
                    | ("POST", ["instances", _, "diagnostics", "repair"])
                    | ("POST", ["instances", _, "database", "leveldb", "inspect"])
                    | (
                        "POST",
                        [
                            "instances",
                            _,
                            "database",
                            "sqlite",
                            "scan" | "schema" | "query" | "export",
                        ],
                    )
                    | ("GET", ["instances", _, "database", "redis", "status"])
                    | (
                        "POST",
                        [
                            "instances",
                            _,
                            "database",
                            "redis",
                            "scan" | "read" | "write-preview" | "write",
                        ],
                    )
                    | ("POST", ["instances", _, "backups", "sqlite", "list" | "preview"])
                    | ("POST", ["instances", _, "backups", "instance", "list"])
                    | ("GET", ["migrations", "target"])
                    | ("POST", ["instances", _, "migration", "ticket" | "activate"])
                    | (
                        "GET",
                        [
                            "instances",
                            _,
                            "resource-history" | "run-history" | "schedules",
                        ],
                    )
                    | ("GET", ["instances", _, "schedules", _, "runs"])
                    | ("PUT", ["instances", _, "schedules", _])
                    | ("GET", ["instances", _, "config", "profile"])
                    | ("GET" | "PUT", ["instances", _, "config", "guoba", "grants"])
                    | ("PUT", ["instances", _, "configuration" | "isolation" | "bridge"])
                    | (
                        "POST",
                        ["instances", _, "terminal", "input" | "resize"]
                        | ["instances", _, "files", "list" | "read" | "write"]
                        | [
                            "instances",
                            _,
                            "config",
                            "files",
                            "read" | "preview" | "history",
                        ],
                    ) => (),
                    (
                        "POST",
                        [
                            "instances",
                            _,
                            "config",
                            "guoba",
                            "schema" | "read" | "validate" | "resolve",
                        ],
                    ) => (),
                    (
                        "POST",
                        ["instances", "inspect" | "import" | "plan" | "install"]
                        | ["migrations", "import"]
                        | ["instances", _, "migration", "export"]
                        | ["instances", _, "start" | "stop" | "restart" | "forget"]
                        | ["instances", _, "config", "files", "write" | "restore"]
                        | ["instances", _, "config", "guoba", "save"]
                        | [
                            "instances",
                            _,
                            "backups",
                            "sqlite" | "instance",
                            "create" | "restore",
                        ],
                    ) => status = 202,
                    (
                        "POST",
                        ["instances", _, "plugins", "scan" | "plan" | "apply"]
                        | ["instances", _, "market-plugins", "plan" | "apply"]
                        | ["instances", _, "dependencies", "plan" | "apply"],
                    ) => status = 202,
                    (
                        "POST",
                        ["runtimes", "install" | "import" | "register"]
                        | ["runtimes", _, "health" | "repair" | "uninstall" | "export"]
                        | ["network", "probe"],
                    ) => status = 202,
                    ("PUT", ["settings"]) | ("POST", ["tasks", _, "cancel"]) => (),
                    ("POST", ["instances"] | ["instances", _, "schedules"]) => status = 201,
                    ("POST", ["tasks", task_id, "retry"]) => {
                        if !self.probes {
                            let task = self
                                .engine
                                .call(
                                    "GET",
                                    &format!("/api/v1/tasks/{task_id}"),
                                    "",
                                    Value::Null,
                                    actor,
                                    None,
                                )
                                .await
                                .map_err(|error| Fault(error.status, error.code, error.message))?;
                            if task["kind"] == "probe.sha256" {
                                return Err(Fault::new(
                                    403,
                                    "capability_disabled",
                                    "The development executor is disabled.",
                                ));
                            }
                        }
                        status = 202;
                    }
                    ("POST", ["tasks", "probe"]) if self.probes => status = 202,
                    ("POST", ["tasks", "probe"]) => {
                        return Err(Fault::new(
                            403,
                            "capability_disabled",
                            "The development executor is disabled.",
                        ));
                    }
                    _ => return Err(Fault::new(404, "not_found", "Unknown v1 operation.")),
                }
                if write
                    && !req.idempotency_key.as_deref().is_some_and(|key| {
                        !key.is_empty()
                            && key.len() <= 128
                            && key.bytes().all(|byte| byte.is_ascii_graphic())
                    })
                {
                    return Err(Fault::new(
                        400,
                        "invalid_idempotency_key",
                        "A bounded Idempotency-Key is required.",
                    ));
                }
                let result = match tsukimi_core::with_request_id(
                    id,
                    self.engine.call(
                        method,
                        path,
                        query,
                        req.body.unwrap_or(Value::Null),
                        actor,
                        req.idempotency_key.as_deref(),
                    ),
                )
                .await
                {
                    Ok(result) => result,
                    Err(error) => return Ok(Fault::core_response(error, id)),
                };
                #[cfg(feature = "headless")]
                if write {
                    let _ = self.live.send(web::Live::Mutation);
                }
                result
            }
        };
        Ok(LocalResponse { status, body })
    }
}

fn logging() {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_target(false)
        .with_max_level(tracing::Level::INFO)
        .try_init();
}

#[tokio::test]
async fn isolation_capabilities_use_the_production_dispatch_and_local_authorization() {
    let temporary = tempfile::tempdir().unwrap();
    let engine = Engine::open(temporary.path()).await.unwrap();
    let service = Service {
        engine: engine.clone(),
        probes: false,
        shutdown_requested: tokio::sync::watch::channel(false).0,
        #[cfg(feature = "headless")]
        live: tokio::sync::broadcast::channel(64).0,
        #[cfg(feature = "headless")]
        remote: None,
    };
    let request = LocalRequest {
        method: "GET".into(),
        path: "/api/v1/isolation/capabilities".into(),
        body: None,
        idempotency_key: None,
    };
    let response = service
        .call(request.clone(), "local", "isolation-fixture")
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.body["available"], false);
    for actor in ["admin", "viewer"] {
        assert_eq!(
            service.call(request.clone(), actor, "denied").await.status,
            403
        );
    }
    let response = service
        .call(
            LocalRequest {
                path: "/api/v1/capabilities".into(),
                ..request
            },
            "local",
            "framework-requirements",
        )
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(
        response.body["frameworkRequirements"],
        tsukimi_core::framework_requirements()
    );
    assert_eq!(
        response.body["frameworkRequirements"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    engine.shutdown().await.unwrap();
}

async fn open(options: &Options) -> anyhow::Result<(Arc<LocalOwner>, Service)> {
    let owner = Arc::new(
        LocalOwner::acquire(&options.root).context("cannot exclusively own this data root")?,
    );
    let engine = Engine::open(owner.root())
        .await
        .map_err(|error| anyhow::anyhow!("storage initialization failed: {}", error.code))?;
    Ok((
        owner,
        Service {
            engine,
            probes: options.probes,
            shutdown_requested: tokio::sync::watch::channel(false).0,
            #[cfg(feature = "headless")]
            live: tokio::sync::broadcast::channel(64).0,
            #[cfg(feature = "headless")]
            remote: None,
        },
    ))
}

async fn ipc(
    owner: &LocalOwner,
    service: Service,
    mut stopping: tokio::sync::watch::Receiver<bool>,
) -> std::io::Result<()> {
    owner
        .serve_until(
            move |request| {
                let api = service.clone();
                async move { api.call(request, "local", &request_id()).await }
            },
            async move {
                while !*stopping.borrow_and_update() {
                    if stopping.changed().await.is_err() {
                        break;
                    }
                }
            },
        )
        .await
}

async fn requested_stop(mut receiver: tokio::sync::watch::Receiver<bool>) {
    while !*receiver.borrow_and_update() {
        if receiver.changed().await.is_err() {
            break;
        }
    }
}

async fn stop_signal() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! { result=tokio::signal::ctrl_c()=>result, _=term.recv()=>Ok(()) }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await
    }
}

pub async fn daemon() -> anyhow::Result<()> {
    logging();
    #[cfg(windows)]
    if let Some(root) = desktop_update_probe_argument()? {
        return desktop_update_probe(&root).await;
    }
    let options = Options::parse(false)?;
    let _ = options.port;
    let (owner, service) = open(&options).await?;
    tracing::info!("authenticated local IPC ready");
    let (drain, receiver) = tokio::sync::watch::channel(false);
    let serving = ipc(&owner, service.clone(), receiver);
    tokio::pin!(serving);
    let mut serving_finished = false;
    let result = tokio::select! { result = &mut serving => { serving_finished=true; result }, result = stop_signal() => result, ()=requested_stop(service.shutdown_requested.subscribe())=>Ok(()) };
    let shutdown = async {
        let stopped = service.engine.shutdown().await;
        drain.send_replace(true);
        stopped
    };
    finish_owner(&owner, serving_finished, shutdown, serving, result).await
}

#[cfg(windows)]
fn desktop_update_probe_argument() -> anyhow::Result<Option<PathBuf>> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--desktop-update-probe")) {
        return Ok(None);
    }
    let root = PathBuf::from(args.next().context("probe directory required")?);
    anyhow::ensure!(args.next().is_none(), "unexpected probe arguments");
    tsukimi_local::desktop_probe_root(&root)?;
    Ok(Some(root))
}

#[cfg(windows)]
async fn desktop_update_probe(root: &std::path::Path) -> anyhow::Result<()> {
    let owner = LocalOwner::acquire(root)?;
    let (before, after) = Engine::probe_update_database(owner.root())
        .await
        .map_err(|error| anyhow::anyhow!("desktop update probe failed: {}", error.code))?;
    let (stop, mut stopped) = tokio::sync::watch::channel(false);
    let serving = owner.serve_until(
        move |req| {
            let stop = stop.clone();
            async move {
                let body = match (req.method.as_str(), req.path.as_str()) {
                    ("GET", "/api/v1/health") => json!({"status":"ok","protocolVersion":1,
                    "version":env!("CARGO_PKG_VERSION"),"beforeSchema":before,"afterSchema":after}),
                    ("POST", "/api/v1/owner/shutdown")
                        if req.body == Some(json!({"confirmed":true})) =>
                    {
                        stop.send_replace(true);
                        json!({"stopping":true})
                    }
                    _ => {
                        return Fault::new(
                            404,
                            "not_found",
                            "Only probe health and shutdown are available",
                        )
                        .response(&request_id());
                    }
                };
                LocalResponse { status: 200, body }
            }
        },
        async move {
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(75),
                stopped.wait_for(|stop| *stop),
            )
            .await;
        },
    );
    serving.await?;
    Ok(owner.write_shutdown_receipt(None)?)
}

async fn finish_owner(
    owner: &LocalOwner,
    serving_finished: bool,
    shutdown: impl Future<Output = tsukimi_core::Result<()>>,
    serving: impl Future<Output = std::io::Result<()>>,
    result: std::io::Result<()>,
) -> anyhow::Result<()> {
    let (stopped, drained) = if serving_finished {
        (shutdown.await, Ok(()))
    } else {
        tokio::join!(shutdown, serving)
    };
    let outcome = stopped.context("instance shutdown failed").and_then(|()| {
        drained.context("local IPC drain failed")?;
        result.context("owner listener failed")
    });
    let receipt = owner
        .write_shutdown_receipt(outcome.as_ref().err().map(|_| "OWNER_SHUTDOWN_FAILED"))
        .context("could not write owner shutdown receipt");
    outcome.and(receipt)
}

#[cfg(feature = "headless")]
pub async fn server() -> anyhow::Result<()> {
    logging();
    let options = Options::parse(true)?;
    let (owner, mut service) = open(&options).await?;
    let tls = options
        .https
        .as_ref()
        .map(|_| tls::configuration(&owner))
        .transpose()?;
    if tls.is_some() {
        service.remote = Some(Arc::new(
            remote::Remote::open(service.engine.pool().clone()).await?,
        ));
    }
    let listener = tokio::net::TcpListener::bind((options.host, options.port)).await?;
    let address = listener.local_addr()?;
    let endpoint = options
        .https
        .unwrap_or_else(|| tls::Endpoint::local(address));
    let (router, setup_code) = web::router(owner.clone(), service.clone(), &endpoint).await?;
    println!("listening={}", endpoint.origin);
    if let Some(code) = setup_code {
        code.announce(&endpoint.origin, owner.root())?;
    }
    let network = async {
        if let Some(tls) = tls {
            axum::serve(tls::Listener::new(listener, tls), router).await
        } else {
            axum::serve(listener, router).await
        }
    };
    let (drain, receiver) = tokio::sync::watch::channel(false);
    let serving = ipc(&owner, service.clone(), receiver);
    tokio::pin!(serving);
    let mut serving_finished = false;
    let result = tokio::select! { result = &mut serving => { serving_finished=true; result }, result = network => result, result = stop_signal() => result, ()=requested_stop(service.shutdown_requested.subscribe())=>Ok(()) };
    let shutdown = async {
        let stopped = service.engine.shutdown().await;
        drain.send_replace(true);
        stopped
    };
    finish_owner(&owner, serving_finished, shutdown, serving, result).await
}
