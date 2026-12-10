use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

use ed25519_dalek::{Signer, SigningKey};
use semver::Version;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const MANIFEST_NAME: &str = "tsukimi-manager-update.json";
const SIGNATURE_NAME: &str = "tsukimi-manager-update.sig";
const MANAGER_DOMAIN: &[u8] = b"tsukimi:manager-update:v1\0";

fn ephemeral_key() -> SigningKey {
    let mut seed = [0; 32];
    getrandom::fill(&mut seed).unwrap();
    SigningKey::from_bytes(&seed)
}

fn target() -> String {
    let platform = match std::env::consts::OS {
        "windows" => "pc-windows-msvc",
        "linux" if cfg!(target_env = "musl") => "unknown-linux-musl",
        "linux" => "unknown-linux-gnu",
        "macos" => "apple-darwin",
        _ => panic!("unsupported native test platform"),
    };
    format!("{}-{platform}", std::env::consts::ARCH)
}

fn sign(path: &Path, key: &SigningKey, domain: &[u8], input: &Value) {
    let bytes = serde_json::to_vec(input).unwrap();
    let signature = key.sign(&[domain, bytes.as_slice()].concat());
    fs::write(path.join(MANIFEST_NAME), bytes).unwrap();
    fs::write(
        path.join(SIGNATURE_NAME),
        format!("{}\n", hex::encode(signature.to_bytes())),
    )
    .unwrap();
}

fn run(bundle: &Path, key: &SigningKey, installed: &str, floor: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tsukimi"));
    command
        .arg("verify-manager-update")
        .arg("--bundle-dir")
        .arg(bundle)
        .args([
            "--manager-key",
            &hex::encode(key.verifying_key().to_bytes()),
            "--component",
            "server",
            "--channel",
            "stable",
            "--installed-version",
            installed,
        ]);
    if let Some(floor) = floor {
        command.args(["--floor-version", floor]);
    }
    command.output().unwrap()
}

fn rejected(output: Output, code: &str) {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(code),
        "the intended rejection did not occur"
    );
}

#[test]
fn native_cli_verifies_only_current_trusted_unmodified_manager_bundle() {
    let temp = tempfile::Builder::new()
        .prefix("月见 manager verification ")
        .tempdir()
        .unwrap();
    let bundle = temp.path().canonicalize().unwrap();
    let installed = Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
    let candidate = Version::new(installed.major + 1, 0, 0).to_string();
    let installed = installed.to_string();
    let target = target();
    let extension = if cfg!(windows) { ".exe" } else { "" };
    let name = format!("tsukimi-server-{candidate}-{target}{extension}");
    let archive = bundle.join(&name);
    let selection = std::env::var_os("TSUKIMI_MANAGER_TEST_ARTIFACT");
    let source = selection
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_tsukimi")));
    let binary = fs::read(&source).unwrap();
    let native = if cfg!(windows) {
        binary.starts_with(b"MZ")
    } else if cfg!(target_os = "linux") {
        binary.starts_with(b"\x7fELF")
    } else {
        binary.starts_with(b"\xcf\xfa\xed\xfe")
    };
    assert!(
        native,
        "release verification fixture requires a real native image"
    );
    fs::write(&archive, &binary).unwrap();
    let digest = hex::encode(Sha256::digest(&binary));
    let key = ephemeral_key();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let manifest = json!({"format":"tsukimi.manager-update.v1","component":"server","channel":"stable","target":target,"version":candidate,"issuedAt":now,"expiresAt":now+3600,"artifact":{"name":name,"bytes":binary.len(),"sha256":digest}});
    sign(&bundle, &key, MANAGER_DOMAIN, &manifest);
    let accepted = run(&bundle, &key, &installed, None);
    assert!(
        accepted.status.success(),
        "{}",
        String::from_utf8_lossy(&accepted.stderr)
    );
    let review: Value = serde_json::from_slice(&accepted.stdout).unwrap();
    assert_eq!(review["status"], "verified");
    assert_eq!(review["installed"], false);
    assert_eq!(review["artifact"]["sha256"], digest);
    assert_eq!(fs::read(&archive).unwrap(), binary);

    rejected(
        run(&bundle, &ephemeral_key(), &installed, None),
        "MANAGER_UPDATE_SIGNATURE",
    );
    rejected(
        run(&bundle, &key, &candidate, None),
        "MANAGER_UPDATE_ROLLBACK",
    );
    rejected(
        run(&bundle, &key, &installed, Some(&candidate)),
        "MANAGER_UPDATE_ROLLBACK",
    );
    let prior = ManifestVariant::field(&manifest, "version", json!(installed));
    sign(&bundle, &key, MANAGER_DOMAIN, &prior);
    rejected(
        run(&bundle, &key, &installed, None),
        "MANAGER_UPDATE_ROLLBACK",
    );

    for (field, value, code) in [
        (
            "target",
            json!("unrelated-architecture"),
            "MANAGER_UPDATE_SCOPE",
        ),
        ("component", json!("desktop"), "MANAGER_UPDATE_SCOPE"),
        ("channel", json!("beta"), "MANAGER_UPDATE_SCOPE"),
        ("version", json!("100.0.0-beta.1"), "MANAGER_UPDATE_SCOPE"),
        ("expiresAt", json!(now), "MANAGER_UPDATE_FRESHNESS"),
        ("issuedAt", json!(now + 600), "MANAGER_UPDATE_FRESHNESS"),
    ] {
        sign(
            &bundle,
            &key,
            MANAGER_DOMAIN,
            &ManifestVariant::field(&manifest, field, value),
        );
        rejected(run(&bundle, &key, &installed, None), code);
    }
    sign(&bundle, &key, b"tsukimi:runtime-catalog:v1\0", &manifest);
    rejected(
        run(&bundle, &key, &installed, None),
        "MANAGER_UPDATE_SIGNATURE",
    );
    sign(&bundle, &key, MANAGER_DOMAIN, &manifest);
    fs::OpenOptions::new()
        .append(true)
        .open(bundle.join(MANIFEST_NAME))
        .unwrap()
        .write_all(b"\n")
        .unwrap();
    rejected(
        run(&bundle, &key, &installed, None),
        "MANAGER_UPDATE_SIGNATURE",
    );
    sign(&bundle, &key, MANAGER_DOMAIN, &manifest);

    let mut traversal = manifest.clone();
    traversal["artifact"]["name"] = json!("../unrelated");
    sign(&bundle, &key, MANAGER_DOMAIN, &traversal);
    rejected(
        run(&bundle, &key, &installed, None),
        "MANAGER_UPDATE_MANIFEST",
    );
    sign(&bundle, &key, MANAGER_DOMAIN, &manifest);

    let alias = bundle.join("duplicate-image");
    fs::hard_link(&archive, &alias).unwrap();
    rejected(run(&bundle, &key, &installed, None), "MANAGER_UPDATE_FILE");
    fs::remove_file(alias).unwrap();
    let mut artifact = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&archive)
        .unwrap();
    let mut original = [0];
    artifact.read_exact(&mut original).unwrap();
    artifact.seek(SeekFrom::Start(0)).unwrap();
    artifact.write_all(&[original[0] ^ 1]).unwrap();
    drop(artifact);
    rejected(
        run(&bundle, &key, &installed, None),
        "MANAGER_UPDATE_ARTIFACT",
    );
    println!(
        "Native Ed25519 manager verification passed ({target}, {} real image, {} bytes): tamper, rollback, freeze, scope and linked inputs rejected; no file installed",
        if selection.is_some() {
            "selected"
        } else {
            "CLI test"
        },
        binary.len()
    );
}

struct ManifestVariant;

impl ManifestVariant {
    fn field(original: &Value, field: &str, value: Value) -> Value {
        let mut result = original.clone();
        result[field] = value;
        result
    }
}

#[cfg(windows)]
#[tokio::test]
#[ignore = "requires an explicitly selected real 0.1.1 Server built in an isolated test version workspace"]
async fn applies_signed_server_and_preserves_active_on_failed_probe() {
    use std::{process::Stdio, time::Duration};
    use tsukimi_local::{LocalRequest, owner_identity, request_for_owner};

    let candidate = PathBuf::from(
        std::env::var_os("TSUKIMI_MANAGER_TEST_CANDIDATE")
            .expect("set the isolated test candidate"),
    );
    let binary = fs::read(candidate).unwrap();
    assert!(binary.starts_with(b"MZ"));
    let temporary = tempfile::Builder::new()
        .prefix("月见 server update ")
        .tempdir()
        .unwrap();
    let bundle = temporary.path().join("签名 更新源");
    let installation = temporary.path().join("独立 server 安装");
    let data = temporary.path().join("独立 server 数据");
    fs::create_dir(&bundle).unwrap();
    fs::create_dir(&data).unwrap();
    fs::write(data.join("keep.txt"), "原始数据").unwrap();
    let key = ephemeral_key();
    let target = target();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let digest = hex::encode(Sha256::digest(&binary));
    let prepare = |version| {
        let name = format!("tsukimi-server-{version}-{target}.exe");
        fs::write(bundle.join(&name), &binary).unwrap();
        sign(
            &bundle,
            &key,
            MANAGER_DOMAIN,
            &json!({"format":"tsukimi.manager-update.v1","component":"server","channel":"stable","target":target,
             "version":version,"issuedAt":now,"expiresAt":now+3600,"artifact":{"name":name,"bytes":binary.len(),"sha256":digest}}),
        );
    };
    let apply = |installed| {
        Command::new(env!("CARGO_BIN_EXE_tsukimi"))
            .arg("apply-server-update")
            .arg("--install-root")
            .arg(&installation)
            .arg("--bundle-dir")
            .arg(&bundle)
            .args([
                "--manager-key",
                &hex::encode(key.verifying_key().to_bytes()),
                "--component",
                "server",
                "--channel",
                "stable",
                "--installed-version",
                installed,
            ])
            .output()
            .unwrap()
    };
    prepare("0.1.1");
    let accepted = apply("0.1.0");
    assert!(
        accepted.status.success(),
        "{}",
        String::from_utf8_lossy(&accepted.stderr)
    );
    let receipt: Value = serde_json::from_slice(&accepted.stdout).unwrap();
    assert_eq!(receipt["version"], "0.1.1");
    assert_eq!(receipt["liveDataOpened"], false);
    let active_path = installation.join("active.json");
    let active = fs::read(&active_path).unwrap();
    let image = installation.join(receipt["image"].as_str().unwrap());
    assert_eq!(fs::read(image).unwrap(), binary);

    prepare("0.1.2");
    rejected(apply("0.1.1"), "MANAGER_UPDATE_HEALTH");
    assert_eq!(fs::read(&active_path).unwrap(), active);
    assert_eq!(
        fs::read_dir(&installation)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().extension().and_then(|ext| ext.to_str()) == Some("exe"))
            .count(),
        1
    );
    assert!(
        !data.join("state").exists(),
        "The candidate probe touched the intended real data directory"
    );
    assert_eq!(
        fs::read_to_string(data.join("keep.txt")).unwrap(),
        "原始数据"
    );

    let launch_root = temporary.path().join("服务启动测试");
    drop(tsukimi_local::LocalOwner::acquire(&launch_root).unwrap());
    let mut launcher = Command::new(env!("CARGO_BIN_EXE_tsukimi"))
        .arg("run-updated-server")
        .arg("--install-root")
        .arg(&installation)
        .arg("--data-dir")
        .arg(&launch_root)
        .args(["--port", "0"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let ready = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if let Ok(identity) = owner_identity(&launch_root) {
                let health = request_for_owner(
                    &launch_root,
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
                {
                    break (identity, health);
                }
            }
            assert!(
                launcher.try_wait().unwrap().is_none(),
                "New activation did not launch"
            );
            tokio::time::sleep(Duration::from_millis(75)).await;
        }
    })
    .await;
    let (identity, health) = match ready {
        Ok(ready) => ready,
        Err(error) => {
            if let Ok(identity) = owner_identity(&launch_root) {
                let _ = request_for_owner(
                    &launch_root,
                    &identity,
                    LocalRequest {
                        method: "POST".into(),
                        path: "/api/v1/owner/shutdown".into(),
                        body: Some(json!({"confirmed":true})),
                        idempotency_key: Some("update-test-shutdown".into()),
                    },
                )
                .await;
            }
            let _ = launcher.kill();
            let _ = launcher.wait();
            panic!("{error}");
        }
    };
    let stop = request_for_owner(
        &launch_root,
        &identity,
        LocalRequest {
            method: "POST".into(),
            path: "/api/v1/owner/shutdown".into(),
            body: Some(json!({"confirmed":true})),
            idempotency_key: Some("update-test-shutdown".into()),
        },
    )
    .await
    .unwrap();
    assert_eq!(stop.status, 200);
    assert!(launcher.wait().unwrap().success());
    assert_eq!(health.body["version"], "0.1.1");
    println!(
        "Native Server update activated real 0.1.1. Mis-versioned signed candidate discarded; previous activation launched unchanged; separate data preserved."
    );
}
