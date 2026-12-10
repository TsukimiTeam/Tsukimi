use super::*;

#[tokio::test]
async fn signed_sources_merge_and_targets_keep_independent_proof_caches() {
    let temporary = tempfile::tempdir().unwrap();
    let engine = Engine::open(temporary.path()).await.unwrap();
    let signing = SigningKey::from_bytes(&[84; 32]);
    configure(&engine, &signing).await;
    let alternative = coordinate("https://gitee.com/fixture/plugin", false).unwrap();
    let alternative_id = stable_id(&alternative.identity());
    let mut tx = engine.pool().begin().await.unwrap();
    for item in declared(
        "Alternative source",
        "Searchable source",
        &["game".into()],
        &alternative,
        "https://gitee.com/fixture/plugin",
    )
    .unwrap()
    {
        save_row(&mut tx, "community", "README.md", &item)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
    let mut value = serde_json::to_value(fixture(1)).unwrap();
    value["schemaVersion"] = json!(3);
    value["advisories"] = json!([]);
    value["withdrawals"] = json!([]);
    value["plugins"][0]["sources"] =
        json!([{"id":"gitee","url":"https://gitee.com/fixture/plugin"}]);
    let registry = Registry::decode(&serde_json::to_vec(&value).unwrap()).unwrap();
    accept(&engine, &registry, &signing).await.unwrap();
    let item = engine.market_item(&alternative_id, true).await.unwrap();
    let primary_id = stable_id(&registry.plugins[0].coordinate().unwrap().identity());
    for source in ["primary", "gitee"] {
        TargetInput {
            id: primary_id.clone(),
            source_id: Some(source.into()),
            version_kind: "latest".into(),
            version: None,
            confirmed: true,
        }
        .validate()
        .unwrap();
    }
    assert_eq!(item["id"], primary_id);
    assert_eq!(item["pluginSources"].as_array().unwrap().len(), 2);
    assert_eq!(
        item["pluginSources"][0]["coordinate"]["repository"],
        "https://github.com/fixture/plugin"
    );
    let selected = Engine::selected_plugin_coordinate(&item, Some("gitee")).unwrap();
    assert_eq!(selected, alternative);
    assert!(Engine::selected_plugin_coordinate(&item, Some("missing")).is_err());
    assert_ne!(
        targets::cache_key(&primary_id, Some("gitee")),
        targets::cache_key(&primary_id, None)
    );
    let page = engine
        .market_read(&[], "search=Searchable", "local")
        .await
        .unwrap();
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn rollback_checks_retained_source_and_risk_survives_restart_until_withdrawal() {
    let temporary = tempfile::tempdir().unwrap();
    let engine = Engine::open(temporary.path()).await.unwrap();
    let signing = SigningKey::from_bytes(&[85; 32]);
    configure(&engine, &signing).await;
    let mut value = serde_json::to_value(fixture(1)).unwrap();
    value["schemaVersion"] = json!(3);
    value["records"] = json!([]);
    value["plugins"][0]["sources"] =
        json!([{"id":"gitee","url":"https://gitee.com/fixture/plugin"}]);
    value["advisories"] = json!([{"id":"source-alert","plugin":"fixture","at":value["generatedAt"],"by":"test","reason":"inert rollback fixture","evidence":"isolated test","scope":{"targets":[{"sourceId":"gitee","scope":{"commit":PIN},"evidence":"retained origin"}]}}]);
    value["withdrawals"] = json!([]);
    let registry = Registry::decode(&serde_json::to_vec(&value).unwrap()).unwrap();
    accept(&engine, &registry, &signing).await.unwrap();
    let instance = identifier();
    sqlx::query("INSERT INTO instances(id,name,framework,project_path,overrides,desired_state,observed_state,bridge_connectivity,created_at) VALUES(?,'fixture','trss','fixture','{}','stopped','stopped','unavailable',0)")
        .bind(&instance).execute(engine.pool()).await.unwrap();
    let plan: tsukimi_framework::plugins::PluginPlan = serde_json::from_value(json!({
        "operationId":"a".repeat(32),"request":{"pluginId":"fixture","action":"rollback","snapshotId":"b".repeat(32)},"framework":"trss","target":"plugins/fixture","repository":"https://github.com/fixture/plugin.git","source":null,"requiresGit":false,"warnings":[],"projectIdentity":"fixture","pluginsIdentity":"fixture","previous":null,
        "restore":{"source":{"repository":"https://gitee.com/fixture/plugin.git","pluginId":"fixture","commit":PIN,"identity":"fixture","cleanSha256":"c".repeat(64)},"state":"retained","worktreeSha256":"c".repeat(64),"head":PIN,"branch":null}
    })).unwrap();
    assert_eq!(
        engine
            .guard_git_plan(&instance, &plan, &CancellationToken::new())
            .await
            .unwrap_err()
            .code,
        "PLUGIN_MALICIOUS_BLOCKED"
    );
    let source = coordinate("https://gitee.com/fixture/plugin", false).unwrap();
    let target = json!({"commit":PIN});
    assert_eq!(
        engine.source_risk(&source, &target).await.unwrap()["state"],
        "blocked"
    );
    let primary = registry.plugins[0].coordinate().unwrap();
    assert_eq!(
        engine.source_risk(&primary, &target).await.unwrap()["state"],
        "no_match"
    );
    let mut unknown = serde_json::to_value(&plan).unwrap();
    unknown["restore"]["source"]["repository"] = Value::Null;
    let unknown = serde_json::from_value(unknown).unwrap();
    assert_eq!(
        engine
            .guard_git_plan(&instance, &unknown, &CancellationToken::new())
            .await
            .unwrap_err()
            .code,
        "PLUGIN_SOURCE_UNKNOWN"
    );
    engine.shutdown().await.unwrap();
    drop(engine);
    let engine = Engine::open(temporary.path()).await.unwrap();
    assert_eq!(
        engine.source_risk(&source, &target).await.unwrap()["state"],
        "blocked"
    );
    configure(&engine, &signing).await;
    value["sequence"] = json!(2);
    value["withdrawals"] = json!([{"id":"corrected","advisory":"source-alert","at":value["generatedAt"],"by":"test","reason":"fixture complete"}]);
    let withdrawn = Registry::decode(&serde_json::to_vec(&value).unwrap()).unwrap();
    accept(&engine, &withdrawn, &signing).await.unwrap();
    assert_eq!(
        engine.source_risk(&source, &target).await.unwrap()["state"],
        "no_match"
    );
    engine.shutdown().await.unwrap();
}
