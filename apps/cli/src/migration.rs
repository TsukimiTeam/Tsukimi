use std::{
    ffi::OsString,
    io::{self, Read},
    path::Path,
};

use serde::Deserialize;
use serde_json::json;
use tsukimi_local::{LocalRequest, request, resolve_root};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Ticket {
    migration_id: String,
    target_host_id: String,
    sha256: String,
    handoff_code: String,
}

pub(crate) async fn run(
    args: impl Iterator<Item = OsString>,
) -> Result<(), Box<dyn std::error::Error>> {
    let args = args.collect::<Vec<_>>();
    let [flag, root, action, remaining @ ..] = args.as_slice() else {
        return Err(usage().into());
    };
    if flag != "--data-dir" {
        return Err(usage().into());
    }
    let root = resolve_root(Some(Path::new(root)))?;
    let tokens = remaining
        .iter()
        .map(|value| value.to_str().ok_or_else(usage))
        .collect::<io::Result<Vec<_>>>()?;
    let (path, body) = match (action.to_str().unwrap_or_default(), tokens.as_slice()) {
        ("target", []) => ("migrations/target".into(), None),
        ("task", [task]) => (format!("tasks/{}", checked(task, 32)?), None),
        ("export", [id, host, "--confirm"]) => (
            format!("instances/{}/migration/export", checked(id, 32)?),
            Some(
                json!({"targetHostId":checked(host, 32)?,"confirmed":true,"confirmedOffline":true,"confirmedSensitive":true}),
            ),
        ),
        ("ticket", [id, "--confirm"]) => (
            format!("instances/{}/migration/ticket", checked(id, 32)?),
            Some(json!({"confirmedSensitive":true})),
        ),
        (mode @ ("preview" | "import"), ["--confirm"]) => {
            let mut bytes = Vec::new();
            io::stdin().take(4097).read_to_end(&mut bytes)?;
            if bytes.len() > 4096 {
                return Err(usage().into());
            }
            let ticket: Ticket =
                serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))?;
            checked(&ticket.target_host_id, 32)?;
            (
                "migrations/import".into(),
                Some(json!({"migrationId":checked(&ticket.migration_id, 32)?,
                "sha256":checked(&ticket.sha256, 64)?,"handoffCode":checked(&ticket.handoff_code, 32)?,
                "reviewOnly":mode == "preview","confirmed":true,"confirmedSensitive":true})),
            )
        }
        ("activate", [id, sha, "--confirm"]) => (
            format!("instances/{}/migration/activate", checked(id, 32)?),
            Some(
                json!({"sha256":checked(sha, 64)?,"confirmed":true,"confirmedPathsAndDependencies":true}),
            ),
        ),
        _ => return Err(usage().into()),
    };
    let key = if body.is_some() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        Some(format!("offline-migration-{}-{nonce}", std::process::id()))
    } else {
        None
    };
    let response = request(
        &root,
        LocalRequest {
            method: if body.is_some() { "POST" } else { "GET" }.into(),
            path: format!("/api/v1/{path}"),
            body,
            idempotency_key: key,
        },
    )
    .await?;
    if response.status >= 300 {
        eprintln!("{}", serde_json::to_string_pretty(&response.body)?);
        return Err(io::Error::other("Migration request not accepted").into());
    }
    println!("{}", serde_json::to_string_pretty(&response.body)?);
    Ok(())
}

fn checked(text: &str, length: usize) -> io::Result<&str> {
    if text.len() != length
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(usage());
    }
    Ok(text)
}

fn usage() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "migration --data-dir PATH target | export INSTANCE TARGET_HOST --confirm | ticket INSTANCE --confirm | preview --confirm (ticket on stdin) | import --confirm (ticket on stdin) | activate INSTANCE SHA256 --confirm | task TASK",
    )
}
