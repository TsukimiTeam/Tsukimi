use super::*;
use tsukimi_framework::ProjectRoot;

const PROTECTION: &str = "/api/v1/plugins/market/protection";
const SCRIPT: &[u8] = b"export const fixture = 1;\n";

fn security_release(sequence: i64, withdrawn: bool) -> Registry {
    let mut value = serde_json::to_value(fixture(sequence)).unwrap();
    let at = value["generatedAt"].as_i64().unwrap();
    value["schemaVersion"] = json!(2);
    value["records"] = json!([]);
    value["plugins"][0]["javascript"] = json!(true);
    value["plugins"][0]["url"] = json!("https://github.com/fixture/plugin/blob/main/fixture.js");
    value["advisories"] = json!([{"id":"isolated-advisory","plugin":"fixture","at":at-100,"by":"isolated signer","reason":"Inert fixture for quarantine verification","evidence":"Isolated test suite","scope":{"sha256":crate::hex(&Sha256::digest(SCRIPT))}}]);
    value["withdrawals"] = if withdrawn {
        json!([{"id":"withdraw-fixture","advisory":"isolated-advisory","at":at,"by":"isolated signer","reason":"Test completed"}])
    } else {
        json!([])
    };
    Registry::decode(&serde_json::to_vec(&value).unwrap()).unwrap()
}

async fn status(engine: &Engine) -> Value {
    engine
        .call("GET", PROTECTION, "", Value::Null, "local", None)
        .await
        .unwrap()
}

async fn set_automatic(engine: &Engine, automatic: bool) {
    engine
        .call(
            "PUT",
            PROTECTION,
            "",
            json!({"automatic":automatic}),
            "local",
            Some(&identifier()),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn only_local_can_set_relay_and_protection_and_old_network_clients_preserve_it() {
    let temp = tempfile::tempdir().unwrap();
    let engine = Engine::open(temp.path()).await.unwrap();
    assert_eq!(status(&engine).await["automatic"], true);
    assert_eq!(
        engine
            .call("GET", PROTECTION, "", Value::Null, "viewer", None)
            .await
            .unwrap_err()
            .status,
        403
    );
    assert_eq!(
        engine
            .call(
                "PUT",
                PROTECTION,
                "",
                json!({"automatic":false}),
                "admin",
                Some("denied-protection")
            )
            .await
            .unwrap_err()
            .status,
        403
    );
    let route = "/api/v1/network/settings";
    let mut network = engine
        .call("GET", route, "", Value::Null, "local", None)
        .await
        .unwrap();
    assert!(network["manager"]["githubInstallRelay"].is_null());
    let relay = json!({"prefix":"http://127.0.0.1:7193/github/"});
    network["manager"]["githubInstallRelay"] = relay.clone();
    assert_eq!(
        engine
            .call(
                "PUT",
                route,
                "",
                network.clone(),
                "admin",
                Some("denied-relay")
            )
            .await
            .unwrap_err()
            .status,
        403
    );
    engine
        .call(
            "PUT",
            route,
            "",
            network.clone(),
            "local",
            Some("set-relay"),
        )
        .await
        .unwrap();
    let old = engine
        .call("GET", route, "", Value::Null, "admin", None)
        .await
        .unwrap();
    assert!(old["manager"].get("githubInstallRelay").is_none());
    engine
        .call("PUT", route, "", old, "admin", Some("old-client"))
        .await
        .unwrap();
    assert_eq!(
        engine
            .call("GET", route, "", Value::Null, "local", None)
            .await
            .unwrap()["manager"]["githubInstallRelay"],
        relay
    );
    network["manager"]["githubInstallRelay"] = Value::Null;
    engine
        .call("PUT", route, "", network, "local", Some("clear-relay"))
        .await
        .unwrap();
    set_automatic(&engine, false).await;
    engine.shutdown().await.unwrap();
    drop(engine);
    let reopened = Engine::open(temp.path()).await.unwrap();
    assert_eq!(status(&reopened).await["automatic"], false);
    assert!(
        reopened
            .call("GET", route, "", Value::Null, "local", None)
            .await
            .unwrap()["manager"]["githubInstallRelay"]
            .is_null()
    );
    reopened.shutdown().await.unwrap();
}

#[cfg(windows)]
#[tokio::test]
async fn imported_trss_warns_and_keeps_mixed_files_after_restart_without_a_registry() {
    let temp = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let example = project.path().join("plugins/example");
    std::fs::create_dir_all(&example).unwrap();
    std::fs::write(example.join("affected.js"), SCRIPT).unwrap();
    std::fs::write(example.join("keep.js"), "export const keep = true;").unwrap();
    let engine = Engine::open(temp.path()).await.unwrap();
    let signing = SigningKey::from_bytes(&[52; 32]);
    configure(&engine, &signing).await;
    let security = security_release(2, false);
    let mut legacy = security.clone();
    legacy.sequence = 1;
    legacy.schema_version = 1;
    legacy.advisories = None;
    legacy.withdrawals = None;
    accept(&engine, &legacy, &signing).await.unwrap();
    accept(&engine, &security, &signing).await.unwrap();
    let mut erased = security.clone();
    erased.sequence += 1;
    erased.advisories = Some(Vec::new());
    assert!(accept(&engine, &erased, &signing).await.is_err());
    let instance = identifier();
    let project_root = ProjectRoot::open(project.path()).unwrap();
    sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES(?,'Imported TRSS','trss',?,'{}','stopped','stopped','unavailable',0)")
        .bind(&instance).bind(project.path().to_str().unwrap()).execute(engine.pool()).await.unwrap();
    sqlx::query("INSERT INTO instance_details(instance_id,canonical_key,inspection,configuration,managed,updated_at) VALUES(?,?,'{}','{}',0,0)")
        .bind(&instance).bind(project_root.identity()).execute(engine.pool()).await.unwrap();
    let work = Work {
        id: identifier(),
        kind: "instance.protection".into(),
        actor: "local".into(),
        spec: json!({"instanceId":instance}),
    };
    let cancel = CancellationToken::new();
    engine.run_protection_task(&work, &cancel).await.unwrap();
    assert_eq!(status(&engine).await["items"][0]["state"], "manual_review");
    let coord = coordinate(&security.plugins[0].url, true).unwrap();
    let target = json!({"sha256":crate::hex(&Sha256::digest(SCRIPT))});
    assert_eq!(
        engine
            .guard_resolved(None, &coord, &target, &cancel)
            .await
            .unwrap_err()
            .code,
        "PLUGIN_MALICIOUS_BLOCKED"
    );
    engine.shutdown().await.unwrap();
    drop(engine);
    let reopened = Engine::open(temp.path()).await.unwrap();
    assert_eq!(
        reopened
            .guard_launch(&instance, &work, &cancel)
            .await
            .unwrap_err()
            .code,
        "PLUGIN_START_BLOCKED"
    );
    assert_eq!(std::fs::read(example.join("affected.js")).unwrap(), SCRIPT);
    assert_eq!(
        std::fs::read_to_string(example.join("keep.js")).unwrap(),
        "export const keep = true;"
    );
    assert!(!project.path().join(".tsukimi-plugins/quarantine").exists());
    reopened.shutdown().await.unwrap();
}

#[cfg(windows)]
#[tokio::test]
async fn an_edited_managed_script_keeps_its_reviewed_origin_and_needs_manual_review() {
    let temp = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let engine = Engine::open(temp.path()).await.unwrap();
    let signing = SigningKey::from_bytes(&[53; 32]);
    configure(&engine, &signing).await;
    let mut release = security_release(2, false);
    release.advisories.as_mut().unwrap()[0].scope = tsukimi_market::AdvisoryScope::Repository {
        repository_id: "15".into(),
        owner_id: "25".into(),
    };
    let coord = coordinate(&release.plugins[0].url, true).unwrap();
    let market_id = stable_id(&coord.identity());
    let relative = format!("plugins/tsukimi-js-{}/fixture.js", &market_id[..12]);
    let path = project.path().join(&relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let edited = b"export const edited = true;\n";
    std::fs::write(&path, edited).unwrap();
    let root = ProjectRoot::open(project.path()).unwrap();
    let instance = identifier();
    sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES(?,'Edited fixture','miao',?,'{}','stopped','stopped','unavailable',0)")
        .bind(&instance).bind(root.path().to_str().unwrap()).execute(engine.pool()).await.unwrap();
    sqlx::query("INSERT INTO instance_details(instance_id,canonical_key,inspection,configuration,managed,updated_at) VALUES(?,?,'{}','{}',1,0)")
        .bind(&instance).bind(root.identity()).execute(engine.pool()).await.unwrap();
    let registration = json!({"pluginId": market_id, "filename": "fixture.js", "url":coord.file_url(Some(PIN)), "commit": PIN, "sha256": crate::hex(&Sha256::digest(SCRIPT))});
    sqlx::query("INSERT INTO market_installations(instance_id,id,coordinate,script,receipt,installed) VALUES(?,?,?,?,'{}',1)")
        .bind(&instance).bind(&market_id).bind(serde_json::to_string(&coord).unwrap()).bind(registration.to_string())
        .execute(engine.pool()).await.unwrap();
    sqlx::query("INSERT INTO plugin_security_identity VALUES(?,?,?,?)")
        .bind(&coord.repository)
        .bind(PIN)
        .bind("15")
        .bind("25")
        .execute(engine.pool())
        .await
        .unwrap();
    accept(&engine, &release, &signing).await.unwrap();
    let work = Work {
        id: identifier(),
        kind: "instance.protection".into(),
        actor: "local".into(),
        spec: json!({"instanceId":instance}),
    };
    assert_eq!(
        engine
            .guard_launch(&instance, &work, &CancellationToken::new())
            .await
            .unwrap_err()
            .code,
        "PLUGIN_START_BLOCKED"
    );
    let page = status(&engine).await;
    assert_eq!(page["items"][0]["state"], "manual_review");
    assert_eq!(page["items"][0]["path"], relative);
    assert_eq!(std::fs::read(&path).unwrap(), edited);
    let renamed = coordinate("https://github.com/fixture/renamed", false).unwrap();
    let fork = coordinate("https://github.com/another-owner/fork", false).unwrap();
    for (target, repo_id, owner_id) in [(&renamed, "15", "25"), (&fork, "99", "42")] {
        sqlx::query("INSERT INTO plugin_security_identity VALUES(?,?,?,?)")
            .bind(&target.repository)
            .bind(PIN)
            .bind(repo_id)
            .bind(owner_id)
            .execute(engine.pool())
            .await
            .unwrap();
    }
    let pin = json!({"commit":PIN});
    assert_eq!(
        engine
            .guard_resolved(None, &renamed, &pin, &CancellationToken::new())
            .await
            .unwrap_err()
            .code,
        "PLUGIN_MALICIOUS_BLOCKED"
    );
    engine
        .guard_resolved(None, &fork, &pin, &CancellationToken::new())
        .await
        .unwrap();
    engine.shutdown().await.unwrap();
}

#[cfg(windows)]
#[tokio::test]
async fn signed_advisory_warns_without_moving_running_files_and_restores_only_after_withdrawal() {
    let temp = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let loader = project.path().join("plugins");
    std::fs::create_dir(&loader).unwrap();
    let active = loader.join("hand-installed.js");
    std::fs::write(&active, SCRIPT).unwrap();
    let engine = Engine::open(temp.path()).await.unwrap();
    let signing = SigningKey::from_bytes(&[51; 32]);
    configure(&engine, &signing).await;
    let manifest = security_release(2, false);
    accept(&engine, &manifest, &signing).await.unwrap();
    let instance = identifier();
    let root = ProjectRoot::open(project.path()).unwrap();
    sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES(?,'Test instance','miao',?,'{}','running','running','unavailable',0)")
        .bind(&instance).bind(root.path().to_str().unwrap()).execute(engine.pool()).await.unwrap();
    sqlx::query("INSERT INTO instance_details(instance_id,canonical_key,inspection,configuration,managed,updated_at) VALUES(?,?,'{}','{}',1,0)")
        .bind(&instance).bind(root.identity()).execute(engine.pool()).await.unwrap();
    let work = Work {
        id: identifier(),
        kind: "instance.protection".into(),
        actor: "local".into(),
        spec: json!({"instanceId":instance}),
    };
    let cancel = CancellationToken::new();
    engine.run_protection_task(&work, &cancel).await.unwrap();
    assert_eq!(
        status(&engine).await["items"][0]["state"],
        "waiting_for_stop"
    );
    assert_eq!(std::fs::read(&active).unwrap(), SCRIPT);
    set_automatic(&engine, false).await;
    sqlx::query("UPDATE instances SET desired_state='stopped',observed_state='stopped' WHERE id=?")
        .bind(&instance)
        .execute(engine.pool())
        .await
        .unwrap();
    assert_eq!(
        engine
            .guard_launch(&instance, &work, &cancel)
            .await
            .unwrap_err()
            .code,
        "PLUGIN_START_BLOCKED"
    );
    let item = status(&engine).await["items"][0].clone();
    assert_eq!(item["state"], "detected");
    assert_eq!(std::fs::read(&active).unwrap(), SCRIPT);
    let action = format!("{PROTECTION}/action");
    engine
        .call(
            "POST",
            &action,
            "",
            json!({"id":item["id"],"action":"acknowledge","confirmed":true}),
            "local",
            Some("ack-risk"),
        )
        .await
        .unwrap();
    engine.run_protection_task(&work, &cancel).await.unwrap();
    assert_eq!(status(&engine).await["items"][0]["acknowledged"], true);
    assert!(
        !engine
            .call("GET", "/api/v1/events", "", Value::Null, "admin", None)
            .await
            .unwrap()
            .to_string()
            .contains("plugin.protectionChanged")
    );

    // Re-enable through the production API. The owner's scheduler performs the move.
    set_automatic(&engine, true).await;
    let wait_for = async |wanted: &str| {
        tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                let found = status(&engine).await;
                if found["items"][0]["state"] == wanted {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(60)).await;
            }
        })
        .await
        .unwrap()
    };
    wait_for("quarantined").await;
    assert!(!active.exists());
    let retained = project
        .path()
        .join(".tsukimi-plugins/quarantine")
        .join(item["id"].as_str().unwrap());
    assert_eq!(std::fs::read(&retained).unwrap(), SCRIPT);
    let restore = json!({"id":item["id"],"action":"restore","confirmed":true});
    assert!(
        engine
            .call(
                "POST",
                &action,
                "",
                restore.clone(),
                "local",
                Some("early-restore")
            )
            .await
            .is_err()
    );

    let mut successor = manifest.clone();
    successor.sequence += 1;
    successor.withdrawals = security_release(3, true).withdrawals;
    successor.generated_at = now() / 1000;
    accept(&engine, &successor, &signing).await.unwrap();
    assert!(accept(&engine, &manifest, &signing).await.is_err());
    assert!(!active.exists());
    assert_eq!(status(&engine).await["items"][0]["withdrawn"], true);
    engine
        .call(
            "POST",
            &action,
            "",
            restore,
            "local",
            Some("restore-fixture"),
        )
        .await
        .unwrap();
    wait_for("restored").await;
    assert_eq!(std::fs::read(&active).unwrap(), SCRIPT);
    assert!(!retained.exists());
    engine.shutdown().await.unwrap();
}
