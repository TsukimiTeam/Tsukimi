use std::{collections::BTreeMap, path::Path, process::Stdio, time::Duration};

use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::{io::AsyncReadExt, process::Command};
use tokio_util::sync::CancellationToken;

use crate::{
    HealthReport, Manifest, Provider, Result, RuntimeError, catalog,
    storage::{SecureDir, external_file, join_relative, random_id},
};

#[cfg(windows)]
#[path = "provider_windows.rs"]
pub(crate) mod native;
#[cfg(unix)]
#[path = "provider_unix.rs"]
mod native;

const OUTPUT_LIMIT: u64 = 1024 * 1024;

fn command(executable: &Path, working: &Path) -> Command {
    let working = native::process_path(working);
    let mut command = Command::new(native::process_path(executable));
    command
        .env_clear()
        .current_dir(&working)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for name in ["SystemRoot", "WINDIR", "COMSPEC", "LANG", "LC_ALL"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
        .env("HOME", &working)
        .env("USERPROFILE", &working)
        .env("TMP", &working)
        .env("TEMP", &working)
        .env("TMPDIR", &working)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("PNPM_HOME", working.join("pnpm-home"))
        .env("npm_config_manage_package_manager_versions", "false")
        .env("npm_config_offline", "true")
        .env(
            "npm_config_userconfig",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("npm_config_store_dir", working.join("pnpm-store"));
    native::configure(&mut command);
    command
}

pub(crate) async fn output(
    executable: &Path,
    arguments: &[&str],
    working: &Path,
    cancel: CancellationToken,
) -> Result<String> {
    let _executable = external_file(executable)
        .map_err(|error| error.with_operation("open_provider_executable"))?;
    let mut command = command(executable, working);
    command.args(arguments);
    let mut child = command
        .spawn()
        .map_err(|error| RuntimeError::from(error).with_operation("spawn_provider"))?;
    let _group = native::Group::attach(&child)?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| RuntimeError::new("PROCESS_PIPE", "Provider output unavailable"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| RuntimeError::new("PROCESS_PIPE", "Provider error output unavailable"))?;
    let read = async move {
        let mut stdout_bytes = Vec::new();
        let mut stderr_bytes = Vec::new();
        let mut stdout = stdout.take(OUTPUT_LIMIT + 1);
        let mut stderr = stderr.take(OUTPUT_LIMIT + 1);
        tokio::try_join!(
            stdout.read_to_end(&mut stdout_bytes),
            stderr.read_to_end(&mut stderr_bytes)
        )?;
        std::io::Result::Ok((stdout_bytes, stderr_bytes))
    };
    let result = tokio::select! {
        _=cancel.cancelled()=>Err(RuntimeError::cancelled()),
        response=tokio::time::timeout(Duration::from_secs(30),async {let (status,bytes)=tokio::try_join!(child.wait(),read)?;std::io::Result::Ok((status,bytes))})=>{
            match response {Ok(Ok((status,(stdout,stderr))))=>{
                if stdout.len() as u64>OUTPUT_LIMIT || stderr.len() as u64>OUTPUT_LIMIT {Err(RuntimeError::new("PROVIDER_OUTPUT_LIMIT","Provider output exceeded its limit"))}
                else if !status.success() {
                    #[cfg(test)]
                    eprintln!("Fixed provider command failure: {}",String::from_utf8_lossy(&stderr).replace(working.to_string_lossy().as_ref(),"<private-health-root>"));
                    let mut error=RuntimeError::new("PROVIDER_EXIT","Provider fixed health command failed");error.detail=json!({"exitCode":status.code()});Err(error)}
                else {String::from_utf8(stdout).map_err(|_|RuntimeError::new("PROVIDER_ENCODING","Provider returned non UTF-8 output"))}
            },Ok(Err(error))=>Err(error.into()),Err(_)=>Err(RuntimeError::new("PROVIDER_TIMEOUT","Provider fixed health command exceeded 30 seconds"))}
        }
    };
    if result.is_err() {
        let _ = child.kill().await;
        let _ = child.wait().await;
    }
    result
}

pub async fn health_external(
    provider: Provider,
    executable_path: &Path,
    node_dependency: Option<&Path>,
    cancel: CancellationToken,
) -> Result<HealthReport> {
    if provider == Provider::Fonts {
        return Err(RuntimeError::new(
            "FONT_HEALTH_UNSUPPORTED",
            "A font file must be verified through browser rendering; it is not an executable provider",
        ));
    }
    let parent = std::env::temp_dir().canonicalize()?;
    let name = format!("tsukimi-runtime-health-{}", random_id()?);
    let scratch = SecureDir::open(&parent.join(&name), true)?;
    let result = if provider == Provider::Browser {
        browser_health(executable_path, &scratch, cancel).await.and_then(|checks| {
            let observed_version = checks.get("browserReportedVersion").and_then(serde_json::Value::as_str)
                .ok_or_else(||RuntimeError::new("PROVIDER_VERSION_INVALID","Browser did not report its version through the private page"))?.to_owned();
            Ok(HealthReport {healthy:true,provider,observed_version,checks,
                warnings:vec!["Private browser screenshot and Chinese glyph rendering passed; sandbox strength is not independently attested".into()],checked_at:catalog::now()})
        })
    } else {
        version_health(
            provider,
            executable_path,
            &scratch.path,
            node_dependency,
            cancel,
        )
        .await
    };
    let cleanup = retry_scratch_cleanup(|| scratch.remove_generated_contents()).await;
    drop(scratch);
    let cleanup = match cleanup {
        Ok(()) => retry_scratch_cleanup(|| Ok(std::fs::remove_dir(parent.join(&name))?)).await,
        Err(error) => Err(error),
    };
    result.and_then(|report| {
        cleanup.map_err(|error| error.with_operation("cleanup_provider_scratch"))?;
        Ok(report)
    })
}

pub(crate) async fn retry_scratch_cleanup(mut cleanup: impl FnMut() -> Result<()>) -> Result<()> {
    for delay in [50, 150, 350, 700] {
        match cleanup() {
            Err(error)
                if cfg!(windows)
                    && error.code == "RUNTIME_IO"
                    && matches!(error.detail["osCode"].as_i64(), Some(32 | 33)) =>
            {
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
            result => return result,
        }
    }
    cleanup()
}

async fn version_health(
    provider: Provider,
    executable: &Path,
    working: &Path,
    node: Option<&Path>,
    cancel: CancellationToken,
) -> Result<HealthReport> {
    let text = match provider {
        Provider::Pnpm => {
            let node = node.ok_or_else(|| {
                RuntimeError::new(
                    "NODE_DEPENDENCY_REQUIRED",
                    "pnpm Node+JS provider requires a healthy selected Node executable",
                )
            })?;
            let version = output(node, &["--version"], working, cancel.clone()).await?;
            let version =
                semver::Version::parse(version.trim().trim_start_matches('v')).map_err(|_| {
                    RuntimeError::new("NODE_VERSION_INVALID", "Node version could not be parsed")
                })?;
            if version < semver::Version::new(18, 12, 0) {
                return Err(RuntimeError::new(
                    "NODE_VERSION_INCOMPATIBLE",
                    "pnpm requires Node >=18.12.0",
                ));
            }
            let _script = external_file(executable)?;
            let executable = native::process_path(executable);
            let path = executable
                .to_str()
                .ok_or_else(|| RuntimeError::new("UNSAFE_PATH", "pnpm path must be UTF-8"))?;
            output(node, &[path, "--version"], working, cancel).await?
        }
        Provider::Node
        | Provider::Git
        | Provider::RedisWindows
        | Provider::Valkey
        | Provider::Browser => output(executable, &["--version"], working, cancel).await?,
        Provider::Ffmpeg => output(executable, &["-version"], working, cancel).await?,
        Provider::Fonts => {
            return Err(RuntimeError::new(
                "FONT_HEALTH_UNSUPPORTED",
                "Use browser glyph rendering to check fonts",
            ));
        }
    };
    let observed = match provider {
        Provider::Node => text.trim().strip_prefix('v').map(str::to_owned),
        Provider::Git => text.trim().strip_prefix("git version ").map(str::to_owned),
        Provider::Pnpm => Some(text.trim().to_owned()),
        Provider::RedisWindows | Provider::Valkey => text
            .split_whitespace()
            .find_map(|part| part.strip_prefix("v=").map(str::to_owned)),
        Provider::Browser => text
            .split_whitespace()
            .find(|part| {
                part.bytes().filter(|byte| *byte == b'.').count() >= 2
                    && part
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || byte == b'.')
            })
            .map(str::to_owned),
        Provider::Ffmpeg => text
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("ffmpeg version "))
            .and_then(|line| line.split_whitespace().next())
            .map(str::to_owned),
        Provider::Fonts => None,
    }
    .filter(|value| !value.is_empty() && value.len() < 128)
    .ok_or_else(|| {
        RuntimeError::new(
            "PROVIDER_VERSION_INVALID",
            "Executable did not return the fixed provider's expected version output",
        )
    })?;
    let mut checks = BTreeMap::new();
    checks.insert("versionCommand".into(), json!(true));
    Ok(HealthReport {
        healthy: true,
        provider,
        observed_version: observed,
        checks,
        warnings: vec![
            "Fixed version command passed; component functionality is separately reported".into(),
        ],
        checked_at: catalog::now(),
    })
}

pub(crate) async fn managed_health(
    manifest: &Manifest,
    directory: &SecureDir,
    scratch: &SecureDir,
    node: Option<&Path>,
    cancel: CancellationToken,
) -> Result<HealthReport> {
    let key = match manifest.provider {
        Provider::Node => "node",
        Provider::Git => "git",
        Provider::Pnpm => "pnpm",
        Provider::RedisWindows => "redis_server",
        Provider::Browser => "browser",
        _ => {
            return Err(RuntimeError::new(
                "PROVIDER_UNSUPPORTED",
                "Managed provider is not reviewed",
            ));
        }
    };
    let entry = manifest
        .entrypoints
        .get(key)
        .ok_or_else(|| RuntimeError::new("ENTRYPOINT_MISSING", "Provider entrypoint is absent"))?;
    let executable = join_relative(&directory.path, entry)?;
    let mut health = version_health(
        manifest.provider,
        &executable,
        &scratch.path,
        node,
        cancel.clone(),
    )
    .await?;
    if health.observed_version != manifest.version {
        return Err(RuntimeError::new(
            "PROVIDER_VERSION_MISMATCH",
            "Installed executable version differs from the signed catalog",
        ));
    }
    match manifest.provider {
        Provider::Node => {
            let text=output(&executable,&["-p","JSON.stringify({arch:process.arch,platform:process.platform,modules:process.versions.modules,napi:process.versions.napi})"],&scratch.path,cancel).await?;
            let report: serde_json::Value = serde_json::from_str(text.trim()).map_err(|_| {
                RuntimeError::new("NODE_HEALTH_INVALID", "Node ABI response was invalid")
            })?;
            health.checks.insert("abi".into(), report);
            health.warnings.clear();
        }
        Provider::Git => {
            directory.read_file("ucrt64/bin/git-remote-https.exe")?;
            directory.read_file("ucrt64/etc/ssl/certs/ca-bundle.crt")?;
            let result = output(
                &executable,
                &["init", "--bare", "probe.git"],
                &scratch.path,
                cancel,
            )
            .await?;
            health.checks.insert(
                "privateRepositoryInitialized".into(),
                json!(result.contains("probe.git")),
            );
            health.checks.insert("httpsHelperAndCa".into(), json!(true));
            health.warnings=vec!["Local repository and bundled HTTPS helper passed; a network clone requires independent target access".into()];
        }
        Provider::Pnpm => {
            health
                .checks
                .insert("selectedNodeExecution".into(), json!(true));
            health.warnings=vec!["Version checked through selected Node; project scripts and dependency installation require separate authorization".into()];
        }
        Provider::RedisWindows => {
            let checks = redis_health(&executable, scratch, cancel).await?;
            health.checks.extend(checks);
            health.warnings=vec!["Private loopback authentication and RDB restart verified; cross-version RDB/AOF compatibility is not established".into()];
        }
        Provider::Browser => {
            health
                .checks
                .extend(browser_health(&executable, scratch, cancel).await?);
            health.warnings=vec!["Headless process retained sandbox defaults; OS sandbox strength is not independently attested".into()];
        }
        _ => {}
    }
    Ok(health)
}

async fn browser_health(
    executable: &Path,
    scratch: &SecureDir,
    cancel: CancellationToken,
) -> Result<BTreeMap<String, serde_json::Value>> {
    let document = r#"<!doctype html><meta charset="utf-8"><style>body{background:white;color:black}span{font:44px "Microsoft YaHei","Noto Sans CJK SC",sans-serif}</style><span>月见环境</span><pre id="probe"></pre><script>
(async()=>{
await document.fonts.ready;
const hashes=[];
let ink=0;
for(const letter of '月见环境'){
    const canvas=document.createElement('canvas');
    canvas.width=64;canvas.height=72;
    const context=canvas.getContext('2d');
    context.fillStyle='white';context.fillRect(0,0,64,72);
    context.font='44px "Microsoft YaHei","Noto Sans CJK SC",sans-serif';
    context.fillStyle='black';context.fillText(letter,4,52);
    const pixels=context.getImageData(0,0,64,72).data;
    let hash=2166136261;
    for(let index=0;index<pixels.length;index+=4){
        hash=Math.imul(hash^pixels[index],16777619);
        if(pixels[index]<128)ink++;
    }
    hashes.push(hash>>>0);
}
const versions=navigator.userAgentData?await navigator.userAgentData.getHighEntropyValues(['fullVersionList']):null;
document.getElementById('probe').textContent='TSUKIMI_FONT_RESULT:'+JSON.stringify({uniqueGlyphs:new Set(hashes).size,ink,fontsReady:document.fonts.status==='loaded',userAgent:navigator.userAgent,fullVersionList:versions?.fullVersionList??[]});
})();</script>"#;
    scratch
        .write_atomic("font.html", document.as_bytes())
        .map_err(|error| error.with_operation("write_browser_page"))?;
    let url = url::Url::from_file_path(scratch.path.join("font.html")).map_err(|_| {
        RuntimeError::new(
            "BROWSER_FILE_URL",
            "Browser probe path cannot be represented as a file URL",
        )
    })?;
    let browser_path = native::process_path(&scratch.path);
    let screenshot = format!("--screenshot={}", browser_path.join("font.png").display());
    let profile = format!(
        "--user-data-dir={}",
        browser_path.join("browser-profile").display()
    );
    let output = output(
        executable,
        &[
            "--headless",
            "--disable-background-networking",
            "--disable-default-apps",
            "--no-first-run",
            "--enable-automation",
            "--window-size=640,240",
            "--virtual-time-budget=1000",
            "--dump-dom",
            &screenshot,
            &profile,
            url.as_str(),
        ],
        &scratch.path,
        cancel,
    )
    .await?;
    let marker = "<pre id=\"probe\">TSUKIMI_FONT_RESULT:";
    let encoded = output
        .split_once(marker)
        .and_then(|(_, tail)| tail.split_once("</pre>"))
        .map(|(value, _)| value)
        .ok_or_else(|| {
            RuntimeError::new(
                "BROWSER_RENDER_FAILED",
                "Browser did not execute the private font-render probe",
            )
        })?;
    let glyphs: serde_json::Value = serde_json::from_str(encoded).map_err(|_| {
        RuntimeError::new(
            "BROWSER_RENDER_FAILED",
            "Browser font-render result was invalid",
        )
    })?;
    if glyphs["uniqueGlyphs"] != 4 || glyphs["ink"].as_u64().is_none_or(|value| value < 100) {
        return Err(RuntimeError::new(
            "CJK_FONT_UNAVAILABLE",
            "Browser did not render four distinct Chinese glyphs",
        ));
    }
    let image = scratch
        .read_small("font.png", 16 * 1024 * 1024)
        .map_err(|error| error.with_operation("read_browser_screenshot"))?;
    if !image.starts_with(b"\x89PNG\r\n\x1a\n") || image.len() < 1000 {
        return Err(RuntimeError::new(
            "BROWSER_SCREENSHOT_FAILED",
            "Browser did not produce a nonempty PNG screenshot",
        ));
    }
    let mut result = BTreeMap::new();
    let version = browser_reported_version(&glyphs).ok_or_else(|| {
        RuntimeError::new(
            "PROVIDER_VERSION_INVALID",
            "Browser did not report a recognized Chromium version",
        )
    })?;
    result.insert("browserReportedVersion".into(), json!(version));
    result.insert("chineseGlyphs".into(), glyphs);
    result.insert("screenshotBytes".into(), json!(image.len()));
    result.insert(
        "screenshotSha256".into(),
        json!(hex::encode(Sha256::digest(&image))),
    );
    Ok(result)
}

fn browser_reported_version(report: &serde_json::Value) -> Option<&str> {
    if let Some(versions) = report["fullVersionList"].as_array() {
        for brand in ["Microsoft Edge", "Google Chrome", "Chromium"] {
            if let Some(version) = versions
                .iter()
                .find(|entry| entry["brand"] == brand)
                .and_then(|entry| entry["version"].as_str())
                .filter(|version| valid_browser_version(version))
            {
                return Some(version);
            }
        }
    }
    let user_agent = report["userAgent"].as_str()?;
    for prefix in ["Edg/", "HeadlessChrome/", "Chrome/"] {
        if let Some(version) = user_agent
            .split_whitespace()
            .find_map(|part| part.strip_prefix(prefix))
            .filter(|version| valid_browser_version(version))
        {
            return Some(version);
        }
    }
    None
}

fn valid_browser_version(version: &str) -> bool {
    version.len() < 128
        && version.split('.').count() == 4
        && version
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

async fn redis_health(
    executable: &Path,
    scratch: &SecureDir,
    cancel: CancellationToken,
) -> Result<BTreeMap<String, serde_json::Value>> {
    #[cfg(not(windows))]
    {
        let _ = (executable, scratch, cancel);
        Err(RuntimeError::new(
            "PROVIDER_UNSUPPORTED",
            "Windows Redis health requires a Windows host",
        ))
    }
    #[cfg(windows)]
    {
        native::redis_health(executable, scratch, cancel).await
    }
}
