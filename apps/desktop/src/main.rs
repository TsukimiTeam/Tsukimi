#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod desktop_feed;
#[cfg(windows)]
mod desktop_update;
mod remote;
mod shell;
#[cfg(windows)]
mod windows_autostart;
#[cfg(windows)]
mod windows_notifications;
#[cfg(windows)]
mod windows_shell;

use remote::RemoteHostConfigs;
use serde_json::json;
use std::{
    env, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{
    AppHandle, Manager, State, WebviewWindow, WindowEvent,
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tsukimi_local::{
    LocalRequest, LocalResponse, OwnerIdentity, OwnerShutdownStatus, ensure_daemon, resolve_root,
};

struct DesktopState {
    root: PathBuf,
    test_hidden: bool,
    probe_closed_to_tray: AtomicBool,
    stopping: AtomicBool,
    stop_item: MenuItem<tauri::Wry>,
    quit_item: MenuItem<tauri::Wry>,
    #[cfg(windows)]
    activation: windows_shell::Activation,
    #[cfg(windows)]
    _profile: windows_shell::DirectoryPin,
    #[cfg(windows)]
    close_behavior: std::sync::Mutex<shell::CloseBehavior>,
    #[cfg(windows)]
    picking: AtomicBool,
    #[cfg(windows)]
    default_startup_profile: bool,
    #[cfg(windows)]
    notifications: windows_notifications::Notifications,
    #[cfg(windows)]
    updater: Option<desktop_update::Updater>,
    #[cfg(windows)]
    update_probe: bool,
}

struct DesktopOptions {
    root: PathBuf,
    hidden: bool,
    test_instance: Option<String>,
    remote_hosts: RemoteHostConfigs,
    #[cfg(windows)]
    default_startup_profile: bool,
    #[cfg(windows)]
    update_base: Option<PathBuf>,
    #[cfg(windows)]
    update_wait: Option<u32>,
    #[cfg(windows)]
    update_probe: bool,
    #[cfg(windows)]
    update_arguments: Vec<std::ffi::OsString>,
    #[cfg(windows)]
    explicit_root: bool,
}

#[tauri::command]
async fn api_request(
    window: WebviewWindow,
    state: State<'_, DesktopState>,
    request: LocalRequest,
) -> Result<LocalResponse, &'static str> {
    if window.label() != "main" {
        return Err("LOCAL_WINDOW_NOT_AUTHORIZED");
    }
    tsukimi_local::request(&state.root, request)
        .await
        .map_err(|_| "LOCAL_API_UNAVAILABLE")
}

fn options() -> io::Result<DesktopOptions> {
    let mut arguments = env::args_os().skip(1);
    let mut root = None;
    let mut hidden = false;
    let mut test_instance = None;
    let mut remote_hosts = RemoteHostConfigs::default();
    #[cfg(windows)]
    let mut custom_startup = false;
    #[cfg(windows)]
    let mut update_base = None;
    #[cfg(windows)]
    let mut update_wait = None;
    #[cfg(windows)]
    let mut update_probe = false;
    #[cfg(windows)]
    let mut update_arguments = Vec::new();
    while let Some(option) = arguments.next() {
        #[cfg(windows)]
        if !matches!(
            option.to_str(),
            Some("--update-base" | "--update-wait" | "--desktop-update-probe")
        ) {
            update_arguments.push(option.clone());
        }
        match option.to_str() {
            Some("--data-dir") if root.is_none() => {
                let path = arguments.next().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, "missing --data-dir path")
                })?;
                #[cfg(windows)]
                update_arguments.push(path.clone());
                root = Some(PathBuf::from(path));
            }
            #[cfg(windows)]
            Some("--update-base") if update_base.is_none() => {
                update_base =
                    Some(PathBuf::from(arguments.next().ok_or_else(|| {
                        io::Error::other("missing desktop launcher")
                    })?));
            }
            #[cfg(windows)]
            Some("--update-wait") if update_wait.is_none() => {
                update_wait = Some(
                    arguments
                        .next()
                        .and_then(|raw| raw.to_str()?.parse().ok())
                        .filter(|pid| *pid != 0)
                        .ok_or_else(|| io::Error::other("invalid GUI process identity"))?,
                );
            }
            #[cfg(windows)]
            Some("--desktop-update-probe")
                if root.is_none()
                    && update_arguments.is_empty()
                    && update_base.is_none()
                    && update_wait.is_none() =>
            {
                let path = PathBuf::from(
                    arguments
                        .next()
                        .ok_or_else(|| io::Error::other("missing desktop probe directory"))?,
                );
                if arguments.next().is_some() {
                    return Err(io::Error::other("unexpected desktop probe arguments"));
                }
                tsukimi_local::desktop_probe_root(&path)?;
                root = Some(path);
                update_probe = true;
                hidden = true;
                break;
            }
            Some(flag @ ("--remote-host" | "--remote-host-ca" | "--remote-host-id")) => {
                #[cfg(windows)]
                {
                    custom_startup = true;
                }
                let value = arguments
                    .next()
                    .and_then(|value| value.into_string().ok())
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "missing remote host declaration",
                        )
                    })?;
                #[cfg(windows)]
                update_arguments.push(value.clone().into());
                remote_hosts.add(flag, &value)?;
            }
            Some("--test-hidden") if cfg!(feature = "dev-probes") && !hidden => {
                hidden = true;
            }
            Some("--test-instance-id")
                if cfg!(feature = "dev-probes") && test_instance.is_none() =>
            {
                let identifier = arguments
                    .next()
                    .and_then(|value| value.into_string().ok())
                    .filter(|value| {
                        value.len() == 32
                            && value
                                .bytes()
                                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                    })
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, "invalid test instance id")
                    })?;
                #[cfg(windows)]
                update_arguments.push(identifier.clone().into());
                test_instance = Some(identifier);
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "usage: tsukimi-desktop [--data-dir PATH] [--remote-host NAME=HTTPS_ORIGIN] [--remote-host-ca NAME=PEM_PATH] [--remote-host-id NAME=HOST_ID]",
                ));
            }
        }
    }
    if test_instance.is_some() && (!hidden || root.is_none()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "instance probes require hidden mode and an explicit test data directory",
        ));
    }
    let resolved = {
        #[cfg(windows)]
        if let Some(base) = &update_base {
            if !base.is_absolute() {
                return Err(io::Error::other("launcher must be absolute"));
            }
            tsukimi_local::resolve_with_executable(root.as_deref(), base)?
        } else {
            resolve_root(root.as_deref())?
        }
        #[cfg(not(windows))]
        resolve_root(root.as_deref())?
    };
    Ok(DesktopOptions {
        root: resolved,
        hidden,
        test_instance,
        remote_hosts,
        #[cfg(windows)]
        default_startup_profile: root.is_none() && !custom_startup && !hidden,
        #[cfg(windows)]
        update_base,
        #[cfg(windows)]
        update_wait,
        #[cfg(windows)]
        update_probe,
        #[cfg(windows)]
        explicit_root: root.is_some(),
        #[cfg(windows)]
        update_arguments,
    })
}

fn show_main(application: &AppHandle) {
    let Some(window) = application.get_webview_window("main") else {
        return;
    };
    if !application.state::<DesktopState>().test_hidden {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn hide_main(application: &AppHandle) {
    if let Some(window) = application.get_webview_window("main")
        && window.hide().is_ok()
    {
        let state = application.state::<DesktopState>();
        if state.test_hidden {
            state.probe_closed_to_tray.store(true, Ordering::Release);
            let _ = window.set_title("Tsukimi · 已隐藏到托盘 / Hidden to tray");
        }
    }
}

async fn shutdown_owner(
    root: &Path,
    expected: &OwnerIdentity,
    only_if_idle: bool,
) -> Result<(), &'static str> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "SYSTEM_CLOCK_UNAVAILABLE")?
        .as_nanos();
    let response = tsukimi_local::request_for_owner(
        root,
        expected,
        LocalRequest {
            method: "POST".into(),
            path: "/api/v1/owner/shutdown".into(),
            body: Some(if only_if_idle {
                json!({"confirmed":true,"onlyIfIdle":true})
            } else {
                json!({"confirmed":true})
            }),
            idempotency_key: Some(format!("desktop-stop-{}-{nonce}", std::process::id())),
        },
    )
    .await
    .map_err(|_| "OWNER_STOP_ACKNOWLEDGEMENT_UNAVAILABLE")?;
    if response.status != 200 || response.body != json!({"stopping":true}) {
        if only_if_idle && response.body["code"] == "OWNER_UPDATE_BUSY" {
            return Err("OWNER_UPDATE_BUSY");
        }
        return Err("OWNER_STOP_NOT_ACCEPTED");
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
    loop {
        match tsukimi_local::request_for_owner(
            root,
            expected,
            LocalRequest {
                method: "GET".into(),
                path: "/api/v1/owner/state".into(),
                body: None,
                idempotency_key: None,
            },
        )
        .await
        {
            Ok(response) if response.status == 200 && response.body == json!({"stopping":true}) => {
            }
            Ok(_) => return Err("OWNER_STOP_STATE_CHANGED"),
            Err(error) => {
                if error.kind() == io::ErrorKind::PermissionDenied {
                    return Err("OWNER_STOP_STATE_CHANGED");
                }
                if std::fs::symlink_metadata(root.join("discovery.json"))
                    .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
                {
                    let receipt = tsukimi_local::read_shutdown_receipt(root, expected)
                        .map_err(|_| "OWNER_STOP_FINAL_RECEIPT_UNAVAILABLE")?;
                    return match receipt.status {
                        OwnerShutdownStatus::Succeeded => Ok(()),
                        OwnerShutdownStatus::Failed => Err("OWNER_STOP_FAILED"),
                    };
                }
            }
        }
        if tokio::time::Instant::now() >= deadline {
            return Err("OWNER_STOP_TIMEOUT");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn finish_stop_attempt(application: &AppHandle, error: Option<&'static str>) {
    let state = application.state::<DesktopState>();
    state.stopping.store(false, Ordering::Release);
    let _ = state.stop_item.set_enabled(true);
    let _ = state.quit_item.set_enabled(true);
    if let Some(code) = error {
        if let Some(window) = application.get_webview_window("main") {
            let _ = window.set_title(&format!("Tsukimi · 停止未确认 / Stop unconfirmed: {code}"));
        }
        show_main(application);
        eprintln!("Tsukimi owner shutdown unconfirmed: {code}");
    }
}

fn confirm_stop(application: &AppHandle) -> Result<bool, &'static str> {
    #[cfg(windows)]
    {
        let window = application
            .get_webview_window("main")
            .ok_or("NATIVE_WINDOW_UNAVAILABLE")?;
        let parent = window.hwnd().map_err(|_| "NATIVE_WINDOW_UNAVAILABLE")?;
        windows_shell::confirm_stop(parent.0).map_err(|_| "NATIVE_CONFIRMATION_UNAVAILABLE")
    }
    #[cfg(not(windows))]
    {
        let _ = application;
        Err("NATIVE_CONFIRMATION_UNSUPPORTED")
    }
}

fn stop_and_exit(application: &AppHandle) {
    let state = application.state::<DesktopState>();
    if state
        .stopping
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let _ = state.stop_item.set_enabled(false);
    let _ = state.quit_item.set_enabled(false);
    let expected = match tsukimi_local::owner_identity(&state.root) {
        Ok(identity) => identity,
        Err(_) => {
            finish_stop_attempt(application, Some("OWNER_GENERATION_UNAVAILABLE"));
            return;
        }
    };
    match confirm_stop(application) {
        Ok(true) => {}
        Ok(false) => {
            finish_stop_attempt(application, None);
            return;
        }
        Err(code) => {
            finish_stop_attempt(application, Some(code));
            return;
        }
    }
    if let Some(window) = application.get_webview_window("main") {
        let _ = window.set_title("Tsukimi · 正在正常停止后台 / Stopping managed instances");
    }
    let root = state.root.clone();
    let application = application.clone();
    tauri::async_runtime::spawn(async move {
        match shutdown_owner(&root, &expected, false).await {
            Ok(()) => application.exit(0),
            Err(code) => finish_stop_attempt(&application, Some(code)),
        }
    });
}

fn menu_action(application: &AppHandle, action: &str) {
    match action {
        "show" => show_main(application),
        "hide" => hide_main(application),
        "exit-gui"
            if !application
                .state::<DesktopState>()
                .stopping
                .load(Ordering::Acquire) =>
        {
            application.exit(0)
        }
        "stop-owner" => stop_and_exit(application),
        #[cfg(windows)]
        "test-notification" => {
            if let Some(window) = application.get_webview_window("main")
                && matches!(
                    windows_notifications::Notifications::notify(
                        &window,
                        windows_notifications::Notice::Test
                    ),
                    Ok(true)
                )
            {
                let _ = window
                    .set_title("Tsukimi · 已连接本地守护进程 · Windows notification requested");
            }
        }
        #[cfg(windows)]
        "open-data-directory" => {
            if let Some(window) = application.get_webview_window("main")
                && let Ok(parent) = window.hwnd()
                && windows_shell::open_data_directory(
                    parent.0,
                    &application.state::<DesktopState>().root,
                )
                .is_err()
            {
                let _ = window
                    .set_title("Tsukimi · 无法打开本机数据目录 / Local data directory unavailable");
            }
        }
        _ => {}
    }
}

fn tray_image() -> Result<tauri::image::Image<'static>, Box<dyn std::error::Error>> {
    let source = std::io::Cursor::new(include_bytes!("../brand/tray-dark.png"));
    let mut decoder = png::Decoder::new(source).read_info()?;
    let capacity = decoder
        .output_buffer_size()
        .ok_or_else(|| io::Error::other("invalid tray image"))?;
    let mut rgba = vec![0; capacity];
    let info = decoder.next_frame(&mut rgba)?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(io::Error::other("tray image must be RGBA8").into());
    }
    rgba.truncate(info.buffer_size());
    Ok(tauri::image::Image::new_owned(
        rgba,
        info.width,
        info.height,
    ))
}

#[derive(Clone, Copy)]
enum StartupPhase {
    Data,
    #[cfg(windows)]
    Update,
    Daemon,
    Window,
}

impl StartupPhase {
    fn report(self, dialog: bool, error: &(dyn std::error::Error + 'static)) {
        let (code, message) = match self {
            Self::Data => (
                "DESKTOP_STARTUP_DATA",
                "无法打开月见的数据目录。请检查目录是否位于本机磁盘，且当前 Windows 账户有权访问。\nCould not open the local data directory.",
            ),
            #[cfg(windows)]
            Self::Update => (
                "DESKTOP_STARTUP_UPDATE",
                "无法读取月见的启动配置。请检查数据目录的权限。\nCould not read the desktop startup configuration.",
            ),
            Self::Daemon => (
                "DESKTOP_STARTUP_DAEMON",
                "无法连接本机后台。请检查安装目录中是否有 tsukimi-daemon.exe。\nCould not connect to the local daemon.",
            ),
            Self::Window => (
                "DESKTOP_STARTUP_WINDOW",
                "无法创建月见窗口。请检查 Microsoft Edge WebView2 Runtime 是否可用。\nCould not create the desktop window.",
            ),
        };
        // Report only the failure stage and OS code. The underlying error can contain a path.
        let diagnostic = match error.downcast_ref::<io::Error>() {
            Some(error) => match error.raw_os_error() {
                Some(number) => format!("{code} ({number})"),
                None => format!("{code} ({})", error.kind()),
            },
            None => code.to_owned(),
        };
        eprintln!("Tsukimi desktop could not start. {diagnostic}");
        #[cfg(windows)]
        if dialog {
            windows_shell::show_startup_failure(&format!("{message}\n\n{diagnostic}"));
        }
        #[cfg(not(windows))]
        let _ = (dialog, message);
    }
}

fn setup_desktop(
    application: &mut tauri::App,
    options: DesktopOptions,
    #[cfg(windows)] update_context: Option<desktop_update::Context>,
    phase: &mut StartupPhase,
) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    let update_probe = options.update_probe;
    #[cfg(not(windows))]
    let update_probe = false;
    let DesktopOptions {
        root,
        hidden,
        test_instance,
        remote_hosts,
        #[cfg(windows)]
        default_startup_profile,
        ..
    } = options;
    #[cfg(windows)]
    let activation = match windows_shell::Activation::acquire(&root) {
        Ok(Some(activation)) => Some(activation),
        Ok(None) => {
            application.handle().exit(0);
            return Ok(());
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    application.manage(remote_hosts.build()?);
    *phase = StartupPhase::Daemon;
    if test_instance.is_some() || update_probe {
        let response = tauri::async_runtime::block_on(tsukimi_local::request(
            &root,
            LocalRequest {
                method: "GET".into(),
                path: "/api/v1/health".into(),
                body: None,
                idempotency_key: None,
            },
        ))?;
        if response.status != 200 {
            return Err(io::Error::other("existing test owner is unavailable").into());
        }
    } else {
        tauri::async_runtime::block_on(ensure_daemon(&root))?;
    }
    #[cfg(windows)]
    {
        *phase = StartupPhase::Update;
    }
    #[cfg(windows)]
    let updater = update_context
        .map(|context| {
            if context.is_dispatched() {
                tauri::async_runtime::block_on(context.live_owner()).map_err(io::Error::other)?;
            }
            desktop_update::Updater::new(context).map_err(io::Error::other)
        })
        .transpose()?;
    *phase = StartupPhase::Data;
    #[cfg(windows)]
    let Some(activation) = (match activation {
        Some(activation) => Some(activation),
        None => windows_shell::Activation::acquire(&root)?,
    }) else {
        application.handle().exit(0);
        return Ok(());
    };
    let webview_data = root.join("desktop-webview");
    #[cfg(windows)]
    let profile = windows_shell::DirectoryPin::profile(&webview_data)?;
    *phase = StartupPhase::Window;
    let show = MenuItem::with_id(
        application,
        "show",
        "显示 Tsukimi / Show Tsukimi",
        true,
        None::<&str>,
    )?;
    let hide = MenuItem::with_id(
        application,
        "hide",
        "隐藏到托盘 / Hide to tray",
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(
        application,
        "exit-gui",
        "退出界面，保持后台 / Exit GUI, keep daemon",
        true,
        None::<&str>,
    )?;
    let stop = MenuItem::with_id(
        application,
        "stop-owner",
        "停止实例与后台并退出 / Stop all and exit",
        cfg!(windows),
        None::<&str>,
    )?;
    let separator = PredefinedMenuItem::separator(application)?;
    let tray_menu = Menu::with_items(application, &[&show, &hide, &separator, &quit, &stop])?;
    let submenu = Submenu::with_items(
        application,
        "Tsukimi",
        true,
        &[&show, &hide, &separator, &quit, &stop],
    )?;
    #[cfg(windows)]
    {
        let open_data = MenuItem::with_id(
            application,
            "open-data-directory",
            "打开本机数据目录 / Open local data directory",
            true,
            None::<&str>,
        )?;
        tray_menu.append(&open_data)?;
        submenu.append(&open_data)?;
        let notification = MenuItem::with_id(
            application,
            "test-notification",
            "测试桌面通知 / Test desktop notification",
            true,
            None::<&str>,
        )?;
        submenu.append(&notification)?;
    }
    let window_menu = Menu::with_items(application, &[&submenu])?;
    application.set_menu(window_menu)?;
    #[cfg(windows)]
    let close_behavior = windows_shell::load_close_behavior(&root).unwrap_or_default();
    application.manage(DesktopState {
        root,
        test_hidden: hidden,
        probe_closed_to_tray: AtomicBool::new(false),
        stopping: AtomicBool::new(false),
        stop_item: stop,
        quit_item: quit,
        #[cfg(windows)]
        activation,
        #[cfg(windows)]
        _profile: profile,
        #[cfg(windows)]
        close_behavior: std::sync::Mutex::new(close_behavior),
        #[cfg(windows)]
        default_startup_profile,
        #[cfg(windows)]
        picking: AtomicBool::new(false),
        #[cfg(windows)]
        notifications: Default::default(),
        #[cfg(windows)]
        updater,
        #[cfg(windows)]
        update_probe,
    });
    let icon = tray_image()?;
    TrayIconBuilder::with_id("tsukimi")
        .icon(icon)
        .tooltip("Tsukimi")
        .menu(&tray_menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show_main(tray.app_handle());
            }
        })
        .build(application)?;
    let window = tauri::WebviewWindowBuilder::from_config(
        application,
        &application.config().app.windows[0],
    )?
    .visible(!hidden)
    .data_directory(webview_data)
    .on_navigation(|url| {
        matches!(
            (url.scheme(), url.host_str()),
            ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
        ) && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
    })
    .on_document_title_changed(|window, title| {
        let state = window.state::<DesktopState>();
        if state.test_hidden
            && state.probe_closed_to_tray.load(Ordering::Acquire)
            && title.starts_with("Tsukimi instance-probe:")
        {
            let _ = window.set_title(&format!("{title} · Hidden to tray"));
        } else {
            let _ = window.set_title(&title);
        }
    });
    #[cfg(feature = "dev-probes")]
    let window = if let Some(identifier) = test_instance {
        window.initialization_script(format!(
            "({})({});",
            include_str!("../tests/instance-probe.js"),
            serde_json::to_string(&identifier)?
        ))
    } else {
        window
    };
    window.build()?;
    #[cfg(windows)]
    {
        let application = application.handle().clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(100)).await;
                let state = application.state::<DesktopState>();
                match state.activation.take_request() {
                    Ok(true) if !state.stopping.load(Ordering::Acquire) => {
                        show_main(&application);
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        });
    }
    Ok(())
}

fn run(dialog: bool) -> Result<(), (StartupPhase, Box<dyn std::error::Error>)> {
    let options = options().map_err(|error| (StartupPhase::Data, error.into()))?;
    #[cfg(windows)]
    let update_context = if options.update_probe {
        None
    } else {
        let mut context = desktop_update::Context::new(&options)
            .map_err(|code| (StartupPhase::Update, io::Error::other(code).into()))?;
        if context
            .bootstrap(options.update_wait)
            .map_err(|code| (StartupPhase::Update, io::Error::other(code).into()))?
        {
            return Ok(());
        }
        Some(context)
    };
    tauri::Builder::default()
        .setup(move |application| {
            let mut phase = StartupPhase::Data;
            if let Err(error) = setup_desktop(
                application,
                options,
                #[cfg(windows)]
                update_context,
                &mut phase,
            ) {
                phase.report(dialog, error.as_ref());
                application.handle().exit(1);
            }
            Ok(())
        })
        .on_menu_event(|application, event| menu_action(application, event.id().as_ref()))
        .on_window_event(|window, event| {
            #[cfg(windows)]
            if matches!(event, WindowEvent::Destroyed)
                && window.label() == "main"
                && let Ok(handle) = window.hwnd()
            {
                windows_notifications::Notifications::remove(handle.0);
            }
            if window.label() == "main"
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                #[cfg(windows)]
                {
                    let state = window.state::<DesktopState>();
                    if state.stopping.load(Ordering::Acquire) {
                        return;
                    }
                    let behavior = state
                        .close_behavior
                        .lock()
                        .map(|preference| *preference)
                        .unwrap_or_default();
                    match behavior {
                        shell::CloseBehavior::KeepDaemon => {
                            window.app_handle().exit(0);
                            return;
                        }
                        shell::CloseBehavior::StopOwner => {
                            stop_and_exit(window.app_handle());
                            return;
                        }
                        shell::CloseBehavior::Tray => {}
                    }
                }
                hide_main(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            api_request,
            remote::remote_host_request,
            shell::desktop_request
        ])
        .run(tauri::generate_context!())
        .map_err(|error| (StartupPhase::Window, error.into()))
}

fn main() {
    let dialog = !env::args_os().skip(1).any(|arg| {
        matches!(
            arg.to_str(),
            Some("--desktop-update-probe" | "--test-hidden")
        )
    });
    if let Err((phase, error)) = run(dialog) {
        phase.report(dialog, error.as_ref());
        std::process::exit(1);
    }
}
