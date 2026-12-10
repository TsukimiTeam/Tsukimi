use std::{
    io::Read,
    path::Path,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tsukimi_network::{
    ArtifactRequest, DownloadPhase, DownloadReceipt, DownloadSource, Downloader, NetworkSettings,
    ProxyCredentials, SourceCategory, SourceKind,
};

const MANIFEST_ID: &str = "node-24-14-1-win-x64";
const SOURCE: &str = "https://nodejs.org/dist/v24.14.1/node-v24.14.1-win-x64.zip";
const SHA256: &str = "6e50ce5498c0cebc20fd39ab3ff5df836ed2f8a31aa093cecad8497cff126d70";
const ARCHIVE_BYTES: u64 = 36_358_527;
const TEMPORARY_PREFIX: &str = "tsukimi-node-download-";

fn reviewed_request() -> Result<ArtifactRequest, &'static str> {
    let catalog: Value = serde_json::from_str(include_str!(
        "../../../manifests/runtimes/reviewed-manifests.json"
    ))
    .map_err(|_| "Reviewed manifest JSON is invalid")?;
    let manifest = catalog["manifests"]
        .as_array()
        .and_then(|manifests| {
            manifests
                .iter()
                .find(|manifest| manifest["id"] == MANIFEST_ID)
        })
        .ok_or("The pinned Node manifest is absent from the reviewed catalog")?;
    if manifest["provider"] != "node"
        || manifest["source"] != SOURCE
        || manifest["archiveBytes"] != ARCHIVE_BYTES
        || manifest["integrity"]["sha256"] != SHA256
    {
        return Err("Pinned Node archive values differ from the reviewed manifest");
    }
    Ok(ArtifactRequest {
        expected_sha256: SHA256.to_owned(),
        expected_size: ARCHIVE_BYTES,
        sources: vec![DownloadSource {
            url: SOURCE.to_owned(),
            kind: SourceKind::Official,
        }],
        category: SourceCategory::Node,
    })
}

fn receipt_json(receipt: &DownloadReceipt) -> Value {
    json!({
        "cacheFile":receipt.path.file_name().and_then(|name| name.to_str()),
        "sha256":receipt.sha256,
        "size":receipt.size,
        "attempts":receipt.attempts,
        "fromCache":receipt.from_cache,
        "resumedBytes":receipt.resumed_bytes,
    })
}

fn independent_digest(path: &Path) -> std::io::Result<(String, u64)> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 65_536];
    let mut total = 0_u64;
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
        total += count as u64;
    }
    Ok((format!("{:x}", hasher.finalize()), total))
}

async fn verify_download(cache: &Path) -> Result<(), &'static str> {
    let request = reviewed_request()?;
    if cache.exists() {
        return Err("Live download requires a new dedicated cache directory");
    }
    let downloader = Downloader::new(
        cache.to_owned(),
        NetworkSettings::default(),
        ProxyCredentials::default(),
    )
    .map_err(|_| "Production Downloader construction failed")?;
    let cancellation = Arc::new(AtomicBool::new(false));
    let timer_signal = cancellation.clone();
    let timer = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(120)).await;
        timer_signal.store(true, Ordering::Release);
    });
    println!(
        "{}",
        json!({"manifestId":MANIFEST_ID,"source":SOURCE,"expectedBytes":ARCHIVE_BYTES,
            "expectedSha256":SHA256,"proxyMode":"auto","cacheInitiallyAbsent":true})
    );
    let started = Instant::now();
    let result = downloader
        .download(&request, cancellation.clone(), |progress| {
            if matches!(
                progress.phase,
                DownloadPhase::WaitingRetry | DownloadPhase::Verifying | DownloadPhase::Complete
            ) {
                println!("{}", json!({"observedProgress":progress}));
            }
        })
        .await;
    timer.abort();
    let _ = timer.await;
    let receipt = result.map_err(|error| {
        println!("{}", json!({"downloadError":error}));
        "The real Node archive download failed"
    })?;
    if receipt.from_cache || receipt.attempts == 0 {
        return Err("Fresh dedicated cache did not yield a real network transfer");
    }
    let (observed_digest, observed_bytes) =
        independent_digest(&receipt.path).map_err(|_| "Independent archive read failed")?;
    if observed_digest != SHA256 || observed_bytes != ARCHIVE_BYTES {
        return Err("Independent archive digest or byte count differs from the reviewed manifest");
    }
    println!(
        "{}",
        json!({"downloadReceipt":receipt_json(&receipt),"elapsedMs":started.elapsed().as_millis(),
            "independentSha256":observed_digest,"independentBytes":observed_bytes})
    );
    let cached = downloader
        .download(&request, cancellation, |_| {})
        .await
        .map_err(|error| {
            println!("{}", json!({"cacheError":error}));
            "Revalidating the downloaded cache failed"
        })?;
    if !cached.from_cache
        || cached.attempts != 0
        || cached.sha256 != observed_digest
        || cached.size != observed_bytes
    {
        return Err("The revalidated cache receipt did not match the fresh archive");
    }
    println!("{}", json!({"verifiedCacheReceipt":receipt_json(&cached)}));
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    let parent = match std::env::temp_dir().canonicalize() {
        Ok(parent) => parent,
        Err(_) => return ExitCode::FAILURE,
    };
    let temporary = match tempfile::Builder::new()
        .prefix(TEMPORARY_PREFIX)
        .tempdir_in(&parent)
    {
        Ok(temporary) => temporary,
        Err(_) => return ExitCode::FAILURE,
    };
    let root = temporary.path().to_owned();
    let result = verify_download(&root.join("月见 下载 cache")).await;
    let safe_cleanup = root.parent() == Some(parent.as_path())
        && root
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(TEMPORARY_PREFIX))
        && root.canonicalize().is_ok_and(|resolved| resolved == root);
    if !safe_cleanup {
        let _retained_directory = temporary.keep();
        eprintln!("Refused cleanup because the dedicated temporary directory identity changed");
        return ExitCode::FAILURE;
    }
    let removed = temporary.close().is_ok() && !root.exists();
    println!("{}", json!({"privateTemporaryDirectoryRemoved":removed}));
    match result {
        Ok(()) if removed => ExitCode::SUCCESS,
        Ok(()) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
