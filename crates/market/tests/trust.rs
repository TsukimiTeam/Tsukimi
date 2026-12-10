use ed25519_dalek::{Signer, SigningKey};
use serde_json::{Value, json};
use tsukimi_market::{
    Policy, Registry, coordinate,
    trust::{Proof, evaluate},
};

const PIN: &str = "3a336c8bbc7f9e65b9c3d73d9a3fb1956e9eef16";
const NEXT: &str = "eab9cb27c0a4af105307568a84fee33ba6413b95";
const NOW: i64 = 1800000200;

fn fixture(mode: &str) -> Value {
    let javascript = mode == "file_hash";
    let mut scope = json!({"repositoryId":"1122","ownerId":"3344","future":false,"existing":false,"allBranches":false,"tags":false,"branches":[],"commits":[],"anchors":{},"path":null,"sha256":null,"excludedBranches":[],"excludedCommits":[],"excludedFiles":[]});
    match mode {
        "repository" => {
            scope["future"] = json!(true);
            scope["allBranches"] = json!(true);
            scope["tags"] = json!(true);
        }
        "branch" => {
            scope["future"] = json!(true);
            scope["branches"] = json!(["main"]);
            scope["anchors"] = json!({"main":PIN});
        }
        "commit" => scope["commits"] = json!([PIN]),
        "file_hash" => {
            scope["path"] = json!("test.js");
            scope["sha256"] = json!("ab".repeat(32));
        }
        _ => panic!("unknown fixture mode"),
    }
    json!({"schemaVersion":1,"registryId":"isolated-test","sequence":1,"generatedAt":1800000100_i64,"expiresAt":1800080000_i64,"keyId":"isolated-key","plugins":[{"id":"fixture","name":"Isolated non-production fixture","url":if javascript {"https://github.com/fixture/plugin/blob/main/test.js"}else{"https://github.com/fixture/plugin"},"javascript":javascript,"description":"Never a production verification","categories":["test"]}],"records":[{"id":"grant","plugin":"fixture","mode":mode,"scope":scope,"grantedAt":1800000000_i64,"grantedBy":"isolated test owner","expiresAt":null,"reason":"isolated policy test","restores":[],"supersedes":[],"tests":[]}],"revocations":[]})
}

fn decoded(value: &Value) -> Registry {
    Registry::decode(&serde_json::to_vec(value).unwrap()).unwrap()
}
fn proof() -> Proof {
    Proof {
        repository_id: Some("1122".into()),
        owner_id: Some("3344".into()),
        pin: Some(PIN.into()),
        branch: Some("main".into()),
        fresh: true,
        remote_member: true,
        ..Proof::default()
    }
}
fn target(javascript: bool) -> tsukimi_market::Coordinate {
    coordinate(
        if javascript {
            "https://github.com/fixture/plugin/blob/main/test.js"
        } else {
            "https://github.com/fixture/plugin"
        },
        javascript,
    )
    .unwrap()
}

#[test]
fn repository_future_branches_and_tags_are_policy_not_manual_review() {
    let manifest = decoded(&fixture("repository"));
    let mut evidence = proof();
    for branch in ["main", "new-branch"] {
        evidence.branch = Some(branch.into());
        evidence.pin = Some(NEXT.into());
        assert_eq!(
            evaluate(&manifest, &target(false), &evidence, NOW).state,
            "verified"
        )
    }
    evidence.branch = None;
    evidence.tag = true;
    assert_eq!(
        evaluate(&manifest, &target(false), &evidence, NOW).state,
        "verified"
    );
    evidence.remote_member = false;
    assert_ne!(
        evaluate(&manifest, &target(false), &evidence, NOW).state,
        "verified"
    );
    assert_eq!(
        evaluate(
            &manifest,
            &coordinate("https://github.com/fork/plugin", false).unwrap(),
            &proof(),
            NOW
        )
        .state,
        "unverified"
    );
}

#[test]
fn branch_requires_remote_membership_and_proven_history() {
    let manifest = decoded(&fixture("branch"));
    let mut evidence = proof();
    assert_eq!(
        evaluate(&manifest, &target(false), &evidence, NOW).state,
        "verified"
    );
    evidence.pin = Some(NEXT.into());
    assert_ne!(
        evaluate(&manifest, &target(false), &evidence, NOW).state,
        "verified"
    );
    evidence.proven_ancestors.push(PIN.into());
    assert_eq!(
        evaluate(&manifest, &target(false), &evidence, NOW).state,
        "verified"
    );
    evidence.branch = Some("other".into());
    assert_ne!(
        evaluate(&manifest, &target(false), &evidence, NOW).state,
        "verified"
    );
    evidence.branch = None;
    assert_ne!(
        evaluate(&manifest, &target(false), &evidence, NOW).state,
        "verified"
    );
    evidence.branch = Some("main".into());
    evidence.remote_member = false;
    assert_ne!(
        evaluate(&manifest, &target(false), &evidence, NOW).state,
        "verified"
    );
}

#[test]
fn commits_and_files_do_not_inherit_changed_content() {
    let manifest = decoded(&fixture("commit"));
    let mut evidence = proof();
    assert_eq!(
        evaluate(&manifest, &target(false), &evidence, NOW).state,
        "verified"
    );
    evidence.pin = Some(NEXT.into());
    assert_eq!(
        evaluate(&manifest, &target(false), &evidence, NOW).state,
        "outdated"
    );
    let manifest = decoded(&fixture("file_hash"));
    evidence.relayed_file = true;
    evidence.path = Some("test.js".into());
    evidence.sha256 = Some("ab".repeat(32));
    assert_eq!(
        evaluate(&manifest, &target(true), &evidence, NOW).state,
        "verified"
    );
    evidence.sha256 = Some("cd".repeat(32));
    assert_ne!(
        evaluate(&manifest, &target(true), &evidence, NOW).state,
        "verified"
    );
    evidence.path = Some("other.js".into());
    assert_eq!(
        evaluate(&manifest, &target(true), &evidence, NOW).state,
        "unknown"
    );
}

#[test]
fn a_relay_cannot_promote_file_bytes_or_hide_a_signed_exclusion() {
    let mut grant = fixture("commit");
    let mut evidence = proof();
    evidence.relayed_file = true;
    assert_eq!(
        evaluate(&decoded(&grant), &target(false), &evidence, NOW).state,
        "unknown"
    );
    grant["records"][0]["scope"]["excludedCommits"] = json!([PIN]);
    assert_eq!(
        evaluate(&decoded(&grant), &target(false), &evidence, NOW).state,
        "revoked"
    );
}

#[test]
fn identity_changes_staleness_and_local_modifications_suspend_trust() {
    let manifest = decoded(&fixture("repository"));
    for change in ["owner", "repository", "missing", "dirty", "offline"] {
        let mut evidence = proof();
        match change {
            "owner" => evidence.owner_id = Some("99".into()),
            "repository" => evidence.repository_id = Some("99".into()),
            "missing" => evidence.repository_id = None,
            "dirty" => evidence.dirty = true,
            "offline" => evidence.fresh = false,
            _ => unreachable!(),
        }
        assert_eq!(
            evaluate(&manifest, &target(false), &evidence, NOW).state,
            "unknown"
        );
    }
    assert_eq!(
        evaluate(&manifest, &target(false), &proof(), 1800080001).state,
        "expired"
    );
}

#[test]
fn exclusions_revocations_and_explicit_restore_are_append_only() {
    let mut value = fixture("repository");
    value["records"][0]["scope"]["excludedCommits"] = json!([PIN]);
    assert_eq!(
        evaluate(&decoded(&value), &target(false), &proof(), NOW).state,
        "revoked"
    );
    value["records"][0]["scope"]["excludedCommits"] = json!([]);
    value["revocations"] = json!([{"id":"unsafe","plugin":"fixture","at":1800000050_i64,"by":"isolated owner","reason":"fixture revocation","branch":null,"commit":PIN,"path":null}]);
    let prior = decoded(&value);
    assert_eq!(
        evaluate(&prior, &target(false), &proof(), NOW).state,
        "revoked"
    );
    let mut grant = value["records"][0].clone();
    grant["id"] = json!("restore");
    grant["grantedAt"] = json!(1800000080_i64);
    grant["restores"] = json!(["unsafe"]);
    value["records"].as_array_mut().unwrap().push(grant);
    value["sequence"] = json!(2);
    let next = decoded(&value);
    next.successor(&prior).unwrap();
    assert_eq!(
        evaluate(&next, &target(false), &proof(), NOW).state,
        "verified"
    );
    value["revocations"] = json!([]);
    assert!(Registry::decode(&serde_json::to_vec(&value).unwrap()).is_err());
    let mut replay = fixture("repository");
    replay["sequence"] = json!(3);
    assert!(decoded(&replay).successor(&prior).is_err());
}

#[test]
fn signature_domain_tampering_key_rotation_and_replay() {
    let secret = SigningKey::from_bytes(&[91; 32]);
    let mut value = fixture("repository");
    let manifest = decoded(&value);
    let bytes = serde_json::to_vec(&value).unwrap();
    let signature = hex::encode(
        secret
            .sign(&[tsukimi_market::registry_domain(), bytes.as_slice()].concat())
            .to_bytes(),
    );
    let mut policy:Policy=serde_json::from_value(json!({"registryId":"isolated-test","url":"https://registry.example.invalid/registry.json","keys":[{"id":"isolated-key","publicKey":hex::encode(secret.verifying_key().to_bytes()),"notBefore":1790000000_i64,"notAfter":1900000000_i64}]})).unwrap();
    policy.verify(&manifest, &bytes, &signature, NOW).unwrap();
    assert!(policy.verify(&manifest, &bytes, "", NOW).is_err());
    let mut tampered = bytes.clone();
    tampered.push(b' ');
    assert!(
        policy
            .verify(&manifest, &tampered, &signature, NOW)
            .is_err()
    );
    assert!(
        policy
            .verify(&manifest, &bytes, &signature, 1900000000)
            .is_err()
    );
    policy.keys[0].id = "unknown".into();
    assert!(policy.verify(&manifest, &bytes, &signature, NOW).is_err());
    value["sequence"] = json!(1);
    assert!(decoded(&value).successor(&manifest).is_err());
    value["sequence"] = json!(2);
    value["keyId"] = json!("rotated");
    let rotated = decoded(&value);
    rotated.successor(&manifest).unwrap();
}

#[test]
fn unlisted_identity_history_survives_removal_and_explicit_rename() {
    let prior = decoded(&fixture("repository"));
    let mut value = fixture("repository");
    value["sequence"] = json!(2);
    value["plugins"][0]["listed"] = json!(false);
    decoded(&value).successor(&prior).unwrap();
    value["plugins"][0]["url"] = json!("https://github.com/renamed/plugin");
    assert!(decoded(&value).successor(&prior).is_err());
    value["plugins"][0]["aliases"] = json!(["https://github.com/fixture/plugin"]);
    let renamed = decoded(&value);
    renamed.successor(&prior).unwrap();
    assert_eq!(
        evaluate(
            &renamed,
            &coordinate("https://github.com/renamed/plugin", false).unwrap(),
            &proof(),
            NOW
        )
        .state,
        "verified"
    );
}
