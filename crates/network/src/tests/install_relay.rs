use super::*;

fn relay(prefix: String) -> InstallRelay {
    InstallRelay {
        prefix,
        address: None,
    }
}

#[test]
fn relay_only_prefixes_github_installation_endpoints() {
    let configured = relay("https://relay.example.invalid/gh/".into());
    for original in [
        "https://github.com/fixture/catalog.git",
        "https://github.com/fixture/catalog.git/info/refs?service=git-upload-pack",
        "https://raw.githubusercontent.com/fixture/catalog/main/plugin.js",
        "https://github.com/fixture/catalog/releases/download/v1/addon.tar.gz",
    ] {
        assert_eq!(
            configured
                .transport_url(original)
                .unwrap()
                .unwrap()
                .as_str(),
            format!("https://relay.example.invalid/gh/{original}")
        );
    }
    for original in [
        "https://api.github.com/repos/fixture/catalog",
        "https://gitee.com/fixture/catalog.git",
        "https://github.com/fixture/catalog/issues",
        "https://github.com/fixture/catalog.git?secret=1",
        "https://example.invalid/fixture/catalog.git",
    ] {
        assert!(configured.transport_url(original).unwrap().is_none());
    }
    assert!(crate::relay::install_status_error(reqwest::StatusCode::NOT_FOUND, true).retryable);
    assert!(!crate::relay::install_status_error(reqwest::StatusCode::NOT_FOUND, false).retryable);
    assert!(!crate::relay::install_status_error(reqwest::StatusCode::UNAUTHORIZED, true).retryable);
}

#[tokio::test]
async fn user_prefix_preserves_original_target_and_never_sends_identity_or_credentials() {
    let server = fixture(|_, _| ResponseSpec::ok(b"fixture"), false).await;
    let configured = relay(format!("http://{}/custom/", server.address));
    let settings = NetworkSettings {
        github_install_relay: Some(configured.clone()),
        ..Default::default()
    };
    let raw = "https://raw.githubusercontent.com/fixture/catalog/main/plugin.js";
    let (response, relayed) = read_install_once(&settings, raw, 1, 1024).await.unwrap();
    assert!(relayed);
    assert_eq!(
        response.validators.url,
        format!("http://{}/custom/{raw}", server.address)
    );
    assert_eq!(response.bytes.unwrap(), b"fixture");
    let refs = "https://github.com/fixture/catalog.git/info/refs?service=git-upload-pack";
    let error = read_install_once(&settings, refs, 1, 1024)
        .await
        .err()
        .unwrap();
    assert!(error.retryable);
    let requests = server.requests.lock().unwrap();
    assert!(requests[0].starts_with(&format!("GET /custom/{raw} HTTP/1.")));
    assert!(requests[1].starts_with(&format!("GET /custom/{refs} HTTP/1.")));
    for headers in requests.iter() {
        assert!(!headers.to_ascii_lowercase().contains("authorization:"));
        assert!(!headers.to_ascii_lowercase().contains("cookie:"));
    }
}

#[tokio::test]
async fn release_download_checks_original_digest_and_tls_even_on_authorized_relay() {
    let body = b"inert fixed release asset";
    let server = fixture(move |_, _| ResponseSpec::ok(body), false).await;
    let temp = tempfile::tempdir().unwrap();
    let mut dl = downloader(&temp);
    dl.settings.github_install_relay = Some(relay(format!("http://{}/prefix", server.address)));
    let source = "https://github.com/fixture/assets/releases/download/v1/native.tar.gz";
    let good = request(source.into(), body);
    let receipt = dl
        .download_install_addon(&good, running(), |_| {})
        .await
        .unwrap();
    assert_eq!(receipt.attempts, 1);
    assert_eq!(
        receipt.source_url,
        Some(format!("http://{}/prefix/{source}", server.address))
    );
    assert!(server.requests.lock().unwrap()[0].starts_with(&format!("GET /prefix/{source} ")));
    let mut incorrect = good.clone();
    incorrect.expected_sha256 = sha256(b"different bytes");
    let err = dl
        .download_install_addon(&incorrect, running(), |_| {})
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::ChecksumMismatch);
    assert_eq!(server.count(), 2);

    let tls = fixture(|_, _| ResponseSpec::ok(b"fixture"), true).await;
    let settings = NetworkSettings {
        github_install_relay: Some(relay(format!("https://{}", tls.address))),
        ..Default::default()
    };
    let err = read_install_once(
        &settings,
        "https://raw.githubusercontent.com/fixture/repo/main/app.js",
        1,
        1024,
    )
    .await
    .err()
    .unwrap();
    assert!(!err.retryable);

    let trusted_body = b"fixed private HTTPS asset";
    let tls = fixture(move |_, _| ResponseSpec::ok(trusted_body), true).await;
    dl.settings.github_install_relay = Some(relay(format!("https://{}/private", tls.address)));
    dl.settings.source_policy = SourcePolicy::Custom;
    Arc::get_mut(&mut dl.policy).unwrap().root_certificate =
        Some(include_bytes!("../../tests/fixtures/localhost.der").to_vec());
    let asset = request(source.into(), trusted_body);
    let receipt = dl
        .download_install_addon(&asset, running(), |_| {})
        .await
        .unwrap();
    assert_eq!(receipt.attempts, 1);
    assert_eq!(tls.count(), 1);
    assert_eq!(std::fs::read(receipt.path).unwrap(), trusted_body);
}

#[tokio::test]
async fn relay_requires_a_local_http_address_or_https_and_pins_authorized_lan() {
    assert!(NetworkSettings::default().github_install_relay.is_none());
    for bad in [
        "http://example.org/",
        "http://192.168.2.1/",
        "file:///tmp/test",
        "https://user@example.org/",
        "https://example.org/?secret=1",
        "https://example.org/../up",
        "https://169.254.169.254/",
    ] {
        assert!(relay(bad.into()).validate().is_err(), "{bad}");
    }
    let private = "192.168.11.17".parse().unwrap();
    let configured = InstallRelay {
        prefix: "https://relay.example.invalid:9443/gh".into(),
        address: Some(private),
    };
    let pinned = configured.route().await.unwrap();
    assert_eq!(pinned.host, "relay.example.invalid");
    assert_eq!(pinned.addresses, [SocketAddr::new(private, 9443)]);
}
