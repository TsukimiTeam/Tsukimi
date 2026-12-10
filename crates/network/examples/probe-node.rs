use std::{
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use tsukimi_network::{
    Downloader, NetworkSettings, ProxyCredentials, ProxyEndpoint, ProxyMode, ProxySettings,
    SourceCategory,
};

#[tokio::main]
async fn main() -> ExitCode {
    let selected = std::env::args().nth(1).unwrap_or_else(|| "auto".to_owned());
    let proxy = match selected.as_str() {
        "auto" => ProxySettings::default(),
        "system" => ProxySettings {
            mode: ProxyMode::System,
            endpoint: None,
        },
        "direct" => ProxySettings {
            mode: ProxyMode::Direct,
            endpoint: None,
        },
        "http7890" | "socks7890" => ProxySettings {
            mode: ProxyMode::Manual,
            endpoint: Some(ProxyEndpoint {
                url: format!(
                    "{}://127.0.0.1:7890",
                    if selected == "http7890" {
                        "http"
                    } else {
                        "socks5h"
                    }
                ),
                credential_id: None,
            }),
        },
        _ => {
            eprintln!("Expected auto, system, direct, http7890 or socks7890");
            return ExitCode::from(2);
        }
    };
    let temporary = match tempfile::Builder::new()
        .prefix("tsukimi-network-live-")
        .tempdir()
    {
        Ok(temporary) => temporary,
        Err(_) => return ExitCode::FAILURE,
    };
    let downloader = match Downloader::new(
        temporary.path().join("cache"),
        NetworkSettings {
            proxy,
            ..NetworkSettings::default()
        },
        ProxyCredentials::default(),
    ) {
        Ok(downloader) => downloader,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let cancellation = Arc::new(AtomicBool::new(false));
    let timer = cancellation.clone();
    let deadline = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(25)).await;
        timer.store(true, Ordering::Release);
    });
    let result = downloader
        .probe(
            "https://nodejs.org/dist/index.json",
            SourceCategory::Node,
            cancellation,
        )
        .await;
    deadline.abort();
    match result {
        Ok(probe) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&probe).expect("Probe serializes")
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&error).expect("Network error serializes")
            );
            ExitCode::FAILURE
        }
    }
}
