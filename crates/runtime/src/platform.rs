use std::{io::Write, path::Path};

use crate::{
    DetectedComponent, PlatformReport, Provider, Result,
    storage::{SecureDir, random_id},
};

pub async fn detect(root: &Path) -> Result<PlatformReport> {
    let root = root.to_owned();
    tokio::task::spawn_blocking(move || detect_sync(&root))
        .await
        .map_err(|_| {
            crate::RuntimeError::new("DETECTION_INTERRUPTED", "Platform detection worker stopped")
        })?
}

pub struct ReadOnlyHostFacts {
    pub available_bytes: Option<u64>,
    pub architecture_matches: bool,
    pub candidates: Vec<Provider>,
}

pub fn inspect_host_read_only(root: &Path) -> ReadOnlyHostFacts {
    let (arch, _, _, _) = native_platform();
    ReadOnlyHostFacts {
        available_bytes: fs2::available_space(root).ok(),
        architecture_matches: arch == std::env::consts::ARCH,
        candidates: candidates().into_iter().map(|item| item.provider).collect(),
    }
}

pub(crate) fn detect_sync(root: &Path) -> Result<PlatformReport> {
    let directory = SecureDir::open(root, false)?;
    let probe = format!(".permission-{}", random_id()?);
    let writable = match directory.create_file(&probe) {
        Ok(mut file) => {
            file.write_all(b"Tsukimi private runtime permission probe")?;
            drop(file);
            directory.remove_file(&probe)?;
            true
        }
        Err(_) => false,
    };
    let (arch, kernel, abi, libc_version) = native_platform();
    let mut report = PlatformReport {
        os: std::env::consts::OS.to_owned(),
        arch,
        process_arch: std::env::consts::ARCH.to_owned(),
        abi,
        kernel,
        libc_version,
        available_bytes: fs2::available_space(root)?,
        writable,
        native_execution: true,
        desktop_dependencies: desktop_dependencies(),
        system_candidates: candidates(),
        limitations: Vec::new(),
    };
    report.native_execution = report.arch == report.process_arch;
    if !report.native_execution {
        report.limitations.push(
            "Process architecture differs from native OS; no implicit managed runtime emulation"
                .into(),
        );
    }
    if !cfg!(windows) {
        report.limitations.push("Native Unix runtime installation is not verified; system/custom providers require explicit health checks".into());
    }
    report.limitations.push(
        "Executable and desktop-library detection is not a health check or redistribution approval"
            .into(),
    );
    Ok(report)
}

fn candidates() -> Vec<DetectedComponent> {
    let mut found = Vec::new();
    let entries = [
        (Provider::Node, "node"),
        (Provider::Git, "git"),
        (Provider::Pnpm, "pnpm"),
        (Provider::RedisWindows, "redis-server"),
        (Provider::Valkey, "valkey-server"),
        (Provider::Ffmpeg, "ffmpeg"),
    ];
    if let Some(path) = std::env::var_os("PATH") {
        let directories: Vec<_> = std::env::split_paths(&path)
            .filter(|directory| directory.is_absolute())
            .collect();
        for (provider, executable) in entries {
            let names = if cfg!(windows) {
                vec![format!("{executable}.exe"), format!("{executable}.cmd")]
            } else {
                vec![executable.to_owned()]
            };
            let candidate = directories
                .iter()
                .flat_map(|directory| names.iter().map(move |name| directory.join(name)))
                .find(|path| {
                    std::fs::symlink_metadata(path).is_ok_and(|metadata| {
                        metadata.is_file() && !metadata.file_type().is_symlink()
                    })
                });
            if let Some(path) = candidate {
                found.push(DetectedComponent {
                    provider,
                    path: path.to_str().map(str::to_owned),
                    version: None,
                    status: "detected_unverified".into(),
                    reason: Some(
                        "Explicit fixed-provider execution authorization and health check required"
                            .into(),
                    ),
                });
            }
        }
    }
    #[cfg(windows)]
    {
        for base in [
            std::env::var_os("ProgramFiles(x86)"),
            std::env::var_os("ProgramFiles"),
        ]
        .into_iter()
        .flatten()
        {
            for relative in [
                "Microsoft/Edge/Application/msedge.exe",
                "Google/Chrome/Application/chrome.exe",
            ] {
                let path = relative
                    .split('/')
                    .fold(std::path::PathBuf::from(&base), |path, component| {
                        path.join(component)
                    });
                if path.is_file() {
                    found.push(DetectedComponent {
                        provider: Provider::Browser,
                        path: path.to_str().map(str::to_owned),
                        version: None,
                        status: "detected_unverified".into(),
                        reason: Some(
                            "Browser sandbox and font health require a private headless launch"
                                .into(),
                        ),
                    });
                }
            }
        }
        if let Some(windows) = std::env::var_os("SystemRoot") {
            for font in ["msyh.ttc", "seguiemj.ttf"] {
                let path = std::path::PathBuf::from(&windows).join("Fonts").join(font);
                if path.is_file() {
                    found.push(DetectedComponent {
                        provider: Provider::Fonts,
                        path: path.to_str().map(str::to_owned),
                        version: None,
                        status: "detected_unverified".into(),
                        reason: Some(
                            "Font file presence requires actual browser glyph verification".into(),
                        ),
                    });
                }
            }
        }
    }
    found
}

#[cfg(windows)]
fn desktop_dependencies() -> Vec<DetectedComponent> {
    use winreg::{RegKey, enums::*};
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for registry_path in [
            r"Software\Microsoft\EdgeUpdate\Clients",
            r"Software\WOW6432Node\Microsoft\EdgeUpdate\Clients",
        ] {
            let Ok(clients) = RegKey::predef(hive).open_subkey_with_flags(registry_path, KEY_READ)
            else {
                continue;
            };
            for child in clients.enum_keys().flatten().take(128) {
                let Ok(client) = clients.open_subkey_with_flags(&child, KEY_READ) else {
                    continue;
                };
                let name: String = client.get_value("name").unwrap_or_default();
                if name.to_ascii_lowercase().contains("webview") {
                    let version: String = client.get_value("pv").unwrap_or_default();
                    return vec![DetectedComponent {provider:Provider::Browser,path:Some(format!("{registry_path}\\{child}")),version:(!version.is_empty()).then_some(version),status:"detected_unverified".into(),reason:Some("WebView2 registry registration; actual desktop health is independently tested".into())}];
                }
            }
        }
    }
    vec![DetectedComponent {
        provider: Provider::Browser,
        path: None,
        version: None,
        status: "not_found".into(),
        reason: Some(
            "No readable WebView2 registration; Headless Server does not require WebView2".into(),
        ),
    }]
}

#[cfg(unix)]
fn desktop_dependencies() -> Vec<DetectedComponent> {
    let mut found = Vec::new();
    for directory in [
        "/usr/lib",
        "/usr/lib64",
        "/lib",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
    ] {
        if let Ok(entries) = std::fs::read_dir(directory) {
            for entry in entries.flatten().take(8192) {
                if entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name.starts_with("libwebkit2gtk-4.1.so"))
                {
                    found.push(DetectedComponent {provider:Provider::Browser,path:entry.path().to_str().map(str::to_owned),version:None,status:"detected_unverified".into(),reason:Some("WebKitGTK file detected; ABI and desktop health unverified; Headless does not require it".into())});
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    if Path::new("/System/Library/Frameworks/WebKit.framework/WebKit").exists() {
        found.push(DetectedComponent {
            provider: Provider::Browser,
            path: Some("/System/Library/Frameworks/WebKit.framework/WebKit".into()),
            version: None,
            status: "detected_unverified".into(),
            reason: Some("System WebKit presence is not a native desktop health test".into()),
        });
    }
    found
}

#[cfg(windows)]
fn native_platform() -> (String, String, String, Option<String>) {
    use windows_sys::Win32::System::{
        SystemInformation::OSVERSIONINFOW,
        Threading::{GetCurrentProcess, IsWow64Process2},
    };
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(information: *mut OSVERSIONINFOW) -> i32;
    }
    let mut information = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    let status = unsafe { RtlGetVersion(&mut information) };
    let kernel = if status == 0 {
        format!(
            "{}.{}.{}",
            information.dwMajorVersion, information.dwMinorVersion, information.dwBuildNumber
        )
    } else {
        format!("unavailable-ntstatus-{status}")
    };
    let mut process = 0;
    let mut native = 0;
    let result = unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, &mut native) };
    let arch = if result != 0 {
        match native {
            0x8664 => "x86_64",
            0xaa64 => "aarch64",
            0x014c => "x86",
            _ => "unknown",
        }
    } else {
        std::env::consts::ARCH
    };
    (arch.into(), kernel, "windows".into(), None)
}

#[cfg(unix)]
fn native_platform() -> (String, String, String, Option<String>) {
    let mut info = unsafe { std::mem::zeroed::<libc::utsname>() };
    let status = unsafe { libc::uname(&mut info) };
    let kernel = if status == 0 {
        unsafe { std::ffi::CStr::from_ptr(info.release.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    } else {
        "unknown".into()
    };
    let machine = if status == 0 {
        unsafe { std::ffi::CStr::from_ptr(info.machine.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    } else {
        std::env::consts::ARCH.into()
    };
    let arch = match machine.as_str() {
        "arm64" => "aarch64",
        "amd64" => "x86_64",
        other => other,
    }
    .to_owned();
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let libc_version = Some(
        unsafe { std::ffi::CStr::from_ptr(libc::gnu_get_libc_version()) }
            .to_string_lossy()
            .into_owned(),
    );
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    let libc_version = None;
    let abi = if cfg!(target_env = "musl") {
        "musl"
    } else if cfg!(target_os = "linux") {
        "glibc"
    } else {
        "darwin"
    };
    (arch, kernel, abi.into(), libc_version)
}
