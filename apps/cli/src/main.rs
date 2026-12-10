use std::{env, ffi::OsString, io, path::PathBuf};
use tsukimi_local::{LocalRequest, request, resolve_root};

#[cfg(windows)]
mod migration;
#[cfg(windows)]
mod server_update;
mod update;
mod verify_files;

fn health_arguments(mut arguments: impl Iterator<Item = OsString>) -> io::Result<Option<PathBuf>> {
    let root = match arguments.next() {
        None => None,
        Some(flag) if flag == "--data-dir" => {
            Some(PathBuf::from(arguments.next().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "missing data directory")
            })?))
        }
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unknown argument",
            ));
        }
    };
    if arguments.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "too many arguments",
        ));
    }
    Ok(root)
}

async fn health(
    arguments: impl Iterator<Item = OsString>,
) -> Result<(), Box<dyn std::error::Error>> {
    let root = resolve_root(health_arguments(arguments)?.as_deref())?;
    let response = request(
        &root,
        LocalRequest {
            method: "GET".into(),
            path: "/api/v1/health".into(),
            body: None,
            idempotency_key: None,
        },
    )
    .await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    if response.status != 200 {
        std::process::exit(1);
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = env::args_os().skip(1);
    match arguments.next().as_deref().and_then(|value| value.to_str()) {
        Some("health") => health(arguments).await,
        Some("verify-manager-update") => {
            let verified = update::verify(arguments)?;
            println!("{}", serde_json::to_string_pretty(&verified)?);
            Ok(())
        }
        #[cfg(windows)]
        Some("apply-server-update") => server_update::apply(arguments).await,
        #[cfg(windows)]
        Some("run-updated-server") => server_update::run(arguments).await,
        #[cfg(windows)]
        Some("migration") => migration::run(arguments).await,
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, update::USAGE).into()),
    }
}
