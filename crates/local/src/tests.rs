use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

fn root() -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().canonicalize().unwrap().join("月见 data");
    (directory, path)
}

#[tokio::test]
async fn locks_data_root_and_rotates_secret_without_erasing_state() {
    let (_temporary, path) = root();
    let owner = LocalOwner::acquire(&path).unwrap();
    assert_eq!(
        LocalOwner::acquire(&path).err().unwrap().kind(),
        io::ErrorKind::AddrInUse
    );
    let previous = owner.secret().to_owned();
    assert!(owner.write_bootstrap(&previous).is_err());
    owner.write_bootstrap("distinct-one-time-setup").unwrap();
    assert_eq!(
        std::fs::read_to_string(path.join(BOOTSTRAP)).unwrap(),
        "distinct-one-time-setup"
    );
    std::fs::write(path.join("preserved-state"), "keep me").unwrap();
    drop(owner);
    assert!(!path.join(DISCOVERY).exists());
    let owner = LocalOwner::acquire(&path).unwrap();
    assert_ne!(previous, owner.secret());
    assert_eq!(
        std::fs::read_to_string(path.join("preserved-state")).unwrap(),
        "keep me"
    );
    owner.clear_bootstrap().unwrap();
    owner.clear_bootstrap().unwrap();
    assert!(owner.admin_password_hash().unwrap().is_none());
    let phc = "$argon2id$v=19$m=19456,t=2,p=1$abcdefghijklmnopqrstuv$abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG";
    owner.install_admin_password_hash(phc).unwrap();
    assert_eq!(owner.admin_password_hash().unwrap().as_deref(), Some(phc));
    assert_eq!(
        owner.install_admin_password_hash(phc).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert!(owner.install_admin_password_hash("plaintext").is_err());
}

#[tokio::test]
async fn native_ipc_authentication_and_request_validation() {
    let (_temporary, path) = root();
    let owner = LocalOwner::acquire(&path).unwrap();
    let discovered = discover(&owner.root).unwrap();
    let expected_owner = owner_identity(&path).unwrap();
    let count = Arc::new(AtomicUsize::new(0));
    let observed = count.clone();
    let service = tokio::spawn(async move {
        owner
            .serve(move |request| {
                observed.fetch_add(1, Ordering::Relaxed);
                async move {
                    LocalResponse {
                        status: 200,
                        body: json!({"path": request.path}),
                    }
                }
            })
            .await
    });
    let response = request(&path, health()).await.unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.body["path"], "/api/v1/health");
    let bound_response = request_for_owner(&path, &expected_owner, health())
        .await
        .unwrap();
    assert_eq!(bound_response.status, 200);
    assert_eq!(bound_response.body, response.body);
    for (version, token, expected) in [
        (1, "not-secret".to_owned(), 401),
        (2, discovered.token.clone(), 400),
    ] {
        let mut stream = platform::connect(&discovered.endpoint, discovered.server_pid)
            .await
            .unwrap();
        write_frame(
            &mut stream,
            &Envelope {
                version,
                token,
                request: health(),
            },
        )
        .await
        .unwrap();
        let response: LocalResponse = read_frame(&mut stream).await.unwrap();
        assert_eq!(response.status, expected);
        assert!(!response.body["requestId"].as_str().unwrap().is_empty());
    }
    let mut stream = platform::connect(&discovered.endpoint, discovered.server_pid)
        .await
        .unwrap();
    stream.write_u32((LIMIT + 1) as u32).await.unwrap();
    let response: LocalResponse = read_frame(&mut stream).await.unwrap();
    assert_eq!(response.status, 400);
    assert_eq!(count.load(Ordering::Relaxed), 2);
    service.abort();
    let _ = service.await;
    assert!(!path.join(DISCOVERY).exists());
}

#[tokio::test]
async fn shutdown_receipts_are_private_bounded_and_bound_to_one_owner_generation() {
    let (_temporary, path) = root();
    let owner = LocalOwner::acquire(&path).unwrap();
    let first = owner_identity(&path).unwrap();
    assert_eq!(first.server_pid, std::process::id());
    assert_eq!(
        read_shutdown_receipt(&path, &first).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    owner.write_shutdown_receipt(None).unwrap();
    let receipt = read_shutdown_receipt(&path, &first).unwrap();
    assert_eq!(receipt.status, OwnerShutdownStatus::Succeeded);
    assert!(receipt.error_code.is_none());
    let saved = std::fs::read_to_string(path.join(SHUTDOWN_RECEIPT)).unwrap();
    assert!(!saved.contains(owner.secret()));
    assert!(!saved.contains("token"));
    owner
        .write_shutdown_receipt(Some("OWNED_PROCESSES_REMAIN"))
        .unwrap();
    let receipt = read_shutdown_receipt(&path, &first).unwrap();
    assert_eq!(receipt.status, OwnerShutdownStatus::Failed);
    assert_eq!(
        receipt.error_code.as_deref(),
        Some("OWNED_PROCESSES_REMAIN")
    );
    assert!(owner.write_shutdown_receipt(Some("")).is_err());
    assert!(
        owner
            .write_shutdown_receipt(Some("private path: C:/data"))
            .is_err()
    );
    drop(owner);
    assert!(!path.join(DISCOVERY).exists());
    assert_eq!(read_shutdown_receipt(&path, &first).unwrap(), receipt);
    let owner = LocalOwner::acquire(&path).unwrap();
    let second = owner_identity(&path).unwrap();
    assert_eq!(first.server_pid, second.server_pid);
    assert_ne!(first.owner_generation, second.owner_generation);
    assert_eq!(
        read_shutdown_receipt(&path, &second).unwrap_err().kind(),
        io::ErrorKind::PermissionDenied
    );
    assert_eq!(
        request_for_owner(&path, &first, health())
            .await
            .unwrap_err()
            .kind(),
        io::ErrorKind::PermissionDenied
    );
    owner.write_shutdown_receipt(None).unwrap();
    assert_eq!(
        read_shutdown_receipt(&path, &second).unwrap().status,
        OwnerShutdownStatus::Succeeded
    );
    owner
        .root
        .write_atomic(SHUTDOWN_RECEIPT, &[b' '; 2049])
        .unwrap();
    assert_eq!(
        read_shutdown_receipt(&path, &second).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
}

#[tokio::test]
async fn legacy_discovery_and_inconsistent_receipts_cannot_confirm_owner_shutdown() {
    let (_temporary, path) = root();
    let owner = LocalOwner::acquire(&path).unwrap();
    let expected = owner_identity(&path).unwrap();
    let mut discovery = serde_json::to_value(&owner.discovery).unwrap();
    discovery.as_object_mut().unwrap().remove("ownerGeneration");
    owner
        .root
        .write_atomic(DISCOVERY, &serde_json::to_vec(&discovery).unwrap())
        .unwrap();
    assert!(discover(&owner.root).unwrap().owner_generation.is_empty());
    assert_eq!(
        owner_identity(&path).unwrap_err().kind(),
        io::ErrorKind::PermissionDenied
    );
    owner.write_shutdown_receipt(None).unwrap();
    let mut receipt: Value =
        serde_json::from_slice(&std::fs::read(path.join(SHUTDOWN_RECEIPT)).unwrap()).unwrap();
    receipt["errorCode"] = json!("UNEXPECTED_FAILURE");
    owner
        .root
        .write_atomic(SHUTDOWN_RECEIPT, &serde_json::to_vec(&receipt).unwrap())
        .unwrap();
    assert_eq!(
        read_shutdown_receipt(&path, &expected).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    receipt["status"] = json!("failed");
    receipt["errorCode"] = Value::Null;
    owner
        .root
        .write_atomic(SHUTDOWN_RECEIPT, &serde_json::to_vec(&receipt).unwrap())
        .unwrap();
    assert_eq!(
        read_shutdown_receipt(&path, &expected).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
}

#[tokio::test]
async fn authenticated_operation_finishes_after_client_timeout_and_owner_stop() {
    let (_temporary, path) = root();
    let owner = LocalOwner::acquire(&path).unwrap();
    let completed = Arc::new(AtomicUsize::new(0));
    let observed = completed.clone();
    let (stop, stopping) = tokio::sync::oneshot::channel();
    let service = tokio::spawn(async move {
        owner
            .serve_until(
                move |_| {
                    let observed = observed.clone();
                    async move {
                        sleep(DEADLINE + Duration::from_millis(200)).await;
                        observed.fetch_add(1, Ordering::SeqCst);
                        LocalResponse {
                            status: 200,
                            body: json!({"completed": true}),
                        }
                    }
                },
                async {
                    let _ = stopping.await;
                },
            )
            .await
    });
    assert_eq!(
        request(&path, health()).await.unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
    stop.send(()).unwrap();
    timeout(Duration::from_secs(3), service)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(completed.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn child_process_cannot_acquire_parent_lock() {
    const KEY: &str = "TSUKIMI_LOCAL_LOCK_TEST_ROOT";
    if let Some(path) = env::var_os(KEY) {
        assert_eq!(
            LocalOwner::acquire(Path::new(&path)).err().unwrap().kind(),
            io::ErrorKind::AddrInUse
        );
        return;
    }
    let (_temporary, path) = root();
    let _owner = LocalOwner::acquire(&path).unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "tests::child_process_cannot_acquire_parent_lock",
            "--nocapture",
        ])
        .env(KEY, &path)
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn portable_marker_and_explicit_root_have_clear_precedence() {
    let temporary = tempfile::tempdir().unwrap();
    let parent = temporary.path().canonicalize().unwrap();
    let executable = parent.join("tsukimi-desktop.exe");
    std::fs::write(parent.join("tsukimi.portable"), "").unwrap();
    assert_eq!(
        resolve_with_executable(None, &executable).unwrap(),
        parent.join("data")
    );
    let custom = parent.join("custom");
    assert_eq!(
        resolve_with_executable(Some(&custom), &executable).unwrap(),
        custom
    );
    assert!(resolve_with_executable(Some(Path::new("relative")), &executable).is_err());
    let traversing = PathBuf::from(format!(
        "{}{}a{}..{}b",
        parent.display(),
        std::path::MAIN_SEPARATOR,
        std::path::MAIN_SEPARATOR,
        std::path::MAIN_SEPARATOR
    ));
    assert!(checked_path(&traversing).is_err());
}

#[tokio::test]
async fn crashed_owner_can_be_replaced_without_reusing_credentials() {
    const KEY: &str = "TSUKIMI_LOCAL_CRASH_TEST_ROOT";
    if let Some(path) = env::var_os(KEY) {
        let _owner = LocalOwner::acquire(Path::new(&path)).unwrap();
        std::process::exit(19);
    }
    let (_temporary, path) = root();
    let status = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "tests::crashed_owner_can_be_replaced_without_reusing_credentials",
            "--nocapture",
        ])
        .env(KEY, &path)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(19));
    let stale_root = platform::SecureRoot::open(&path, false).unwrap();
    let stale = discover(&stale_root).unwrap();
    let owner = LocalOwner::acquire(&path).unwrap();
    let next = discover(&owner.root).unwrap();
    assert_ne!(next.token, stale.token);
    assert_ne!(next.server_pid, stale.server_pid);
    assert!(
        next.endpoint
            .starts_with(if cfg!(windows) { r"\\.\pipe\" } else { "/" })
    );
}

#[test]
fn rejects_non_api_and_control_character_requests() {
    for path in [
        "https://example.invalid/api/v1/health",
        "/other",
        "/api/v1/x\r\nBad: header",
        "/api/v1/\\bad",
    ] {
        let mut candidate = health();
        candidate.path = path.into();
        assert!(!valid_request(&candidate));
    }
    let mut candidate = health();
    candidate.path = "/api/v1/events?after=9".into();
    assert!(valid_request(&candidate));
}

#[cfg(unix)]
#[tokio::test]
async fn rejects_symlinks_and_world_accessible_secrets() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let (temporary, path) = root();
    let owner = LocalOwner::acquire(&path).unwrap();
    let link = temporary.path().canonicalize().unwrap().join("link");
    symlink(&path, &link).unwrap();
    assert!(LocalOwner::acquire(&link).is_err());
    std::fs::set_permissions(path.join(DISCOVERY), std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(discover(&owner.root).is_err());
    std::fs::set_permissions(path.join(DISCOVERY), std::fs::Permissions::from_mode(0o600)).unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn rejects_writable_nonsticky_ancestors() {
    use std::os::unix::fs::PermissionsExt;
    let (temporary, path) = root();
    std::fs::set_permissions(temporary.path(), std::fs::Permissions::from_mode(0o777)).unwrap();
    assert_eq!(
        LocalOwner::acquire(&path).err().unwrap().kind(),
        io::ErrorKind::PermissionDenied
    );
    std::fs::set_permissions(temporary.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
}

#[cfg(windows)]
#[tokio::test]
async fn rejects_existing_directory_with_broad_inherited_acl() {
    let (_temporary, path) = root();
    std::fs::create_dir(&path).unwrap();
    assert_eq!(
        LocalOwner::acquire(&path).err().unwrap().kind(),
        io::ErrorKind::PermissionDenied
    );
}
