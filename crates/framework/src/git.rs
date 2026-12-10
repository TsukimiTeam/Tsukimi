use crate::{FrameworkError, ProjectRoot, Result, project::validate_absolute, types::GitState};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::{Child, Command},
};
use tokio_util::sync::CancellationToken;

const OUTPUT_LIMIT: usize = 256 * 1024;
const GIT_TIMEOUT: Duration = Duration::from_secs(180);
const FETCH_TIMEOUT: Duration = Duration::from_secs(900);

pub struct GitExecutable {
    program: PathBuf,
    _held: tsukimi_runtime::ExternalFile,
    transfers: std::sync::Mutex<Vec<String>>,
    network: Option<tsukimi_network::NetworkSettings>,
    plugin_route: Option<(String, String)>,
}

impl GitExecutable {
    pub fn new(path: PathBuf) -> Result<Self> {
        validate_absolute(&path)?;
        let held = tsukimi_runtime::external_file(&path)
            .map_err(|error| FrameworkError::new("UNSAFE_PATH", error.message))?;
        let expected = if cfg!(windows) { "git.exe" } else { "git" };
        if !path
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(expected))
        {
            return Err(FrameworkError::new(
                "INVALID_EXECUTABLE",
                "A bound Git executable is required",
            ));
        }
        Ok(Self {
            program: path,
            _held: held,
            transfers: Default::default(),
            network: None,
            plugin_route: None,
        })
    }

    pub fn with_install_network(
        mut self,
        network: tsukimi_network::NetworkSettings,
    ) -> Result<Self> {
        network.validate().map_err(|_| {
            FrameworkError::new(
                "GIT_NETWORK_SETTINGS",
                "Invalid manager Git network settings",
            )
        })?;
        self.network = Some(network);
        Ok(self)
    }

    pub fn select_reviewed_plugin_mirror(&mut self, origin: String, mirror: String) -> Result<()> {
        if origin == mirror
            || [&origin, &mirror].iter().any(|url| {
                ![
                    "https://github.com/",
                    "https://gitee.com/",
                    "https://gitcode.com/",
                ]
                .iter()
                .any(|prefix| url.starts_with(prefix))
                    || !url.ends_with(".git")
            })
        {
            return Err(FrameworkError::new(
                "PLUGIN_MIRROR_INVALID",
                "A mirror must be a distinct reviewed public Git repository",
            ));
        }
        self.plugin_route = Some((origin, mirror));
        Ok(())
    }

    pub fn transfers(&self) -> Vec<String> {
        self.transfers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub(crate) async fn version(
        &self,
        cwd: &Path,
        cancellation: &CancellationToken,
    ) -> Result<String> {
        let output = self.run(cwd, ["--version"], None, cancellation).await?;
        let version = output
            .trim()
            .strip_prefix("git version ")
            .filter(|text| text.len() <= 128);
        version.map(str::to_owned).ok_or_else(|| {
            FrameworkError::new("INVALID_EXECUTABLE", "Git did not report a version")
        })
    }

    pub(crate) async fn run<I, Argument>(
        &self,
        cwd: &Path,
        args: I,
        shadow: Option<(&Path, &Path)>,
        cancellation: &CancellationToken,
    ) -> Result<String>
    where
        I: IntoIterator<Item = Argument>,
        Argument: AsRef<OsStr>,
    {
        self.run_bounded(cwd, args, shadow, GIT_TIMEOUT, cancellation)
            .await
    }

    pub(crate) async fn fetch(
        &self,
        project: &ProjectRoot,
        repository: &str,
        commit: &str,
        cancellation: &CancellationToken,
    ) -> Result<()> {
        let sources = self.sources(repository)?;
        self.fetch_sources(project, repository, commit, &sources, cancellation)
            .await
            .map(|_| ())
    }

    async fn fetch_sources(
        &self,
        project: &ProjectRoot,
        repository: &str,
        commit: &str,
        sources: &[&str],
        cancellation: &CancellationToken,
    ) -> Result<Vec<String>> {
        let mut source_index = 0;
        let mut route_index = 0;
        let mut missing = Vec::new();
        let mut history = Vec::new();
        for attempt in 1..=3 {
            let defaults = tsukimi_network::NetworkSettings::default();
            let settings = self.network.as_ref().unwrap_or(&defaults);
            let relay = settings
                .github_install_relay
                .as_ref()
                .filter(|_| (attempt == 1 || sources.is_empty()) && self.plugin_route.is_none());
            let relay_url = relay
                .map(|r| r.transport_url(repository))
                .transpose()
                .map_err(|_| {
                    FrameworkError::new("GIT_SOURCE_REFUSED", "Invalid installation relay")
                })?
                .flatten();
            let relayed = relay_url.is_some();
            let source = relay_url
                .as_ref()
                .map(|url| url.as_str())
                .or_else(|| sources.get(source_index).copied())
                .ok_or_else(|| {
                    FrameworkError::new(
                        "GIT_SOURCE_UNREVIEWED",
                        "No approved Git source is available",
                    )
                })?;
            let port = relay_url
                .as_ref()
                .and_then(|url| url.port_or_known_default())
                .unwrap_or(443);
            let routing = if let Some(relay) = relay.filter(|_| relayed) {
                relay.route().await
            } else {
                tsukimi_network::public_route(
                    settings,
                    tsukimi_network::SourceCategory::Git,
                    source,
                    (route_index + 1).min(3),
                )
                .await
            };
            let route = match routing {
                Ok(route) => route,
                Err(error) => {
                    let code = if error.retryable {
                        "GIT_NETWORK_UNAVAILABLE"
                    } else {
                        "GIT_SOURCE_REFUSED"
                    };
                    history.push(format!("{attempt}:route:{code}"));
                    if !error.retryable || attempt == 3 {
                        return Err(FrameworkError::new(
                            code,
                            format!(
                                "Public Git route validation failed [{}]",
                                history.join(", ")
                            ),
                        ));
                    }
                    if !relayed {
                        route_index += 1;
                        source_index = (source_index + 1) % sources.len();
                    }
                    tokio::select! {()=cancellation.cancelled()=>return Err(cancelled()),_=tokio::time::sleep(Duration::from_secs(if attempt==1{2}else{5}))=>{}}
                    continue;
                }
            };
            let proxy_config = format!("http.proxy={}", route.proxy.as_deref().unwrap_or_default());
            let addresses = route
                .addresses
                .iter()
                .map(|addr| match addr.ip() {
                    std::net::IpAddr::V4(ip) => ip.to_string(),
                    std::net::IpAddr::V6(ip) => format!("[{ip}]"),
                })
                .collect::<Vec<_>>()
                .join(",");
            let resolve_config = if addresses.is_empty() {
                "http.curloptResolve=".to_owned()
            } else {
                format!(
                    "http.curloptResolve={}:{port}:{addresses}",
                    if route.host.contains(':') {
                        format!("[{}]", route.host)
                    } else {
                        route.host.clone()
                    }
                )
            };
            project.ensure_current()?;
            let temp = tempfile::Builder::new()
                .prefix(".ts-git-")
                .tempdir_in(project.path())?;
            let stage = ProjectRoot::open(temp.path())?;
            crate::install::initialize(&stage, self, cancellation).await?;
            let result = self
                .run_bounded(
                    stage.path(),
                    [
                        "-c",
                        &proxy_config,
                        "-c",
                        if relayed && source.starts_with("http://") {
                            "protocol.http.allow=always"
                        } else {
                            "protocol.http.allow=never"
                        },
                        "-c",
                        &resolve_config,
                        "-c",
                        "http.sslVerify=true",
                        "-c",
                        "http.version=HTTP/1.1",
                        "-c",
                        "http.lowSpeedLimit=1024",
                        "-c",
                        "http.lowSpeedTime=45",
                        "-c",
                        "fetch.fsckObjects=true",
                        "fetch",
                        "--quiet",
                        "--no-tags",
                        "--depth=1",
                        "--no-recurse-submodules",
                        source,
                        commit,
                    ],
                    None,
                    FETCH_TIMEOUT,
                    cancellation,
                )
                .await;
            if let Err(mut error) = result {
                let label = if relayed {
                    "relay"
                } else if source == repository {
                    "official"
                } else {
                    "mirror"
                };
                history.push(format!("{attempt}:{label}:{}", error.code));
                if !relayed && error.code == "GIT_REF_NOT_FOUND" {
                    missing.push(source_index);
                }
                let next = (1..=sources.len())
                    .map(|advance| (source_index + advance) % sources.len())
                    .find(|index| !missing.contains(index));
                drop(stage);
                temp.close()?;
                if attempt == 3
                    || (!sources.is_empty() && next.is_none())
                    || (sources.is_empty() && !transient_fetch_failure(error.code))
                    || !(transient_fetch_failure(error.code)
                        || error.code == "GIT_REF_NOT_FOUND"
                        || relayed && error.code == "GIT_SMART_HTTP_UNAVAILABLE")
                {
                    error.message = format!(
                        "Pinned Git fetch failed [{}]: {}",
                        history.join(", "),
                        error.message
                    );
                    return Err(error);
                }
                if !relayed {
                    source_index = next.expect("checked candidate");
                }
                if !relayed && transient_fetch_failure(error.code) {
                    route_index += 1;
                }
                tokio::select! {
                    () = cancellation.cancelled() => return Err(cancelled()),
                    () = tokio::time::sleep(Duration::from_secs(if attempt == 1 { 2 } else { 5 })) => {}
                }
                continue;
            }
            let observed = self
                .run(
                    stage.path(),
                    ["rev-parse", "--verify", "FETCH_HEAD^{commit}"],
                    None,
                    cancellation,
                )
                .await?;
            if observed.trim() != commit {
                return Err(FrameworkError::new(
                    "SOURCE_COMMIT_MISMATCH",
                    "Fetched commit does not match the immutable source pin",
                ));
            }
            self.run(
                stage.path(),
                ["remote", "add", "origin", repository],
                None,
                cancellation,
            )
            .await?;
            let identity = stage.subdirectory(".git")?.identity().to_owned();
            stage.publish_directory(".git", &identity, project, ".git")?;
            drop(stage);
            temp.close()?;
            self.transfers
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(source.to_owned());
            return Ok(history);
        }
        Err(FrameworkError::new(
            "GIT_TRANSFER_FAILED",
            "Pinned Git fetch exhausted its retry budget",
        ))
    }

    pub(crate) fn sources<'source>(
        &'source self,
        official: &'source str,
    ) -> Result<Vec<&'source str>> {
        use tsukimi_network::{SourceCategory, SourcePolicy};
        if let Some((origin, mirror)) = &self.plugin_route {
            if origin != official {
                return Err(FrameworkError::new(
                    "PLUGIN_MIRROR_INVALID",
                    "The selected mirror is not bound to this original repository",
                ));
            }
            return Ok(vec![mirror]);
        }
        let Some(settings) = &self.network else {
            return Ok(vec![official]);
        };
        let mirror = match official {
            "https://github.com/yoimiya-kokomi/Miao-Yunzai.git" => {
                Some("https://gitee.com/yoimiya-kokomi/Miao-Yunzai.git")
            }
            "https://github.com/yoimiya-kokomi/miao-plugin.git" => {
                Some("https://gitcode.com/TimeRainStarSky/miao-plugin.git")
            }
            _ => None,
        };
        let policy = settings
            .source_policies
            .get(&SourceCategory::Git)
            .unwrap_or(&settings.source_policy);
        if *policy == SourcePolicy::Custom
            || settings
                .source_overrides
                .get(&SourceCategory::Git)
                .is_some_and(|urls| !urls.is_empty())
        {
            if let Some(relay) = &settings.github_install_relay
                && relay
                    .transport_url(official)
                    .map_err(|_| {
                        FrameworkError::new("GIT_SOURCE_REFUSED", "Invalid installation relay")
                    })?
                    .is_some()
            {
                return Ok(Vec::new());
            }
            return Err(FrameworkError::new(
                "GIT_SOURCE_UNREVIEWED",
                "Framework installation supports only the reviewed official and companion mirror repositories",
            ));
        }
        let mut sources = vec![official];
        sources.extend(mirror);
        if *policy == SourcePolicy::MirrorFirst {
            sources.reverse();
        }
        Ok(sources)
    }

    pub fn review_routes(&self, plan: &mut crate::InstallPlan) -> Result<()> {
        for official in std::iter::once(&plan.framework.repository).chain(
            plan.framework
                .required_plugins
                .iter()
                .map(|plugin| &plugin.repository),
        ) {
            let sources = self.sources(official)?;
            if let Some(network) = &self.network {
                if let Some(relay) = &network.github_install_relay
                    && let Some(url) = relay.transport_url(official).map_err(|_| {
                        FrameworkError::new("GIT_SOURCE_REFUSED", "Invalid installation relay")
                    })?
                {
                    plan.warnings
                        .push(format!("GitHub installation relay first: {url}"));
                }
                if let Some(source) = sources.first() {
                    network.git_proxy(source, 0).map_err(|_| {
                        FrameworkError::new(
                            "GIT_PROXY_UNAVAILABLE",
                            "Review the manager Git proxy; credentialed Git proxies are not supported",
                        )
                    })?;
                }
            }
            if sources.is_empty() {
                plan.warnings.push("Only the configured GitHub installation relay is approved by the selected source policy.".into());
            } else {
                plan.warnings.push(format!("Pinned Git sources in attempt order: {}. Three transfers maximum; the original remote and commit are retained.", sources.join(", ")));
            }
        }
        Ok(())
    }

    async fn run_bounded<I, Argument>(
        &self,
        cwd: &Path,
        args: I,
        shadow: Option<(&Path, &Path)>,
        deadline: Duration,
        cancellation: &CancellationToken,
    ) -> Result<String>
    where
        I: IntoIterator<Item = Argument>,
        Argument: AsRef<OsStr>,
    {
        let mut command = tool_command(&self.program, cwd);
        let disabled_path = if cfg!(windows) { "NUL" } else { "/dev/null" };
        command
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", disabled_path)
            .env("GIT_CONFIG_SYSTEM", disabled_path)
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "Never")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .args([
                "-c",
                "credential.helper=",
                "-c",
                "core.fsmonitor=false",
                "-c",
            ])
            .arg(format!("core.hooksPath={disabled_path}"))
            .args([
                "-c",
                "core.protectNTFS=true",
                "-c",
                "core.protectHFS=true",
                "-c",
                "http.followRedirects=false",
                "-c",
                "protocol.allow=never",
                "-c",
                "protocol.https.allow=always",
                "-c",
                "submodule.recurse=false",
                "-c",
                "core.quotePath=false",
                "-c",
                "maintenance.auto=false",
                "-c",
                "gc.auto=0",
            ])
            .args(args);
        if let Some((directory, objects)) = shadow {
            command
                .env("GIT_DIR", directory)
                .env("GIT_WORK_TREE", cwd)
                .env("GIT_OBJECT_DIRECTORY", objects);
        }
        run_tool(command, "Git", deadline, cancellation).await
    }
}

pub fn transient_fetch_failure(code: &str) -> bool {
    matches!(
        code,
        "GIT_DNS_FAILED"
            | "GIT_NETWORK_UNAVAILABLE"
            | "GIT_NETWORK_TIMEOUT"
            | "GIT_TRANSFER_FAILED"
            | "TOOL_TIMEOUT"
    )
}

pub(crate) struct ApprovedFile {
    pub(crate) path: PathBuf,
    _directory: ProjectRoot,
    _file: crate::ProjectFile,
}

impl ApprovedFile {
    pub(crate) fn open(path: PathBuf) -> Result<Self> {
        validate_absolute(&path)?;
        let parent = path.parent().ok_or_else(crate::project::unsafe_path)?;
        let directory = ProjectRoot::open(parent)?;
        let name = path
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(crate::project::unsafe_path)?;
        let file = directory.hold_file(name)?;
        Ok(Self {
            path: directory.path().join(name),
            _directory: directory,
            _file: file,
        })
    }
}

pub(crate) fn tool_command(program: &Path, cwd: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(cwd)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for key in ["SystemRoot", "WINDIR", "TEMP", "TMP", "TMPDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command.env("LANG", "C.UTF-8").env("LC_ALL", "C.UTF-8");
    #[cfg(windows)]
    command.creation_flags(
        windows_sys::Win32::System::Threading::CREATE_NO_WINDOW
            | windows_sys::Win32::System::Threading::CREATE_SUSPENDED,
    );
    #[cfg(unix)]
    command.process_group(0);
    command
}

pub(crate) async fn run_tool(
    mut command: Command,
    tool: &str,
    deadline: Duration,
    cancellation: &CancellationToken,
) -> Result<String> {
    if cancellation.is_cancelled() {
        return Err(cancelled());
    }
    let mut child = command.spawn().map_err(|error| {
        FrameworkError::new(
            "TOOL_START_FAILED",
            format!("Could not start {tool}: {}", error.kind()),
        )
    })?;
    let mut group = CommandGroup::attach(&child)?;
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let result = tokio::select! {
        biased;
        () = cancellation.cancelled() => Err(cancelled()),
        result = tokio::time::timeout(deadline, async {
            let (status, output, diagnostic) = tokio::try_join!(group.wait(&mut child), bounded(stdout), bounded(stderr))?;
            if !status.success() {
                let code = status.code().map_or_else(|| "signal".to_owned(), |code| code.to_string());
                let label = diagnostic_label(&output, &diagnostic);
                return Ok(Err(FrameworkError::new(label, format!("{tool} exited with {code} ({} stdout and {} diagnostic bytes; raw output not returned)", output.len(), diagnostic.len()))));
            }
            Ok::<_, std::io::Error>(Ok(String::from_utf8_lossy(&output).into_owned()))
        }) => match result {
            Ok(Ok(value)) => value,
            Ok(Err(error)) => Err(FrameworkError::new("TOOL_OUTPUT_FAILED", format!("{tool} output exceeded a bound or could not be read: {}", error.kind()))),
            Err(_) => Err(FrameworkError::new("TOOL_TIMEOUT", format!("{tool} timed out"))),
        },
    };
    drop(group);
    if result.is_err() {
        let _ = child.kill().await;
    }
    result
}

fn diagnostic_label(output: &[u8], diagnostic: &[u8]) -> &'static str {
    for label in [
        "ERR_PNPM_NO_MATCHING_VERSION",
        "ERR_PNPM_FETCH_404",
        "ERR_PNPM_PATCH_NOT_APPLIED",
        "ERR_PNPM_PATCH_FAILED",
        "ERR_PNPM_LINKED_PKG_DIR_NOT_FOUND",
        "ERR_PNPM_UNSUPPORTED_ENGINE",
        "ERR_PNPM_META_FETCH_FAIL",
        "ERR_PNPM_FETCH_FAIL",
        "ERR_PNPM_TARBALL_INTEGRITY",
        "ERR_PNPM_OUTDATED_LOCKFILE",
        "ENOTFOUND",
        "ECONNREFUSED",
        "CERT_HAS_EXPIRED",
    ] {
        if [output, diagnostic].iter().any(|bytes| {
            bytes
                .windows(label.len())
                .any(|window| window == label.as_bytes())
        }) {
            return label;
        }
    }
    let text = String::from_utf8_lossy(diagnostic);
    if text.contains("fatal: repository ") && text.contains(" not found") {
        return "GIT_SMART_HTTP_UNAVAILABLE";
    }
    if text.contains("shallow.lock") && text.contains("File exists") {
        return "GIT_LOCK_CONFLICT";
    }
    for (needle, code) in [
        ("curl 60 ", "GIT_TLS_FAILED"),
        ("SSL certificate", "GIT_TLS_FAILED"),
        ("certificate verification failed", "GIT_TLS_FAILED"),
        ("CERT_TRUST_", "GIT_TLS_FAILED"),
        ("SEC_E_UNTRUSTED_ROOT", "GIT_TLS_FAILED"),
        ("curl 28 ", "GIT_NETWORK_TIMEOUT"),
        ("timed out", "GIT_NETWORK_TIMEOUT"),
        ("Operation too slow", "GIT_NETWORK_TIMEOUT"),
        ("missing close_notify", "GIT_TRANSFER_FAILED"),
        ("Connection was reset", "GIT_TRANSFER_FAILED"),
        ("Connection reset by peer", "GIT_TRANSFER_FAILED"),
        ("schannel:", "GIT_TLS_FAILED"),
        ("Could not resolve proxy", "GIT_DNS_FAILED"),
        (
            "CONNECT tunnel failed, response 503",
            "GIT_NETWORK_UNAVAILABLE",
        ),
        (
            "CONNECT tunnel failed, response 502",
            "GIT_NETWORK_UNAVAILABLE",
        ),
        (
            "CONNECT tunnel failed, response 504",
            "GIT_NETWORK_UNAVAILABLE",
        ),
        ("CONNECT tunnel failed, response 407", "GIT_ACCESS_DENIED"),
        ("returned error: 502", "GIT_TRANSFER_FAILED"),
        ("returned error: 503", "GIT_TRANSFER_FAILED"),
        ("returned error: 504", "GIT_TRANSFER_FAILED"),
        ("returned error: 500", "GIT_TRANSFER_FAILED"),
        ("returned error: 429", "GIT_TRANSFER_FAILED"),
        ("returned error: 403", "GIT_ACCESS_DENIED"),
        ("returned error: 401", "GIT_ACCESS_DENIED"),
        ("could not read Username", "GIT_ACCESS_DENIED"),
        ("not our ref", "GIT_REF_NOT_FOUND"),
        (
            "not valid: is this a git repository",
            "GIT_SMART_HTTP_UNAVAILABLE",
        ),
        (
            "does not appear to be a git repository",
            "GIT_SMART_HTTP_UNAVAILABLE",
        ),
        ("dumb http transport", "GIT_SMART_HTTP_UNAVAILABLE"),
        ("returned error: 405", "GIT_SMART_HTTP_UNAVAILABLE"),
        ("returned error: 404", "GIT_SMART_HTTP_UNAVAILABLE"),
        ("repository not found", "GIT_SMART_HTTP_UNAVAILABLE"),
        ("unadvertised object", "GIT_REF_NOT_FOUND"),
        ("Could not find remote branch", "GIT_REF_NOT_FOUND"),
        ("fsck error", "GIT_OBJECT_INVALID"),
        ("Failed to connect", "GIT_NETWORK_UNAVAILABLE"),
        ("Could not resolve host", "GIT_DNS_FAILED"),
        ("early EOF", "GIT_TRANSFER_FAILED"),
        ("curl 18 ", "GIT_TRANSFER_FAILED"),
        ("curl 56 ", "GIT_TRANSFER_FAILED"),
        ("Permission denied", "TOOL_PERMISSION_DENIED"),
        ("couldn't find remote ref", "GIT_REF_NOT_FOUND"),
    ] {
        if text.contains(needle) {
            return code;
        }
    }
    "TOOL_FAILED"
}

async fn bounded(reader: impl AsyncRead + Unpin) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take((OUTPUT_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .await?;
    if bytes.len() > OUTPUT_LIMIT {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Output limit exceeded",
        ));
    }
    Ok(bytes)
}

pub(crate) fn cancelled() -> FrameworkError {
    FrameworkError::new("CANCELLED", "Framework operation cancelled")
}

#[cfg(windows)]
struct CommandGroup(std::os::windows::io::OwnedHandle);
#[cfg(windows)]
impl CommandGroup {
    fn attach(child: &Child) -> std::io::Result<Self> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::System::JobObjects::*;
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let process = child
            .raw_handle()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "Child exited"))?;
        if unsafe {
            SetInformationJobObject(
                handle.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            ) == 0
                || AssignProcessToJobObject(handle.as_raw_handle(), process) == 0
        } {
            return Err(std::io::Error::last_os_error());
        }
        let group = Self(handle);
        resume_assigned(
            child
                .id()
                .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "Child exited"))?,
        )?;
        Ok(group)
    }

    async fn wait(&mut self, child: &mut Child) -> std::io::Result<std::process::ExitStatus> {
        let status = child.wait().await?;
        use std::os::windows::io::AsRawHandle;
        unsafe {
            windows_sys::Win32::System::JobObjects::TerminateJobObject(self.0.as_raw_handle(), 1)
        };
        Ok(status)
    }
}

#[cfg(windows)]
fn resume_assigned(pid: u32) -> std::io::Result<()> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::*,
        System::{Diagnostics::ToolHelp::*, Threading::*},
    };
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error());
    }
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = THREADENTRY32 {
        dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    if unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut resumed = 0;
    loop {
        if entry.th32OwnerProcessID == pid {
            let thread = unsafe {
                OpenThread(
                    THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION,
                    0,
                    entry.th32ThreadID,
                )
            };
            if thread.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
            if unsafe { GetProcessIdOfThread(thread.as_raw_handle()) } != pid {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "Tool thread ownership changed",
                ));
            }
            if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
                return Err(std::io::Error::last_os_error());
            }
            resumed += 1;
        }
        if unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) } == 0 {
            if unsafe { GetLastError() } != ERROR_NO_MORE_FILES {
                return Err(std::io::Error::last_os_error());
            }
            break;
        }
    }
    if resumed != 1 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Expected exactly one suspended initial tool thread",
        ));
    }
    Ok(())
}
#[cfg(windows)]
impl Drop for CommandGroup {
    fn drop(&mut self) {
        use std::os::windows::io::AsRawHandle;
        unsafe {
            windows_sys::Win32::System::JobObjects::TerminateJobObject(self.0.as_raw_handle(), 1)
        };
    }
}

#[cfg(unix)]
struct CommandGroup(Option<i32>);
#[cfg(unix)]
impl CommandGroup {
    fn attach(child: &Child) -> std::io::Result<Self> {
        child
            .id()
            .and_then(|pid| i32::try_from(pid).ok())
            .map(|pid| Self(Some(pid)))
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "Child exited"))
    }

    async fn wait(&mut self, child: &mut Child) -> std::io::Result<std::process::ExitStatus> {
        let pid = self.0.expect("tracked child");
        loop {
            if process_exit_observed(pid)? {
                self.terminate();
                return child.wait().await;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    fn terminate(&mut self) {
        if let Some(pid) = self.0.take() {
            unsafe { libc::kill(-pid, libc::SIGKILL) };
        }
    }
}
#[cfg(unix)]
fn process_exit_observed(pid: i32) -> std::io::Result<bool> {
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    if unsafe {
        libc::waitid(
            libc::P_PID,
            pid as libc::id_t,
            &mut info,
            libc::WEXITED | libc::WNOWAIT | libc::WNOHANG,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(unsafe { info.si_pid() } != 0)
}
#[cfg(unix)]
impl Drop for CommandGroup {
    fn drop(&mut self) {
        self.terminate();
    }
}

pub(crate) fn is_commit(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(crate) fn read_head(project: &ProjectRoot) -> Result<(Option<String>, String)> {
    let head = project.read(".git/HEAD", 4096)?.content;
    let head = head.trim();
    if is_commit(head) {
        return Ok((None, head.to_ascii_lowercase()));
    }
    let reference = head
        .strip_prefix("ref: refs/heads/")
        .filter(|branch| {
            !branch.is_empty()
                && branch.len() <= 256
                && branch.split('/').all(crate::project::valid_component)
                && !branch.contains("..")
                && !branch.contains("@{")
        })
        .ok_or_else(|| {
            FrameworkError::new(
                "GIT_HEAD_UNSUPPORTED",
                "Only normal branch refs or detached SHA-1 HEAD are supported",
            )
        })?;
    let full_ref = format!("refs/heads/{reference}");
    let commit = match project.read(&format!(".git/{full_ref}"), 4096) {
        Ok(file) => file.content.trim().to_owned(),
        Err(error) if error.code == "NOT_FOUND" => {
            let refs = project.read(".git/packed-refs", 1024 * 1024)?.content;
            refs.lines()
                .filter_map(|line| line.split_once(' '))
                .find_map(|(commit, name)| {
                    (name == full_ref && is_commit(commit)).then(|| commit.to_owned())
                })
                .ok_or_else(|| {
                    FrameworkError::new("GIT_HEAD_UNSUPPORTED", "Current Git branch ref is missing")
                })?
        }
        Err(error) => return Err(error),
    };
    if !is_commit(&commit) {
        return Err(FrameworkError::new(
            "GIT_HEAD_UNSUPPORTED",
            "Current Git branch ref is not a SHA-1 commit",
        ));
    }
    Ok((Some(reference.to_owned()), commit.to_ascii_lowercase()))
}

pub(crate) async fn inspect_git(
    project: &ProjectRoot,
    git: &GitExecutable,
    cancellation: &CancellationToken,
) -> Result<GitState> {
    inspect_git_status(project, git, cancellation, false).await
}

pub(crate) async fn inspect_git_status(
    project: &ProjectRoot,
    git: &GitExecutable,
    cancellation: &CancellationToken,
    include_ignored: bool,
) -> Result<GitState> {
    let _metadata = project.subdirectory(".git")?;
    let objects = project.subdirectory(".git/objects")?;
    let mut objects_held = Vec::new();
    hold_object_tree(&objects, 0, &mut objects_held)?;
    for unsupported in [
        ".git/commondir",
        ".git/objects/info/alternates",
        ".git/objects/info/http-alternates",
    ] {
        match project.read_bytes(unsupported, 1) {
            Err(error) if error.code == "NOT_FOUND" => {}
            _ => {
                return Err(FrameworkError::new(
                    "GIT_STORAGE_UNSUPPORTED",
                    "Worktree, alternate, linked or shared Git metadata is not inspected",
                ));
            }
        }
    }
    let (branch, commit) = read_head(project)?;
    let index = match project.read_bytes(".git/index", 8 * 1024 * 1024) {
        Ok(index) => Some(index),
        Err(error) if error.code == "NOT_FOUND" => None,
        Err(error) => return Err(error),
    };
    let temp = tempfile::Builder::new()
        .prefix("tsukimi-git-inspect-")
        .tempdir()?;
    let repo = ProjectRoot::open(temp.path())?;
    let shadow = repo.create_directory("repo")?;
    shadow.create_directory("refs")?;
    shadow.create_directory("objects")?;
    shadow.create_file("HEAD", format!("{commit}\n").as_bytes())?;
    shadow.create_file("config", if cfg!(windows) { b"[core]\nrepositoryformatversion=0\nbare=false\nfilemode=false\nsymlinks=false\nignorecase=true\n" } else { b"[core]\nrepositoryformatversion=0\nbare=false\nfilemode=true\n" })?;
    if include_ignored {
        git.run(
            project.path(),
            ["read-tree", commit.as_str()],
            Some((shadow.path(), objects.path())),
            cancellation,
        )
        .await?;
    } else if let Some(index) = index {
        shadow.create_file("index", &index)?;
    }
    match project.read_bytes(".git/info/exclude", 256 * 1024) {
        Ok(exclude) => {
            shadow.create_directory("info")?;
            shadow.create_file("info/exclude", &exclude)?;
        }
        Err(error) if error.code == "NOT_FOUND" => {}
        Err(error) => return Err(error),
    }
    project.ensure_current()?;
    let output = git
        .run(
            project.path(),
            [
                "status",
                "--porcelain=v1",
                "--untracked-files=normal",
                if include_ignored {
                    "--ignored=matching"
                } else {
                    "--ignored=no"
                },
                "--ignore-submodules=all",
                "--no-renames",
            ],
            Some((shadow.path(), objects.path())),
            cancellation,
        )
        .await?;
    project.ensure_current()?;
    let status: Vec<_> = output.lines().map(str::to_owned).collect();
    if status.len() > 1024 {
        return Err(FrameworkError::new(
            "GIT_STATUS_LIMIT",
            "Git status exceeds the entry limit",
        ));
    }
    Ok(GitState {
        branch,
        commit,
        dirty: !status.is_empty(),
        status,
    })
}

fn hold_object_tree(
    root: &ProjectRoot,
    depth: usize,
    held: &mut Vec<crate::ProjectFile>,
) -> Result<()> {
    if depth > 4 {
        return Err(FrameworkError::new(
            "GIT_STORAGE_UNSUPPORTED",
            "Git object directory nesting exceeds the safe inspection bound",
        ));
    }
    for entry in root.list("", 4096)? {
        match entry.kind.as_str() {
            "directory" => hold_object_tree(&root.subdirectory(&entry.name)?, depth + 1, held)?,
            "file" if held.len() < 16384 => held.push(root.hold_file(&entry.name)?),
            _ => {
                return Err(FrameworkError::new(
                    "GIT_STORAGE_UNSUPPORTED",
                    "Git object store is linked, special or exceeds the inspection bound",
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod fetch_tests;
