use std::{
    io,
    net::SocketAddr,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Duration,
};

use anyhow::{Context as _, ensure};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::{TcpListener, TcpStream},
    sync::{OwnedSemaphorePermit, Semaphore},
    task::JoinSet,
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        ServerConfig,
        crypto::ring,
        pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    },
    server::TlsStream,
};
use tsukimi_local::LocalOwner;
use url::Url;

pub(super) struct Endpoint {
    pub origin: String,
    pub authority: String,
}

impl Endpoint {
    pub fn parse(raw: &str, port: u16) -> anyhow::Result<Self> {
        ensure!(
            raw.len() <= 256 && port != 0,
            "HTTPS needs an explicit, nonzero port and bounded origin"
        );
        let url = Url::parse(raw).context("invalid HTTPS origin")?;
        let origin = url.origin().ascii_serialization();
        ensure!(
            url.scheme() == "https" && raw == origin && url.port_or_known_default() == Some(port),
            "use a canonical HTTPS origin with the listening port, no userinfo, path or query"
        );
        let authority = origin
            .strip_prefix("https://")
            .context("missing HTTPS authority")?
            .to_owned();
        Ok(Self { origin, authority })
    }

    pub fn local(address: SocketAddr) -> Self {
        Self {
            origin: format!("http://{address}"),
            authority: address.to_string(),
        }
    }
}

pub(super) fn configuration(owner: &LocalOwner) -> anyhow::Result<TlsAcceptor> {
    let (chain, key_bytes) = owner
        .tls_material()
        .context("read private TLS chain and key from the owner root")?;
    let certificates = CertificateDer::pem_slice_iter(&chain).collect::<Result<Vec<_>, _>>()?;
    ensure!(
        (1..=8).contains(&certificates.len()),
        "expected one TLS leaf and up to seven intermediates"
    );
    let key = PrivateKeyDer::from_pem_slice(&key_bytes)
        .context("expected an unencrypted private key in PEM")?;
    let mut config = ServerConfig::builder_with_provider(Arc::new(ring::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(certificates, key)?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(TlsAcceptor::from(Arc::new(config)))
}

pub(super) struct Listener {
    tcp: TcpListener,
    tls: TlsAcceptor,
    handshakes: JoinSet<Option<(Connection, SocketAddr)>>,
    slots: Arc<Semaphore>,
}

impl Listener {
    pub fn new(tcp: TcpListener, tls: TlsAcceptor) -> Self {
        Self {
            tcp,
            tls,
            handshakes: JoinSet::new(),
            slots: Arc::new(Semaphore::new(128)),
        }
    }
}

impl axum::serve::Listener for Listener {
    type Io = Connection;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            tokio::select! {
                biased;
                ready = self.handshakes.join_next(), if !self.handshakes.is_empty() => {
                    if let Some(Ok(Some(connection))) = ready {
                        return connection;
                    }
                }
                incoming = self.tcp.accept(), if self.handshakes.len() < 16 => {
                    match incoming {
                        Ok((tcp, peer)) => {
                            let Ok(permit) = self.slots.clone().try_acquire_owned() else { continue; };
                            let tls = self.tls.clone();
                            self.handshakes.spawn(async move {
                                let stream = tokio::time::timeout(Duration::from_secs(5), tls.accept(tcp)).await.ok()?.ok()?;
                                Some((Connection { stream, _permit: permit }, peer))
                            });
                        }
                        Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                    }
                }
            }
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.tcp.local_addr()
    }
}

pub(super) struct Connection {
    stream: TlsStream<TcpStream>,
    _permit: OwnedSemaphorePermit,
}

impl AsyncRead for Connection {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(context, buffer)
    }
}

impl AsyncWrite for Connection {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(context, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}

#[cfg(test)]
#[test]
fn tls_origin_binds_exact_normalized_authority() {
    assert_eq!(
        Endpoint::parse("https://server.example:17321", 17321)
            .unwrap()
            .authority,
        "server.example:17321"
    );
    assert_eq!(
        Endpoint::parse("https://[::1]", 443).unwrap().authority,
        "[::1]"
    );
    for input in [
        "http://server.example:17321",
        "https://user@server.example:17321",
        "https://server.example:17322",
        "https://server.example:17321/",
        "https://server.example:17321?a=1",
        "https://SERVER.example:17321",
    ] {
        assert!(Endpoint::parse(input, 17321).is_err());
    }
    assert!(Endpoint::parse("https://server.example", 0).is_err());
}
