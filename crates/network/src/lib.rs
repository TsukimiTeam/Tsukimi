mod cache;
mod error;
mod metadata;
mod model;
mod proxy;
mod relay;
pub use relay::InstallRelay;

pub use error::{ErrorKind, NetworkError, Result};
pub use metadata::{
    MetadataResponse, MetadataValidators, PublicRoute, public_route, read_install_once,
    read_metadata_once,
};
pub use model::*;

use std::{
    future::Future,
    io::SeekFrom,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

use rand::Rng;
use reqwest::{Url, header};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use cache::CacheRoot;
use error::{request_error, status_error};
use proxy::{ClientPolicy, Route, redacted_origin, route_name};

#[derive(Clone)]
pub struct Downloader {
    cache: Arc<CacheRoot>,
    settings: NetworkSettings,
    credentials: ProxyCredentials,
    policy: Arc<ClientPolicy>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ResumeRecord {
    version: u8,
    sha256: String,
    size: u64,
    source_sha256: String,
    etag: String,
}

struct CacheNames {
    blob: String,
    partial: String,
    resume: String,
    lock: String,
}

impl CacheNames {
    fn new(digest: &str) -> Self {
        Self {
            blob: format!("{digest}.blob"),
            partial: format!("{digest}.part"),
            resume: format!("{digest}.resume"),
            lock: format!("{digest}.lock"),
        }
    }
}

struct AttemptFailure {
    error: NetworkError,
    retry_after: Option<Duration>,
}

struct AttemptContext<'context> {
    source: &'context Url,
    route: &'context Route,
    number: u8,
    relay: Option<&'context InstallRelay>,
}

impl From<NetworkError> for AttemptFailure {
    fn from(error: NetworkError) -> Self {
        Self {
            error,
            retry_after: None,
        }
    }
}

impl From<std::io::Error> for AttemptFailure {
    fn from(error: std::io::Error) -> Self {
        NetworkError::from(error).into()
    }
}

impl Downloader {
    pub fn new(
        cache_dir: PathBuf,
        settings: NetworkSettings,
        credentials: ProxyCredentials,
    ) -> Result<Self> {
        settings.validate()?;
        Ok(Self {
            cache: Arc::new(CacheRoot::new(cache_dir)?),
            settings,
            credentials,
            policy: Arc::new(ClientPolicy::default()),
        })
    }

    pub async fn download(
        &self,
        request: &ArtifactRequest,
        cancellation: Arc<AtomicBool>,
        progress: impl Fn(DownloadProgress) + Send + Sync,
    ) -> Result<DownloadReceipt> {
        self.download_sources(request, cancellation, progress, None)
            .await
    }

    pub async fn download_install_addon(
        &self,
        request: &ArtifactRequest,
        cancellation: Arc<AtomicBool>,
        progress: impl Fn(DownloadProgress) + Send + Sync,
    ) -> Result<DownloadReceipt> {
        self.download_sources(
            request,
            cancellation,
            progress,
            self.settings.github_install_relay.as_ref(),
        )
        .await
    }

    async fn download_sources(
        &self,
        request: &ArtifactRequest,
        cancellation: Arc<AtomicBool>,
        progress: impl Fn(DownloadProgress) + Send + Sync,
        relay: Option<&InstallRelay>,
    ) -> Result<DownloadReceipt> {
        check_cancelled(&cancellation)?;
        let sources = self.sources(request)?;
        let relay_url = request
            .sources
            .iter()
            .find(|src| src.kind == SourceKind::Official)
            .and_then(|src| relay.map(|r| r.transport_url(&src.url)))
            .transpose()?
            .flatten();
        if sources.is_empty() && relay_url.is_none() {
            return Err(NetworkError::new(
                ErrorKind::InvalidRequest,
                "No trusted artifact source matches the selected source policy",
            ));
        }
        let digest = request.expected_sha256.to_ascii_lowercase();
        let names = CacheNames::new(&digest);
        let _lock = self.cache.lock(&names.lock)?;
        if let Some(file) = self.cache.read(&names.blob)? {
            let (cached_digest, cached_size) = hash_file(&file, &cancellation).await?;
            if cached_digest != digest || cached_size != request.expected_size {
                drop(file);
                self.cache.remove(&names.blob)?;
                return Err(NetworkError::new(
                    ErrorKind::ChecksumMismatch,
                    "Cached content does not match the trusted artifact manifest",
                ));
            }
            progress(progress_value(
                DownloadPhase::Complete,
                request.expected_size,
                request.expected_size,
                0,
                "cache",
                None,
            ));
            return Ok(self.receipt(request, &names, 0, None, 0));
        }
        if let Some(file) = self.cache.staged(&names.partial)?
            && file.metadata()?.len() == request.expected_size
        {
            let (partial_digest, _) = hash_file(&file, &cancellation).await?;
            if partial_digest != digest {
                drop(file);
                self.discard_partial(&names)?;
                return Err(NetworkError::new(
                    ErrorKind::ChecksumMismatch,
                    "Completed partial content does not match the trusted artifact manifest",
                ));
            }
            self.cache.commit(&file, &names.partial, &names.blob)?;
            self.cache.remove(&names.resume)?;
            progress(progress_value(
                DownloadPhase::Complete,
                request.expected_size,
                request.expected_size,
                0,
                "cache",
                None,
            ));
            return Ok(self.receipt(request, &names, 0, None, request.expected_size));
        }
        let routes = self.routes(request.category);
        let mut route_index = 0;
        for attempt in 1..=3 {
            check_cancelled(&cancellation).map_err(|error| error.attempts(attempt - 1))?;
            let via_relay = relay_url
                .as_ref()
                .filter(|_| attempt == 1 || sources.is_empty());
            let index = (attempt - 1).saturating_sub(u8::from(relay_url.is_some()));
            let source = via_relay.unwrap_or_else(|| &sources[usize::from(index) % sources.len()]);
            let route = &routes[route_index];
            let result = self
                .transfer(
                    request,
                    &names,
                    AttemptContext {
                        source,
                        route,
                        number: attempt,
                        relay: relay.filter(|_| via_relay.is_some()),
                    },
                    &cancellation,
                    &progress,
                )
                .await;
            match result {
                Ok(resumed_bytes) => {
                    return Ok(self.receipt(request, &names, attempt, Some(source), resumed_bytes));
                }
                Err(failure) => {
                    let error = failure.error.attempts(attempt);
                    if matches!(
                        error.kind,
                        ErrorKind::ChecksumMismatch
                            | ErrorKind::SizeMismatch
                            | ErrorKind::InvalidResume
                    ) {
                        self.discard_partial(&names)?;
                    }
                    if !error.retryable
                        || attempt == 3
                        || failure
                            .retry_after
                            .is_some_and(|delay| delay > Duration::from_secs(60 * 60))
                    {
                        return Err(error);
                    }
                    if via_relay.is_none()
                        && matches!(error.kind, ErrorKind::Connection | ErrorKind::Timeout)
                        && route_index + 1 < routes.len()
                    {
                        route_index += 1;
                    }
                    let delay = self.retry_delay(attempt, failure.retry_after);
                    progress(progress_value(
                        DownloadPhase::WaitingRetry,
                        self.partial_size(&names)?,
                        request.expected_size,
                        attempt,
                        &redacted_origin(source),
                        None,
                    ));
                    cancellable(&cancellation, tokio::time::sleep(delay))
                        .await
                        .map_err(|error| error.attempts(attempt))?;
                }
            }
        }
        unreachable!("The bounded attempt loop always returns")
    }

    pub async fn probe(
        &self,
        target: &str,
        category: SourceCategory,
        cancellation: Arc<AtomicBool>,
    ) -> Result<NetworkProbe> {
        let target = self.policy.url(target)?;
        let routes = self.routes(category);
        let mut route_index = 0;
        for attempt in 1..=3 {
            check_cancelled(&cancellation).map_err(|error| error.attempts(attempt - 1))?;
            let route = &routes[route_index];
            let client = self.policy.client(route, &self.credentials)?;
            let started = Instant::now();
            let response = cancellable(&cancellation, client.head(target.clone()).send())
                .await
                .map_err(|error| error.attempts(attempt))?;
            let (error, retry_after) = match response {
                Ok(response) if response.status().is_success() => {
                    return Ok(NetworkProbe {
                        source: category,
                        target: redacted_origin(&target),
                        route: route_name(route),
                        status: response.status().as_u16(),
                        latency_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
                        attempts: attempt,
                    });
                }
                Ok(response) => (status_error(response.status()), retry_after(&response)),
                Err(error) => (request_error(error), None),
            };
            if !error.retryable
                || attempt == 3
                || retry_after.is_some_and(|delay| delay > Duration::from_secs(60 * 60))
            {
                return Err(error.attempts(attempt));
            }
            if matches!(error.kind, ErrorKind::Connection | ErrorKind::Timeout)
                && route_index + 1 < routes.len()
            {
                route_index += 1;
            }
            cancellable(
                &cancellation,
                tokio::time::sleep(self.retry_delay(attempt, retry_after)),
            )
            .await
            .map_err(|error| error.attempts(attempt))?;
        }
        unreachable!("The bounded probe loop always returns")
    }

    fn sources(&self, request: &ArtifactRequest) -> Result<Vec<Url>> {
        if request.expected_sha256.len() != 64
            || !request
                .expected_sha256
                .bytes()
                .all(|value| value.is_ascii_hexdigit())
            || request.expected_size == 0
            || request.expected_size > 64 * 1024 * 1024 * 1024
            || request.sources.is_empty()
            || request.sources.len() > 16
        {
            return Err(NetworkError::new(
                ErrorKind::InvalidRequest,
                "A trusted SHA-256, bounded size and one to sixteen sources are required",
            ));
        }
        let policy = self
            .settings
            .source_policies
            .get(&request.category)
            .copied()
            .unwrap_or(self.settings.source_policy);
        let mut sources = Vec::new();
        let overrides = self.settings.source_overrides.get(&request.category);
        for source in request
            .sources
            .iter()
            .chain(overrides.into_iter().flatten())
        {
            let url = self.policy.url(&source.url)?;
            let priority = match (policy, source.kind) {
                (SourcePolicy::Custom, SourceKind::Custom)
                | (SourcePolicy::MirrorFirst, SourceKind::Mirror)
                | (SourcePolicy::OfficialFirst | SourcePolicy::Auto, SourceKind::Official) => 0,
                (SourcePolicy::MirrorFirst, SourceKind::Official)
                | (SourcePolicy::OfficialFirst | SourcePolicy::Auto, SourceKind::Mirror) => 1,
                _ => continue,
            };
            sources.push((priority, url));
        }
        sources.sort_by_key(|(priority, _)| *priority);
        Ok(sources.into_iter().map(|(_, url)| url).collect())
    }

    fn routes(&self, category: SourceCategory) -> Vec<Route> {
        let routes = self.settings.routes(category);
        #[cfg(test)]
        let routes = self.policy.routes_override.clone().unwrap_or(routes);
        routes
    }

    fn receipt(
        &self,
        request: &ArtifactRequest,
        names: &CacheNames,
        attempts: u8,
        source: Option<&Url>,
        resumed_bytes: u64,
    ) -> DownloadReceipt {
        DownloadReceipt {
            path: self.cache.path.join(&names.blob),
            sha256: request.expected_sha256.to_ascii_lowercase(),
            size: request.expected_size,
            attempts,
            from_cache: source.is_none(),
            source_url: source.map(|url| url.as_str().to_owned()),
            resumed_bytes,
        }
    }

    fn retry_delay(&self, attempt: u8, retry_after: Option<Duration>) -> Duration {
        let jitter = rand::thread_rng().gen_range(0..=250);
        let delay =
            Duration::from_secs(if attempt == 1 { 2 } else { 5 }) + Duration::from_millis(jitter);
        #[cfg(test)]
        let delay = if self.policy.fast_retry {
            Duration::ZERO
        } else {
            delay
        };
        delay.max(retry_after.unwrap_or_default())
    }

    fn partial_size(&self, names: &CacheNames) -> Result<u64> {
        self.cache
            .read(&names.partial)?
            .map(|file| file.metadata().map(|metadata| metadata.len()))
            .transpose()
            .map(|size| size.unwrap_or(0))
            .map_err(NetworkError::from)
    }

    fn discard_partial(&self, names: &CacheNames) -> Result<()> {
        self.cache.remove(&names.partial)?;
        self.cache.remove(&names.resume)
    }

    async fn resume_record(&self, names: &CacheNames) -> Result<Option<ResumeRecord>> {
        let Some(file) = self.cache.read(&names.resume)? else {
            return Ok(None);
        };
        if file.metadata()?.len() > 16 * 1024 {
            return Ok(None);
        }
        let mut file = tokio::fs::File::from_std(file);
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).await?;
        Ok(serde_json::from_slice(&bytes).ok())
    }

    async fn write_resume(&self, names: &CacheNames, record: &ResumeRecord) -> Result<()> {
        let encoded = serde_json::to_vec(record).map_err(|_| {
            NetworkError::new(
                ErrorKind::Protocol,
                "Could not encode download resume metadata",
            )
        })?;
        let mut file = tokio::fs::File::from_std(self.cache.write(&names.resume)?);
        file.set_len(0).await?;
        file.write_all(&encoded).await?;
        file.sync_all().await?;
        Ok(())
    }

    async fn transfer(
        &self,
        request: &ArtifactRequest,
        names: &CacheNames,
        context: AttemptContext<'_>,
        cancellation: &AtomicBool,
        progress: &(impl Fn(DownloadProgress) + Send + Sync),
    ) -> std::result::Result<u64, AttemptFailure> {
        let AttemptContext {
            source,
            route,
            number: attempt,
            relay,
        } = context;
        let source_digest = sha256(source.as_str().as_bytes());
        let previous = self.resume_record(names).await?;
        let partial_size = self.partial_size(names)?;
        let previous = previous.filter(|record| {
            record.version == 1
                && record.sha256.eq_ignore_ascii_case(&request.expected_sha256)
                && record.size == request.expected_size
                && record.source_sha256 == source_digest
                && strong_etag(&record.etag)
                && partial_size > 0
                && partial_size < request.expected_size
        });
        let mut offset = if previous.is_some() { partial_size } else { 0 };
        if self.cache.available_space()? < request.expected_size - offset {
            return Err(NetworkError::new(
                ErrorKind::DiskFull,
                "The download cache has insufficient free space",
            )
            .into());
        }
        let client = if let Some(relay) = relay {
            let route = relay.route().await?;
            self.policy.build_client(
                &Route::Direct,
                &ProxyCredentials::default(),
                true,
                Some((&route.host, &route.addresses)),
            )?
        } else {
            self.policy.client(route, &self.credentials)?
        };
        let mut builder = client
            .get(source.clone())
            .header(header::ACCEPT_ENCODING, "identity");
        if let Some(record) = &previous {
            builder = builder
                .header(header::RANGE, format!("bytes={offset}-"))
                .header(header::IF_RANGE, &record.etag);
        }
        let mut response = cancellable(cancellation, builder.send())
            .await?
            .map_err(request_error)?;
        if !response.status().is_success() {
            return Err(AttemptFailure {
                error: relay::install_status_error(response.status(), relay.is_some()),
                retry_after: retry_after(&response),
            });
        }
        let etag = response
            .headers()
            .get(header::ETAG)
            .and_then(|value| value.to_str().ok())
            .filter(|value| strong_etag(value))
            .map(str::to_owned);
        if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
            let range = response
                .headers()
                .get(header::CONTENT_RANGE)
                .and_then(|value| value.to_str().ok());
            if offset == 0
                || !valid_range(range, offset, request.expected_size)
                || previous.as_ref().map(|record| &record.etag) != etag.as_ref()
            {
                return Err(NetworkError::new(
                    ErrorKind::InvalidResume,
                    "The source returned an invalid Range or changed ETag",
                )
                .into());
            }
        } else if response.status() == reqwest::StatusCode::OK {
            offset = 0;
        } else {
            return Err(NetworkError::new(
                ErrorKind::Protocol,
                "The source did not return an artifact response",
            )
            .into());
        }
        if response
            .headers()
            .get(header::CONTENT_ENCODING)
            .is_some_and(|value| value != "identity")
        {
            return Err(NetworkError::new(
                ErrorKind::Protocol,
                "Encoded artifact responses are not accepted",
            )
            .into());
        }
        if let Some(length) = response.content_length()
            && length != request.expected_size - offset
        {
            return Err(NetworkError::new(
                ErrorKind::SizeMismatch,
                "The source size differs from the trusted artifact size",
            )
            .into());
        }
        if self.cache.available_space()? < request.expected_size - offset {
            return Err(NetworkError::new(
                ErrorKind::DiskFull,
                "The download cache has insufficient free space",
            )
            .into());
        }
        let resumable = etag.is_some();
        if let Some(etag) = etag {
            self.write_resume(
                names,
                &ResumeRecord {
                    version: 1,
                    sha256: request.expected_sha256.to_ascii_lowercase(),
                    size: request.expected_size,
                    source_sha256: source_digest,
                    etag,
                },
            )
            .await?;
        } else {
            self.cache.remove(&names.resume)?;
        }
        let mut output = tokio::fs::File::from_std(self.cache.write(&names.partial)?);
        output.set_len(offset).await?;
        output.seek(SeekFrom::Start(offset)).await?;
        let started = Instant::now();
        let mut received = offset;
        let origin = redacted_origin(source);
        let transfer_result: Result<()> = async {
            progress(progress_value(
                DownloadPhase::Downloading,
                received,
                request.expected_size,
                attempt,
                &origin,
                None,
            ));
            loop {
                let chunk = cancellable(cancellation, response.chunk())
                    .await?
                    .map_err(request_error)?;
                let Some(chunk) = chunk else {
                    break;
                };
                let length = u64::try_from(chunk.len()).map_err(|_| {
                    NetworkError::new(
                        ErrorKind::SizeMismatch,
                        "The source exceeded the trusted artifact size",
                    )
                })?;
                if received.saturating_add(length) > request.expected_size {
                    return Err(NetworkError::new(
                        ErrorKind::SizeMismatch,
                        "The source exceeded the trusted artifact size",
                    ));
                }
                output.write_all(&chunk).await?;
                received += length;
                let seconds = started.elapsed().as_secs_f64();
                let speed = if seconds > 0.0 {
                    Some((received - offset) as f64 / seconds)
                } else {
                    None
                };
                progress(progress_value(
                    DownloadPhase::Downloading,
                    received,
                    request.expected_size,
                    attempt,
                    &origin,
                    speed,
                ));
            }
            if received != request.expected_size {
                return Err(NetworkError::new(
                    ErrorKind::SizeMismatch,
                    "The source ended before the trusted artifact size",
                ));
            }
            check_cancelled(cancellation)?;
            Ok(())
        }
        .await;
        output.sync_all().await?;
        drop(output);
        if let Err(error) = transfer_result {
            if !resumable {
                self.discard_partial(names)?;
            }
            return Err(error.into());
        }
        progress(progress_value(
            DownloadPhase::Verifying,
            received,
            request.expected_size,
            attempt,
            &origin,
            None,
        ));
        let file = self.cache.staged(&names.partial)?.ok_or_else(|| {
            NetworkError::new(
                ErrorKind::UnsafePath,
                "The download staging file disappeared",
            )
        })?;
        let (actual_digest, actual_size) = hash_file(&file, cancellation).await?;
        if actual_digest != request.expected_sha256.to_ascii_lowercase()
            || actual_size != request.expected_size
        {
            return Err(NetworkError::new(
                ErrorKind::ChecksumMismatch,
                "Downloaded content does not match the trusted SHA-256",
            )
            .into());
        }
        check_cancelled(cancellation)?;
        self.cache.commit(&file, &names.partial, &names.blob)?;
        self.cache.remove(&names.resume)?;
        progress(progress_value(
            DownloadPhase::Complete,
            received,
            request.expected_size,
            attempt,
            &origin,
            None,
        ));
        Ok(offset)
    }
}

fn progress_value(
    phase: DownloadPhase,
    downloaded_bytes: u64,
    total_bytes: u64,
    attempt: u8,
    source: &str,
    bytes_per_second: Option<f64>,
) -> DownloadProgress {
    DownloadProgress {
        phase,
        downloaded_bytes,
        total_bytes,
        bytes_per_second,
        eta_seconds: bytes_per_second.filter(|speed| *speed > 0.0).map(|speed| {
            (total_bytes.saturating_sub(downloaded_bytes) as f64 / speed).ceil() as u64
        }),
        attempt,
        source: source.to_owned(),
    }
}

fn retry_after(response: &reqwest::Response) -> Option<Duration> {
    let value = response.headers().get(header::RETRY_AFTER)?.to_str().ok()?;
    if let Ok(seconds) = value.parse::<u64>() {
        Some(Duration::from_secs(seconds))
    } else {
        httpdate::parse_http_date(value)
            .ok()?
            .duration_since(SystemTime::now())
            .ok()
    }
}

fn valid_range(value: Option<&str>, offset: u64, total: u64) -> bool {
    let Some(value) = value.and_then(|value| value.strip_prefix("bytes ")) else {
        return false;
    };
    let Some((range, size)) = value.split_once('/') else {
        return false;
    };
    let Some((start, end)) = range.split_once('-') else {
        return false;
    };
    start.parse::<u64>().ok() == Some(offset)
        && end.parse::<u64>().ok() == total.checked_sub(1)
        && size.parse::<u64>().ok() == Some(total)
}

fn strong_etag(value: &str) -> bool {
    value.len() >= 2
        && value.len() <= 512
        && value.starts_with('"')
        && value.ends_with('"')
        && value.as_bytes()[1..value.len() - 1]
            .iter()
            .all(|character| matches!(character, 0x21 | 0x23..=0x7e))
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

async fn hash_file(file: &std::fs::File, cancellation: &AtomicBool) -> Result<(String, u64)> {
    let mut file = tokio::fs::File::from_std(file.try_clone()?);
    let mut digest = Sha256::new();
    let mut bytes = vec![0_u8; 256 * 1024];
    let mut length = 0;
    loop {
        check_cancelled(cancellation)?;
        let count = file.read(&mut bytes).await?;
        if count == 0 {
            break;
        }
        digest.update(&bytes[..count]);
        length += count as u64;
    }
    Ok((format!("{:x}", digest.finalize()), length))
}

fn check_cancelled(cancellation: &AtomicBool) -> Result<()> {
    if cancellation.load(Ordering::Acquire) {
        Err(NetworkError::cancelled())
    } else {
        Ok(())
    }
}

async fn cancellable<Value>(
    cancellation: &AtomicBool,
    future: impl Future<Output = Value>,
) -> Result<Value> {
    check_cancelled(cancellation)?;
    tokio::select! {
        result = future => Ok(result),
        () = async {
            while !cancellation.load(Ordering::Acquire) {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        } => Err(NetworkError::cancelled()),
    }
}

#[cfg(test)]
mod tests;
