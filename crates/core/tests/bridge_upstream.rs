#![cfg(windows)]

use std::{
    collections::BTreeMap,
    env, fs,
    net::SocketAddr,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use rand::RngCore;
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional},
    net::{TcpListener, TcpStream},
    sync::{mpsc, watch},
    task::JoinHandle,
    time::{Instant, sleep, timeout},
};
use tsukimi_core::bridge::{Bridge, BridgeLaunch, BridgeState, BridgeStatus};
use tsukimi_local::LocalOwner;
use tsukimi_runtime::{BridgeArtifact, DatabaseStorage};
use tsukimi_supervisor::{LaunchSpec, ManagedProcess, TerminalSize, matches_identity};

const ARTIFACT: &[u8] = include_bytes!("../../../packages/manager-bridge/artifact/index.js");

fn id() -> String {
    let mut bytes = [0_u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn tools(name: &str) -> PathBuf {
    PathBuf::from(env::var_os(name).expect("Set the reviewed Phase 03 trial input"))
        .canonicalize()
        .unwrap()
}

fn compatible_path(path: &Path) -> String {
    let text = path.to_str().unwrap();
    text.strip_prefix(r"\\?\").unwrap_or(text).into()
}

fn prepare_environment(home: &Path) -> BTreeMap<String, String> {
    let home = compatible_path(home);
    fs::create_dir_all(&home).unwrap();
    let mut result = BTreeMap::new();
    for name in ["SYSTEMROOT", "WINDIR", "TEMP", "TMP"] {
        if let Ok(value) = env::var(name) {
            result.insert(name.into(), value);
        }
    }
    for name in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "PM2_HOME",
        "PATH",
    ] {
        result.insert(name.into(), home.clone());
    }
    if let Ok(system) = env::var("SYSTEMROOT") {
        result.insert("ComSpec".into(), format!("{system}\\System32\\cmd.exe"));
    }
    result.insert("PUPPETEER_SKIP_DOWNLOAD".into(), "true".into());
    result.insert("FORCE_TTY".into(), "1".into());
    result
}

struct Child {
    process: ManagedProcess,
    output: mpsc::Receiver<Vec<u8>>,
    transcript: Vec<u8>,
    redactions: Vec<String>,
}

impl Child {
    fn start(spec: LaunchSpec, terminal: bool, redactions: Vec<String>) -> Self {
        let mut process = if terminal {
            ManagedProcess::spawn(spec)
        } else {
            ManagedProcess::spawn_piped(spec)
        }
        .unwrap();
        let output = process.take_output().unwrap();
        Self {
            process,
            output,
            transcript: Vec::new(),
            redactions,
        }
    }

    fn drain(&mut self) {
        while let Ok(bytes) = self.output.try_recv() {
            self.transcript.extend(bytes);
            if self.transcript.len() > 131_072 {
                self.transcript.drain(..65_536);
            }
        }
    }

    fn redact(&self) -> String {
        let mut text = String::from_utf8_lossy(&self.transcript).into_owned();
        for secret in &self.redactions {
            text = text.replace(secret, "[REDACTED]");
        }
        text
    }

    async fn until(&mut self, marker: &str) {
        let end = Instant::now() + Duration::from_secs(60);
        while Instant::now() < end {
            self.drain();
            if self.redact().contains(marker) {
                return;
            }
            if self.process.try_wait().unwrap().is_some() {
                break;
            }
            sleep(Duration::from_millis(30)).await;
        }
        panic!("upstream did not report {marker:?}: {}", self.redact());
    }

    async fn wait(&mut self) -> tsukimi_supervisor::ExitStatus {
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            self.drain();
            if let Some(exit) = self.process.try_wait().unwrap() {
                return exit;
            }
            sleep(Duration::from_millis(20)).await;
        }
        panic!("upstream did not exit: {}", self.redact());
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.drain();
            eprintln!(
                "owned test child {}: {}",
                self.process.identity().pid,
                self.redact()
            );
        }
        let _ = self.process.terminate_tree();
    }
}

fn spec(executable: &Path, cwd: &Path, home: &Path, arguments: Vec<String>) -> LaunchSpec {
    LaunchSpec {
        executable: executable.into(),
        allow_windows_executable_hardlinks: false,
        arguments,
        cwd: cwd.into(),
        environment: prepare_environment(home),
        inherit_environment: false,
        terminal_size: TerminalSize {
            columns: 120,
            rows: 40,
        },
    }
}

async fn resp(stream: &mut TcpStream, words: &[&str]) -> String {
    let mut wire = format!("*{}\r\n", words.len());
    for word in words {
        wire.push_str(&format!("${}\r\n{word}\r\n", word.len()));
    }
    stream.write_all(wire.as_bytes()).await.unwrap();
    let mut answer = [0_u8; 4096];
    let amount = timeout(Duration::from_secs(5), stream.read(&mut answer))
        .await
        .unwrap()
        .unwrap();
    String::from_utf8(answer[..amount].to_vec()).unwrap()
}

async fn redis(
    binary: &Path,
    state: &Path,
    home: &Path,
) -> (Child, TcpStream, DatabaseStorage, u16) {
    let reservation = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = reservation.local_addr().unwrap().port();
    let storage = DatabaseStorage::prepare(state, &id(), port).unwrap();
    drop(reservation);
    let child = Child::start(
        spec(binary, storage.directory(), home, vec!["redis.conf".into()]),
        false,
        vec![storage.credential().into()],
    );
    let end = Instant::now() + Duration::from_secs(10);
    let mut stream = loop {
        if let Ok(stream) = TcpStream::connect(("127.0.0.1", port)).await {
            break stream;
        }
        assert!(Instant::now() < end, "owned Redis failed to listen");
        sleep(Duration::from_millis(30)).await;
    };
    DatabaseStorage::verify_connection(&stream, child.process.identity().pid)
        .await
        .unwrap();
    assert!(resp(&mut stream, &["PING"]).await.starts_with("-NOAUTH"));
    assert_eq!(
        resp(&mut stream, &["AUTH", storage.credential()]).await,
        "+OK\r\n"
    );
    (child, stream, storage, port)
}

struct Relay {
    address: SocketAddr,
    cut: watch::Sender<u64>,
    task: JoinHandle<()>,
}

impl Relay {
    async fn start(url: &str) -> Self {
        let backend: SocketAddr = url
            .strip_prefix("ws://")
            .unwrap()
            .strip_suffix("/bridge")
            .unwrap()
            .parse()
            .unwrap();
        assert!(backend.ip().is_loopback());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (cut, mut signal) = watch::channel(0);
        let task = tokio::spawn(async move {
            while let Ok((mut client, peer)) = listener.accept().await {
                assert!(peer.ip().is_loopback());
                signal.borrow_and_update();
                let upgrade = async {
                    let mut request = Vec::with_capacity(1024);
                    while !request.ends_with(b"\r\n\r\n") {
                        if request.len() >= 8192 {
                            return Err(std::io::Error::other("upgrade too long"));
                        }
                        request.push(client.read_u8().await?);
                    }
                    let request = String::from_utf8(request).map_err(std::io::Error::other)?;
                    let mut lines = request.split("\r\n");
                    if lines.next() != Some("GET /bridge HTTP/1.1") {
                        return Err(std::io::Error::other("not bridge"));
                    }
                    let mut rewritten = String::from("GET /bridge HTTP/1.1\r\n");
                    let mut hosts = 0;
                    for line in lines {
                        if let Some((name, value)) = line.split_once(':')
                            && name.eq_ignore_ascii_case("host")
                        {
                            if value.trim() != address.to_string() {
                                return Err(std::io::Error::other("unexpected host"));
                            }
                            rewritten.push_str(&format!("Host: {backend}"));
                            hosts += 1;
                        } else {
                            rewritten.push_str(line);
                        }
                        rewritten.push_str("\r\n");
                    }
                    if hosts != 1 {
                        return Err(std::io::Error::other("unexpected host count"));
                    }
                    let mut server = TcpStream::connect(backend).await?;
                    server
                        .write_all(rewritten.trim_end_matches("\r\n").as_bytes())
                        .await?;
                    server.write_all(b"\r\n\r\n").await?;
                    Ok::<_, std::io::Error>(server)
                };
                if let Ok(Ok(mut server)) = timeout(Duration::from_secs(3), upgrade).await {
                    tokio::select! {
                        _ = copy_bidirectional(&mut client, &mut server) => (),
                        _ = signal.changed() => (),
                    }
                }
            }
        });
        Self { address, cut, task }
    }

    fn url(&self) -> String {
        format!("ws://{}/bridge", self.address)
    }

    fn disconnect(&self) {
        self.cut.send_modify(|number| *number += 1);
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn framework(
    node: &Path,
    project: &Path,
    home: &Path,
    name: &str,
    connection: (&BridgeLaunch, &str),
    artifact_url: Option<&str>,
    redis_secret: &str,
) -> Child {
    let (credentials, url) = connection;
    let mut arguments = Vec::new();
    if let Some(url) = artifact_url {
        arguments.extend(["--import".into(), url.into()]);
    }
    arguments.push("app.js".into());
    if name == "trss" {
        arguments.push("start".into());
    }
    let mut launch = spec(node, project, home, arguments);
    for (key, value) in [
        ("TSUKIMI_BRIDGE_URL", url.into()),
        ("TSUKIMI_BRIDGE_TOKEN", credentials.token.clone()),
        (
            "TSUKIMI_BRIDGE_INSTANCE_ID",
            credentials.instance_id.clone(),
        ),
        ("TSUKIMI_BRIDGE_SESSION_ID", credentials.session_id.clone()),
        ("TSUKIMI_BRIDGE_FRAMEWORK", name.into()),
        ("TSUKIMI_BRIDGE_FRAMEWORK_ROOT", compatible_path(project)),
        ("TSUKIMI_BRIDGE_ADVANCED_MONITORING", "true".into()),
    ] {
        launch.environment.insert(key.into(), value);
    }
    Child::start(
        launch,
        true,
        vec![credentials.token.clone(), redis_secret.into()],
    )
}

async fn status(
    bridge: &Bridge,
    id: &str,
    condition: impl Fn(&BridgeStatus) -> bool,
) -> BridgeStatus {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let view = bridge.status(id).expect("reservation must exist");
        if condition(&view) {
            return view;
        }
        assert!(
            Instant::now() < end,
            "Bridge did not reach the expected state: {view:?}"
        );
        sleep(Duration::from_millis(20)).await;
    }
}

fn configured(project: &Path, file: &str, content: &str) {
    let path = project.join("config").join("config").join(file);
    fs::write(path, content).unwrap();
}

#[tokio::test]
#[ignore = "runs reviewed Windows Node/Redis and two actual pinned Yunzai copies without real accounts"]
async fn actual_upstream_bridge() {
    let node = tools("TSUKIMI_PHASE04_NODE");
    let binary = tools("TSUKIMI_PHASE04_REDIS");
    let upstream = tools("TSUKIMI_PHASE04_UPSTREAM");
    let temporary = tempfile::Builder::new().prefix("t4b-").tempdir().unwrap();
    let root = temporary.path();
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/phase04/prepare-upstream.mjs");
    assert!(
        Command::new(&node)
            .arg(script)
            .arg(&upstream)
            .arg(root)
            .status()
            .unwrap()
            .success()
    );
    let trss = root.join("TRSS 月见");
    let miao = root.join("Miao 月见");
    let owner = LocalOwner::acquire(&root.join("state")).unwrap();
    let state = owner.root();
    let artifact =
        BridgeArtifact::prepare(state, &format!("{:x}", Sha256::digest(ARTIFACT)), ARTIFACT)
            .unwrap();
    let (mut trss_redis, mut trss_db, trss_storage, trss_port) =
        redis(&binary, state, &root.join("trss-redis-home")).await;
    let (mut miao_redis, mut miao_db, miao_storage, miao_port) =
        redis(&binary, state, &root.join("miao-redis-home")).await;
    for (project, port, secret) in [
        (&trss, trss_port, trss_storage.credential()),
        (&miao, miao_port, miao_storage.credential()),
    ] {
        configured(
            project,
            "redis.yaml",
            &format!("host: localhost\nport: {port}\npassword: {secret}\ndb: 0\n"),
        );
    }
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let http = listener.local_addr().unwrap().port();
    configured(
        &trss,
        "server.yaml",
        &format!(
            "url: http://127.0.0.1:{http}\nport:\n  host: 127.0.0.1\n  port: {http}\n  exclusive: true\nauth:\n  Authorization: Bearer {}\nhttps: {{}}\n",
            trss_storage.credential()
        ),
    );
    configured(&trss, "other.yaml", "master:\n  - stdin:stdin\n");
    configured(&trss, "bot.yaml", "online_msg: false\n");
    configured(&miao, "bot.yaml", "skip_login: true\nonline_msg: false\n");
    let bridge = Bridge::start().await.unwrap();
    let trss_id = id();
    let miao_id = id();
    let trss_launch = bridge.reserve(&trss_id, &id()).unwrap();
    let miao_launch = bridge.reserve(&miao_id, &id()).unwrap();
    let trss_relay = Relay::start(&trss_launch.url).await;
    let miao_relay = Relay::start(&miao_launch.url).await;
    drop(listener);
    let mut trss_child = framework(
        &node,
        &trss,
        &root.join("trss-home"),
        "trss",
        (&trss_launch, &trss_relay.url()),
        Some(artifact.module_url()),
        trss_storage.credential(),
    );
    let mut miao_child = framework(
        &node,
        &miao,
        &root.join("miao-home"),
        "miao",
        (&miao_launch, &miao_relay.url()),
        Some(artifact.module_url()),
        miao_storage.credential(),
    );
    trss_child.until("标准输入(stdin) 已连接").await;
    miao_child.until("加载插件[").await;
    for (name, instance, relay, expected_ready) in [
        ("trss", &trss_id, &trss_relay, Some(true)),
        ("miao", &miao_id, &miao_relay, None),
    ] {
        let first = status(&bridge, instance, |view| {
            view.fresh
                && view.snapshot.as_ref().is_some_and(|snapshot| {
                    snapshot.ready == expected_ready && snapshot.plugins.len() > 5
                })
        })
        .await;
        let snapshot = first.snapshot.unwrap();
        assert!(snapshot.accounts.is_empty());
        let metrics = snapshot.metrics.unwrap();
        assert!(
            metrics.uptime_seconds > 0.0 && metrics.rss_bytes > 0 && metrics.heap_used_bytes > 0
        );
        assert_eq!(serde_json::to_value(snapshot.redis).unwrap(), "connected");
        relay.disconnect();
        let stale = status(&bridge, instance, |view| view.state == BridgeState::Stale).await;
        assert!(!stale.fresh);
        let after = status(&bridge, instance, |view| view.fresh && view.seq > first.seq).await;
        assert_eq!(after.runtime_id, first.runtime_id);
        assert_eq!(after.session_id, first.session_id);
        eprintln!(
            "bridgeUpstream framework={name} mode=preload authenticated=true reconnected=true retainedRuntimeId=true seqBefore={:?} seqAfter={:?} ready={expected_ready:?} loadedObservations={} rssBytes={} heapUsedBytes={} realRedis=true accountLogin=false",
            first.seq,
            after.seq,
            snapshot.plugins.len(),
            metrics.rss_bytes,
            metrics.heap_used_bytes
        );
    }
    let trss_identity = trss_child.process.identity().clone();
    let old_revision = bridge.status(&trss_id).unwrap().revision;
    trss_child
        .process
        .write_input("#重启\r".as_bytes())
        .unwrap();
    assert!(trss_child.wait().await.success());
    assert!(!matches_identity(&trss_identity).unwrap());
    assert!(
        bridge
            .history(&trss_id, old_revision)
            .iter()
            .any(|notice| notice.kind == "restart_intent")
    );
    assert!(miao_child.process.try_wait().unwrap().is_none());
    drop(trss_launch);
    let replacement = bridge.reserve(&trss_id, &id()).unwrap();
    let mut trss_again = framework(
        &node,
        &trss,
        &root.join("trss-home"),
        "trss",
        (&replacement, &replacement.url),
        Some(artifact.module_url()),
        trss_storage.credential(),
    );
    trss_again.until("重启成功").await;
    let new = status(&bridge, &trss_id, |view| {
        view.fresh
            && view
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.ready == Some(true))
    })
    .await;
    assert_eq!(new.session_id, replacement.session_id);
    assert_ne!(trss_again.process.identity(), &trss_identity);
    trss_again
        .process
        .write_input("#停机\r".as_bytes())
        .unwrap();
    let stopped = trss_again.wait().await;
    assert!(!stopped.success());
    assert!(
        bridge
            .history(&trss_id, new.revision)
            .iter()
            .any(|notice| notice.kind == "shutdown_intent")
    );
    miao_child.process.request_interrupt().unwrap();
    miao_child.wait().await;
    eprintln!(
        "bridgeUpstream trssActualRestartIntent=true trssActualShutdownIntent=true newOwnedProcessAndSession=true miaoDidNotExitDuringTrssRestart=true"
    );
    for (name, project, secret) in [
        ("trss", &trss, trss_storage.credential()),
        ("miao", &miao, miao_storage.credential()),
    ] {
        let folder = project.join("plugins").join("tsukimi-manager-bridge");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("index.js"), ARTIFACT).unwrap();
        let registration = bridge.reserve(&id(), &id()).unwrap();
        let mut child = framework(
            &node,
            project,
            &root.join(format!("{name}-loader-home")),
            name,
            (&registration, &registration.url),
            None,
            secret,
        );
        child.until("加载插件[").await;
        let result = status(&bridge, &registration.instance_id, |view| {
            view.fresh
                && view.snapshot.as_ref().is_some_and(|snapshot| {
                    snapshot
                        .plugins
                        .iter()
                        .any(|item| item.name == "tsukimi-manager-bridge")
                })
        })
        .await;
        assert!(result.snapshot.unwrap().accounts.is_empty());
        child.process.request_interrupt().unwrap();
        child.wait().await;
        eprintln!(
            "bridgeUpstream framework={name} mode=framework_loader authenticated=true upstreamPriorityRegistration=true accountLogin=false"
        );
    }
    for (child, stream) in [
        (&mut trss_redis, &mut trss_db),
        (&mut miao_redis, &mut miao_db),
    ] {
        assert_eq!(resp(stream, &["PING"]).await, "+PONG\r\n");
        assert_eq!(resp(stream, &["SHUTDOWN", "SAVE"]).await, "");
        assert!(child.wait().await.success());
    }
    bridge.shutdown().await;
    drop((
        trss_child,
        miao_child,
        trss_again,
        trss_redis,
        miao_redis,
        trss_storage,
        miao_storage,
        artifact,
        owner,
    ));
    temporary.close().unwrap();
    eprintln!("bridgeUpstream privateTrialCleaned=true retainedSourceProjectUntouched=true");
}
