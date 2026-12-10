use std::{
    ffi::OsString,
    fs::File,
    io::{self, Read},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use tsukimi_local::{
    LocalRequest, OwnerShutdownStatus, ServerInstallation, owner_identity, read_shutdown_receipt,
    request_for_owner,
};

use crate::{
    update,
    verify_files::{Bundle, portable_filename},
};

type Result<Value> = std::result::Result<Value, Box<dyn std::error::Error>>;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Active {
    version: String,
    image: String,
    sha256: String,
    bytes: u64,
    previous: Option<String>,
}

fn install_args(arguments: &mut impl Iterator<Item = OsString>) -> Result<PathBuf> {
    if arguments.next().as_deref() != Some(std::ffi::OsStr::new("--install-root")) {
        return Err(update::Failure(
            "MANAGER_UPDATE_OPTIONS",
            "Specify the isolated Windows Server --install-root first",
        )
        .into());
    }
    Ok(PathBuf::from(arguments.next().ok_or(update::Failure(
        "MANAGER_UPDATE_OPTIONS",
        "Missing the private Server installation root",
    ))?))
}

fn active(install: &ServerInstallation) -> Result<Option<Active>> {
    install
        .active()?
        .map(|bytes| {
            let record: Active = serde_json::from_slice(&bytes)?;
            if record.version.len() > 64
                || semver::Version::parse(&record.version).is_err()
                || !portable_filename(&record.image)
                || !record.image.ends_with(".exe")
                || record.sha256.len() != 64
                || !record.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
                || !(1..=1024 * 1024 * 1024).contains(&record.bytes)
            {
                return Err(update::Failure(
                    "MANAGER_UPDATE_ACTIVE",
                    "The private Server activation receipt is invalid",
                )
                .into());
            }
            Ok(record)
        })
        .transpose()
}

pub(crate) async fn apply(mut arguments: impl Iterator<Item = OsString>) -> Result<()> {
    let root = install_args(&mut arguments)?;
    let (verified, mut original) = update::verify_payload(arguments)?;
    if !verified.server_image() {
        return Err(update::Failure(
            "MANAGER_UPDATE_SCOPE",
            "Only a single native Windows Server PE can be activated by this operation",
        )
        .into());
    }
    let install = ServerInstallation::open(&root, true)?;
    let prior = active(&install)?;
    let version = semver::Version::parse(verified.version())?;
    if let Some(prior) = &prior
        && semver::Version::parse(&prior.version)? >= version
    {
        return Err(update::Failure(
            "MANAGER_UPDATE_ROLLBACK",
            "The candidate does not exceed the active Server release",
        )
        .into());
    }
    let (image, mut stage) = install.new_candidate()?;
    let copied = io::copy(
        &mut original.by_ref().take(verified.bytes() + 1),
        &mut stage,
    )
    .and_then(|bytes| {
        stage.sync_all()?;
        Ok(bytes)
    });
    drop(stage);
    let state = Active {
        version: version.to_string(),
        image,
        sha256: verified.sha256().into(),
        bytes: verified.bytes(),
        previous: prior.map(|receipt| receipt.image),
    };
    let verification: Result<File> = async {
        let bundle = Bundle::open(install.path())?;
        let mut file = bundle.file(&state.image)?;
        if copied? != state.bytes || !check_image(&mut file, &state)? {
            return Err(update::Failure("MANAGER_UPDATE_ARTIFACT", "The staged Server copy failed its signed image check; the active version was preserved").into());
        }
        let probe_root = install.new_probe_root()?;
        if let Err(error) = probe(&install.path().join(&state.image), &probe_root, &state.version).await {
            eprintln!("MANAGER_UPDATE_PROBE_DETAIL: {error}");
            return Err(update::Failure("MANAGER_UPDATE_HEALTH", "Candidate failed its private start/health/stop check; active selection was preserved").into());
        }
        Ok(file)
    }.await;
    let _verified_image = match verification {
        Ok(file) => file,
        Err(error) => {
            install.discard_candidate(&state.image)?;
            return Err(error);
        }
    };
    if let Err(error) = install.activate(&serde_json::to_vec(&state)?) {
        return Err(io::Error::other(format!(
            "Could not confirm activation; inspect the private receipt: {}",
            error.kind()
        ))
        .into());
    }
    println!(
        "{}",
        json!({"status":"activated","version":state.version,"image":state.image,
        "previousRetained":state.previous.is_some(),"liveDataOpened":false})
    );
    Ok(())
}

pub(crate) async fn run(mut arguments: impl Iterator<Item = OsString>) -> Result<()> {
    let root = install_args(&mut arguments)?;
    let data = match (arguments.next(), arguments.next()) {
        (Some(flag), Some(path)) if flag == "--data-dir" => PathBuf::from(path),
        _ => {
            return Err(update::Failure(
                "MANAGER_UPDATE_OPTIONS",
                "Supply an explicit --data-dir outside the installation root",
            )
            .into());
        }
    };
    let port = match (arguments.next(), arguments.next(), arguments.next()) {
        (None, None, None) => 17321,
        (Some(flag), Some(value), None) if flag == "--port" => {
            value.to_string_lossy().parse::<u16>()?
        }
        _ => {
            return Err(update::Failure(
                "MANAGER_UPDATE_OPTIONS",
                "Use an optional --port followed by an unsigned 16-bit port",
            )
            .into());
        }
    };
    let install = ServerInstallation::open(&root, false)?;
    let root = install.path().canonicalize()?;
    let data = data.canonicalize()?;
    if !data.is_dir() || within(&data, &root) || within(&root, &data) {
        return Err(update::Failure(
            "MANAGER_UPDATE_SCOPE",
            "Server data and installation require separate existing directories",
        )
        .into());
    }
    let current = active(&install)?.ok_or(update::Failure(
        "MANAGER_UPDATE_ACTIVE",
        "No verified version has been activated",
    ))?;
    let bundle = Bundle::open(install.path())?;
    let mut file = bundle.file(&current.image)?;
    if !check_image(&mut file, &current)? {
        return Err(update::Failure(
            "MANAGER_UPDATE_ARTIFACT",
            "The active Server image no longer matches its verified bytes",
        )
        .into());
    }
    let child = Command::new(root.join(&current.image))
        .arg("--data-dir")
        .arg(data)
        .args(["--port", &port.to_string()])
        .spawn()?;
    drop(install);
    let status = tokio::task::spawn_blocking(move || {
        let mut child = child;
        let _pin = file;
        child.wait()
    })
    .await??;
    if !status.success() {
        return Err(io::Error::other("The active Server returned an error").into());
    }
    Ok(())
}

fn within(path: &Path, parent: &Path) -> bool {
    Path::new(&path.to_string_lossy().to_lowercase())
        .starts_with(parent.to_string_lossy().to_lowercase())
}

fn check_image(file: &mut File, state: &Active) -> io::Result<bool> {
    let mut magic = [0; 2];
    if file.metadata()?.len() != state.bytes || state.bytes < 2 {
        return Ok(false);
    }
    file.read_exact(&mut magic)?;
    if &magic != b"MZ" {
        return Ok(false);
    }
    let mut hash = Sha256::new();
    hash.update(magic);
    let count = io::copy(&mut file.take(state.bytes - 1), &mut hash)?;
    Ok(count == state.bytes - 2 && hex::encode(hash.finalize()) == state.sha256)
}

async fn probe(image: &Path, root: &Path, version: &str) -> Result<()> {
    let mut command = Command::new(image);
    command
        .current_dir(root)
        .arg("--data-dir")
        .arg(root)
        .args(["--host", "127.0.0.1", "--port", "0"])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x08000000);
    for key in ["SystemRoot", "WINDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command.env("TEMP", root).env("TMP", root);
    let mut child = command.spawn()?;
    let result = tokio::time::timeout(
        Duration::from_secs(25),
        health_and_stop(&mut child, root, version),
    )
    .await;
    if !matches!(&result, Ok(Ok(()))) && child.try_wait()?.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result?
}

async fn health_and_stop(child: &mut Child, root: &Path, version: &str) -> Result<()> {
    let identity = loop {
        if child.try_wait()?.is_some() {
            return Err(io::Error::other("Candidate exited before reporting health").into());
        }
        if let Ok(identity) = owner_identity(root) {
            if identity.server_pid != child.id() {
                return Err(io::Error::other("Candidate owner identity differs").into());
            }
            let health = request_for_owner(
                root,
                &identity,
                LocalRequest {
                    method: "GET".into(),
                    path: "/api/v1/health".into(),
                    body: None,
                    idempotency_key: None,
                },
            )
            .await;
            if let Ok(health) = health
                && health.status == 200
                && health.body["status"] == "ok"
                && health.body["protocolVersion"] == 1
            {
                if health.body["version"] != version {
                    return Err(io::Error::other(
                        "Candidate health version differs from its signed manifest",
                    )
                    .into());
                }
                break identity;
            }
        }
        tokio::time::sleep(Duration::from_millis(75)).await;
    };
    let request = LocalRequest {
        method: "POST".into(),
        path: "/api/v1/owner/shutdown".into(),
        body: Some(json!({"confirmed":true})),
        idempotency_key: Some("manager-update-candidate-stop".into()),
    };
    if request_for_owner(root, &identity, request).await?.status != 200 {
        return Err(io::Error::other("Candidate did not accept graceful shutdown").into());
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait()? {
            if status.success()
                && read_shutdown_receipt(root, &identity)?.status == OwnerShutdownStatus::Succeeded
            {
                return Ok(());
            }
            break;
        }
        tokio::time::sleep(Duration::from_millis(75)).await;
    }
    Err(io::Error::other("Candidate did not stop cleanly").into())
}
