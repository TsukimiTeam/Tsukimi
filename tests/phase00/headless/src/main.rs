use std::{error::Error, net::SocketAddr, time::Duration};

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    routing::get,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};

const PAYLOAD: &[u8] = include_bytes!("../probe.txt");
type ProbeResult<T> = Result<T, Box<dyn Error>>;

#[derive(Clone)]
struct Gate {
    host: String,
    bearer: String,
}

async fn asset(State(gate): State<Gate>, headers: HeaderMap) -> Result<&'static [u8], StatusCode> {
    if headers.get(header::HOST).map(|value| value.as_bytes()) != Some(gate.host.as_bytes())
        || headers.contains_key(header::ORIGIN)
    {
        return Err(StatusCode::FORBIDDEN);
    }
    if headers
        .get(header::AUTHORIZATION)
        .map(|value| value.as_bytes())
        != Some(gate.bearer.as_bytes())
    {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(PAYLOAD)
}

async fn fetch(address: SocketAddr, host: &str, extra: &str) -> ProbeResult<(u16, Vec<u8>)> {
    let mut stream = TcpStream::connect(address).await?;
    let request =
        format!("GET /probe HTTP/1.1\r\nHost: {host}\r\n{extra}Connection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await?;
    let mut response = Vec::new();
    stream.take(16384).read_to_end(&mut response).await?;
    let split = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or("incomplete HTTP response")?;
    let status = std::str::from_utf8(&response[..split])?
        .split_whitespace()
        .nth(1)
        .ok_or("missing HTTP status")?
        .parse()?;
    Ok((status, response[split + 4..].to_vec()))
}

async fn run() -> ProbeResult<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let random: [u64; 2] = [
        getrandom::u64().map_err(|error| error.to_string())?,
        getrandom::u64().map_err(|error| error.to_string())?,
    ];
    let gate = Gate {
        host: address.to_string(),
        bearer: format!("Bearer {:016x}{:016x}", random[0], random[1]),
    };
    let router = Router::new()
        .route("/probe", get(asset))
        .with_state(gate.clone());
    let server = tokio::spawn(async move { axum::serve(listener, router).await });
    let checks = timeout(Duration::from_secs(8), async {
        let auth = format!("Authorization: {}\r\n", gate.bearer);
        let origin = format!("{auth}Origin: https://example.invalid\r\n");
        if fetch(address, &gate.host, "").await?.0 != 401
            || fetch(address, "example.invalid", &auth).await?.0 != 403
            || fetch(address, &gate.host, &origin).await?.0 != 403
            || fetch(address, &gate.host, &auth).await? != (200, PAYLOAD.to_vec())
        {
            return Err("unexpected HTTP decision or embedded bytes".into());
        }
        Ok::<(), Box<dyn Error>>(())
    })
    .await;
    server.abort();
    let _ = server.await;
    checks??;
    println!("loopback no_auth=401 wrong_host=403 origin=403 authorized=200 embedded_bytes=match");
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ProbeResult<()> {
    run().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn embedded_bytes_and_access_decisions_over_tcp() -> ProbeResult<()> {
        run().await
    }
}
