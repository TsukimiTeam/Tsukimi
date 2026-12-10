use std::time::Duration;

use reqwest::{Client, Url, redirect};

use crate::{
    ErrorKind, NetworkError, NetworkSettings, ProxyCredentials, ProxyEndpoint, ProxyMode,
    ProxySettings, Result, SourceCategory,
};

#[derive(Clone)]
pub(crate) enum Route {
    System,
    Direct,
    Explicit(ProxyEndpoint),
}

impl NetworkSettings {
    pub fn git_proxy(&self, destination: &str, route_index: usize) -> Result<Option<String>> {
        self.selected_proxy(SourceCategory::Git, destination, route_index)
    }

    pub(crate) fn selected_proxy(
        &self,
        category: SourceCategory,
        destination: &str,
        route_index: usize,
    ) -> Result<Option<String>> {
        let routes = self.routes(category);
        match routes.get(route_index).or_else(|| routes.last()) {
            Some(Route::System) => {
                let uri = destination.parse().map_err(|_| invalid_source())?;
                let matched =
                    hyper_util::client::proxy::matcher::Matcher::from_system().intercept(&uri);
                let Some(proxy) = matched else {
                    return Ok(None);
                };
                if proxy.basic_auth().is_some() || proxy.raw_auth().is_some() {
                    return Err(invalid_proxy());
                }
                let url = proxy.uri().to_string();
                let endpoint = ProxyEndpoint {
                    url: url.clone(),
                    credential_id: None,
                };
                validate_proxy(&ProxySettings {
                    mode: ProxyMode::Manual,
                    endpoint: Some(endpoint),
                })?;
                Ok(Some(url))
            }
            Some(Route::Explicit(endpoint)) if endpoint.credential_id.is_none() => {
                Ok(Some(endpoint.url.clone()))
            }
            Some(Route::Direct) => Ok(None),
            _ => Err(invalid_proxy()),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if let Some(relay) = &self.github_install_relay {
            relay.validate()?;
        }
        validate_proxy(&self.proxy)?;
        for proxy in self.source_proxies.values() {
            validate_proxy(proxy)?;
        }
        for sources in self.source_overrides.values() {
            if sources.len() > 8 {
                return Err(invalid_source());
            }
            for source in sources {
                let url = ClientPolicy::default().url(&source.url)?;
                if url.query().is_some() {
                    return Err(NetworkError::new(
                        ErrorKind::InvalidRequest,
                        "Configured artifact URLs must not contain query credentials",
                    ));
                }
                if source.kind == crate::SourceKind::Official {
                    return Err(NetworkError::new(
                        ErrorKind::InvalidRequest,
                        "A configured source cannot claim to be an official provider source",
                    ));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn routes(&self, category: SourceCategory) -> Vec<Route> {
        let settings = self.source_proxies.get(&category).unwrap_or(&self.proxy);
        match settings.mode {
            ProxyMode::Direct => vec![Route::Direct],
            ProxyMode::System => vec![Route::System],
            ProxyMode::Manual => settings
                .endpoint
                .clone()
                .map(Route::Explicit)
                .into_iter()
                .collect(),
            ProxyMode::Auto => vec![
                Route::System,
                Route::Explicit(ProxyEndpoint {
                    url: "http://127.0.0.1:7890".to_owned(),
                    credential_id: None,
                }),
                Route::Explicit(ProxyEndpoint {
                    url: "socks5h://127.0.0.1:7890".to_owned(),
                    credential_id: None,
                }),
            ],
        }
    }
}

fn validate_proxy(settings: &ProxySettings) -> Result<()> {
    if settings.mode == ProxyMode::Manual {
        let endpoint = settings.endpoint.as_ref().ok_or_else(|| {
            NetworkError::new(
                ErrorKind::InvalidRequest,
                "Manual proxy requires an endpoint",
            )
        })?;
        let parsed = Url::parse(&endpoint.url).map_err(|_| invalid_proxy())?;
        if !matches!(parsed.scheme(), "http" | "https" | "socks5" | "socks5h")
            || parsed.host_str().is_none()
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
            || !matches!(parsed.path(), "" | "/")
            || endpoint.url.len() > 2048
        {
            return Err(invalid_proxy());
        }
        if endpoint.credential_id.as_ref().is_some_and(|id| {
            id.is_empty()
                || id.len() > 128
                || !id.bytes().all(|character| {
                    character.is_ascii_alphanumeric() || matches!(character, b'-' | b'_')
                })
        }) {
            return Err(invalid_proxy());
        }
    } else if settings.endpoint.is_some() {
        return Err(invalid_proxy());
    }
    Ok(())
}

fn invalid_proxy() -> NetworkError {
    NetworkError::new(
        ErrorKind::InvalidRequest,
        "Proxy URL must have a supported scheme and no credentials, query, fragment or path",
    )
}

#[derive(Default)]
pub(crate) struct ClientPolicy {
    #[cfg(test)]
    pub(crate) loopback_http: bool,
    #[cfg(test)]
    pub(crate) root_certificate: Option<Vec<u8>>,
    #[cfg(test)]
    pub(crate) fast_retry: bool,
    #[cfg(test)]
    pub(crate) timeout: Option<Duration>,
    #[cfg(test)]
    pub(crate) routes_override: Option<Vec<Route>>,
}

impl ClientPolicy {
    pub(crate) fn url(&self, value: &str) -> Result<Url> {
        let parsed = Url::parse(value).map_err(|_| invalid_source())?;
        if !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.fragment().is_some()
            || parsed.host_str().is_none()
            || value.len() > 8192
        {
            return Err(invalid_source());
        }
        if parsed.scheme() == "https" {
            return Ok(parsed);
        }
        #[cfg(test)]
        if self.loopback_http && loopback_http(&parsed) {
            return Ok(parsed);
        }
        Err(invalid_source())
    }

    pub(crate) fn client(&self, route: &Route, credentials: &ProxyCredentials) -> Result<Client> {
        self.build_client(route, credentials, false, None)
    }

    pub(crate) fn build_client(
        &self,
        route: &Route,
        credentials: &ProxyCredentials,
        metadata: bool,
        addresses: Option<(&str, &[std::net::SocketAddr])>,
    ) -> Result<Client> {
        #[cfg(test)]
        let loopback = self.loopback_http;
        let redirect_policy = redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("The redirect limit was reached");
            }
            let target = attempt.url();
            let secure = target.scheme() == "https";
            #[cfg(test)]
            let secure = secure || (loopback && loopback_http(target));
            if !secure || !target.username().is_empty() || target.password().is_some() {
                attempt.error("An unsafe redirect was refused")
            } else {
                attempt.follow()
            }
        });
        let timeout = Duration::from_secs(30);
        #[cfg(test)]
        let timeout = self.timeout.unwrap_or(timeout);
        let mut builder = Client::builder()
            .use_rustls_tls()
            .retry(reqwest::retry::never())
            .user_agent(concat!("tsukimi/", env!("CARGO_PKG_VERSION")))
            .redirect(if metadata {
                redirect::Policy::none()
            } else {
                redirect_policy
            })
            .connect_timeout(Duration::from_secs(10).min(timeout))
            .read_timeout(timeout)
            .timeout(Duration::from_secs(if metadata { 25 } else { 60 * 60 }))
            .pool_max_idle_per_host(0);
        if let Some((host, pinned)) = addresses {
            builder = builder.resolve_to_addrs(host, pinned);
        }
        #[cfg(test)]
        if let Some(certificate) = &self.root_certificate {
            builder = builder.add_root_certificate(
                reqwest::Certificate::from_der(certificate).map_err(|_| invalid_source())?,
            );
        }
        match route {
            Route::System => {}
            Route::Direct => builder = builder.no_proxy(),
            Route::Explicit(endpoint) => {
                let mut proxy = reqwest::Proxy::all(&endpoint.url).map_err(|_| invalid_proxy())?;
                if let Some(id) = &endpoint.credential_id {
                    let (username, password) = credentials.get(id).ok_or_else(|| {
                        NetworkError::new(
                            ErrorKind::Unauthorized,
                            "The selected proxy credential is unavailable in the credential store",
                        )
                    })?;
                    proxy = proxy.basic_auth(username, password);
                }
                builder = builder.no_proxy().proxy(proxy);
            }
        }
        builder.build().map_err(crate::error::request_error)
    }
}

pub(crate) fn route_name(route: &Route) -> String {
    match route {
        Route::System => "system".to_owned(),
        Route::Direct => "direct".to_owned(),
        Route::Explicit(endpoint) => Url::parse(&endpoint.url)
            .map(|url| redacted_origin(&url))
            .unwrap_or_else(|_| "proxy".to_owned()),
    }
}

pub(crate) fn redacted_origin(url: &Url) -> String {
    format!(
        "{}://{}{}",
        url.scheme(),
        url.host_str().unwrap_or("source"),
        url.port()
            .map(|port| format!(":{port}"))
            .unwrap_or_default()
    )
}

fn invalid_source() -> NetworkError {
    NetworkError::new(
        ErrorKind::InvalidRequest,
        "Source URL must be HTTPS and must not contain credentials or a fragment",
    )
}

#[cfg(test)]
fn loopback_http(url: &Url) -> bool {
    url.scheme() == "http"
        && url
            .host_str()
            .and_then(|host| {
                host.trim_matches(['[', ']'])
                    .parse::<std::net::IpAddr>()
                    .ok()
            })
            .is_some_and(|address| address.is_loopback())
}
