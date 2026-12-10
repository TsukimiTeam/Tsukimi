mod multisource;
mod protection;

use super::*;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use tsukimi_market::{Policy, Registry, trust::Proof};

const PIN: &str = "3a336c8bbc7f9e65b9c3d73d9a3fb1956e9eef16";

fn fixture(sequence: i64) -> Registry {
    let timestamp = now() / 1000;
    Registry::decode(&serde_json::to_vec(&json!({
        "schemaVersion":1,"registryId":"isolated-test","sequence":sequence,"generatedAt":timestamp,
        "expiresAt":timestamp+86400,"keyId":"test-key",
        "plugins":[{"id":"fixture","name":"Isolated listing","url":"https://github.com/fixture/plugin","javascript":false,"description":"Fixture only, never a production verification","categories":["function"]}],
        "records":[{"id":"grant","plugin":"fixture","mode":"repository","scope":{"repositoryId":"15","ownerId":"25","future":true,"allBranches":true},"grantedAt":timestamp-10,"grantedBy":"isolated test maintainer","expiresAt":null,"reason":"controlled test scope"}],"revocations":[]
    })).unwrap()).unwrap()
}

async fn accept(engine: &Engine, manifest: &Registry, signing: &SigningKey) -> Result<()> {
    let bytes = serde_json::to_vec(manifest)?;
    let signature = crate::hex(
        &signing
            .sign(&[manifest.signing_domain(), &bytes].concat())
            .to_bytes(),
    );
    let _guard = engine.inner.writer.lock().await;
    let mut transaction = engine.pool().begin().await?;
    engine
        .accept_registry(
            &mut transaction,
            manifest,
            &bytes,
            &crate::hex(&Sha256::digest(&bytes)),
            &signature,
        )
        .await?;
    sqlx::query("DELETE FROM market_rows WHERE source='maintainer'")
        .execute(&mut *transaction)
        .await?;
    for plugin in manifest.plugins.iter().filter(|plugin| plugin.listed) {
        for item in declared(
            &plugin.name,
            &plugin.description,
            &plugin.categories,
            &plugin.coordinate().unwrap(),
            &plugin.url,
        )? {
            save_row(&mut transaction, "maintainer", "registry.json", &item).await?;
        }
    }
    transaction.commit().await?;
    Ok(())
}

async fn configure(engine: &Engine, signing: &SigningKey) {
    let timestamp = now() / 1000;
    let policy:Policy=serde_json::from_value(json!({"registryId":"isolated-test","url":"https://registry.example.invalid/registry.json","keys":[{"id":"test-key","publicKey":crate::hex(&signing.verifying_key().to_bytes()),"notBefore":timestamp-100,"notAfter":timestamp+100000}]})).unwrap();
    *engine.inner.market_test_policy.lock().unwrap() = Some(policy);
    engine.configure_market_registry().await.unwrap();
}

#[tokio::test]
async fn real_sqlite_multisource_merge_keeps_unverified_and_installed_metadata_separate() {
    let temporary = tempfile::tempdir().unwrap();
    let engine = Engine::open(temporary.path()).await.unwrap();
    let signing = SigningKey::from_bytes(&[83; 32]);
    configure(&engine, &signing).await;
    let coord = coordinate("https://github.com/fixture/plugin", false).unwrap();
    let id = stable_id(&coord.identity());
    let mut transaction = engine.pool().begin().await.unwrap();
    for item in declared(
        "Community name",
        "Community description",
        &["game".into(), "recommended".into()],
        &coord,
        "https://github.com/fixture/plugin",
    )
    .unwrap()
    {
        save_row(&mut transaction, "community", "README.md", &item)
            .await
            .unwrap()
    }
    transaction.commit().await.unwrap();
    let mut manifest = fixture(1);
    manifest.records.clear();
    manifest.plugins[0]
        .mirrors
        .push("https://gitee.com/fixture/plugin".into());
    accept(&engine, &manifest, &signing).await.unwrap();
    assert_eq!(
        engine
            .reviewed_market_mirror(&coord, "https://gitee.com/fixture/plugin")
            .await
            .unwrap(),
        "https://gitee.com/fixture/plugin.git"
    );
    assert!(
        engine
            .reviewed_market_mirror(&coord, "https://gitee.com/fork/plugin")
            .await
            .is_err()
    );
    let personal=engine.call("PUT","/api/v1/plugins/market/personal","",json!({"name":"Personal name","url":"https://github.com/FIXTURE/plugin.git","javascript":false,"description":"note","categories":["personal"],"confirmed":true}),"local",Some("personal")).await.unwrap();
    assert_eq!(personal["id"], id);
    let item = engine.market_item(&id, true).await.unwrap();
    assert_eq!(item["name"], "Isolated listing");
    assert_eq!(item["trust"]["state"], "unverified");
    assert_eq!(item["origins"].as_array().unwrap().len(), 4);
    assert_eq!(item["categories"].as_array().unwrap().len(), 4);
    assert_eq!(
        engine
            .market_read(&[], "search=Community&limit=20", "local")
            .await
            .unwrap()["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(!item["conflicts"].as_array().unwrap().is_empty());
    let mut unlisted = manifest.clone();
    unlisted.sequence = 2;
    unlisted.plugins[0].listed = false;
    accept(&engine, &unlisted, &signing).await.unwrap();
    assert_eq!(
        engine.market_item(&id, true).await.unwrap()["fieldSource"],
        "community"
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn signed_cache_watermark_and_revocation_survive_clear_and_old_manifest_replay() {
    let temporary = tempfile::tempdir().unwrap();
    let engine = Engine::open(temporary.path()).await.unwrap();
    let signing = SigningKey::from_bytes(&[84; 32]);
    configure(&engine, &signing).await;
    let manifest = fixture(1);
    let coord = manifest.plugins[0].coordinate().unwrap();
    let id = stable_id(&coord.identity());
    accept(&engine, &manifest, &signing).await.unwrap();
    let proof = Proof {
        repository_id: Some("15".into()),
        owner_id: Some("25".into()),
        pin: Some(PIN.into()),
        branch: Some("main".into()),
        fresh: true,
        remote_member: true,
        ..Proof::default()
    };
    sqlx::query("INSERT INTO market_targets VALUES(?,?,?,?,?)")
        .bind(&id)
        .bind(serde_json::to_string(&coord).unwrap())
        .bind(serde_json::to_string(&proof).unwrap())
        .bind(now())
        .bind("{}")
        .execute(engine.pool())
        .await
        .unwrap();
    assert_eq!(
        engine.market_item(&id, true).await.unwrap()["trust"]["state"],
        "verified"
    );
    let mut revoked = manifest.clone();
    revoked.sequence = 2;
    revoked.revocations=serde_json::from_value(json!([{"id":"revocation","plugin":"fixture","at":manifest.generated_at-5,"by":"test maintainer","reason":"fixture revocation","branch":null,"commit":PIN,"path":null}])).unwrap();
    accept(&engine, &revoked, &signing).await.unwrap();
    assert_eq!(
        engine.market_item(&id, true).await.unwrap()["trust"]["state"],
        "revoked"
    );
    engine.call("PUT","/api/v1/plugins/market/personal","",json!({"name":"Added again","url":"https://github.com/fixture/plugin","javascript":false,"description":"","categories":[],"confirmed":true}),"local",Some("add-again")).await.unwrap();
    engine
        .call(
            "POST",
            "/api/v1/plugins/market/clear-cache",
            "",
            json!({"sourceId":"maintainer","confirmed":true}),
            "local",
            Some("clear"),
        )
        .await
        .unwrap();
    assert_eq!(
        engine.market_item(&id, true).await.unwrap()["trust"]["state"],
        "revoked"
    );
    assert_eq!(
        accept(&engine, &manifest, &signing).await.unwrap_err().code,
        "REGISTRY_REPLAY"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT sequence FROM market_trust_state")
            .fetch_one(engine.pool())
            .await
            .unwrap(),
        2
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn private_source_preview_tasks_are_hidden_in_lists_snapshots_events_and_detail() {
    let temporary = tempfile::tempdir().unwrap();
    let engine = Engine::open(temporary.path()).await.unwrap();
    let mut transaction = engine.pool().begin().await.unwrap();
    let task = create_work(
        &mut transaction,
        "market.resolve",
        "market-target:fixture",
        &json!({}),
        "local",
        1,
        None,
    )
    .await
    .unwrap();
    sqlx::query("UPDATE tasks SET state='succeeded',result=? WHERE id=?")
        .bind(json!({"preview":"private fixture text"}).to_string())
        .bind(&task)
        .execute(&mut *transaction)
        .await
        .unwrap();
    crate::record(
        &mut transaction,
        "local",
        "task.succeeded",
        None,
        Some(&task),
        json!({"preview":"private fixture text"}),
    )
    .await
    .unwrap();
    transaction.commit().await.unwrap();
    assert!(
        engine
            .call("GET", "/api/v1/tasks", "", Value::Null, "viewer", None)
            .await
            .unwrap()["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        engine
            .call("GET", "/api/v1/snapshot", "", Value::Null, "viewer", None)
            .await
            .unwrap()["tasks"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        engine
            .call(
                "GET",
                &format!("/api/v1/tasks/{task}"),
                "",
                Value::Null,
                "admin",
                None
            )
            .await
            .unwrap_err()
            .status,
        403
    );
    assert_eq!(
        engine
            .call(
                "POST",
                &format!("/api/v1/tasks/{task}/cancel"),
                "",
                json!({}),
                "admin",
                Some("cancel-private")
            )
            .await
            .unwrap_err()
            .status,
        403
    );
    assert!(
        !engine
            .call("GET", "/api/v1/events", "", Value::Null, "viewer", None)
            .await
            .unwrap()
            .to_string()
            .contains("private fixture text")
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn unsigned_user_source_cannot_replace_owner_authority_or_accept_unsafe_urls() {
    let temporary = tempfile::tempdir().unwrap();
    let engine = Engine::open(temporary.path()).await.unwrap();
    for location in [
        "file:///private/registry.json",
        "http://127.0.0.1/registry.json",
        "https://127.0.0.1/registry.json",
        "https://user:pass@example.invalid/registry.json",
    ] {
        assert!(engine.call("PUT","/api/v1/plugins/market/sources","",json!({"kind":"json","location":location,"branch":"main","channel":"auto","enabled":true,"ttlSeconds":21600,"confirmed":true}),"local",Some(location)).await.is_err());
    }
    assert!(engine.call("PUT","/api/v1/plugins/market/sources","",json!({"id":"maintainer","kind":"json","location":"https://example.invalid/registry.json","branch":"main","channel":"auto","enabled":true,"ttlSeconds":21600,"confirmed":true}),"local",Some("authority-forgery")).await.is_err());
    assert_eq!(engine.call("PUT","/api/v1/plugins/market/preferences","",json!({"id":"a".repeat(64),"favorite":true,"personalTrust":true,"note":"user trust"}),"admin",Some("user-trust")).await.unwrap_err().status,403);
    engine.shutdown().await.unwrap();
}
