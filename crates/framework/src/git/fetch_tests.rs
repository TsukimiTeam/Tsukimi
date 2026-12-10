use super::*;

#[tokio::test]
#[ignore = "run tests/phase10/install-relay-git.py for the isolated Git Smart HTTP server"]
async fn loopback_install_relay_preserves_git_origin_and_exact_pin() {
    let relay = std::env::var("TSUKIMI_TEST_INSTALL_RELAY").unwrap();
    let commit = std::env::var("TSUKIMI_TEST_INSTALL_PIN").unwrap();
    let settings = tsukimi_network::NetworkSettings {
        github_install_relay: Some(tsukimi_network::InstallRelay {
            prefix: relay.clone(),
            address: None,
        }),
        ..Default::default()
    };
    let git = GitExecutable::new(std::env::var_os("TSUKIMI_FRAMEWORK_GIT").unwrap().into())
        .unwrap()
        .with_install_network(settings)
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let project = ProjectRoot::open(dir.path()).unwrap();
    let original = "https://github.com/fixture/relay-test.git";
    let cancel = CancellationToken::new();
    let history = git
        .fetch_sources(&project, original, &commit, &[original], &cancel)
        .await
        .unwrap();
    assert!(history.is_empty());
    assert_eq!(git.transfers(), [format!("{relay}/{original}")]);
    for (args, expected) in [
        (["remote", "get-url", "origin"], original),
        (
            ["rev-parse", "--verify", "FETCH_HEAD^{commit}"],
            commit.as_str(),
        ),
    ] {
        assert_eq!(
            git.run(project.path(), args, None, &cancel)
                .await
                .unwrap()
                .trim(),
            expected
        );
    }
}

#[test]
fn curl_disconnect_is_not_a_certificate_error_or_a_missing_ref() {
    for (diagnostic, expected) in [
        (
            "RPC failed; curl 56 schannel: server closed abruptly (missing close_notify)\nfatal: early EOF",
            "GIT_TRANSFER_FAILED",
        ),
        (
            "RPC failed; curl 60 schannel: SEC_E_UNTRUSTED_ROOT",
            "GIT_TLS_FAILED",
        ),
        ("curl 28 Operation too slow", "GIT_NETWORK_TIMEOUT"),
        (
            "fatal: Unable to create '.git/shallow.lock': File exists.",
            "GIT_LOCK_CONFLICT",
        ),
        (
            "remote error: upload-pack: not our ref",
            "GIT_REF_NOT_FOUND",
        ),
        (
            "fatal: CONNECT tunnel failed, response 503",
            "GIT_NETWORK_UNAVAILABLE",
        ),
        (
            "fatal: CONNECT tunnel failed, response 407",
            "GIT_ACCESS_DENIED",
        ),
    ] {
        assert_eq!(diagnostic_label(&[], diagnostic.as_bytes()), expected);
    }
}

#[tokio::test]
#[ignore = "uses real HTTPS Git and a second public repository lacking the requested commit"]
async fn mirror_without_pin_falls_back_without_changing_origin() {
    use crate::{FrameworkProvider, framework_info};
    let git =
        GitExecutable::new(std::env::var_os("TSUKIMI_FRAMEWORK_GIT").unwrap().into()).unwrap();
    let official = framework_info(FrameworkProvider::Miao);
    let independent = "https://github.com/YunzaiDocs/Yunzai-Docs.git";
    let temp = tempfile::tempdir().unwrap();
    let project = ProjectRoot::open(temp.path()).unwrap();
    let cancel = CancellationToken::new();
    let history = git
        .fetch_sources(
            &project,
            &official.repository,
            &official.commit,
            &[independent, &official.repository],
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(history, ["1:mirror:GIT_REF_NOT_FOUND"]);
    for (arguments, expected) in [
        (["remote", "get-url", "origin"], &official.repository),
        (
            ["rev-parse", "--verify", "FETCH_HEAD^{commit}"],
            &official.commit,
        ),
    ] {
        assert_eq!(
            git.run(project.path(), arguments, None, &cancel)
                .await
                .unwrap()
                .trim(),
            expected
        );
    }
}
