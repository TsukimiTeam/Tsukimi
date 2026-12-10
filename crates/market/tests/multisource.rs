use serde_json::json;
use tsukimi_market::{
    Registry, coordinate,
    trust::{Proof, evaluate},
};

fn fixture() -> serde_json::Value {
    json!({"schemaVersion":3,"registryId":"test","sequence":1,"generatedAt":100,"expiresAt":1000,"keyId":"test",
        "plugins":[{"id":"plugin","name":"Test","url":"https://github.com/example/plugin","javascript":false,
            "description":"Inert test","categories":[],"sources":[{"id":"gitee","url":"https://gitee.com/example/plugin","repositoryId":"17","ownerId":"27"}]}],
        "records":[],"revocations":[],"advisories":[],"withdrawals":[]})
}

fn decode(value: &serde_json::Value) -> Registry {
    Registry::decode(&serde_json::to_vec(value).unwrap()).unwrap()
}

#[test]
fn grants_are_bound_to_each_source_even_when_platform_ids_and_commits_overlap() {
    let mut value = fixture();
    let pin = "a".repeat(40);
    value["records"] = json!([{"id":"grant","plugin":"plugin","sourceId":"gitee","mode":"commit",
        "scope":{"repositoryId":"17","ownerId":"27","commits":[pin]},"grantedAt":100,"grantedBy":"test","expiresAt":null,"reason":"inert"}]);
    let registry = decode(&value);
    let proof = Proof {
        repository_id: Some("17".into()),
        owner_id: Some("27".into()),
        pin: Some(pin),
        fresh: true,
        ..Proof::default()
    };
    assert_eq!(
        evaluate(
            &registry,
            &coordinate("https://gitee.com/example/plugin", false).unwrap(),
            &proof,
            101
        )
        .state,
        "verified"
    );
    assert_eq!(
        evaluate(
            &registry,
            &coordinate("https://github.com/example/plugin", false).unwrap(),
            &proof,
            101
        )
        .state,
        "unverified"
    );
    value["records"][0]["sourceId"] = json!("primary");
    value["plugins"][0]["aliases"] = json!(["https://gitee.com/alternate/alias"]);
    let registry = decode(&value);
    assert_eq!(
        evaluate(
            &registry,
            &coordinate("https://gitee.com/alternate/alias", false).unwrap(),
            &proof,
            101
        )
        .state,
        "unverified"
    );
}

#[test]
fn advisory_matches_only_explicit_sources_and_preserves_append_only_history() {
    let mut value = fixture();
    let pin = "b".repeat(40);
    value["advisories"] = json!([{"id":"alert","plugin":"plugin","at":100,"by":"test","reason":"inert","evidence":"fixture",
        "scope":{"targets":[{"sourceId":"gitee","scope":{"commit":pin},"evidence":"fixture source"}]}}]);
    let registry = decode(&value);
    let (advisory, plugin) = registry.active_advisories().next().unwrap();
    for (url, expected) in [
        ("https://gitee.com/example/plugin", true),
        ("https://github.com/example/plugin", false),
        ("https://gitee.com/other/plugin", false),
    ] {
        assert_eq!(
            advisory.matches(
                plugin,
                coordinate(url, false).as_ref(),
                Some(&pin),
                None,
                None
            ),
            expected
        );
    }
    value["sequence"] = json!(2);
    value["plugins"][0]["sources"][0]["ownerId"] = json!("28");
    assert!(decode(&value).successor(&registry).is_err());
    value["plugins"][0]["sources"][0]["ownerId"] = json!("27");
    value["withdrawals"] =
        json!([{"id":"withdraw","advisory":"alert","at":100,"by":"test","reason":"corrected"}]);
    let withdrawn = decode(&value);
    withdrawn.successor(&registry).unwrap();
    assert_eq!(withdrawn.active_advisories().count(), 0);
}

#[test]
fn repository_advisories_follow_stable_identity_within_the_original_platform() {
    let mut value = fixture();
    value["advisories"] = json!([{"id":"alert","plugin":"plugin","at":100,"by":"test","reason":"inert","evidence":"fixture",
        "scope":{"targets":[{"sourceId":"gitee","scope":{"repositoryId":"17","ownerId":"27"},"evidence":"identity evidence"}]}}]);
    let registry = decode(&value);
    let (advisory, plugin) = registry.active_advisories().next().unwrap();
    let renamed = coordinate("https://gitee.com/example/renamed", false).unwrap();
    assert!(advisory.requires_identity(plugin, &renamed));
    assert!(!advisory.known_identity_target(plugin, &renamed));
    assert!(advisory.matches(plugin, Some(&renamed), None, None, Some(("17", "27"))));
    assert!(!advisory.matches(plugin, Some(&renamed), None, None, Some(("17", "28"))));
    let unrelated = coordinate("https://github.com/example/renamed", false).unwrap();
    assert!(!advisory.requires_identity(plugin, &unrelated));
    assert!(!advisory.matches(plugin, Some(&unrelated), None, None, Some(("17", "27"))));
}

#[test]
fn old_versions_reject_new_sources_and_v3_rejects_collisions() {
    let mut value = fixture();
    value["schemaVersion"] = json!(2);
    assert!(Registry::decode(&serde_json::to_vec(&value).unwrap()).is_err());
    value["schemaVersion"] = json!(3);
    value["plugins"][0]["sources"][0]["url"] = json!("https://github.com/example/plugin");
    assert!(Registry::decode(&serde_json::to_vec(&value).unwrap()).is_err());
}

#[test]
fn unknown_source_identity_can_be_completed_and_known_identity_cannot_change_platform() {
    let mut value = fixture();
    value["plugins"][0]["sources"][0]["repositoryId"] = json!(null);
    value["plugins"][0]["sources"][0]["ownerId"] = json!(null);
    let prior = decode(&value);
    let mut completed = fixture();
    completed["sequence"] = json!(2);
    decode(&completed).successor(&prior).unwrap();
    value["sequence"] = json!(2);
    value["plugins"][0]["sources"][0]["url"] = json!("https://gitcode.com/example/plugin");
    value["plugins"][0]["sources"][0]["aliases"] = json!(["https://gitee.com/example/plugin"]);
    assert!(decode(&value).successor(&prior).is_err());
}

#[test]
fn same_repository_file_branches_keep_distinct_grants_and_hash_alerts_match_unmanaged_bytes() {
    let mut value = fixture();
    value["plugins"][0]["javascript"] = json!(true);
    value["plugins"][0]["url"] = json!("https://github.com/example/plugin/blob/main/test.js");
    value["plugins"][0]["sources"] =
        json!([{"id":"dev","url":"https://github.com/example/plugin/blob/dev/test.js"}]);
    let hash = "e".repeat(64);
    value["records"] = json!([{"id":"grant","plugin":"plugin","sourceId":"dev","mode":"file_hash",
        "scope":{"repositoryId":"17","ownerId":"27","path":"test.js","sha256":hash},"grantedAt":100,"grantedBy":"test","expiresAt":null,"reason":"inert"}]);
    value["advisories"] = json!([{"id":"alert","plugin":"plugin","at":100,"by":"test","reason":"inert","evidence":"fixture",
        "scope":{"targets":[{"sourceId":"dev","scope":{"sha256":hash},"evidence":"fixture source"}]}}]);
    let registry = decode(&value);
    let proof = Proof {
        sha256: Some(hash.clone()),
        path: Some("test.js".into()),
        fresh: true,
        ..Proof::default()
    };
    for (branch, state) in [("main", "unverified"), ("dev", "verified")] {
        let coordinate = coordinate(
            &format!("https://github.com/example/plugin/blob/{branch}/test.js"),
            true,
        )
        .unwrap();
        assert_eq!(evaluate(&registry, &coordinate, &proof, 101).state, state);
    }
    let (advisory, plugin) = registry.active_advisories().next().unwrap();
    assert!(advisory.has_file_targets());
    assert!(advisory.matches(plugin, None, None, Some(&hash), None));
    assert!(!advisory.matches(plugin, None, None, Some(&"f".repeat(64)), None));
}
