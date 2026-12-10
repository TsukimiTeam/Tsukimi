use std::io::{BufRead, Write};

use super::*;

#[test]
fn accepts_only_canonical_reviewed_https_origins() {
    for origin in [
        "https://localhost",
        "https://127.0.0.1:49152/",
        "https://[::1]:49152",
    ] {
        assert!(exact_origin(origin).is_ok());
    }
    for origin in [
        "http://127.0.0.1",
        "https://user@127.0.0.1",
        "https://127.0.0.1:0",
        "https://127.0.0.1:443",
        "https://127.1",
        "https://localhost.",
        "https://localhost/scope",
        "https://localhost/..",
        "https://localhost//",
        "https://localhost?mode=1",
        "https://localhost#fragment",
        "https://localhost\\other",
        "https://localhost\n",
        "https://%6cocalhost",
    ] {
        assert!(
            exact_origin(origin).is_err(),
            "accepted a noncanonical origin: {origin:?}"
        );
    }
    let mut configs = RemoteHostConfigs::default();
    configs
        .add("--remote-host", "alpha=https://localhost")
        .unwrap();
    configs
        .add("--remote-host", "beta=https://localhost/")
        .unwrap();
    assert!(configs.build().is_err());
    assert!(
        serde_json::from_value::<RemoteAction>(
            json!({"operation":"list","origin":"https://localhost"})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<RemoteAction>(json!({"operation":"register","host":"alpha"}))
            .is_err()
    );
}

#[test]
fn accepts_only_secure_host_specific_session_cookie() {
    let identity = "1".repeat(32);
    let token = "a".repeat(64);
    let pair = format!("__Host-tsukimi_{identity}={token}");
    let mut reply = Reply {
        status: StatusCode::OK,
        identity,
        cookie: None,
        body: Vec::new(),
    };
    for attributes in [
        "HttpOnly; SameSite=Strict; Path=/",
        "Secure; SameSite=Strict; Path=/",
        "Secure; HttpOnly; SameSite=Lax; Path=/",
        "Secure; HttpOnly; SameSite=Strict; Path=/api/v1",
        "Secure; HttpOnly; SameSite=Strict; Path=/; Domain=localhost",
        "Secure; HttpOnly; SameSite=Strict; Path=/; Path=/api/v1",
    ] {
        reply.cookie = Some(HeaderValue::from_str(&format!("{pair}; {attributes}")).unwrap());
        assert!(session_cookie(&reply).is_err());
    }
    let attributes = "HttpOnly; SameSite=Strict; Secure; Path=/; Max-Age=3600";
    let wrong_pair = format!("__Host-tsukimi_{}={token}", "2".repeat(32));
    reply.cookie = Some(HeaderValue::from_str(&format!("{wrong_pair}; {attributes}")).unwrap());
    assert!(session_cookie(&reply).is_err());
    reply.cookie = Some(HeaderValue::from_str(&format!("{pair}; {attributes}")).unwrap());
    let selected = session_cookie(&reply).unwrap();
    assert!(selected.is_sensitive());
    assert!(selected.to_str().is_ok_and(|value| value == pair));
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NativeSuite {
    alpha: NativeHost,
    beta: NativeHost,
    ca: String,
    redirect_origin: String,
    wrong_name_origin: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NativeHost {
    origin: String,
    host_id: String,
    instance_id: String,
    secret: String,
}

impl NativeHost {
    fn login(&self, host: &str, read_only: bool) -> RemoteAction {
        RemoteAction::Login {
            host: host.into(),
            credentials: Login {
                username: None,
                password: self.secret.clone(),
                read_only: Some(read_only),
            },
        }
    }

    fn poll(&self, host: &str, after: u64) -> RemoteAction {
        RemoteAction::Events {
            host: host.into(),
            host_id: self.host_id.clone(),
            after,
            limit: 50,
        }
    }
}

fn checkpoint(input: &mut impl BufRead, name: &str) {
    println!("desktop-remote-checkpoint:{name}");
    io::stdout().flush().unwrap();
    let mut resume = String::new();
    input.read_line(&mut resume).unwrap();
    assert_eq!(resume.trim(), "continue");
}

#[test]
#[ignore = "requires TLS fixtures and two private production owners from tests/phase07/desktop_remote_native.py"]
fn native_remote_production_owners() {
    let mut input = io::stdin().lock();
    let mut line = String::new();
    input.read_line(&mut line).unwrap();
    let suite: NativeSuite =
        serde_json::from_str(&line).expect("invalid isolated desktop TLS fixture");
    drop(line);
    tauri::async_runtime::block_on(async {
        let mut untrusted = RemoteHostConfigs::default();
        untrusted
            .add("--remote-host", &format!("alpha={}", suite.alpha.origin))
            .unwrap();
        let untrusted = untrusted.build().unwrap();
        let rejected = untrusted
            .dispatch(RemoteAction::Probe {
                host: "alpha".into(),
            })
            .await
            .unwrap_err();
        assert_eq!(rejected.code, "REMOTE_CONNECTION_FAILED");
        let mut configs = RemoteHostConfigs::default();
        for (name, origin) in [
            ("alpha", &suite.alpha.origin),
            ("beta", &suite.beta.origin),
            ("redirect", &suite.redirect_origin),
            ("wrong-name", &suite.wrong_name_origin),
        ] {
            configs
                .add("--remote-host", &format!("{name}={origin}"))
                .unwrap();
            configs
                .add("--remote-host-ca", &format!("{name}={}", suite.ca))
                .unwrap();
        }
        configs
            .add(
                "--remote-host-id",
                &format!("alpha={}", suite.alpha.host_id),
            )
            .unwrap();
        let remote = configs.build().unwrap();
        for (host, code) in [
            ("redirect", "REMOTE_REDIRECT_DENIED"),
            ("wrong-name", "REMOTE_CONNECTION_FAILED"),
        ] {
            let rejected = remote
                .dispatch(RemoteAction::Probe { host: host.into() })
                .await
                .unwrap_err();
            assert_eq!(rejected.code, code);
        }
        for (host, fixture, read_only, role) in [
            ("alpha", &suite.alpha, false, "admin"),
            ("beta", &suite.beta, true, "viewer"),
        ] {
            let probe = remote
                .dispatch(RemoteAction::Probe { host: host.into() })
                .await
                .unwrap();
            assert_eq!(
                probe,
                json!({"observedHostId":fixture.host_id,"authenticated":false})
            );
            let info = remote
                .dispatch(fixture.login(host, read_only))
                .await
                .unwrap();
            assert_eq!(info["role"], role);
            assert_eq!(info["hostId"], fixture.host_id);
            assert_eq!(info["protocolVersion"], 1);
            assert!(info.get("csrfToken").is_none());
        }
        let alpha = remote
            .dispatch(RemoteAction::Snapshot {
                host: "alpha".into(),
            })
            .await
            .unwrap();
        let beta = remote
            .dispatch(RemoteAction::Snapshot {
                host: "beta".into(),
            })
            .await
            .unwrap();
        for (projection, fixture) in [(&alpha, &suite.alpha), (&beta, &suite.beta)] {
            let instances = projection["items"].as_array().unwrap();
            assert_eq!(instances.len(), 1);
            assert_eq!(instances[0]["name"], "同名实例");
            assert_eq!(instances[0]["id"], fixture.instance_id);
            assert_eq!(instances[0].as_object().unwrap().len(), 8);
        }
        let alpha_after = alpha["cursor"].as_u64().unwrap();
        let beta_after = beta["cursor"].as_u64().unwrap();
        assert_ne!(suite.alpha.host_id, suite.beta.host_id);
        let wrong_cursor = remote
            .dispatch(suite.alpha.poll("beta", alpha_after))
            .await
            .unwrap_err();
        assert_eq!(wrong_cursor.code, "REMOTE_CURSOR_HOST_MISMATCH");
        let listing = remote.dispatch(RemoteAction::List {}).await.unwrap();
        assert!(
            listing["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|entry| entry.as_object().unwrap().len() == 5)
        );
        println!(
            "desktop-remote:trusted CA only, wrong SAN and redirect denied, isolated admin/viewer and same-name projections"
        );
        checkpoint(&mut input, "append-alpha-event");
        let alpha_events = remote
            .dispatch(suite.alpha.poll("alpha", alpha_after))
            .await
            .unwrap();
        let items = alpha_events["items"].as_array().unwrap();
        assert!(
            items
                .iter()
                .any(|event| event["type"] == "instance.registered")
        );
        assert!(
            items
                .iter()
                .all(|event| event["hostId"] == suite.alpha.host_id && event["data"] == json!({}))
        );
        let alpha_latest = alpha_events["cursor"].as_u64().unwrap();
        let beta_events = remote
            .dispatch(suite.beta.poll("beta", beta_after))
            .await
            .unwrap();
        assert_eq!(beta_events["items"], json!([]));
        println!("desktop-remote:only alpha advanced; cross-host cursor rejected before network");

        checkpoint(&mut input, "stop-alpha");
        let offline = remote
            .dispatch(suite.alpha.poll("alpha", alpha_latest))
            .await
            .unwrap_err();
        assert_eq!(offline.code, "REMOTE_CONNECTION_FAILED");
        assert_eq!(
            remote.dispatch(RemoteAction::List {}).await.unwrap()["items"][0]["status"],
            "offline"
        );
        remote
            .dispatch(suite.beta.poll("beta", beta_after))
            .await
            .unwrap();

        checkpoint(&mut input, "restart-alpha");
        let lost_session = remote
            .dispatch(suite.alpha.poll("alpha", alpha_latest))
            .await
            .unwrap_err();
        assert_eq!(lost_session.code, "REMOTE_AUTHENTICATION_REQUIRED");
        let reconnected = remote
            .dispatch(suite.alpha.login("alpha", false))
            .await
            .unwrap();
        assert_eq!(reconnected["hostId"], suite.alpha.host_id);
        let fresh = remote
            .dispatch(RemoteAction::Snapshot {
                host: "alpha".into(),
            })
            .await
            .unwrap();
        assert_eq!(fresh["items"].as_array().unwrap().len(), 2);
        println!(
            "desktop-remote:alpha outage detected; beta stayed connected; restart retained identity and required fresh authentication/snapshot"
        );

        checkpoint(&mut input, "replace-alpha");
        let changed = remote
            .dispatch(RemoteAction::Host {
                host: "alpha".into(),
            })
            .await
            .unwrap_err();
        assert_eq!(changed.code, "REMOTE_HOST_MISMATCH");
        let wrong_target = remote
            .dispatch(suite.alpha.login("alpha", false))
            .await
            .unwrap_err();
        assert_eq!(wrong_target.code, "REMOTE_HOST_MISMATCH");
        let logout = remote
            .dispatch(RemoteAction::Logout {
                host: "beta".into(),
            })
            .await
            .unwrap();
        assert_eq!(logout, json!({"ok":true}));
        let no_session = remote
            .dispatch(RemoteAction::Snapshot {
                host: "beta".into(),
            })
            .await
            .unwrap_err();
        assert_eq!(no_session.code, "REMOTE_AUTHENTICATION_REQUIRED");
        println!(
            "desktop-remote:replacement identity denied before login; beta logout acknowledged"
        );
    });
}
