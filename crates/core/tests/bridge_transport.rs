use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::{sleep, timeout},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tsukimi_core::bridge::{Bridge, BridgeLaunch, BridgeState};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

fn fixture_snapshot() -> Value {
    json!({"ready":true,"plugins":[{"name":"fixture-runtime","status":"loaded"}],"redis":"unknown","metrics":null,"accounts":[
        {"adapter":"qq:fixture","accountId":"same","state":"online","nickname":null,"avatarUrl":null,"onlineSince":null},
        {"adapter":"telegram:fixture","accountId":"same","state":"offline","nickname":null,"avatarUrl":null,"onlineSince":null}
    ]})
}

fn digest_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn proof(
    launch: &BridgeLaunch,
    challenge: &str,
    runtime: &str,
    capabilities: &[&str],
    server: bool,
) -> String {
    let secret = launch
        .token
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect::<Vec<_>>();
    let prefix = if server {
        "tsukimi-bridge-server-v1"
    } else {
        "tsukimi-bridge-v1"
    };
    let payload = format!(
        "{prefix}\n{challenge}\n{}\n{}\n{runtime}\n{}",
        launch.instance_id,
        launch.session_id,
        capabilities.join(",")
    );
    let mut signer = Hmac::<Sha256>::new_from_slice(&secret).unwrap();
    signer.update(payload.as_bytes());
    digest_hex(&signer.finalize().into_bytes())
}

async fn next_json(socket: &mut Socket) -> Value {
    timeout(Duration::from_secs(4), async {
        loop {
            match socket.next().await.unwrap().unwrap() {
                Message::Text(text) => return serde_json::from_str(&text).unwrap(),
                Message::Ping(_) | Message::Pong(_) => (),
                other => panic!("Expected JSON, received {other:?}"),
            }
        }
    })
    .await
    .unwrap()
}

async fn send_json(socket: &mut Socket, value: Value) {
    socket
        .send(Message::Text(value.to_string().into()))
        .await
        .unwrap();
}

async fn begin(launch: &BridgeLaunch, runtime: &str) -> (Socket, Value, String) {
    begin_with(
        launch,
        runtime,
        &["accounts.observe", "runtime.lifecycle", "runtime.snapshot"],
    )
    .await
}

async fn begin_with(
    launch: &BridgeLaunch,
    runtime: &str,
    capabilities: &[&str],
) -> (Socket, Value, String) {
    let (mut socket, _) = connect_async(&launch.url).await.unwrap();
    let challenge = next_json(&mut socket).await;
    assert_eq!(challenge["kind"], "challenge");
    let challenge = challenge["challenge"].as_str().unwrap();
    let hello = json!({"kind":"hello","protocolVersion":1,"instanceId":launch.instance_id,"sessionId":launch.session_id,"runtimeId":runtime,"challenge":challenge,"proof":proof(launch,challenge,runtime,capabilities,false),"capabilities":capabilities});
    let server_proof = proof(launch, challenge, runtime, capabilities, true);
    (socket, hello, server_proof)
}

async fn authenticated(launch: &BridgeLaunch, runtime: &str) -> (Socket, String) {
    let (mut socket, hello, server_proof) = begin(launch, runtime).await;
    let request = accept_hello(&mut socket, hello, server_proof).await;
    (socket, request)
}

async fn accept_hello(socket: &mut Socket, hello: Value, server_proof: String) -> String {
    send_json(socket, hello).await;
    let welcome = next_json(socket).await;
    assert_eq!(welcome["kind"], "welcome");
    assert_eq!(welcome["proof"], server_proof);
    assert_eq!(welcome["heartbeatMs"], 5_000);
    let request = next_json(socket).await;
    assert_eq!(request["method"], "snapshot.get");
    request["requestId"].as_str().unwrap().to_owned()
}

async fn respond(socket: &mut Socket, request_id: &str, seq: u64) {
    send_json(
        socket,
        json!({"kind":"response","requestId":request_id,"seq":seq,"snapshot":fixture_snapshot()}),
    )
    .await;
}

async fn wait_seq(bridge: &Bridge, instance: &str, seq: u64) {
    timeout(Duration::from_secs(3), async {
        loop {
            if bridge
                .status(instance)
                .is_some_and(|status| status.seq == Some(seq))
            {
                break;
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

async fn closed(socket: &mut Socket) {
    timeout(Duration::from_secs(4), async {
        loop {
            match socket.next().await {
                Some(Ok(Message::Ping(_))) | Some(Ok(Message::Pong(_))) => (),
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                other => panic!("Expected a closed socket, got {other:?}"),
            }
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn real_socket_authentication_snapshot_reconnect_and_revocation() {
    let bridge = Bridge::start().await.unwrap();
    let launch = bridge.reserve(&"a".repeat(32), &"b".repeat(32)).unwrap();
    let runtime = "c".repeat(32);
    let (mut socket, request) = authenticated(&launch, &runtime).await;
    respond(&mut socket, &request, 1).await;
    wait_seq(&bridge, &launch.instance_id, 1).await;
    let first = bridge.status(&launch.instance_id).unwrap();
    assert_eq!(first.state, BridgeState::Ready);
    assert!(first.fresh);
    assert_eq!(first.accounts_observed_since.len(), 2);
    assert!(first.snapshot.as_ref().unwrap().metrics.is_none());
    assert!(
        !serde_json::to_string(&first)
            .unwrap()
            .contains(&launch.token)
    );
    socket.close(None).await.unwrap();
    closed(&mut socket).await;
    sleep(Duration::from_millis(30)).await;
    let stale = bridge.status(&launch.instance_id).unwrap();
    assert!(!stale.fresh);
    assert_eq!(
        serde_json::to_value(&stale).unwrap()["snapshot"]["accounts"][0]["state"],
        "unknown"
    );
    assert_eq!(stale.snapshot.unwrap().ready, None);
    let (mut second, request) = authenticated(&launch, &runtime).await;
    respond(&mut second, &request, 2).await;
    wait_seq(&bridge, &launch.instance_id, 2).await;
    assert_eq!(
        bridge
            .status(&launch.instance_id)
            .unwrap()
            .accounts_observed_since[0]
            .observed_since,
        first.accounts_observed_since[0].observed_since
    );
    assert!(
        bridge
            .history(&launch.instance_id, 0)
            .iter()
            .any(|event| event.kind == "reconnected")
    );
    bridge.revoke(&launch.instance_id, &launch.session_id);
    closed(&mut second).await;
    let revoked = bridge.status(&launch.instance_id).unwrap();
    assert_eq!(revoked.state, BridgeState::Revoked);
    assert!(!revoked.fresh);
    assert_eq!(
        serde_json::to_value(revoked).unwrap()["snapshot"]["accounts"][0]["state"],
        "unknown"
    );
    bridge.shutdown().await;
}

#[tokio::test]
async fn credential_instance_session_protocol_and_unknown_fields_are_rejected() {
    let bridge = Bridge::start().await.unwrap();
    let launch = bridge.reserve(&"a".repeat(32), &"b".repeat(32)).unwrap();
    for mutation in [
        "proof",
        "instanceId",
        "sessionId",
        "protocolVersion",
        "extra",
    ] {
        let (mut socket, mut hello, _) = begin(&launch, &"c".repeat(32)).await;
        match mutation {
            "proof" => hello[mutation] = json!("0".repeat(64)),
            "instanceId" | "sessionId" => hello[mutation] = json!("d".repeat(32)),
            "protocolVersion" => hello[mutation] = json!(2),
            "extra" => hello[mutation] = json!("no_credentials_allowed"),
            _ => unreachable!(),
        }
        send_json(&mut socket, hello).await;
        closed(&mut socket).await;
    }
    assert_eq!(
        bridge.status(&launch.instance_id).unwrap().state,
        BridgeState::Incompatible
    );
    assert!(
        bridge
            .status(&launch.instance_id)
            .unwrap()
            .snapshot
            .is_none()
    );
    let (mut socket, request) = authenticated(&launch, &"c".repeat(32)).await;
    respond(&mut socket, &request, 1).await;
    wait_seq(&bridge, &launch.instance_id, 1).await;
    bridge.shutdown().await;
}

#[tokio::test]
async fn http_origin_host_query_and_slow_headers_are_rejected() {
    let bridge = Bridge::start().await.unwrap();
    let launch = bridge.reserve(&"a".repeat(32), &"b".repeat(32)).unwrap();
    for header in [
        "Origin",
        "Host",
        "Authorization",
        "Cookie",
        "X-Forwarded-Host",
    ] {
        let mut request = launch.url.as_str().into_client_request().unwrap();
        request.headers_mut().insert(
            axum::http::HeaderName::from_bytes(header.as_bytes()).unwrap(),
            "untrusted.invalid".parse().unwrap(),
        );
        assert!(connect_async(request).await.is_err(), "accepted {header}");
    }
    assert!(
        connect_async(format!("{}?token=forbidden", launch.url))
            .await
            .is_err()
    );
    let address = launch
        .url
        .strip_prefix("ws://")
        .unwrap()
        .strip_suffix("/bridge")
        .unwrap();
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream
        .write_all(b"GET /bridge HTTP/1.1\r\nHost: ")
        .await
        .unwrap();
    let mut buffer = [0_u8; 32];
    let result = timeout(Duration::from_secs(5), stream.read(&mut buffer))
        .await
        .unwrap();
    assert!(result.is_err() || matches!(result, Ok(0)));
    bridge.shutdown().await;
}

#[tokio::test]
async fn replay_gap_and_correlated_response_enforce_snapshot_reconciliation() {
    let bridge = Bridge::start().await.unwrap();
    let launch = bridge.reserve(&"a".repeat(32), &"b".repeat(32)).unwrap();
    let (mut socket, request) = authenticated(&launch, &"c".repeat(32)).await;
    respond(&mut socket, &request, 1).await;
    wait_seq(&bridge, &launch.instance_id, 1).await;
    send_json(
        &mut socket,
        json!({"kind":"snapshot","seq":5,"snapshot":fixture_snapshot()}),
    )
    .await;
    let resync = next_json(&mut socket).await;
    assert_eq!(resync["method"], "snapshot.get");
    assert!(!bridge.status(&launch.instance_id).unwrap().fresh);
    respond(&mut socket, resync["requestId"].as_str().unwrap(), 6).await;
    wait_seq(&bridge, &launch.instance_id, 6).await;
    send_json(
        &mut socket,
        json!({"kind":"event","seq":7,"event":"restart_intent","source":"framework"}),
    )
    .await;
    wait_seq(&bridge, &launch.instance_id, 7).await;
    send_json(
        &mut socket,
        json!({"kind":"event","seq":7,"event":"restart_intent","source":"framework"}),
    )
    .await;
    closed(&mut socket).await;
    assert_eq!(
        bridge
            .history(&launch.instance_id, 0)
            .iter()
            .filter(|event| event.kind == "restart_intent")
            .count(),
        1
    );
    let (mut socket, _) = authenticated(&launch, &"d".repeat(32)).await;
    respond(&mut socket, &"0".repeat(32), 1).await;
    closed(&mut socket).await;
    assert!(
        bridge
            .history(&launch.instance_id, 0)
            .iter()
            .any(|event| event.kind == "runtime_replaced")
    );
    bridge.shutdown().await;
}

#[tokio::test]
async fn independent_instances_oversized_frame_unknown_rpc_and_stale_generation() {
    let bridge = Bridge::start().await.unwrap();
    let first = bridge.reserve(&"a".repeat(32), &"b".repeat(32)).unwrap();
    let second = bridge.reserve(&"d".repeat(32), &"e".repeat(32)).unwrap();
    let (mut healthy, request) = authenticated(&second, &"f".repeat(32)).await;
    respond(&mut healthy, &request, 1).await;
    wait_seq(&bridge, &second.instance_id, 1).await;
    let (mut broken, _) = authenticated(&first, &"c".repeat(32)).await;
    let _ = broken.send(Message::Text("x".repeat(65_537).into())).await;
    closed(&mut broken).await;
    assert!(bridge.status(&second.instance_id).unwrap().fresh);
    let (mut broken, _) = authenticated(&first, &"c".repeat(32)).await;
    send_json(&mut broken, json!({"kind":"request","requestId":"unexpected","method":"shell.exec","command":"forbidden"})).await;
    closed(&mut broken).await;
    let replacement = bridge.reserve(&first.instance_id, &"1".repeat(32)).unwrap();
    let (mut old_socket, hello, _) = begin(&first, &"c".repeat(32)).await;
    send_json(&mut old_socket, hello).await;
    closed(&mut old_socket).await;
    drop(first);
    let (mut current, request) = authenticated(&replacement, &"2".repeat(32)).await;
    respond(&mut current, &request, 1).await;
    wait_seq(&bridge, &replacement.instance_id, 1).await;
    assert!(bridge.status(&replacement.instance_id).unwrap().fresh);
    assert!(bridge.status(&second.instance_id).unwrap().fresh);
    bridge.shutdown().await;
    closed(&mut healthy).await;
}

#[tokio::test]
async fn frames_are_rate_limited_and_credentials_cannot_enter_account_dto() {
    let bridge = Bridge::start().await.unwrap();
    let launch = bridge.reserve(&"a".repeat(32), &"b".repeat(32)).unwrap();
    let (mut socket, request) = authenticated(&launch, &"c".repeat(32)).await;
    let mut snapshot = fixture_snapshot();
    snapshot["accounts"][0]["token"] = json!("forbidden_fixture_value");
    send_json(
        &mut socket,
        json!({"kind":"response","requestId":request,"seq":1,"snapshot":snapshot}),
    )
    .await;
    closed(&mut socket).await;
    assert!(
        bridge
            .status(&launch.instance_id)
            .unwrap()
            .snapshot
            .is_none()
    );
    let (mut socket, request) = authenticated(&launch, &"c".repeat(32)).await;
    respond(&mut socket, &request, 1).await;
    wait_seq(&bridge, &launch.instance_id, 1).await;
    for _ in 0..40 {
        let _ = socket.send(Message::Pong(Vec::new().into())).await;
    }
    closed(&mut socket).await;
    sleep(Duration::from_millis(30)).await;
    assert_eq!(
        bridge
            .status(&launch.instance_id)
            .unwrap()
            .reason
            .as_deref(),
        Some("rate_limited")
    );
    bridge.shutdown().await;
}

#[tokio::test]
async fn missing_initial_snapshot_and_authentication_expire() {
    let bridge = Bridge::start().await.unwrap();
    let launch = bridge.reserve(&"a".repeat(32), &"b".repeat(32)).unwrap();
    let (mut anonymous, _, _) = begin(&launch, &"c".repeat(32)).await;
    closed(&mut anonymous).await;
    let (mut socket, _) = authenticated(&launch, &"c".repeat(32)).await;
    timeout(Duration::from_secs(7), async {
        loop {
            match socket.next().await {
                Some(Ok(Message::Ping(_))) => (),
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                other => panic!("Unexpected response {other:?}"),
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(
        bridge
            .status(&launch.instance_id)
            .unwrap()
            .reason
            .as_deref(),
        Some("snapshot_timeout")
    );
    bridge.shutdown().await;
}

#[tokio::test]
async fn captured_hello_cannot_authenticate_a_new_socket_and_resync_cannot_regress() {
    let bridge = Bridge::start().await.unwrap();
    let launch = bridge.reserve(&"a".repeat(32), &"b".repeat(32)).unwrap();
    let runtime = "c".repeat(32);
    let (mut first, hello, _) = begin(&launch, &runtime).await;
    first.close(None).await.unwrap();
    let (mut next, new_hello, _) = begin(&launch, &runtime).await;
    assert_ne!(hello["challenge"], new_hello["challenge"]);
    send_json(&mut next, hello).await;
    closed(&mut next).await;
    let (mut socket, request) = authenticated(&launch, &runtime).await;
    respond(&mut socket, &request, 1).await;
    wait_seq(&bridge, &launch.instance_id, 1).await;
    send_json(
        &mut socket,
        json!({"kind":"snapshot","seq":10,"snapshot":fixture_snapshot()}),
    )
    .await;
    let request = next_json(&mut socket).await;
    respond(&mut socket, request["requestId"].as_str().unwrap(), 2).await;
    closed(&mut socket).await;
    let status = bridge.status(&launch.instance_id).unwrap();
    assert_eq!(status.seq, Some(1));
    assert_eq!(status.reason.as_deref(), Some("sequence_regressed"));
    assert!(!status.fresh);
    bridge.shutdown().await;
}

#[tokio::test]
async fn steady_snapshots_do_not_amplify_history_and_account_change_is_observed() {
    let bridge = Bridge::start().await.unwrap();
    let launch = bridge.reserve(&"a".repeat(32), &"b".repeat(32)).unwrap();
    let (mut socket, request) = authenticated(&launch, &"c".repeat(32)).await;
    respond(&mut socket, &request, 1).await;
    wait_seq(&bridge, &launch.instance_id, 1).await;
    let initial = bridge.status(&launch.instance_id).unwrap();
    let initial_revision = initial.revision;
    send_json(
        &mut socket,
        json!({"kind":"snapshot","seq":2,"snapshot":fixture_snapshot()}),
    )
    .await;
    wait_seq(&bridge, &launch.instance_id, 2).await;
    assert_eq!(
        initial_revision,
        bridge.status(&launch.instance_id).unwrap().revision
    );
    let mut snapshot = fixture_snapshot();
    snapshot["accounts"][0]["state"] = "connecting".into();
    send_json(
        &mut socket,
        json!({"kind":"snapshot","seq":3,"snapshot":snapshot}),
    )
    .await;
    wait_seq(&bridge, &launch.instance_id, 3).await;
    let events = bridge.history(&launch.instance_id, initial_revision);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, "accounts_changed");
    assert_eq!(events[0].seq, Some(3));
    assert_eq!(
        bridge
            .status(&launch.instance_id)
            .unwrap()
            .accounts_observed_since[0]
            .observed_since,
        initial.accounts_observed_since[0].observed_since
    );
    bridge.shutdown().await;
}

#[tokio::test]
async fn reservation_limits_recover_after_the_revoked_history_window() {
    let bridge = Bridge::start().await.unwrap();
    let session = "b".repeat(32);
    let active: Vec<_> = (0..24)
        .map(|index| bridge.reserve(&format!("{index:032x}"), &session).unwrap())
        .collect();
    assert!(bridge.reserve(&format!("{:032x}", 24), &session).is_err());
    drop(active);
    for index in 24..128 {
        let launch = bridge.reserve(&format!("{index:032x}"), &session).unwrap();
        drop(launch);
    }
    let next_id = format!("{:032x}", 128);
    assert!(bridge.reserve(&next_id, &session).is_err());
    assert_eq!(
        bridge.status(&"0".repeat(32)).unwrap().state,
        BridgeState::Revoked
    );
    sleep(Duration::from_millis(5_050)).await;
    let next = bridge.reserve(&next_id, &session).unwrap();
    assert!(bridge.status(&"0".repeat(32)).is_none());
    assert_eq!(
        bridge.status(&next.instance_id).unwrap().state,
        BridgeState::Connecting
    );
    bridge.shutdown().await;
}

#[tokio::test]
async fn pongs_do_not_keep_old_account_snapshots_fresh() {
    let bridge = Bridge::start().await.unwrap();
    let launch = bridge.reserve(&"a".repeat(32), &"b".repeat(32)).unwrap();
    let (mut socket, request) = authenticated(&launch, &"c".repeat(32)).await;
    respond(&mut socket, &request, 1).await;
    wait_seq(&bridge, &launch.instance_id, 1).await;
    let resync = timeout(Duration::from_secs(12), async {
        loop {
            match socket.next().await.unwrap().unwrap() {
                Message::Ping(body) => socket.send(Message::Pong(body)).await.unwrap(),
                Message::Text(text) => break serde_json::from_str::<Value>(&text).unwrap(),
                other => panic!("Unexpected heartbeat response {other:?}"),
            }
        }
    })
    .await
    .unwrap();
    let stale = bridge.status(&launch.instance_id).unwrap();
    assert_eq!(stale.state, BridgeState::Stale);
    assert!(!stale.fresh);
    assert_eq!(stale.reason.as_deref(), Some("snapshot_stale"));
    assert_eq!(
        serde_json::to_value(stale).unwrap()["snapshot"]["accounts"][0]["state"],
        "unknown"
    );
    respond(&mut socket, resync["requestId"].as_str().unwrap(), 2).await;
    wait_seq(&bridge, &launch.instance_id, 2).await;
    assert!(bridge.status(&launch.instance_id).unwrap().fresh);
    bridge.shutdown().await;
    closed(&mut socket).await;
    let address = launch
        .url
        .strip_prefix("ws://")
        .unwrap()
        .strip_suffix("/bridge")
        .unwrap();
    assert!(TcpStream::connect(address).await.is_err());
    assert!(
        bridge
            .reserve(&launch.instance_id, &launch.session_id)
            .is_err()
    );
}

#[tokio::test]
async fn login_challenge_fixture_is_recipient_scoped_ephemeral_and_revoked_on_disconnect() {
    let bridge = Bridge::start().await.unwrap();
    let launch = bridge.reserve(&"a".repeat(32), &"b".repeat(32)).unwrap();
    let runtime = "c".repeat(32);
    let capabilities = ["accounts.challenge", "accounts.observe", "runtime.snapshot"];
    let (mut socket, hello, server_proof) = begin_with(&launch, &runtime, &capabilities).await;
    let request = accept_hello(&mut socket, hello, server_proof).await;
    respond(&mut socket, &request, 1).await;
    wait_seq(&bridge, &launch.instance_id, 1).await;
    let challenge = |seq: u64, account: &str, expires: u32| json!({"kind":"loginChallenge","seq":seq,"challengeKind":"qr_code","adapter":"qq:icqq","accountId":account,"expiresInMs":expires});
    send_json(&mut socket, challenge(2, "12345", 60_000)).await;
    wait_seq(&bridge, &launch.instance_id, 2).await;
    let scope = Duration::from_secs(5);
    assert!(
        bridge
            .grant_login_challenge(
                &launch.instance_id,
                &"0".repeat(32),
                "qq:icqq",
                "12345",
                scope
            )
            .is_err()
    );
    let recipient = bridge
        .grant_login_challenge(
            &launch.instance_id,
            &launch.session_id,
            "qq:icqq",
            "12345",
            scope,
        )
        .unwrap();
    assert!(recipient.read().is_none());
    assert!(
        bridge
            .grant_login_challenge(
                &launch.instance_id,
                &launch.session_id,
                "qq:icqq",
                "12345",
                scope
            )
            .is_err()
    );
    send_json(&mut socket, challenge(3, "12346", 60_000)).await;
    wait_seq(&bridge, &launch.instance_id, 3).await;
    assert!(recipient.read().is_none());
    let history_rev = bridge.status(&launch.instance_id).unwrap().revision;
    send_json(&mut socket, challenge(4, "12345", 300)).await;
    wait_seq(&bridge, &launch.instance_id, 4).await;
    let received = serde_json::to_value(recipient.read().unwrap()).unwrap();
    assert_eq!(received["kind"], "qr_code");
    assert_eq!(received["adapter"], "qq:icqq");
    assert_eq!(received["accountId"], "12345");
    assert!(received["expiresAt"].as_i64().unwrap() > 0);
    assert_eq!(received.as_object().unwrap().len(), 4);
    assert!(bridge.history(&launch.instance_id, history_rev).is_empty());
    assert!(
        !serde_json::to_string(&bridge.status(&launch.instance_id).unwrap())
            .unwrap()
            .contains("12345")
    );
    sleep(Duration::from_millis(350)).await;
    assert!(recipient.read().is_none());
    send_json(&mut socket, challenge(5, "12345", 60_000)).await;
    wait_seq(&bridge, &launch.instance_id, 5).await;
    assert!(recipient.read().is_some());
    socket.close(None).await.unwrap();
    closed(&mut socket).await;
    assert!(recipient.read().is_none());
    let (mut socket, hello, server_proof) = begin_with(&launch, &runtime, &capabilities).await;
    let request = accept_hello(&mut socket, hello, server_proof).await;
    respond(&mut socket, &request, 6).await;
    wait_seq(&bridge, &launch.instance_id, 6).await;
    let second = bridge
        .grant_login_challenge(
            &launch.instance_id,
            &launch.session_id,
            "qq:icqq",
            "12345",
            scope,
        )
        .unwrap();
    drop(recipient);
    let mut challenge_with_payload = challenge(7, "12345", 60_000);
    challenge_with_payload["verificationUrl"] = json!("not_permitted_in_production_wire");
    send_json(&mut socket, challenge_with_payload).await;
    closed(&mut socket).await;
    assert!(second.read().is_none());
    bridge.shutdown().await;
}
