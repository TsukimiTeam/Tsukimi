use crate::{
    ErrorKind, NetworkError, NetworkSettings, ProxyCredentials, ProxyEndpoint, Result,
    SourceCategory,
    error::{request_error, status_error},
    proxy::{ClientPolicy, Route},
};
use reqwest::{StatusCode, header};
use serde::{Deserialize, Serialize};
use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataValidators {
    pub url: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}
pub struct MetadataResponse {
    pub bytes: Option<Vec<u8>>,
    pub validators: MetadataValidators,
}

pub struct PublicRoute {
    pub host: String,
    pub proxy: Option<String>,
    pub addresses: Vec<SocketAddr>,
}

fn unsafe_destination() -> NetworkError {
    NetworkError::new(
        ErrorKind::InvalidRequest,
        "Public metadata requires a permitted, non-local HTTPS destination",
    )
}
pub(crate) fn public_ip(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => {
            let [first, second, third, _] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_documentation()
                || ip.is_multicast()
                || first == 0
                || first >= 224
                || first == 100 && (64..128).contains(&second)
                || first == 192 && second == 0
                || first == 192 && second == 88 && third == 99
                || first == 198 && (18..=19).contains(&second))
        }
        IpAddr::V6(ip) => {
            let parts = ip.segments();
            (parts[0] & 0xe000) == 0x2000
                && parts[0] != 0x2002
                && !(parts[0] == 0x2001 && (parts[1] < 0x200 || parts[1] == 0xdb8))
                && !(parts[0] == 0x3fff && parts[1] < 0x1000)
        }
    }
}

pub async fn public_route(
    settings: &NetworkSettings,
    category: SourceCategory,
    url: &str,
    attempt: usize,
) -> Result<PublicRoute> {
    route_for(settings, category, url, attempt, false).await
}

async fn route_for(
    settings: &NetworkSettings,
    category: SourceCategory,
    url: &str,
    attempt: usize,
    gitee_redirect: bool,
) -> Result<PublicRoute> {
    if !(1..=3).contains(&attempt) {
        return Err(unsafe_destination());
    }
    let target = ClientPolicy::default().url(url)?;
    let host = target.domain().ok_or_else(unsafe_destination)?;
    if target.port().is_some()
        || !host.contains('.')
        || host.ends_with('.')
        || target.query().is_some_and(|query| {
            !gitee_redirect && !matches!(query, "service=git-upload-pack" | "per_page=1")
        })
    {
        return Err(unsafe_destination());
    }
    let known = matches!(
        host,
        "github.com" | "api.github.com" | "raw.githubusercontent.com" | "gitee.com" | "gitcode.com"
    ) || gitee_redirect;
    let proxy = if known {
        settings.selected_proxy(category, url, attempt - 1)?
    } else {
        None
    };
    let addresses = if proxy.is_none() {
        let addresses: Vec<_> =
            tokio::time::timeout(Duration::from_secs(5), tokio::net::lookup_host((host, 443)))
                .await
                .map_err(|_| {
                    NetworkError::new(ErrorKind::Timeout, "Public name resolution timed out")
                })?
                .map_err(|_| {
                    NetworkError::new(ErrorKind::Connection, "Public name resolution failed")
                })?
                .collect();
        if addresses.is_empty()
            || addresses.len() > 64
            || !addresses.iter().all(|addr| public_ip(addr.ip()))
        {
            if known
                && settings
                    .source_proxies
                    .get(&category)
                    .unwrap_or(&settings.proxy)
                    .mode
                    == crate::ProxyMode::Auto
            {
                return Err(NetworkError::new(
                    ErrorKind::Connection,
                    "Direct DNS is not publicly routable; the configured automatic proxy may be tried within the same budget",
                ));
            }
            return Err(unsafe_destination());
        }
        addresses
    } else {
        Vec::new()
    };
    Ok(PublicRoute {
        host: host.to_owned(),
        proxy,
        addresses,
    })
}

pub async fn read_metadata_once(
    settings: &NetworkSettings,
    url: &str,
    previous: Option<&MetadataValidators>,
    attempt: usize,
    limit: usize,
) -> Result<MetadataResponse> {
    if limit == 0 || limit > 4 * 1024 * 1024 {
        return Err(unsafe_destination());
    }
    let mut response = metadata_request(settings, url, previous, attempt, false).await?;
    if response.status().is_redirection() && response.status() != StatusCode::NOT_MODIFIED {
        let origin = reqwest::Url::parse(url).map_err(|_| unsafe_destination())?;
        let location = response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(unsafe_destination)?;
        let target = gitee_raw_redirect(&origin, location).ok_or_else(unsafe_destination)?;
        response = metadata_request(settings, target.as_str(), None, attempt, true).await?;
    }
    bounded_metadata(response, url, previous, limit).await
}

async fn bounded_metadata(
    mut response: reqwest::Response,
    url: &str,
    previous: Option<&MetadataValidators>,
    limit: usize,
) -> Result<MetadataResponse> {
    let conditional = previous.filter(|entry| {
        entry.url == url && (entry.etag.is_some() || entry.last_modified.is_some())
    });
    if response.status() == StatusCode::NOT_MODIFIED
        && let Some(entry) = conditional
    {
        return Ok(MetadataResponse {
            bytes: None,
            validators: entry.clone(),
        });
    }
    if response.status() != StatusCode::OK {
        return Err(status_error(response.status()));
    }
    let bounded = |key| {
        response
            .headers()
            .get(key)
            .and_then(|value| value.to_str().ok())
            .filter(|value| value.len() <= 512)
            .map(str::to_owned)
    };
    let validators = MetadataValidators {
        url: url.to_owned(),
        etag: bounded(header::ETAG),
        last_modified: bounded(header::LAST_MODIFIED),
    };
    let size_error = || {
        NetworkError::new(
            ErrorKind::SizeMismatch,
            "Public metadata exceeds the response limit",
        )
    };
    if response
        .content_length()
        .is_some_and(|bytes| bytes > limit as u64)
    {
        return Err(size_error());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(request_error)? {
        if bytes.len().saturating_add(chunk.len()) > limit {
            return Err(size_error());
        }
        bytes.extend_from_slice(&chunk)
    }
    Ok(MetadataResponse {
        bytes: Some(bytes),
        validators,
    })
}

/// Returns whether the bytes came through the user-configured installation relay.
pub async fn read_install_once(
    settings: &NetworkSettings,
    url: &str,
    attempt: usize,
    limit: usize,
) -> Result<(MetadataResponse, bool)> {
    if !(1..=3).contains(&attempt) || !(1..=4 * 1024 * 1024).contains(&limit) {
        return Err(unsafe_destination());
    }
    if attempt == 1
        && let Some(relay) = &settings.github_install_relay
        && let Some(target) = relay.transport_url(url)?
    {
        let route = relay.route().await?;
        let client = ClientPolicy::default().build_client(
            &Route::Direct,
            &ProxyCredentials::default(),
            true,
            Some((&route.host, &route.addresses)),
        )?;
        let response = client
            .get(target.clone())
            .send()
            .await
            .map_err(request_error)?;
        if !response.status().is_success() {
            return Err(crate::relay::install_status_error(response.status(), true));
        }
        if url.ends_with("/info/refs?service=git-upload-pack")
            && !response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|h| h.to_str().ok())
                .is_some_and(|t| {
                    t.split(';').next() == Some("application/x-git-upload-pack-advertisement")
                })
        {
            return Err(NetworkError::new(
                ErrorKind::Connection,
                "Relay does not provide Git Smart HTTP",
            ));
        }
        return Ok((
            bounded_metadata(response, target.as_str(), None, limit).await?,
            true,
        ));
    }
    Ok((
        read_metadata_once(settings, url, None, attempt, limit).await?,
        false,
    ))
}

fn gitee_raw_redirect(origin: &reqwest::Url, location: &str) -> Option<reqwest::Url> {
    if origin.host_str() != Some("gitee.com")
        || !origin
            .path()
            .split('/')
            .nth(3)
            .is_some_and(|part| part == "raw")
    {
        return None;
    }
    let target = ClientPolicy::default().url(location).ok()?;
    if target.host_str() != Some("raw.giteeusercontent.com")
        || target.port().is_some()
        || target.path() != origin.path()
    {
        return None;
    }
    let mut query = target.query_pairs();
    if !query
        .next()
        .is_some_and(|(key, value)| key == "signature" && !value.is_empty() && value.len() <= 1024)
        || query.next().is_some()
    {
        return None;
    }
    Some(target)
}

async fn metadata_request(
    settings: &NetworkSettings,
    url: &str,
    previous: Option<&MetadataValidators>,
    attempt: usize,
    gitee_redirect: bool,
) -> Result<reqwest::Response> {
    let route = route_for(
        settings,
        SourceCategory::Github,
        url,
        attempt,
        gitee_redirect,
    )
    .await?;
    let policy = ClientPolicy::default();
    let client = if let Some(url) = route.proxy {
        policy.build_client(
            &Route::Explicit(ProxyEndpoint {
                url,
                credential_id: None,
            }),
            &ProxyCredentials::default(),
            true,
            None,
        )?
    } else {
        policy.build_client(
            &Route::Direct,
            &ProxyCredentials::default(),
            true,
            Some((&route.host, &route.addresses)),
        )?
    };
    let mut request = client.get(url);
    let conditional = previous.filter(|entry| {
        entry.url == url && (entry.etag.is_some() || entry.last_modified.is_some())
    });
    if let Some(entry) = conditional {
        if let Some(etag) = &entry.etag {
            request = request.header(header::IF_NONE_MATCH, etag)
        }
        if let Some(modified) = &entry.last_modified {
            request = request.header(header::IF_MODIFIED_SINCE, modified)
        }
    }
    request.send().await.map_err(request_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_nonpublic_and_transition_ranges() {
        for value in [
            "127.0.0.1",
            "169.254.169.254",
            "100.64.1.2",
            "10.1.2.3",
            "198.18.0.1",
            "2001:db8::1",
            "::ffff:10.1.2.3",
            "2002:7f00:1::",
            "fc00::1",
            "224.0.0.1",
        ] {
            assert!(!public_ip(value.parse().unwrap()))
        }
        assert!(public_ip("1.1.1.1".parse().unwrap()));
    }
    #[test]
    fn permits_only_the_gitee_raw_path_on_its_own_delivery_host() {
        let origin =
            reqwest::Url::parse("https://gitee.com/example/plugin/raw/main/source.js").unwrap();
        assert!(gitee_raw_redirect(&origin,"https://raw.giteeusercontent.com/example/plugin/raw/main/source.js?signature=fixture").is_some());
        assert!(
            gitee_raw_redirect(
                &origin,
                "https://example.invalid/example/plugin/raw/main/source.js?signature=fixture"
            )
            .is_none()
        );
        assert!(gitee_raw_redirect(&origin,"https://raw.giteeusercontent.com/example/plugin/raw/other/source.js?signature=fixture").is_none());
    }
}
