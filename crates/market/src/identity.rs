use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Coordinate {
    pub repository: String,
    pub reference: Option<String>,
    pub path: Option<String>,
}

pub fn stable_id(identity: &str) -> String {
    hex::encode(Sha256::digest(identity.as_bytes()))
}

pub fn public_link(input: &str, base: &Url) -> Option<Url> {
    if input.is_empty()
        || input.len() > 2048
        || input.contains(['\\', '\0'])
        || input.chars().any(char::is_control)
    {
        return None;
    }
    let url = base.join(input).ok()?;
    (url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.query().is_none())
    .then_some(url)
}

fn component(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && !text.starts_with(['.', '-'])
        && !text.ends_with('.')
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(&byte))
}

pub fn repository(input: &str) -> Option<String> {
    let translated;
    let input = if let Some(rest) = input.strip_prefix("git@") {
        let (host, path) = rest.split_once(':')?;
        translated = format!("https://{host}/{path}");
        &translated
    } else if let Some(rest) = input.strip_prefix("ssh://git@") {
        translated = format!("https://{rest}");
        &translated
    } else {
        input
    };
    let url = Url::parse(input).ok()?;
    if url.scheme() != "https"
        || url.query().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let host = url.host_str()?;
    if !matches!(host, "github.com" | "gitee.com" | "gitcode.com") {
        return None;
    }
    let parts: Vec<_> = url.path().trim_matches('/').split('/').collect();
    let [owner, name] = parts.as_slice() else {
        return None;
    };
    let name = name.strip_suffix(".git").unwrap_or(name);
    if !component(owner) || !component(name) {
        return None;
    }
    let id = format!("https://{host}/{owner}/{name}");
    Some(if host == "github.com" {
        id.to_ascii_lowercase()
    } else {
        id
    })
}

fn hosted_coordinate(input: &str, javascript: bool) -> Option<Coordinate> {
    if !javascript && let Some(repository) = repository(input) {
        return Some(Coordinate {
            repository,
            reference: None,
            path: None,
        });
    }
    let url = Url::parse(input).ok()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let host = url.host_str()?;
    let segments: Vec<_> = url.path_segments()?.collect();
    let [owner, name, tail @ ..] = segments.as_slice() else {
        return None;
    };
    let canonical_host = if host == "raw.githubusercontent.com" {
        "github.com"
    } else {
        host
    };
    let repository = repository(&format!("https://{canonical_host}/{owner}/{name}"))?;
    let tail = match (host, tail) {
        ("raw.githubusercontent.com", rest) if javascript => rest,
        (_, ["blob" | "raw", rest @ ..]) if javascript => rest,
        (_, ["tree", rest @ ..]) if !javascript => rest,
        _ => return None,
    };
    let tail = tail.strip_prefix(&["refs", "heads"]).unwrap_or(tail);
    let (reference, path) = tail.split_first()?;
    if !component(reference) {
        return None;
    }
    let path = if javascript {
        Some(js_path(path.iter().copied())?)
    } else if path.iter().all(|part| part.is_empty()) {
        None
    } else {
        return None;
    };
    Some(Coordinate {
        repository,
        reference: Some((*reference).into()),
        path,
    })
}

fn js_path<'a>(segments: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let mut decoded = Vec::new();
    for segment in segments {
        let part = percent_decode_str(segment).decode_utf8().ok()?;
        let stem = part.split('.').next()?.trim_end().to_ascii_uppercase();
        let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ["COM", "LPT"].iter().any(|prefix| {
                stem.strip_prefix(prefix).is_some_and(|suffix| {
                    matches!(
                        suffix,
                        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                    )
                })
            });
        if device
            || part.is_empty()
            || part.len() > 240
            || part.starts_with(['.', ' '])
            || part.ends_with(['.', ' '])
            || part.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*', '%'])
            || part.chars().any(char::is_control)
        {
            return None;
        }
        decoded.push(part);
    }
    let path = decoded.join("/");
    (path.len() <= 1024 && path.to_ascii_lowercase().ends_with(".js")).then_some(path)
}

pub fn coordinate(input: &str, javascript: bool) -> Option<Coordinate> {
    if let Some(hosted) = hosted_coordinate(input, javascript) {
        return Some(hosted);
    }
    if !javascript {
        return None;
    }
    let url = Url::parse(input).ok()?;
    let host = url.domain()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.as_str().len() > 2048
        || !host.contains('.')
        || host.ends_with('.')
        || matches!(
            host,
            "github.com" | "raw.githubusercontent.com" | "gitee.com" | "gitcode.com"
        )
    {
        return None;
    }
    let filename = url.path_segments()?.next_back()?;
    Some(Coordinate {
        path: Some(js_path([filename])?),
        repository: url.to_string(),
        reference: None,
    })
}

impl Coordinate {
    pub(crate) fn same_host(&self, other: &Self) -> bool {
        let Ok(origin) = Url::parse(&self.repository) else {
            return false;
        };
        let Ok(target) = Url::parse(&other.repository) else {
            return false;
        };
        origin.host_str().is_some() && origin.host_str() == target.host_str()
    }

    pub fn identity(&self) -> String {
        serde_json::to_string(&(self.repository.as_str(), &self.reference, &self.path))
            .expect("string tuple")
    }

    pub fn file_url(&self, commit: Option<&str>) -> Option<String> {
        let path = self.path.as_deref()?;
        if self.reference.is_none() {
            return commit.is_none().then(|| self.repository.clone());
        }
        let reference = commit.or(self.reference.as_deref())?;
        let repo = Url::parse(&self.repository).ok()?;
        let mut url = match repo.host_str()? {
            "github.com" => {
                Url::parse(&format!("https://raw.githubusercontent.com{}", repo.path())).ok()?
            }
            "gitee.com" => repo.join(&format!("{}/raw", repo.path())).ok()?,
            "gitcode.com" => return None,
            _ => return None,
        };
        url.path_segments_mut()
            .ok()?
            .push(reference)
            .extend(path.split('/'));
        Some(url.into())
    }
}
