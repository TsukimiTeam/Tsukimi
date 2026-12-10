use crate::ProjectRoot;
use std::{
    collections::BTreeMap,
    env, fs,
    net::TcpListener,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::mpsc,
    time::{Instant, sleep, timeout},
};
use tsukimi_runtime::{DatabaseStorage, RuntimeManager};
use tsukimi_supervisor::{LaunchSpec, ManagedProcess, TerminalSize, matches_identity};

struct Running {
    process: ManagedProcess,
    output: mpsc::Receiver<Vec<u8>>,
    captured: Vec<u8>,
    secrets: Vec<String>,
    name: String,
}

impl Running {
    fn start(spec: LaunchSpec, name: &str, secrets: Vec<String>, terminal: bool) -> Self {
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
            captured: Vec::new(),
            secrets,
            name: name.into(),
        }
    }

    fn transcript(&self) -> String {
        let mut text = String::from_utf8_lossy(&self.captured).into_owned();
        for secret in &self.secrets {
            text = text.replace(secret, "[REDACTED]");
        }
        text
    }

    async fn until(&mut self, marker: &str) {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if self.transcript().contains(marker) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "{} missing marker {marker:?}: {}",
                self.name,
                self.transcript()
            );
            match timeout(Duration::from_millis(200), self.output.recv()).await {
                Ok(Some(bytes)) => {
                    self.captured.extend(bytes);
                    assert!(self.captured.len() <= 2 * 1024 * 1024);
                }
                Ok(None) => panic!(
                    "{} ended before {marker:?}: {:?}; {}",
                    self.name,
                    self.process.try_wait(),
                    self.transcript()
                ),
                Err(_) => {
                    assert!(
                        self.process.try_wait().unwrap().is_none(),
                        "{} exited before {marker:?}: {}",
                        self.name,
                        self.transcript()
                    );
                }
            }
        }
    }

    async fn exited(&mut self) -> tsukimi_supervisor::ExitStatus {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            while let Ok(bytes) = self.output.try_recv() {
                self.captured.extend(bytes);
            }
            if let Some(exit) = self.process.try_wait().unwrap() {
                self.process.close_terminal();
                while let Ok(Some(bytes)) =
                    timeout(Duration::from_secs(1), self.output.recv()).await
                {
                    self.captured.extend(bytes);
                }
                eprintln!(
                    "frameworkTranscript name={}\n{}",
                    self.name,
                    self.transcript()
                );
                return exit;
            }
            assert!(
                Instant::now() < deadline,
                "{} did not exit: {}",
                self.name,
                self.transcript()
            );
            sleep(Duration::from_millis(20)).await;
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if std::thread::panicking() {
            while let Ok(bytes) = self.output.try_recv() {
                self.captured.extend(bytes);
            }
            eprintln!(
                "frameworkFailureTranscript name={}\n{}",
                self.name,
                self.transcript()
            );
        }
        let _ = self.process.terminate_tree();
    }
}

fn environment(project: &Path) -> BTreeMap<String, String> {
    let private_home = project.join(".git/tsukimi-lifecycle-home");
    fs::create_dir_all(&private_home).unwrap();
    let mut values = BTreeMap::new();
    for (key, value) in env::vars() {
        if ["SYSTEMROOT", "WINDIR", "TEMP", "TMP"].contains(&key.to_ascii_uppercase().as_str()) {
            values.insert(key, value);
        }
    }
    for key in ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "PM2_HOME"] {
        values.insert(key.into(), private_home.to_string_lossy().into_owned());
    }
    values.insert("PATH".into(), private_home.to_string_lossy().into_owned());
    if let Some(system_root) =
        env::vars().find_map(|(key, value)| key.eq_ignore_ascii_case("SYSTEMROOT").then_some(value))
    {
        values.insert(
            "ComSpec".into(),
            Path::new(&system_root)
                .join("System32")
                .join("cmd.exe")
                .to_string_lossy()
                .into_owned(),
        );
    }
    values.insert("PUPPETEER_SKIP_DOWNLOAD".into(), "true".into());
    values.insert("FORCE_TTY".into(), "1".into());
    values
}

fn spec(executable: &Path, cwd: &Path, arguments: Vec<String>) -> LaunchSpec {
    LaunchSpec {
        executable: executable.into(),
        allow_windows_executable_hardlinks: false,
        arguments,
        cwd: cwd.into(),
        environment: environment(cwd),
        inherit_environment: false,
        terminal_size: TerminalSize {
            columns: 140,
            rows: 40,
        },
    }
}

fn reserve() -> TcpListener {
    TcpListener::bind("127.0.0.1:0").unwrap()
}

fn exclusive_listener(address: std::net::SocketAddr) -> tokio::net::TcpListener {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{SO_EXCLUSIVEADDRUSE, SOL_SOCKET, setsockopt};
    let socket = if address.is_ipv4() {
        tokio::net::TcpSocket::new_v4()
    } else {
        tokio::net::TcpSocket::new_v6()
    }
    .unwrap();
    let enabled = 1i32;
    assert_eq!(
        unsafe {
            setsockopt(
                socket.as_raw_socket() as usize,
                SOL_SOCKET,
                SO_EXCLUSIVEADDRUSE,
                (&enabled as *const i32).cast(),
                std::mem::size_of::<i32>() as i32,
            )
        },
        0
    );
    socket.bind(address).unwrap();
    socket.listen(16).unwrap()
}

async fn connection(port: u16, owner: u32) -> TcpStream {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Ok(stream) = TcpStream::connect(("127.0.0.1", port)).await {
            DatabaseStorage::verify_connection(&stream, owner)
                .await
                .unwrap();
            return stream;
        }
        assert!(Instant::now() < deadline, "Owned service did not listen");
        sleep(Duration::from_millis(40)).await;
    }
}

async fn command(stream: &mut TcpStream, arguments: &[&str]) -> String {
    let mut encoded = format!("*{}\r\n", arguments.len());
    for argument in arguments {
        encoded.push_str(&format!("${}\r\n{argument}\r\n", argument.len()));
    }
    stream.write_all(encoded.as_bytes()).await.unwrap();
    let mut buffer = vec![0; 65536];
    let count = timeout(Duration::from_secs(5), stream.read(&mut buffer))
        .await
        .unwrap()
        .unwrap();
    String::from_utf8(buffer[..count].to_vec()).unwrap()
}

fn configuration(root: &ProjectRoot, file: &str, content: String) {
    let relative = format!("config/config/{file}");
    if root.path().join(&relative).exists() {
        let previous = root.read(&relative, 1024 * 1024).unwrap();
        root.atomic_write(&relative, &previous.sha256, content.as_bytes())
            .unwrap();
    } else {
        root.create_file(&relative, content.as_bytes()).unwrap();
    }
}

async fn redis_start(
    binary: &Path,
    storage: &DatabaseStorage,
    port: u16,
    label: &str,
) -> (Running, TcpStream) {
    let redis = Running::start(
        spec(binary, storage.directory(), vec!["redis.conf".into()]),
        label,
        vec![storage.credential().into()],
        false,
    );
    let mut stream = connection(port, redis.process.identity().pid).await;
    assert!(command(&mut stream, &["PING"]).await.starts_with("-NOAUTH"));
    assert_eq!(
        command(&mut stream, &["AUTH", storage.credential()]).await,
        "+OK\r\n"
    );
    assert_eq!(command(&mut stream, &["PING"]).await, "+PONG\r\n");
    (redis, stream)
}

#[tokio::test]
#[ignore = "starts the two reviewed real framework trials without accounts; owned Redis, ports, PTY and Job only"]
async fn actual_framework_start_missing_account_restart_and_stop() {
    let trial = PathBuf::from(
        env::var_os("TSUKIMI_FRAMEWORK_TRIAL_ROOT").expect("approved new trial root"),
    );
    assert!(
        trial
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("t3f-")
    );
    let tools: serde_json::Value =
        serde_json::from_slice(&fs::read(env::var_os("TSUKIMI_FRAMEWORK_TOOLS").unwrap()).unwrap())
            .unwrap();
    let node = PathBuf::from(tools["node"].as_str().unwrap());
    let redis_binary = PathBuf::from(tools["redis_server"].as_str().unwrap());
    let trss = ProjectRoot::open(&trial.join("TRSS 月见")).unwrap();
    let miao = ProjectRoot::open(&trial.join("Miao 月见")).unwrap();
    assert_eq!(
        trss.read("pnpm-lock.yaml", 8 * 1024 * 1024).unwrap().sha256,
        "1681495e8dbd6680163bc960c537cd4a27c80ccf69680f9e390ff87e53c767f3"
    );
    assert_eq!(
        miao.read("pnpm-lock.yaml", 8 * 1024 * 1024).unwrap().sha256,
        "b1bada921dcca9e4a99c8db13aa8fe9eb94c7ebcb77f840fae935829aab6bb76"
    );
    let trss_entry = trss.hold_file("app.js").unwrap();
    let miao_entry = miao.hold_file("app.js").unwrap();
    let temporary = tempfile::Builder::new()
        .prefix("t3l-")
        .tempdir()
        .unwrap()
        .keep();
    let state = ProjectRoot::open(&temporary)
        .unwrap()
        .create_directory("managed")
        .unwrap();
    let manager = RuntimeManager::open(state.path()).unwrap();
    for project in [&trss, &miao] {
        if !project.path().join("config/config").exists() {
            project.create_directory("config/config").unwrap();
        }
    }
    let trss_reservation = reserve();
    let miao_reservation = reserve();
    let http_reservation = reserve();
    let trss_port = trss_reservation.local_addr().unwrap().port();
    let miao_port = miao_reservation.local_addr().unwrap().port();
    let http_port = http_reservation.local_addr().unwrap().port();
    let trss_database =
        DatabaseStorage::prepare(state.path(), "11111111111111111111111111111111", trss_port)
            .unwrap();
    let miao_database =
        DatabaseStorage::prepare(state.path(), "22222222222222222222222222222222", miao_port)
            .unwrap();
    drop(trss_reservation);
    let (mut trss_redis, mut trss_connection) =
        redis_start(&redis_binary, &trss_database, trss_port, "TRSS Redis").await;
    drop(miao_reservation);
    let (mut miao_redis, mut miao_connection) =
        redis_start(&redis_binary, &miao_database, miao_port, "Miao Redis").await;
    configuration(
        &trss,
        "redis.yaml",
        format!(
            "host: localhost\nport: {trss_port}\npassword: {}\ndb: 0\n",
            trss_database.credential()
        ),
    );
    configuration(
        &miao,
        "redis.yaml",
        format!(
            "host: localhost\nport: {miao_port}\npassword: {}\ndb: 0\n",
            miao_database.credential()
        ),
    );
    configuration(
        &trss,
        "server.yaml",
        format!(
            "url: http://127.0.0.1:{http_port}\nport:\n  host: 127.0.0.1\n  port: {http_port}\n  exclusive: true\nauth:\n  Authorization: Bearer {}\nhttps: {{}}\n",
            trss_database.credential()
        ),
    );
    configuration(&trss, "other.yaml", "master:\n  - stdin:stdin\n".into());
    configuration(&trss, "bot.yaml", "online_msg: false\n".into());
    configuration(
        &miao,
        "bot.yaml",
        "skip_login: false\nonline_msg: false\n".into(),
    );
    let miao_secrets = vec![miao_database.credential().into()];
    let mut prompt = Running::start(
        spec(&node, miao.path(), vec!["app.js".into()]),
        "Miao missing account",
        miao_secrets.clone(),
        true,
    );
    prompt.until("请输入机器人QQ号").await;
    prompt.process.request_interrupt().unwrap();
    prompt.until("ExitPromptError").await;
    sleep(Duration::from_secs(2)).await;
    let prompt_forced = prompt.process.try_wait().unwrap().is_none();
    if prompt_forced {
        prompt.process.terminate_tree().unwrap();
    }
    let prompt_exit = prompt.exited().await;
    assert!(
        !miao
            .read("config/config/qq.yaml", 65536)
            .unwrap()
            .content
            .contains("88888")
    );
    eprintln!(
        "missingAccountPrompt=true accountCredentialsProvided=false interruptPromptError=true forcedAfterGrace={prompt_forced} exit={prompt_exit:?}"
    );
    configuration(
        &miao,
        "bot.yaml",
        "skip_login: true\nonline_msg: false\n".into(),
    );
    let mut miao_process = Running::start(
        spec(&node, miao.path(), vec!["app.js".into()]),
        "Miao skip_login",
        miao_secrets,
        true,
    );
    miao_process.until("加载插件[").await;
    drop(http_reservation);
    let trss_spec = || spec(&node, trss.path(), vec!["app.js".into(), "start".into()]);
    let trss_secrets = vec![trss_database.credential().into()];
    let mut trss_process = Running::start(trss_spec(), "TRSS initial", trss_secrets.clone(), true);
    trss_process.until("标准输入(stdin) 已连接").await;
    let http = connection(http_port, trss_process.process.identity().pid).await;
    drop(http);
    assert_eq!(
        command(
            &mut trss_connection,
            &["SET", "phase03:isolation", "TRSS 月见"]
        )
        .await,
        "+OK\r\n"
    );
    assert_eq!(
        command(&mut miao_connection, &["GET", "phase03:isolation"]).await,
        "$-1\r\n"
    );
    assert_eq!(
        command(
            &mut miao_connection,
            &["SET", "phase03:isolation", "Miao 月见"]
        )
        .await,
        "+OK\r\n"
    );
    eprintln!(
        "simultaneousFrameworks=true trssPid={} miaoPid={} isolatedDatabasePorts={trss_port},{miao_port} trssHttpPort={http_port}",
        trss_process.process.identity().pid,
        miao_process.process.identity().pid
    );
    let previous = trss_process.process.identity().clone();
    trss_process
        .process
        .write_input("#重启\r".as_bytes())
        .unwrap();
    let restart_exit = trss_process.exited().await;
    assert!(!matches_identity(&previous).unwrap());
    let restart = command(&mut trss_connection, &["GET", "Yz:restart"]).await;
    assert!(
        restart.contains("stdin") && !restart.contains("\"isExit\":true"),
        "Missing real upstream restart intent"
    );
    assert!(miao_process.process.try_wait().unwrap().is_none());
    let mut restarted = Running::start(trss_spec(), "TRSS controlled restart", trss_secrets, true);
    restarted.until("重启成功").await;
    assert_ne!(restarted.process.identity(), &previous);
    restarted.process.write_input("#停机\r".as_bytes()).unwrap();
    let stop_exit = restarted.exited().await;
    let stopping = command(&mut trss_connection, &["GET", "Yz:restart"]).await;
    assert!(stopping.contains("\"isExit\":true"));
    assert!(miao_process.process.try_wait().unwrap().is_none());
    assert_eq!(command(&mut trss_connection, &["PING"]).await, "+PONG\r\n");
    miao_process.process.request_interrupt().unwrap();
    let miao_exit = miao_process.exited().await;
    assert_eq!(command(&mut miao_connection, &["PING"]).await, "+PONG\r\n");
    assert_eq!(
        command(&mut trss_connection, &["SHUTDOWN", "SAVE"]).await,
        ""
    );
    assert_eq!(
        command(&mut miao_connection, &["SHUTDOWN", "SAVE"]).await,
        ""
    );
    assert!(trss_redis.exited().await.success());
    assert!(miao_redis.exited().await.success());
    assert!(trss_database.directory().join("data/dump.rdb").is_file());
    assert!(miao_database.directory().join("data/dump.rdb").is_file());
    eprintln!(
        "frameworkLifecycle actualUpstream=true sourceCoreUnchanged=true trssExternal=true trssCommandRestartIntent=true trssCommandStopIntent=true trssRestartExit={restart_exit:?} trssStopExit={stop_exit:?} miaoInterruptExit={miao_exit:?} accountLogin=false lifecycleScripts=false databaseShutdownSave=true databaseRoot={}",
        state.path().display()
    );
    drop((trss_entry, miao_entry, manager));
}

async fn handoff(listener: &tokio::net::TcpListener, ipv6: &tokio::net::TcpListener, route: &str) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let accept = async {
            tokio::select! { result = listener.accept() => result, result = ipv6.accept() => result }
        };
        let (mut stream, peer) =
            timeout(deadline.saturating_duration_since(Instant::now()), accept)
                .await
                .unwrap()
                .unwrap();
        assert!(peer.ip().is_loopback());
        let mut bytes = vec![0; 8192];
        let count = timeout(Duration::from_secs(3), stream.read(&mut bytes))
            .await
            .unwrap()
            .unwrap();
        if count == 0 {
            continue;
        }
        let request = String::from_utf8(bytes[..count].to_vec()).unwrap();
        assert!(request.starts_with(&format!("GET {route} HTTP/1.1\r\n")));
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK").await.unwrap();
        stream.shutdown().await.unwrap();
        eprintln!(
            "miaoUpstreamHandoff route={route} loopback=true reply=OK authentication=absent productionCapability=blocked"
        );
        return;
    }
}

#[tokio::test]
#[ignore = "known failed native probe: Miao dispatcher enters npm fallback despite occupied dual loopback restart listeners; see framework-miao-handoff-diagnostic.log"]
async fn actual_miao_local_command_handoff() {
    let trial = PathBuf::from(
        env::var_os("TSUKIMI_FRAMEWORK_TRIAL_ROOT").expect("approved new trial root"),
    );
    assert!(
        trial
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("t3f-")
    );
    let tools: serde_json::Value =
        serde_json::from_slice(&fs::read(env::var_os("TSUKIMI_FRAMEWORK_TOOLS").unwrap()).unwrap())
            .unwrap();
    let node = PathBuf::from(tools["node"].as_str().unwrap());
    let redis_binary = PathBuf::from(tools["redis_server"].as_str().unwrap());
    let miao = ProjectRoot::open(&trial.join("Miao 月见")).unwrap();
    let miao_entry = miao.hold_file("app.js").unwrap();
    let temporary = tempfile::Builder::new()
        .prefix("t3m-")
        .tempdir()
        .unwrap()
        .keep();
    let state = ProjectRoot::open(&temporary)
        .unwrap()
        .create_directory("managed")
        .unwrap();
    let manager = RuntimeManager::open(state.path()).unwrap();
    let reservation = reserve();
    let port = reservation.local_addr().unwrap().port();
    let listener = exclusive_listener("127.0.0.1:0".parse().unwrap());
    let restart_port = listener.local_addr().unwrap().port();
    let ipv6 = exclusive_listener(std::net::SocketAddr::new(
        std::net::Ipv6Addr::LOCALHOST.into(),
        restart_port,
    ));
    let storage =
        DatabaseStorage::prepare(state.path(), "33333333333333333333333333333333", port).unwrap();
    drop(reservation);
    let (mut redis, mut stream) =
        redis_start(&redis_binary, &storage, port, "Miao handoff Redis").await;
    configuration(
        &miao,
        "redis.yaml",
        format!(
            "host: localhost\nport: {port}\npassword: {}\ndb: 0\n",
            storage.credential()
        ),
    );
    configuration(
        &miao,
        "bot.yaml",
        format!("skip_login: true\nonline_msg: false\nrestart_port: {restart_port}\n"),
    );
    configuration(
        &miao,
        "other.yaml",
        "masterQQ:\n  - tsukimi-local-fixture\n".into(),
    );
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/phase03/framework-miao-command-fixture.mjs")
        .canonicalize()
        .unwrap();
    let launch = || {
        spec(
            &node,
            miao.path(),
            vec![fixture.to_string_lossy().trim_start_matches(r"\\?\").into()],
        )
    };
    let mut initial = Running::start(
        launch(),
        "Miao local dispatcher first",
        vec![storage.credential().into()],
        true,
    );
    initial.until("MIAO_LOCAL_COMMAND_FIXTURE_READY").await;
    let previous = initial.process.identity().clone();
    initial.process.write_input("#重启\r".as_bytes()).unwrap();
    handoff(&listener, &ipv6, "/restart").await;
    initial.until("MIAO_LOCAL_COMMAND_COMPLETE #重启").await;
    let restart = command(&mut stream, &["GET", "Yz:restart"]).await;
    assert!(restart.contains("tsukimi-local-fixture"));
    assert_eq!(command(&mut stream, &["DEL", "Yz:restart"]).await, ":1\r\n");
    initial.process.request_interrupt().unwrap();
    let restart_exit = initial.exited().await;
    assert!(!matches_identity(&previous).unwrap());
    let mut restarted = Running::start(
        launch(),
        "Miao local dispatcher restarted",
        vec![storage.credential().into()],
        true,
    );
    restarted.until("MIAO_LOCAL_COMMAND_FIXTURE_READY").await;
    assert_ne!(restarted.process.identity(), &previous);
    restarted.process.write_input("#停机\r".as_bytes()).unwrap();
    handoff(&listener, &ipv6, "/exit").await;
    restarted.until("MIAO_LOCAL_COMMAND_COMPLETE #停机").await;
    restarted.process.request_interrupt().unwrap();
    let stop_exit = restarted.exited().await;
    assert_eq!(command(&mut stream, &["PING"]).await, "+PONG\r\n");
    assert_eq!(command(&mut stream, &["SHUTDOWN", "SAVE"]).await, "");
    assert!(redis.exited().await.success());
    eprintln!(
        "miaoCommandHandoff actualFrameworkDispatcher=true explicitLocalMessageFixture=true realAccount=false externalMessages=false actualRedisIntent=true fixedLoopbackListener=true ownedSupervisorRestart=true restartExit={restart_exit:?} stopExit={stop_exit:?} productionRestartApi=blockedUnauthenticatedUpstreamRoute restartSuccessMessageSuppressed=true noPM2Path=true"
    );
    drop((miao_entry, manager));
}
