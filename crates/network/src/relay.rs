use crate::{ErrorKind, NetworkError, PublicRoute, Result, metadata::public_ip};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    time::Duration,
};

/// This prefix and optional private IP are authorized on the local IPC transport.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstallRelay {
    pub prefix: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<IpAddr>,
}

fn invalid() -> NetworkError {
    NetworkError::new(
        ErrorKind::InvalidRequest,
        "Invalid GitHub installation relay or address",
    )
}

pub(crate) fn install_status_error(status: reqwest::StatusCode, via_relay: bool) -> NetworkError {
    if via_relay && matches!(status.as_u16(), 404 | 405 | 415 | 501) {
        NetworkError::new(
            ErrorKind::Connection,
            "The installation relay does not provide this endpoint",
        )
    } else {
        crate::error::status_error(status)
    }
}

fn private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback(),
        IpAddr::V6(ip) => ip.is_unique_local() || ip.is_loopback(),
    }
}

impl InstallRelay {
    fn endpoint(&self) -> Result<Url> {
        if self.prefix.len() > 2048
            || self
                .prefix
                .chars()
                .any(|c| c.is_control() || c.is_whitespace())
            || self.prefix.contains(['\\', '%', '@', '?', '#'])
            || self.prefix.split('/').any(|p| matches!(p, "." | ".."))
        {
            return Err(invalid());
        }
        let url = Url::parse(&self.prefix).map_err(|_| invalid())?;
        let host = url.host_str().ok_or_else(invalid)?.trim_matches(['[', ']']);
        let literal = host.parse::<IpAddr>().ok();
        let loopback = host == "localhost" || literal.is_some_and(|ip| ip.is_loopback());
        if !(url.scheme() == "https" || url.scheme() == "http" && loopback)
            || url.port_or_known_default().is_none_or(|p| p == 0)
            || url.path_segments().is_none_or(|mut parts| {
                !parts.all(|part| {
                    part.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b))
                })
            })
            || literal.is_some_and(|ip| !(private(ip) || public_ip(ip)))
            || self
                .address
                .is_some_and(|ip| !private(ip) || literal.is_some() || host == "localhost")
        {
            return Err(invalid());
        }
        Ok(url)
    }

    pub fn validate(&self) -> Result<()> {
        self.endpoint().map(|_| ())
    }

    /// Called only for provider-generated repository, refs, Raw or release asset URLs.
    pub fn transport_url(&self, original: &str) -> Result<Option<Url>> {
        let origin = Url::parse(original).map_err(|_| invalid())?;
        if origin.scheme() != "https"
            || origin.port().is_some()
            || !origin.username().is_empty()
            || origin.password().is_some()
            || origin.fragment().is_some()
        {
            return Ok(None);
        }
        let parts: Vec<_> = origin.path().trim_start_matches('/').split('/').collect();
        let valid = match origin.host_str() {
            Some("github.com") => match parts.as_slice() {
                [_, repo] => repo.ends_with(".git") && origin.query().is_none(),
                [_, repo, "info", "refs"] => {
                    repo.ends_with(".git") && origin.query() == Some("service=git-upload-pack")
                }
                [_, _, "releases", "download", _, _, ..] => origin.query().is_none(),
                _ => false,
            },
            Some("raw.githubusercontent.com") => parts.len() >= 4 && origin.query().is_none(),
            _ => false,
        };
        if !valid {
            return Ok(None);
        }
        let prefix = self.endpoint()?;
        Url::parse(&format!(
            "{}/{}",
            prefix.as_str().trim_end_matches('/'),
            origin
        ))
        .map(Some)
        .map_err(|_| invalid())
    }

    pub async fn route(&self) -> Result<PublicRoute> {
        let prefix = self.endpoint()?;
        let host = prefix
            .host_str()
            .ok_or_else(invalid)?
            .trim_matches(['[', ']']);
        let port = prefix.port_or_known_default().ok_or_else(invalid)?;
        let literal = host
            .parse()
            .ok()
            .or(self.address)
            .or_else(|| (host == "localhost").then_some(IpAddr::V4(Ipv4Addr::LOCALHOST)));
        let addresses = if let Some(ip) = literal {
            vec![SocketAddr::new(ip, port)]
        } else {
            let resolved: Vec<_> = tokio::time::timeout(
                Duration::from_secs(5),
                tokio::net::lookup_host((host, port)),
            )
            .await
            .map_err(|_| NetworkError::new(ErrorKind::Timeout, "Relay DNS timed out"))?
            .map_err(|_| NetworkError::new(ErrorKind::Connection, "Relay DNS failed"))?
            .take(65)
            .collect();
            if resolved.is_empty()
                || resolved.len() > 64
                || resolved.iter().any(|a| !public_ip(a.ip()))
            {
                return Err(invalid());
            }
            resolved
        };
        Ok(PublicRoute {
            host: host.into(),
            addresses,
            proxy: None,
        })
    }
}
