use std::{
    env,
    ffi::OsString,
    fs::{self, File},
    io::{self, Read, Seek},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::Duration,
};

use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::process::{Child, Command as AsyncCommand};
use tsukimi_local::{
    DesktopUpdateStorage, LocalRequest, OfflineOwner, OwnerIdentity, OwnerShutdownStatus,
    owner_identity, request_for_owner,
};
use windows_sys::Win32::{
    Foundation::{ERROR_INVALID_PARAMETER, WAIT_OBJECT_0},
    System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        QueryFullProcessImageNameW, WaitForSingleObject,
    },
};

use crate::desktop_feed::{DAEMON, Feed, GUI, Offer, STORE, UpdateResult};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const PROBE: &str = "DESKTOP_UPDATE_PROBE_FAILED";
const OWNER: &str = "DESKTOP_UPDATE_OWNER_MISMATCH";
const RESTART: &str = "DESKTOP_UPDATE_RESTART_FAILED";
const SPACE: &str = "DESKTOP_UPDATE_SPACE";
const INTERRUPTED: &str = "DESKTOP_UPDATE_INTERRUPTED";
const CANCELLED: &str = "DESKTOP_UPDATE_CANCELLED";
const BOUND: u64 = 64 * 1024 * 1024;

pub(crate) struct Context {
    root: PathBuf,
    base: PathBuf,
    image: PathBuf,
    arguments: Vec<OsString>,
    namespace: String,
    flavor: &'static str,
    feed: Option<Feed>,
    dispatched: bool,
    _verified_slot: Option<(DesktopUpdateStorage, Vec<File>)>,
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Release {
    id: String,
    version: Version,
    revision: String,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Journal {
    active: Option<Release>,
    pending: Option<Release>,
    last_error: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    enabled: bool,
    flavor: &'static str,
    current_version: &'static str,
    phase: &'static str,
    version: Option<String>,
    revision: Option<String>,
    bytes: u64,
    total_bytes: Option<u64>,
    error_code: Option<String>,
}

pub(crate) struct Updater {
    context: Context,
    state: Mutex<(Status, Option<Offer>)>,
    cancellation: tokio::sync::watch::Sender<bool>,
}

impl Context {
    pub(crate) fn new(options: &crate::DesktopOptions) -> UpdateResult<Self> {
        let image = canonical(&env::current_exe().map_err(|_| STORE)?)?;
        let dispatched = options.update_base.is_some();
        let base = options
            .update_base
            .as_deref()
            .map(canonical)
            .transpose()?
            .unwrap_or_else(|| image.clone());
        if base.file_name().and_then(|name| name.to_str()) != Some(GUI) {
            return Err(STORE);
        }
        let directory = base.parent().ok_or(STORE)?;
        let portable = match fs::symlink_metadata(directory.join("tsukimi.portable")) {
            Ok(file) => {
                use std::os::windows::fs::MetadataExt;
                if !file.is_file() || file.file_attributes() & 0x400 != 0 {
                    return Err(STORE);
                }
                !options.explicit_root
                    || (options.root.is_dir()
                        && directory.join("data").is_dir()
                        && canonical(&options.root)? == canonical(&directory.join("data"))?)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(_) => return Err(STORE),
        };
        let (namespace, flavor) = if portable {
            ("portable".into(), "portable")
        } else {
            let digest = Sha256::digest(directory.to_string_lossy().to_lowercase());
            (
                format!("installed-{}", hex::encode(&digest[..16])),
                "installed",
            )
        };
        let feed = if cfg!(all(target_arch = "x86_64", target_env = "msvc")) {
            configured_feed(options, portable, flavor)?
        } else {
            None
        };
        Ok(Self {
            root: options.root.clone(),
            base,
            image,
            arguments: options.update_arguments.clone(),
            namespace,
            flavor,
            feed,
            dispatched,
            _verified_slot: None,
        })
    }

    pub(crate) fn bootstrap(&mut self, wait_for: Option<u32>) -> UpdateResult<bool> {
        if let Some(pid) = wait_for {
            if self.dispatched {
                return Err(RESTART);
            }
            wait_for_exit(pid)?;
        }
        let store = match DesktopUpdateStorage::open(&self.root, &self.namespace, false) {
            Ok(store) => store,
            Err(error) if !self.dispatched && error.kind() == io::ErrorKind::NotFound => {
                return Ok(false);
            }
            Err(_) => return Err(STORE),
        };
        let mut journal = read_journal(&store)?;
        let Some(feed) = &self.feed else {
            return if self.dispatched || journal.active.is_some() {
                Err("DESKTOP_UPDATE_CHANNEL_UNCONFIGURED")
            } else {
                Ok(false)
            };
        };
        if journal.pending.is_some()
            && let Ok(_lock) = store.lock()
        {
            journal = read_journal(&store)?;
            if journal.pending.take().is_some() {
                journal.last_error = Some(INTERRUPTED.into());
                save_journal(&store, &journal)?;
            }
        }
        let Some(release) = journal.active else {
            return if self.dispatched {
                Err(STORE)
            } else {
                Ok(false)
            };
        };
        let slot = store.generation(&release.id).map_err(|_| STORE)?;
        let offer = feed.read(&slot)?;
        if offer.manifest.version != release.version || offer.revision != release.revision {
            return Err(STORE);
        }
        let pins = offer.manifest.pin(&slot)?;
        let selected = slot.path().join(GUI);
        if self.dispatched {
            if canonical(&selected)? != self.image || release.version.to_string() != CURRENT {
                return Err(STORE);
            }
            self._verified_slot = Some((slot, pins));
            return Ok(false);
        }
        Command::new(selected)
            .args(&self.arguments)
            .arg("--update-base")
            .arg(&self.base)
            .current_dir(slot.path())
            .spawn()
            .map_err(|_| RESTART)?;
        Ok(true)
    }

    fn store(&self) -> UpdateResult<DesktopUpdateStorage> {
        DesktopUpdateStorage::open(&self.root, &self.namespace, true).map_err(|_| STORE)
    }

    pub(crate) fn launcher(&self) -> &Path {
        &self.base
    }

    pub(crate) fn is_dispatched(&self) -> bool {
        self.dispatched
    }

    pub(crate) async fn live_owner(&self) -> UpdateResult<OwnerIdentity> {
        let owner = owner_identity(&self.root).map_err(|_| OWNER)?;
        let expected = self.image.with_file_name(DAEMON);
        if canonical(&process_image(owner.server_pid)?)? != canonical(&expected)? {
            return Err(OWNER);
        }
        let value = request_for_owner(&self.root, &owner, health())
            .await
            .map_err(|_| OWNER)?;
        if value.status != 200
            || value.body["status"] != "ok"
            || value.body["protocolVersion"] != 1
            || value.body["version"] != CURRENT
        {
            return Err(OWNER);
        }
        Ok(owner)
    }
}

impl Updater {
    pub(crate) fn new(context: Context) -> UpdateResult<Self> {
        let enabled = context.feed.is_some();
        let mut status = Status {
            enabled,
            flavor: context.flavor,
            current_version: CURRENT,
            phase: if enabled { "idle" } else { "unsupported" },
            version: None,
            revision: None,
            bytes: 0,
            total_bytes: None,
            error_code: None,
        };
        if enabled {
            let journal = read_journal(&context.store()?)?;
            if let Some(error) = journal.last_error {
                status.phase = match error.as_str() {
                    INTERRUPTED => "interrupted",
                    CANCELLED => "cancelled",
                    _ => "failed",
                };
                status.error_code = Some(error);
            } else if context.dispatched {
                status.phase = "activated";
            }
        }
        Ok(Self {
            context,
            state: Mutex::new((status, None)),
            cancellation: tokio::sync::watch::channel(false).0,
        })
    }

    pub(crate) fn status(&self) -> UpdateResult<Status> {
        Ok(self.state.lock().map_err(|_| STORE)?.0.clone())
    }

    pub(crate) fn launcher(&self) -> &Path {
        self.context.launcher()
    }

    pub(crate) async fn check(&self) -> UpdateResult<Status> {
        let feed = self
            .context
            .feed
            .as_ref()
            .ok_or("DESKTOP_UPDATE_CHANNEL_UNCONFIGURED")?;
        {
            let mut state = self.state.lock().map_err(|_| STORE)?;
            if matches!(
                state.0.phase,
                "checking" | "downloading" | "stopping" | "snapshotting" | "probing" | "restarting"
            ) {
                return Err("DESKTOP_UPDATE_BUSY");
            }
            state.0.phase = "checking";
            state.0.error_code = None;
            state.0.version = None;
            state.0.revision = None;
            state.0.total_bytes = None;
            state.0.bytes = 0;
            state.1 = None;
        }
        let result = feed.check().await;
        let mut state = self.state.lock().map_err(|_| STORE)?;
        match result {
            Ok(offer) if offer.manifest.version > current()? => {
                state.0.phase = "available";
                state.0.version = Some(offer.manifest.version.to_string());
                state.0.revision = Some(offer.revision.clone());
                state.0.total_bytes = Some(offer.manifest.total());
                state.1 = Some(offer);
            }
            Ok(_) => state.0.phase = "upToDate",
            Err(error) => {
                state.0.phase = "failed";
                state.0.error_code = Some(error.into());
            }
        }
        Ok(state.0.clone())
    }

    pub(crate) fn begin(&self, revision: &str, confirmed: bool) -> UpdateResult<()> {
        let mut state = self.state.lock().map_err(|_| STORE)?;
        if !confirmed
            || state.0.phase != "available"
            || state.0.revision.as_deref() != Some(revision)
        {
            return Err("DESKTOP_UPDATE_REVIEW_REQUIRED");
        }
        self.cancellation.send_replace(false);
        state.0.phase = "downloading";
        Ok(())
    }

    pub(crate) fn cancel(&self) -> UpdateResult<()> {
        let state = self.state.lock().map_err(|_| STORE)?;
        if state.0.phase != "downloading" {
            return Err("DESKTOP_UPDATE_CANNOT_CANCEL");
        }
        self.cancellation.send_replace(true);
        Ok(())
    }

    pub(crate) async fn apply(&self) -> UpdateResult<()> {
        let result = self.run().await;
        if let Err(error) = result
            && let Ok(mut state) = self.state.lock()
        {
            state.0.phase = if error == CANCELLED {
                "cancelled"
            } else {
                "failed"
            };
            state.0.error_code = Some(error.into());
        }
        result
    }

    async fn run(&self) -> UpdateResult<()> {
        let offer = self
            .state
            .lock()
            .map_err(|_| STORE)?
            .1
            .take()
            .ok_or("DESKTOP_UPDATE_REVIEW_REQUIRED")?;
        let feed = self.context.feed.as_ref().ok_or(STORE)?;
        let store = self.context.store()?;
        let _serial = store.lock().map_err(|_| "DESKTOP_UPDATE_BUSY")?;
        let mut journal = read_journal(&store)?;
        if journal.pending.is_some()
            || offer.manifest.version <= current()?
            || journal
                .active
                .as_ref()
                .is_some_and(|active| offer.manifest.version <= active.version)
        {
            return Err("DESKTOP_UPDATE_VERSION_FLOOR");
        }
        feed.verify_offer_age(&offer)?;
        if store.space().map_err(|_| SPACE)? < offer.manifest.total() + BOUND {
            return Err(SPACE);
        }
        let (id, slot) = store.allocate().map_err(|_| STORE)?;
        let release = Release {
            id,
            version: offer.manifest.version.clone(),
            revision: offer.revision.clone(),
        };
        journal.pending = Some(release.clone());
        journal.last_error = None;
        save_journal(&store, &journal)?;

        let mut stopped = false;
        let staged = async {
            let mut cancellation = self.cancellation.subscribe();
            let download = feed.stage(&slot, &offer, |bytes| {
                if let Ok(mut state) = self.state.lock() {
                    state.0.bytes = bytes;
                }
            });
            tokio::select! {
                biased;
                _ = cancellation.wait_for(|cancel| *cancel) => return Err(CANCELLED),
                result = download => result?,
            }
            feed.verify_offer_age(&offer)?;
            let pins = offer.manifest.pin(&slot)?;
            let owner = self.context.live_owner().await?;
            {
                let mut state = self.state.lock().map_err(|_| STORE)?;
                if *cancellation.borrow() {
                    return Err(CANCELLED);
                }
                state.0.phase = "stopping";
            }
            crate::shutdown_owner(&self.context.root, &owner, true).await?;
            stopped = true;
            let offline = acquire_offline(&self.context.root, &owner).await?;
            self.phase("snapshotting");
            let (probe, digest, bytes) = snapshot(&offline, &slot)?;
            self.phase("probing");
            let (before, after) = probe_release(&slot, &probe, &offer).await?;
            slot.write(
                "snapshot.json",
                &serde_json::to_vec(&json!({"bytes":bytes,"sha256":digest,
                "previousVersion":CURRENT,"beforeSchema":before,"afterSchema":after}))
                .map_err(|_| STORE)?,
            )
            .map_err(|_| STORE)?;
            feed.verify_offer_age(&offer)?;
            Ok((offline, pins))
        }
        .await;

        let mut uncertain = false;
        let committed = staged.and_then(|(_offline, _pins)| {
            self.phase("restarting");
            Command::new(&self.context.base)
                .args(&self.context.arguments)
                .arg("--update-wait")
                .arg(std::process::id().to_string())
                .current_dir(self.context.base.parent().ok_or(RESTART)?)
                .spawn()
                .map_err(|_| RESTART)?;
            let next = Journal {
                active: Some(release),
                pending: None,
                last_error: None,
            };
            if let Err(error) = save_journal(&store, &next) {
                match read_journal(&store) {
                    Ok(observed)
                        if observed.active == next.active && observed.pending.is_none() =>
                    {
                        Ok(())
                    }
                    Ok(observed)
                        if observed.active == journal.active
                            && observed.pending == journal.pending =>
                    {
                        Err(error)
                    }
                    _ => {
                        uncertain = true;
                        Err("DESKTOP_UPDATE_ACTIVATION_UNCERTAIN")
                    }
                }
            } else {
                Ok(())
            }
        });
        if let Err(error) = committed {
            if uncertain {
                return Err(error);
            }
            journal.pending = None;
            journal.last_error = Some(error.into());
            let persisted = save_journal(&store, &journal);
            if stopped {
                tsukimi_local::ensure_daemon(&self.context.root)
                    .await
                    .map_err(|_| "DESKTOP_UPDATE_PREVIOUS_OWNER_UNAVAILABLE")?;
                self.context.live_owner().await?;
            }
            persisted?;
            return Err(error);
        }
        Ok(())
    }

    fn phase(&self, phase: &'static str) {
        if let Ok(mut state) = self.state.lock() {
            state.0.phase = phase;
        }
    }
}

#[cfg(not(feature = "update-test-channel"))]
fn configured_feed(
    _: &crate::DesktopOptions,
    _: bool,
    flavor: &'static str,
) -> UpdateResult<Option<Feed>> {
    match (
        option_env!("TSUKIMI_DESKTOP_UPDATE_FEED").filter(|value| !value.is_empty()),
        option_env!("TSUKIMI_DESKTOP_UPDATE_PUBLIC_KEY").filter(|value| !value.is_empty()),
    ) {
        (Some(url), Some(key)) => Ok(Some(Feed::new(url, key, flavor, false)?)),
        _ => Ok(None),
    }
}

#[cfg(feature = "update-test-channel")]
fn configured_feed(
    options: &crate::DesktopOptions,
    portable: bool,
    flavor: &'static str,
) -> UpdateResult<Option<Feed>> {
    let (Ok(url), Ok(key)) = (
        env::var("TSUKIMI_R3_TEST_FEED"),
        env::var("TSUKIMI_R3_TEST_PUBLIC_KEY"),
    ) else {
        return Ok(None);
    };
    if !(options.explicit_root || portable)
        || !DesktopUpdateStorage::authorized_test_root(&options.root).map_err(|_| STORE)?
    {
        return Ok(None);
    }
    Ok(Some(Feed::new(&url, &key, flavor, true)?))
}

async fn acquire_offline(root: &Path, owner: &OwnerIdentity) -> UpdateResult<OfflineOwner> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        match OfflineOwner::acquire(root, owner) {
            Ok(offline) => return Ok(offline),
            Err(error)
                if (error.kind() == io::ErrorKind::WouldBlock
                    || error.raw_os_error() == Some(33))
                    && tokio::time::Instant::now() < deadline =>
            {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(_) => return Err("DESKTOP_UPDATE_OFFLINE_OWNER"),
        }
    }
}

fn snapshot(
    owner: &OfflineOwner,
    slot: &DesktopUpdateStorage,
) -> UpdateResult<(PathBuf, String, u64)> {
    let mut source = owner
        .database()
        .map_err(|_| "DESKTOP_UPDATE_SNAPSHOT_UNAVAILABLE")?;
    let length = source.metadata().map_err(|_| STORE)?.len();
    if !(100..=1024 * 1024 * 1024).contains(&length)
        || slot.space().map_err(|_| SPACE)? < 3 * length + BOUND
    {
        return Err(SPACE);
    }
    let expected = hash_file(&mut source, length)?;
    {
        let mut copy = slot.create("manager-before.sqlite").map_err(|_| STORE)?;
        if io::copy(&mut source.take(length + 1), &mut copy).map_err(|_| STORE)? != length {
            return Err(STORE);
        }
        copy.sync_all().map_err(|_| STORE)?;
    }
    let mut copy = slot.pin("manager-before.sqlite").map_err(|_| STORE)?;
    if hash_file(&mut copy, length)? != expected {
        return Err(STORE);
    }
    let probe = slot.probe_copy(&mut copy).map_err(|_| STORE)?;
    Ok((probe, expected, length))
}

fn hash_file(file: &mut File, length: u64) -> UpdateResult<String> {
    let mut digest = Sha256::new();
    if io::copy(&mut file.take(length + 1), &mut digest).map_err(|_| STORE)? != length {
        return Err(STORE);
    }
    file.rewind().map_err(|_| STORE)?;
    Ok(hex::encode(digest.finalize()))
}

async fn probe_release(
    slot: &DesktopUpdateStorage,
    probe: &Path,
    offer: &Offer,
) -> UpdateResult<(u64, u64)> {
    let mut daemon = spawn_probe(slot, DAEMON, probe)?;
    let result = tokio::time::timeout(Duration::from_secs(70), async {
        let (owner, before, after) = probe_health(&mut daemon, probe, offer).await?;
        let mut gui = spawn_probe(slot, GUI, probe)?;
        if !gui.wait().await.map_err(|_| PROBE)?.success()
            || !tsukimi_local::desktop_probe_ready(probe, &offer.manifest.version.to_string())
                .map_err(|_| PROBE)?
        {
            return Err(PROBE);
        }
        let stop = request_for_owner(
            probe,
            &owner,
            LocalRequest {
                method: "POST".into(),
                path: "/api/v1/owner/shutdown".into(),
                body: Some(json!({"confirmed":true})),
                idempotency_key: Some("desktop-update-probe-stop".into()),
            },
        )
        .await
        .map_err(|_| PROBE)?;
        if stop.body != json!({"stopping":true})
            || !daemon.wait().await.map_err(|_| PROBE)?.success()
            || tsukimi_local::read_shutdown_receipt(probe, &owner)
                .map_err(|_| PROBE)?
                .status
                != OwnerShutdownStatus::Succeeded
        {
            return Err(PROBE);
        }
        Ok((before, after))
    })
    .await;
    if !matches!(result, Ok(Ok(_))) {
        let _ = daemon.kill().await;
    }
    result.map_err(|_| PROBE)?
}

fn spawn_probe(slot: &DesktopUpdateStorage, name: &str, root: &Path) -> UpdateResult<Child> {
    AsyncCommand::new(slot.path().join(name))
        .arg("--desktop-update-probe")
        .arg(root)
        .current_dir(slot.path())
        .env_remove("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x08000000)
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| PROBE)
}

async fn probe_health(
    daemon: &mut Child,
    probe: &Path,
    offer: &Offer,
) -> UpdateResult<(OwnerIdentity, u64, u64)> {
    let version = offer.manifest.version.to_string();
    loop {
        if daemon.try_wait().map_err(|_| PROBE)?.is_some() {
            return Err(PROBE);
        }
        if let Ok(owner) = owner_identity(probe) {
            if Some(owner.server_pid) != daemon.id() {
                return Err(PROBE);
            }
            if let Ok(response) = request_for_owner(probe, &owner, health()).await {
                let before = response.body["beforeSchema"].as_u64().ok_or(PROBE)?;
                let after = response.body["afterSchema"].as_u64().ok_or(PROBE)?;
                if response.status != 200
                    || response.body["status"] != "ok"
                    || response.body["protocolVersion"] != 1
                    || response.body["version"] != version
                    || after != u64::from(offer.manifest.schema_version)
                    || before > after
                    || before == 0
                {
                    return Err(PROBE);
                }
                return Ok((owner, before, after));
            }
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
}

pub(crate) fn health() -> LocalRequest {
    LocalRequest {
        method: "GET".into(),
        path: "/api/v1/health".into(),
        body: None,
        idempotency_key: None,
    }
}

pub(crate) fn probe_ready(root: &Path, response: &Value) -> UpdateResult<()> {
    if response["status"] != "ok"
        || response["version"] != CURRENT
        || response["afterSchema"].as_u64().is_none()
    {
        return Err(PROBE);
    }
    tsukimi_local::mark_desktop_probe_ready(root, CURRENT).map_err(|_| PROBE)
}

fn read_journal(store: &DesktopUpdateStorage) -> UpdateResult<Journal> {
    store
        .read("active.json")
        .map_err(|_| STORE)?
        .map(|bytes| serde_json::from_slice(&bytes).map_err(|_| STORE))
        .transpose()
        .map(Option::unwrap_or_default)
}

fn save_journal(store: &DesktopUpdateStorage, state: &Journal) -> UpdateResult<()> {
    store
        .write(
            "active.json",
            &serde_json::to_vec(state).map_err(|_| STORE)?,
        )
        .map_err(|_| STORE)
}

fn current() -> UpdateResult<Version> {
    Version::parse(CURRENT).map_err(|_| STORE)
}

fn canonical(path: &Path) -> UpdateResult<PathBuf> {
    path.canonicalize().map_err(|_| STORE)
}

fn process_image(pid: u32) -> UpdateResult<PathBuf> {
    let handle = process(pid, PROCESS_QUERY_LIMITED_INFORMATION).map_err(|_| OWNER)?;
    let mut path = vec![0u16; 32768];
    let mut length = path.len() as u32;
    if unsafe {
        QueryFullProcessImageNameW(handle.as_raw_handle(), 0, path.as_mut_ptr(), &mut length)
    } == 0
    {
        return Err(OWNER);
    }
    use std::os::windows::ffi::OsStringExt;
    Ok(PathBuf::from(OsString::from_wide(&path[..length as usize])))
}

fn wait_for_exit(pid: u32) -> UpdateResult<()> {
    match process(pid, PROCESS_SYNCHRONIZE) {
        Ok(handle)
            if unsafe { WaitForSingleObject(handle.as_raw_handle(), 45_000) } == WAIT_OBJECT_0 =>
        {
            Ok(())
        }
        Err(error) if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) && pid != 0 => {
            Ok(())
        }
        _ => Err(RESTART),
    }
}

fn process(pid: u32, access: u32) -> io::Result<OwnedHandle> {
    let handle = unsafe { OpenProcess(access, 0, pid) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}
