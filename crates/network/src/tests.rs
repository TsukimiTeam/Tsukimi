use std::{
    collections::BTreeMap,
    io,
    net::SocketAddr,
    sync::{Mutex, atomic::AtomicUsize},
};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};

use super::*;

mod install_relay;

#[derive(Clone)]
struct ResponseSpec {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    declared_size: Option<usize>,
    split: Option<(usize, Duration)>,
}

impl ResponseSpec {
    fn ok(body: &[u8]) -> Self {
        Self {
            status: 200,
            headers: vec![("ETag".to_owned(), "\"fixture-v1\"".to_owned())],
            body: body.to_vec(),
            declared_size: None,
            split: None,
        }
    }

    fn status(status: u16) -> Self {
        Self {
            status,
            ..Self::ok(b"")
        }
    }
}

struct Fixture {
    address: SocketAddr,
    requests: Arc<Mutex<Vec<String>>>,
    connections: Arc<AtomicUsize>,
    worker: JoinHandle<()>,
}

impl Fixture {
    fn url(&self) -> String {
        format!("http://{}/artifact.zip", self.address)
    }

    fn https_url(&self) -> String {
        format!("https://{}/artifact.zip", self.address)
    }

    fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.worker.abort();
    }
}

async fn read_headers(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<String> {
    let mut bytes = Vec::new();
    while bytes.len() < 16 * 1024 {
        let next = stream.read_u8().await?;
        bytes.push(next);
        if bytes.ends_with(b"\r\n\r\n") {
            return String::from_utf8(bytes)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error));
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "Oversized fixture request",
    ))
}

async fn write_response(
    stream: &mut (impl AsyncWrite + Unpin),
    request: &str,
    response: ResponseSpec,
) -> io::Result<()> {
    let mut header = format!(
        "HTTP/1.1 {} Fixture\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        response.declared_size.unwrap_or(response.body.len())
    );
    for (name, value) in &response.headers {
        header.push_str(&format!("{name}: {value}\r\n"));
    }
    header.push_str("\r\n");
    stream.write_all(header.as_bytes()).await?;
    if !request.starts_with("HEAD ") {
        if let Some((split, pause)) = response.split {
            stream.write_all(&response.body[..split]).await?;
            stream.flush().await?;
            tokio::time::sleep(pause).await;
            stream.write_all(&response.body[split..]).await?;
        } else {
            stream.write_all(&response.body).await?;
        }
    }
    stream.shutdown().await
}

async fn fixture(
    handler: impl Fn(usize, &str) -> ResponseSpec + Send + Sync + 'static,
    tls: bool,
) -> Fixture {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let connections = Arc::new(AtomicUsize::new(0));
    let observed = requests.clone();
    let connected = connections.clone();
    let acceptor = tls.then(|| {
        let certificate =
            CertificateDer::from(include_bytes!("../tests/fixtures/localhost.der").to_vec());
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(
            include_bytes!("../tests/fixtures/localhost-key.der").to_vec(),
        ));
        let config = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .unwrap();
        tokio_rustls::TlsAcceptor::from(Arc::new(config))
    });
    let handler = Arc::new(handler);
    let worker = tokio::spawn(async move {
        let mut children = tokio::task::JoinSet::new();
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            connected.fetch_add(1, Ordering::SeqCst);
            let observed = observed.clone();
            let handler = handler.clone();
            let acceptor = acceptor.clone();
            children.spawn(async move {
                if let Some(acceptor) = acceptor {
                    if let Ok(mut stream) = acceptor.accept(stream).await
                        && let Ok(request) = read_headers(&mut stream).await
                    {
                        let index = record(&observed, &request);
                        let _ =
                            write_response(&mut stream, &request, handler(index, &request)).await;
                    }
                } else {
                    let mut stream = stream;
                    if let Ok(request) = read_headers(&mut stream).await {
                        let index = record(&observed, &request);
                        let _ =
                            write_response(&mut stream, &request, handler(index, &request)).await;
                    }
                }
            });
        }
    });
    Fixture {
        address,
        requests,
        connections,
        worker,
    }
}

fn record(observed: &Mutex<Vec<String>>, request: &str) -> usize {
    let mut observed = observed.lock().unwrap();
    let index = observed.len();
    observed.push(request.to_owned());
    index
}

fn downloader(directory: &tempfile::TempDir) -> Downloader {
    let settings = NetworkSettings {
        proxy: ProxySettings {
            mode: ProxyMode::Direct,
            endpoint: None,
        },
        ..NetworkSettings::default()
    };
    let mut downloader = Downloader::new(
        directory.path().join("中文 缓存"),
        settings,
        ProxyCredentials::default(),
    )
    .unwrap();
    downloader.policy = Arc::new(ClientPolicy {
        loopback_http: true,
        fast_retry: true,
        root_certificate: None,
        timeout: Some(Duration::from_secs(2)),
        routes_override: None,
    });
    downloader
}

fn request(url: String, body: &[u8]) -> ArtifactRequest {
    ArtifactRequest {
        expected_sha256: sha256(body),
        expected_size: body.len() as u64,
        sources: vec![DownloadSource {
            url,
            kind: SourceKind::Official,
        }],
        category: SourceCategory::Node,
    }
}

fn running() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

#[tokio::test]
async fn retries_and_mirrors_share_exactly_three_requests() {
    let original = fixture(|_, _| ResponseSpec::status(503), false).await;
    let mirror = fixture(|_, _| ResponseSpec::status(502), false).await;
    let temporary = tempfile::tempdir().unwrap();
    let downloader = downloader(&temporary);
    let mut request = request(original.url(), b"verified archive");
    request.sources.push(DownloadSource {
        url: mirror.url(),
        kind: SourceKind::Mirror,
    });
    let error = downloader
        .download(&request, running(), |_| {})
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Server);
    assert_eq!(error.attempts, 3);
    assert!(error.retryable);
    assert_eq!(original.count(), 2);
    assert_eq!(mirror.count(), 1);
}

#[tokio::test]
async fn a_successful_mirror_keeps_the_manifest_hash_and_cache_is_rehashed() {
    let original = fixture(|_, _| ResponseSpec::status(503), false).await;
    let mirror = fixture(|_, _| ResponseSpec::ok(b"verified archive"), false).await;
    let temporary = tempfile::tempdir().unwrap();
    let downloader = downloader(&temporary);
    let mut request = request(original.url(), b"verified archive");
    request.sources.push(DownloadSource {
        url: mirror.url(),
        kind: SourceKind::Mirror,
    });
    let receipt = downloader
        .download(&request, running(), |_| {})
        .await
        .unwrap();
    assert_eq!(receipt.attempts, 2);
    assert_eq!(std::fs::read(&receipt.path).unwrap(), b"verified archive");
    let cached = downloader
        .download(&request, running(), |_| {})
        .await
        .unwrap();
    assert!(cached.from_cache);
    assert_eq!(cached.attempts, 0);
    assert_eq!(original.count() + mirror.count(), 2);
    std::fs::write(&receipt.path, b"tampered archive").unwrap();
    let error = downloader
        .download(&request, running(), |_| {})
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::ChecksumMismatch);
    assert_eq!(original.count() + mirror.count(), 2);
    assert!(!receipt.path.exists());
}

#[tokio::test]
async fn http_auth_not_found_and_integrity_failures_do_not_retry() {
    for (status, kind) in [
        (401, ErrorKind::Unauthorized),
        (403, ErrorKind::Forbidden),
        (404, ErrorKind::NotFound),
    ] {
        let source = fixture(move |_, _| ResponseSpec::status(status), false).await;
        let temporary = tempfile::tempdir().unwrap();
        let downloader = downloader(&temporary);
        let error = downloader
            .download(&request(source.url(), b"artifact"), running(), |_| {})
            .await
            .unwrap_err();
        assert_eq!(error.kind, kind);
        assert_eq!(error.attempts, 1);
        assert!(!error.retryable);
        assert_eq!(source.count(), 1);
    }
    let source = fixture(|_, _| ResponseSpec::ok(b"TAMPERED"), false).await;
    let temporary = tempfile::tempdir().unwrap();
    let downloader = downloader(&temporary);
    let request = request(source.url(), b"artifact");
    let error = downloader
        .download(&request, running(), |_| {})
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::ChecksumMismatch);
    assert_eq!(error.attempts, 1);
    assert_eq!(source.count(), 1);
    assert_eq!(
        downloader
            .partial_size(&CacheNames::new(&request.expected_sha256))
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn oversized_or_wrong_length_response_is_rejected_without_retry() {
    let source = fixture(|_, _| ResponseSpec::ok(b"artifact too large"), false).await;
    let temporary = tempfile::tempdir().unwrap();
    let downloader = downloader(&temporary);
    let error = downloader
        .download(&request(source.url(), b"artifact"), running(), |_| {})
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::SizeMismatch);
    assert_eq!(source.count(), 1);
}

#[tokio::test]
async fn reset_recovers_only_with_matching_strong_etag_and_range() {
    let body = b"verified artifact bytes";
    let source = fixture(
        move |index, headers| {
            if index == 0 {
                let mut response = ResponseSpec::ok(&body[..5]);
                response.declared_size = Some(body.len());
                response
            } else {
                assert!(headers.to_ascii_lowercase().contains("range: bytes=5-"));
                assert!(
                    headers
                        .to_ascii_lowercase()
                        .contains("if-range: \"fixture-v1\"")
                );
                let mut response = ResponseSpec::ok(&body[5..]);
                response.status = 206;
                response.headers.push((
                    "Content-Range".to_owned(),
                    format!("bytes 5-{}/{}", body.len() - 1, body.len()),
                ));
                response
            }
        },
        false,
    )
    .await;
    let temporary = tempfile::tempdir().unwrap();
    let downloader = downloader(&temporary);
    let receipt = downloader
        .download(&request(source.url(), body), running(), |_| {})
        .await
        .unwrap();
    assert_eq!(receipt.resumed_bytes, 5);
    assert_eq!(receipt.attempts, 2);
    assert_eq!(std::fs::read(receipt.path).unwrap(), body);
    assert_eq!(source.count(), 2);
}

async fn seed_partial(downloader: &Downloader, request: &ArtifactRequest, body: &[u8]) {
    let names = CacheNames::new(&request.expected_sha256);
    let mut partial = tokio::fs::File::from_std(downloader.cache.write(&names.partial).unwrap());
    partial.write_all(body).await.unwrap();
    partial.sync_all().await.unwrap();
    downloader
        .write_resume(
            &names,
            &ResumeRecord {
                version: 1,
                sha256: request.expected_sha256.clone(),
                size: request.expected_size,
                source_sha256: sha256(request.sources[0].url.as_bytes()),
                etag: "\"fixture-v1\"".to_owned(),
            },
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn server_ignoring_range_restarts_instead_of_appending() {
    let body = b"complete correct artifact";
    let source = fixture(
        move |_, headers| {
            assert!(headers.to_ascii_lowercase().contains("range: bytes=5-"));
            ResponseSpec::ok(body)
        },
        false,
    )
    .await;
    let temporary = tempfile::tempdir().unwrap();
    let downloader = downloader(&temporary);
    let request = request(source.url(), body);
    seed_partial(&downloader, &request, b"wrong").await;
    let receipt = downloader
        .download(&request, running(), |_| {})
        .await
        .unwrap();
    assert_eq!(receipt.resumed_bytes, 0);
    assert_eq!(std::fs::read(receipt.path).unwrap(), body);
}

#[tokio::test]
async fn changed_etag_or_invalid_content_range_never_combines_versions() {
    for changed_etag in [true, false] {
        let body = b"complete correct artifact";
        let source = fixture(
            move |_, _| {
                let mut response = ResponseSpec::ok(&body[5..]);
                response.status = 206;
                if changed_etag {
                    response.headers[0].1 = "\"fixture-v2\"".to_owned();
                }
                response.headers.push((
                    "Content-Range".to_owned(),
                    format!(
                        "bytes {}-{}/{}",
                        if changed_etag { 5 } else { 4 },
                        body.len() - 1,
                        body.len()
                    ),
                ));
                response
            },
            false,
        )
        .await;
        let temporary = tempfile::tempdir().unwrap();
        let downloader = downloader(&temporary);
        let request = request(source.url(), body);
        seed_partial(&downloader, &request, &body[..5]).await;
        let error = downloader
            .download(&request, running(), |_| {})
            .await
            .unwrap_err();
        assert_eq!(error.kind, ErrorKind::InvalidResume);
        assert_eq!(source.count(), 1);
        assert_eq!(
            downloader
                .partial_size(&CacheNames::new(&request.expected_sha256))
                .unwrap(),
            0
        );
    }
}

#[tokio::test]
async fn cancellation_preserves_only_resumable_bytes_and_old_runtime() {
    for resumable in [true, false] {
        let body = b"complete correct artifact";
        let source = fixture(
            move |_, _| {
                let mut response = ResponseSpec::ok(body);
                response.split = Some((5, Duration::from_secs(1)));
                if !resumable {
                    response.headers.clear();
                }
                response
            },
            false,
        )
        .await;
        let temporary = tempfile::tempdir().unwrap();
        let old = temporary.path().join("old-runtime");
        std::fs::write(&old, b"existing runtime is unchanged").unwrap();
        let downloader = downloader(&temporary);
        let request = request(source.url(), body);
        let cancellation = running();
        let callback_cancel = cancellation.clone();
        let error = downloader
            .download(&request, cancellation, move |progress| {
                if progress.downloaded_bytes >= 5 {
                    callback_cancel.store(true, Ordering::Release);
                }
            })
            .await
            .unwrap_err();
        assert_eq!(error.kind, ErrorKind::Cancelled);
        assert_eq!(source.count(), 1);
        assert_eq!(
            downloader
                .partial_size(&CacheNames::new(&request.expected_sha256))
                .unwrap(),
            if resumable { 5 } else { 0 }
        );
        assert_eq!(
            std::fs::read(old).unwrap(),
            b"existing runtime is unchanged"
        );
    }
}

#[tokio::test]
async fn actual_tls_handshake_rejects_untrusted_certificate_and_accepts_test_root() {
    let source = fixture(|_, _| ResponseSpec::ok(b"TLS protected artifact"), true).await;
    let temporary = tempfile::tempdir().unwrap();
    let mut downloader = downloader(&temporary);
    let request = request(source.https_url(), b"TLS protected artifact");
    let error = downloader
        .download(&request, running(), |_| {})
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Certificate);
    assert_eq!(error.attempts, 1);
    assert_eq!(source.connections.load(Ordering::SeqCst), 1);
    assert_eq!(source.count(), 0);
    Arc::get_mut(&mut downloader.policy)
        .unwrap()
        .root_certificate = Some(include_bytes!("../tests/fixtures/localhost.der").to_vec());
    let receipt = downloader
        .download(&request, running(), |_| {})
        .await
        .unwrap();
    assert_eq!(receipt.attempts, 1);
    assert_eq!(source.count(), 1);
}

#[tokio::test]
async fn retry_after_is_respected_and_wait_is_cancellable() {
    let source = fixture(
        |_, _| {
            let mut response = ResponseSpec::status(429);
            response
                .headers
                .push(("Retry-After".to_owned(), "1".to_owned()));
            response
        },
        false,
    )
    .await;
    let temporary = tempfile::tempdir().unwrap();
    let downloader = downloader(&temporary);
    let cancellation = running();
    let callback_cancel = cancellation.clone();
    let started = Instant::now();
    let error = downloader
        .download(
            &request(source.url(), b"artifact"),
            cancellation,
            move |progress| {
                if progress.phase == DownloadPhase::WaitingRetry {
                    let flag = callback_cancel.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        flag.store(true, Ordering::Release);
                    });
                }
            },
        )
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Cancelled);
    assert!(started.elapsed() < Duration::from_millis(700));
    assert_eq!(source.count(), 1);
    let started = Instant::now();
    let error = downloader
        .download(&request(source.url(), b"artifact"), running(), |_| {})
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::RateLimited);
    assert_eq!(error.attempts, 3);
    assert!(started.elapsed() >= Duration::from_secs(2));
}

#[tokio::test]
async fn cache_lock_prevents_concurrent_writers() {
    let source = fixture(|_, _| ResponseSpec::ok(b"artifact"), false).await;
    let temporary = tempfile::tempdir().unwrap();
    let downloader = downloader(&temporary);
    let request = request(source.url(), b"artifact");
    let names = CacheNames::new(&request.expected_sha256);
    let _lock = downloader.cache.lock(&names.lock).unwrap();
    let error = downloader
        .download(&request, running(), |_| {})
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Busy);
    assert_eq!(source.count(), 0);
}

#[tokio::test]
async fn hardlinked_cache_entry_is_rejected_before_io() {
    let temporary = tempfile::tempdir().unwrap();
    let downloader = downloader(&temporary);
    let original = temporary.path().join("user-owned-file");
    std::fs::write(&original, b"artifact").unwrap();
    let request = request("https://example.invalid/archive".to_owned(), b"artifact");
    let names = CacheNames::new(&request.expected_sha256);
    std::fs::hard_link(&original, downloader.cache.path.join(&names.partial)).unwrap();
    let error = downloader
        .download(&request, running(), |_| {})
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::UnsafePath);
    assert_eq!(std::fs::read(original).unwrap(), b"artifact");
}

#[test]
fn settings_validate_separate_credentials_sources_and_redact_debug() {
    let endpoint = ProxyEndpoint {
        url: "http://user:secret@127.0.0.1:7890".to_owned(),
        credential_id: None,
    };
    let mut settings = NetworkSettings {
        proxy: ProxySettings {
            mode: ProxyMode::Manual,
            endpoint: Some(endpoint.clone()),
        },
        ..NetworkSettings::default()
    };
    assert!(settings.validate().is_err());
    assert!(!format!("{endpoint:?}").contains("secret"));
    settings.proxy.endpoint.as_mut().unwrap().url = "socks5h://127.0.0.1:7890".to_owned();
    settings.proxy.endpoint.as_mut().unwrap().credential_id = Some("personal_proxy".to_owned());
    settings.source_proxies = BTreeMap::from([(
        SourceCategory::Node,
        ProxySettings {
            mode: ProxyMode::Direct,
            endpoint: None,
        },
    )]);
    assert!(settings.validate().is_ok());
    assert!(matches!(
        settings.routes(SourceCategory::Node)[0],
        Route::Direct
    ));
    let json = serde_json::to_value(&settings).unwrap();
    assert_eq!(json["proxy"]["endpoint"]["credentialId"], "personal_proxy");
    let mut credentials = ProxyCredentials::default();
    credentials.insert(
        "personal_proxy".to_owned(),
        "user".to_owned(),
        "proxy-password".to_owned(),
    );
    assert!(!format!("{credentials:?}").contains("proxy-password"));
    assert_eq!(
        NetworkSettings::default()
            .routes(SourceCategory::Node)
            .len(),
        3
    );
}

#[test]
fn production_policy_rejects_http_and_request_userinfo() {
    let policy = ClientPolicy::default();
    for invalid in [
        "http://127.0.0.1/a",
        "http://example.com/a",
        "https://user:secret@example.com/a",
        "https://example.com/a#fragment",
    ] {
        assert!(policy.url(invalid).is_err());
    }
    assert!(policy.url("https://example.com/archive.zip").is_ok());
}

async fn proxy_fixture(target: SocketAddr, socks: bool, authenticate: bool) -> Fixture {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let observed = requests.clone();
    let connections = Arc::new(AtomicUsize::new(0));
    let connected = connections.clone();
    let worker = tokio::spawn(async move {
        let mut children = tokio::task::JoinSet::new();
        loop {
            let Ok((mut inbound, _)) = listener.accept().await else {
                break;
            };
            connected.fetch_add(1, Ordering::SeqCst);
            let observed = observed.clone();
            children.spawn(async move {
                let result: io::Result<()> = async {
                    if socks {
                        assert_eq!(inbound.read_u8().await?, 5);
                        let methods = inbound.read_u8().await?;
                        let mut offered = vec![0_u8; usize::from(methods)];
                        inbound.read_exact(&mut offered).await?;
                        let method = if authenticate { 2 } else { 0 };
                        assert!(offered.contains(&method));
                        inbound.write_all(&[5, method]).await?;
                        if authenticate {
                            assert_eq!(inbound.read_u8().await?, 1);
                            let length = usize::from(inbound.read_u8().await?);
                            let mut username = vec![0_u8; length];
                            inbound.read_exact(&mut username).await?;
                            let length = usize::from(inbound.read_u8().await?);
                            let mut password = vec![0_u8; length];
                            inbound.read_exact(&mut password).await?;
                            assert_eq!(username, b"user");
                            assert_eq!(password, b"proxy-password");
                            inbound.write_all(&[1, 0]).await?;
                        }
                        let mut prefix = [0_u8; 4];
                        inbound.read_exact(&mut prefix).await?;
                        assert_eq!(&prefix[..3], &[5, 1, 0]);
                        let host = match prefix[3] {
                            1 => {
                                let mut octets = [0_u8; 4];
                                inbound.read_exact(&mut octets).await?;
                                std::net::Ipv4Addr::from(octets).to_string()
                            }
                            3 => {
                                let length = usize::from(inbound.read_u8().await?);
                                let mut hostname = vec![0_u8; length];
                                inbound.read_exact(&mut hostname).await?;
                                String::from_utf8(hostname).unwrap()
                            }
                            _ => {
                                return Err(io::Error::other(
                                    "Unexpected fixture SOCKS address type",
                                ));
                            }
                        };
                        let port = inbound.read_u16().await?;
                        assert_eq!(host, target.ip().to_string());
                        assert_eq!(port, target.port());
                        record(
                            &observed,
                            &format!("SOCKS5 {host}:{port} authenticated={authenticate}"),
                        );
                        inbound.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0]).await?;
                    } else {
                        let headers = read_headers(&mut inbound).await?;
                        assert!(headers.starts_with(&format!("CONNECT {target} HTTP/1.1\r\n")));
                        if authenticate {
                            assert!(
                                headers
                                    .to_ascii_lowercase()
                                    .contains("proxy-authorization: basic ")
                            );
                        }
                        record(&observed, &headers);
                        inbound
                            .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                            .await?;
                    }
                    let mut outbound = TcpStream::connect(target).await?;
                    tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await?;
                    Ok(())
                }
                .await;
                if let Err(error) = result {
                    assert!(matches!(
                        error.kind(),
                        io::ErrorKind::UnexpectedEof
                            | io::ErrorKind::ConnectionReset
                            | io::ErrorKind::BrokenPipe
                    ));
                }
            });
        }
    });
    Fixture {
        address,
        requests,
        connections,
        worker,
    }
}

#[tokio::test]
async fn http_connect_and_socks5_authenticate_and_reach_real_tls_target() {
    for socks in [false, true] {
        let target = fixture(
            |_, headers| {
                assert!(!headers.to_ascii_lowercase().contains("proxy-authorization"));
                ResponseSpec::ok(b"proxy target artifact")
            },
            true,
        )
        .await;
        let proxy = proxy_fixture(target.address, socks, true).await;
        let temporary = tempfile::tempdir().unwrap();
        let mut downloader = downloader(&temporary);
        Arc::get_mut(&mut downloader.policy)
            .unwrap()
            .root_certificate = Some(include_bytes!("../tests/fixtures/localhost.der").to_vec());
        downloader.credentials.insert(
            "proxy_fixture".to_owned(),
            "user".to_owned(),
            "proxy-password".to_owned(),
        );
        downloader.settings.source_proxies.insert(
            SourceCategory::Node,
            ProxySettings {
                mode: ProxyMode::Manual,
                endpoint: Some(ProxyEndpoint {
                    url: format!(
                        "{}://{}",
                        if socks { "socks5h" } else { "http" },
                        proxy.address
                    ),
                    credential_id: Some("proxy_fixture".to_owned()),
                }),
            },
        );
        downloader.settings.validate().unwrap();
        let probe = downloader
            .probe(&target.https_url(), SourceCategory::Node, running())
            .await
            .unwrap();
        assert_eq!(probe.status, 200);
        assert_eq!(probe.attempts, 1);
        assert!(
            probe
                .route
                .starts_with(if socks { "socks5h://" } else { "http://" })
        );
        let receipt = downloader
            .download(
                &request(target.https_url(), b"proxy target artifact"),
                running(),
                |_| {},
            )
            .await
            .unwrap();
        assert_eq!(
            std::fs::read(receipt.path).unwrap(),
            b"proxy target artifact"
        );
        assert_eq!(proxy.count(), 2);
        assert_eq!(target.count(), 2);
        assert!(
            !serde_json::to_string(&probe)
                .unwrap()
                .contains("proxy-password")
        );
    }
}

#[tokio::test]
async fn open_proxy_port_without_target_handshake_never_reports_success() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let accepted = Arc::new(AtomicUsize::new(0));
    let observed = accepted.clone();
    let worker = tokio::spawn(async move {
        let mut children = tokio::task::JoinSet::new();
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            observed.fetch_add(1, Ordering::SeqCst);
            children.spawn(async move {
                let _ = read_headers(&mut stream).await;
                let _ = stream
                    .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                    .await;
                tokio::time::sleep(Duration::from_secs(10)).await;
            });
        }
    });
    let temporary = tempfile::tempdir().unwrap();
    let mut downloader = downloader(&temporary);
    Arc::get_mut(&mut downloader.policy).unwrap().timeout = Some(Duration::from_millis(100));
    downloader.settings.proxy = ProxySettings {
        mode: ProxyMode::Manual,
        endpoint: Some(ProxyEndpoint {
            url: format!("http://{address}"),
            credential_id: None,
        }),
    };
    let error = downloader
        .probe(
            "https://127.0.0.1:1/target",
            SourceCategory::Node,
            running(),
        )
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Timeout);
    assert_eq!(error.attempts, 3);
    assert_eq!(accepted.load(Ordering::SeqCst), 3);
    worker.abort();
}

#[tokio::test]
async fn custom_source_settings_keep_trusted_hash_and_do_not_fallback_to_official() {
    let original = fixture(|_, _| ResponseSpec::ok(b"artifact"), true).await;
    let replacement = fixture(|_, _| ResponseSpec::ok(b"TAMPERED"), true).await;
    let temporary = tempfile::tempdir().unwrap();
    let mut downloader = downloader(&temporary);
    Arc::get_mut(&mut downloader.policy)
        .unwrap()
        .root_certificate = Some(include_bytes!("../tests/fixtures/localhost.der").to_vec());
    downloader
        .settings
        .source_policies
        .insert(SourceCategory::Node, SourcePolicy::Custom);
    downloader.settings.source_overrides.insert(
        SourceCategory::Node,
        vec![DownloadSource {
            url: replacement.https_url(),
            kind: SourceKind::Custom,
        }],
    );
    downloader.settings.validate().unwrap();
    let error = downloader
        .download(
            &request(original.https_url(), b"artifact"),
            running(),
            |_| {},
        )
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::ChecksumMismatch);
    assert_eq!(replacement.count(), 1);
    assert_eq!(original.count(), 0);
}

#[tokio::test]
async fn target_timeout_retries_three_times_and_reports_real_failure() {
    let source = fixture(
        |_, _| {
            let mut response = ResponseSpec::ok(b"artifact");
            response.split = Some((0, Duration::from_secs(2)));
            response
        },
        false,
    )
    .await;
    let temporary = tempfile::tempdir().unwrap();
    let mut downloader = downloader(&temporary);
    Arc::get_mut(&mut downloader.policy).unwrap().timeout = Some(Duration::from_millis(60));
    let error = downloader
        .download(&request(source.url(), b"artifact"), running(), |_| {})
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Timeout);
    assert_eq!(error.attempts, 3);
    assert_eq!(source.count(), 3);
}

#[tokio::test]
async fn https_redirect_cannot_downgrade_or_send_a_request_to_http() {
    let insecure = fixture(|_, _| ResponseSpec::ok(b"artifact"), false).await;
    let destination = insecure.url();
    let source = fixture(
        move |_, _| {
            let mut response = ResponseSpec::status(302);
            response
                .headers
                .push(("Location".to_owned(), destination.clone()));
            response
        },
        true,
    )
    .await;
    let temporary = tempfile::tempdir().unwrap();
    let mut downloader = downloader(&temporary);
    let policy = Arc::get_mut(&mut downloader.policy).unwrap();
    policy.loopback_http = false;
    policy.root_certificate = Some(include_bytes!("../tests/fixtures/localhost.der").to_vec());
    let error = downloader
        .download(&request(source.https_url(), b"artifact"), running(), |_| {})
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Protocol);
    assert_eq!(error.attempts, 1);
    assert_eq!(source.count(), 1);
    assert_eq!(insecure.count(), 0);
}

#[tokio::test]
async fn new_attempt_resumes_a_cancelled_download_from_persisted_bytes() {
    let body = b"artifact for resumed cancellation";
    let source = fixture(
        move |index, headers| {
            if index == 0 {
                let mut response = ResponseSpec::ok(body);
                response.split = Some((5, Duration::from_secs(1)));
                response
            } else {
                assert!(headers.to_ascii_lowercase().contains("range: bytes=5-"));
                let mut response = ResponseSpec::ok(&body[5..]);
                response.status = 206;
                response.headers.push((
                    "Content-Range".to_owned(),
                    format!("bytes 5-{}/{}", body.len() - 1, body.len()),
                ));
                response
            }
        },
        false,
    )
    .await;
    let temporary = tempfile::tempdir().unwrap();
    let first = downloader(&temporary);
    let request = request(source.url(), body);
    let cancellation = running();
    let flag = cancellation.clone();
    let error = first
        .download(&request, cancellation, move |progress| {
            if progress.downloaded_bytes >= 5 {
                flag.store(true, Ordering::Release);
            }
        })
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Cancelled);
    drop(first);
    let second = downloader(&temporary);
    let receipt = second.download(&request, running(), |_| {}).await.unwrap();
    assert_eq!(receipt.resumed_bytes, 5);
    assert_eq!(receipt.attempts, 1);
    assert_eq!(std::fs::read(receipt.path).unwrap(), body);
}

#[tokio::test]
async fn automatic_proxy_fallback_uses_target_handshakes_within_the_same_budget() {
    for socks in [false, true] {
        let target = fixture(|_, _| ResponseSpec::ok(b"artifact"), true).await;
        let proxy = proxy_fixture(target.address, socks, false).await;
        let unavailable = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let unavailable_address = unavailable.local_addr().unwrap();
        drop(unavailable);
        let temporary = tempfile::tempdir().unwrap();
        let mut downloader = downloader(&temporary);
        downloader.settings.proxy.mode = ProxyMode::Auto;
        let policy = Arc::get_mut(&mut downloader.policy).unwrap();
        policy.root_certificate = Some(include_bytes!("../tests/fixtures/localhost.der").to_vec());
        let failed = Route::Explicit(ProxyEndpoint {
            url: format!("http://{unavailable_address}"),
            credential_id: None,
        });
        let working = Route::Explicit(ProxyEndpoint {
            url: format!(
                "{}://{}",
                if socks { "socks5h" } else { "http" },
                proxy.address
            ),
            credential_id: None,
        });
        policy.routes_override = Some(if socks {
            vec![failed.clone(), failed, working]
        } else {
            vec![failed, working]
        });
        let probe = downloader
            .probe(&target.https_url(), SourceCategory::Node, running())
            .await
            .unwrap();
        assert_eq!(probe.attempts, if socks { 3 } else { 2 });
        assert_eq!(proxy.count(), 1);
        assert_eq!(target.count(), 1);
    }
    let automatic = NetworkSettings::default().routes(SourceCategory::Node);
    assert_eq!(route_name(&automatic[1]), "http://127.0.0.1:7890");
    assert_eq!(route_name(&automatic[2]), "socks5h://127.0.0.1:7890");
}

#[cfg(windows)]
#[test]
fn windows_cache_ancestry_and_verification_handle_cannot_be_replaced() {
    let temporary = tempfile::tempdir().unwrap();
    let downloader = downloader(&temporary);
    let renamed = temporary.path().join("renamed cache");
    assert!(std::fs::rename(&downloader.cache.path, &renamed).is_err());
    assert!(std::fs::remove_file(downloader.cache.path.join("cache.guard")).is_err());
    assert!(std::fs::write(downloader.cache.path.join("cache.guard"), b"replace guard").is_err());
    let name = format!("{}.part", sha256(b"verified"));
    let path = downloader.cache.path.join(&name);
    let file = downloader.cache.write(&name).unwrap();
    drop(file);
    let pinned = downloader.cache.staged(&name).unwrap().unwrap();
    assert!(std::fs::rename(&path, downloader.cache.path.join("changed.part")).is_err());
    assert!(std::fs::write(&path, b"changed").is_err());
    drop(pinned);
    std::fs::write(&path, b"verified").unwrap();
}

#[cfg(windows)]
#[tokio::test]
async fn windows_readonly_partial_reports_permission_failure_without_network_retry() {
    let source = fixture(|_, _| ResponseSpec::ok(b"artifact"), false).await;
    let temporary = tempfile::tempdir().unwrap();
    let downloader = downloader(&temporary);
    let request = request(source.url(), b"artifact");
    let path = downloader
        .cache
        .path
        .join(format!("{}.part", request.expected_sha256));
    std::fs::write(&path, b"art").unwrap();
    let original = std::fs::metadata(&path).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    std::fs::set_permissions(&path, readonly).unwrap();
    let result = downloader.download(&request, running(), |_| {}).await;
    std::fs::set_permissions(&path, original).unwrap();
    let error = result.unwrap_err();
    assert_eq!(error.kind, ErrorKind::PermissionDenied);
    assert!(!error.retryable);
    assert!(source.count() <= 1);
    assert_eq!(std::fs::read(path).unwrap(), b"art");
}

#[tokio::test]
async fn an_unbounded_retry_after_does_not_overflow_or_retry_early() {
    let source = fixture(
        |_, _| {
            let mut response = ResponseSpec::status(429);
            response
                .headers
                .push(("Retry-After".to_owned(), u64::MAX.to_string()));
            response
        },
        false,
    )
    .await;
    let temporary = tempfile::tempdir().unwrap();
    let downloader = downloader(&temporary);
    let error = downloader
        .download(&request(source.url(), b"artifact"), running(), |_| {})
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::RateLimited);
    assert_eq!(error.attempts, 1);
    assert!(error.retryable);
    assert_eq!(source.count(), 1);
}

#[cfg(windows)]
fn set_junction(directory: &std::path::Path, target: &std::path::Path) -> io::Result<()> {
    use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::{
        Foundation::GENERIC_WRITE,
        Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE,
            FILE_SHARE_READ, FILE_SHARE_WRITE,
        },
        System::{IO::DeviceIoControl, Ioctl::FSCTL_SET_REPARSE_POINT},
    };

    let file = std::fs::OpenOptions::new()
        .access_mode(GENERIC_WRITE)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(directory)?;
    let printable: Vec<u16> = target.as_os_str().encode_wide().collect();
    let substitute: Vec<u16> = "\\??\\"
        .encode_utf16()
        .chain(printable.iter().copied())
        .collect();
    let mut data = Vec::new();
    data.extend_from_slice(&0xa0000003_u32.to_le_bytes());
    data.extend_from_slice(
        &((8 + (substitute.len() + printable.len() + 2) * 2) as u16).to_le_bytes(),
    );
    data.extend_from_slice(&0_u16.to_le_bytes());
    data.extend_from_slice(&0_u16.to_le_bytes());
    data.extend_from_slice(&((substitute.len() * 2) as u16).to_le_bytes());
    data.extend_from_slice(&(((substitute.len() + 1) * 2) as u16).to_le_bytes());
    data.extend_from_slice(&((printable.len() * 2) as u16).to_le_bytes());
    for character in substitute
        .into_iter()
        .chain([0])
        .chain(printable)
        .chain([0])
    {
        data.extend_from_slice(&character.to_le_bytes());
    }
    let mut returned = 0;
    if unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_SET_REPARSE_POINT,
            data.as_ptr().cast(),
            data.len() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn windows_reparse_ancestry_and_in_place_junction_substitution_are_refused() {
    let temporary = tempfile::tempdir().unwrap();
    let outside = temporary.path().join("outside-data");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("unchanged"), b"user data").unwrap();
    let junction = temporary.path().join("junction");
    std::fs::create_dir(&junction).unwrap();
    set_junction(&junction, &outside).unwrap();
    let result = Downloader::new(
        junction.join("cache"),
        NetworkSettings::default(),
        ProxyCredentials::default(),
    );
    assert!(matches!(
        result,
        Err(NetworkError {
            kind: ErrorKind::UnsafePath,
            ..
        })
    ));
    assert!(!outside.join("cache").exists());
    let downloader = downloader(&temporary);
    assert!(set_junction(&downloader.cache.path, &outside).is_err());
    assert!(downloader.cache.path.join("cache.guard").exists());
    assert_eq!(
        std::fs::read(outside.join("unchanged")).unwrap(),
        b"user data"
    );
    std::fs::remove_dir(&junction).unwrap();
}
