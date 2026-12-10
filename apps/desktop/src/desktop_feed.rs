use std::{
    fs::File,
    io::{self, Read},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use ed25519_dalek::{Signature, VerifyingKey};
use reqwest::{Client, Response, Url};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tsukimi_local::DesktopUpdateStorage;

pub(crate) const GUI: &str = "tsukimi-desktop.exe";
pub(crate) const DAEMON: &str = "tsukimi-daemon.exe";
pub(crate) const STORE: &str = "DESKTOP_UPDATE_STORAGE";
const SIGNATURE: &str = "DESKTOP_UPDATE_SIGNATURE";
const FORMAT: &str = "DESKTOP_UPDATE_METADATA";
const ARTIFACT: &str = "DESKTOP_UPDATE_ARTIFACT";
const NETWORK: &str = "DESKTOP_UPDATE_NETWORK";
const DOMAIN: &[u8] = b"tsukimi:desktop-update:v1\0";
const MAX_IMAGE: u64 = 128 * 1024 * 1024;
const MAX_LIFETIME: u64 = 31 * 24 * 60 * 60;
const OFFICIAL_FEED: &str = "https://tsukimiteam.github.io/Tsukim/updates/";

pub(crate) type UpdateResult<T> = Result<T, &'static str>;

#[derive(Clone)]
pub(crate) struct Feed {
    url: Url,
    key: VerifyingKey,
    client: Client,
    flavor: &'static str,
    github_assets: bool,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Manifest {
    format: String,
    channel: String,
    target: String,
    flavor: String,
    pub(crate) version: Version,
    issued_at: u64,
    expires_at: u64,
    pub(crate) schema_version: u32,
    protocol_version: u32,
    desktop: Image,
    daemon: Image,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Image {
    bytes: u64,
    sha256: String,
}

#[derive(Clone)]
pub(crate) struct Offer {
    pub(crate) manifest: Manifest,
    pub(crate) revision: String,
    manifest_bytes: Vec<u8>,
    signature_bytes: Vec<u8>,
}

impl Feed {
    pub(crate) fn new(
        raw: &str,
        key: &str,
        flavor: &'static str,
        test: bool,
    ) -> UpdateResult<Self> {
        let mut url = Url::parse(raw).map_err(|_| FORMAT)?;
        let numeric_loopback = url.host_str() == Some("127.0.0.1");
        if !(if test {
            numeric_loopback && url.scheme() == "http" && url.port().is_some()
        } else {
            url.scheme() == "https" && !numeric_loopback && url.host_str().is_some()
        }) || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.path().ends_with('/')
            || raw.len() > 512
        {
            return Err(FORMAT);
        }
        url = url.join(&format!("{flavor}/")).map_err(|_| FORMAT)?;
        let key = VerifyingKey::from_bytes(&decode(key).ok_or(SIGNATURE)?)
            .ok()
            .filter(|key| !key.is_weak())
            .ok_or(SIGNATURE)?;
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(180))
            .build()
            .map_err(|_| NETWORK)?;
        Ok(Self {
            url,
            key,
            client,
            flavor,
            github_assets: !test && raw == OFFICIAL_FEED,
        })
    }

    pub(crate) async fn check(&self) -> UpdateResult<Offer> {
        let manifest = self.small("manifest.json", 8192).await?;
        let signature = self.small("manifest.sig", 130).await?;
        self.verify(manifest, signature, true)
    }

    pub(crate) fn read(&self, slot: &DesktopUpdateStorage) -> UpdateResult<Offer> {
        let manifest = slot
            .read("manifest.json")
            .map_err(|_| STORE)?
            .ok_or(FORMAT)?;
        let signature = slot
            .read("manifest.sig")
            .map_err(|_| STORE)?
            .ok_or(FORMAT)?;
        self.verify(manifest, signature, false)
    }

    fn verify(
        &self,
        manifest_bytes: Vec<u8>,
        signature_bytes: Vec<u8>,
        fresh: bool,
    ) -> UpdateResult<Offer> {
        let encoded = std::str::from_utf8(&signature_bytes).map_err(|_| SIGNATURE)?;
        let encoded = encoded
            .strip_suffix("\r\n")
            .or_else(|| encoded.strip_suffix('\n'))
            .unwrap_or(encoded);
        let signature = Signature::from_bytes(&decode(encoded).ok_or(SIGNATURE)?);
        self.key
            .verify_strict(&[DOMAIN, &manifest_bytes].concat(), &signature)
            .map_err(|_| SIGNATURE)?;
        let manifest: Manifest = serde_json::from_slice(&manifest_bytes).map_err(|_| FORMAT)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| FORMAT)?
            .as_secs();
        if manifest.format != "tsukimi.desktop-update.v1"
            || manifest.target != "x86_64-pc-windows-msvc"
            || manifest.channel != "stable"
            || manifest.flavor != self.flavor
            || manifest.protocol_version != 1
            || !(1..=1024).contains(&manifest.schema_version)
            || !manifest.version.pre.is_empty()
            || !manifest.version.build.is_empty()
            || manifest.version.to_string().len() > 64
            || !(1..=MAX_LIFETIME).contains(&manifest.expires_at.saturating_sub(manifest.issued_at))
            || (fresh && !(manifest.issued_at..manifest.expires_at).contains(&now))
            || [&manifest.desktop, &manifest.daemon]
                .into_iter()
                .any(|image| {
                    !(2..=MAX_IMAGE).contains(&image.bytes) || decode::<32>(&image.sha256).is_none()
                })
        {
            return Err(FORMAT);
        }
        let revision = hex::encode(Sha256::digest(&manifest_bytes));
        Ok(Offer {
            manifest,
            revision,
            manifest_bytes,
            signature_bytes,
        })
    }

    pub(crate) fn verify_offer_age(&self, offer: &Offer) -> UpdateResult<()> {
        self.verify(
            offer.manifest_bytes.clone(),
            offer.signature_bytes.clone(),
            true,
        )?;
        Ok(())
    }

    async fn response(&self, name: &str) -> UpdateResult<Response> {
        let url = self.url.join(name).map_err(|_| FORMAT)?;
        let response = self.client.get(url).send().await.map_err(|_| NETWORK)?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(NETWORK);
        }
        Ok(response)
    }

    async fn small(&self, name: &str, limit: usize) -> UpdateResult<Vec<u8>> {
        let mut response = self.response(name).await?;
        let mut buf = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
            if buf.len() + chunk.len() > limit {
                return Err(FORMAT);
            }
            buf.extend_from_slice(&chunk);
        }
        Ok(buf)
    }

    async fn image_response(&self, version: &Version, name: &str) -> UpdateResult<Response> {
        if !self.github_assets {
            return self.response(&format!("{version}/{name}")).await;
        }
        let mut url = github_asset_url(version, name)?;
        for redirects in 0..=2 {
            let response = self
                .client
                .get(url.clone())
                .send()
                .await
                .map_err(|_| NETWORK)?;
            if response.status() == reqwest::StatusCode::OK {
                return Ok(response);
            }
            if redirects == 2 || !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308)
            {
                return Err(NETWORK);
            }
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or(NETWORK)?;
            let next = url.join(location).map_err(|_| NETWORK)?;
            if !allowed_asset_redirect(&next) {
                return Err(NETWORK);
            }
            url = next;
        }
        Err(NETWORK)
    }

    pub(crate) async fn stage(
        &self,
        slot: &DesktopUpdateStorage,
        offer: &Offer,
        progress: impl Fn(u64),
    ) -> UpdateResult<()> {
        use tokio::io::AsyncWriteExt;

        let mut completed = 0u64;
        for (name, image) in offer.manifest.images() {
            let mut response = self.image_response(&offer.manifest.version, name).await?;
            if response
                .content_length()
                .is_some_and(|length| length != image.bytes)
            {
                return Err(ARTIFACT);
            }
            let mut output = tokio::fs::File::from_std(slot.create(name).map_err(|_| STORE)?);
            let mut seen = 0u64;
            let mut hash = Sha256::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
                seen += chunk.len() as u64;
                if seen > image.bytes {
                    return Err(ARTIFACT);
                }
                output.write_all(&chunk).await.map_err(|_| STORE)?;
                hash.update(&chunk);
                progress(completed + seen);
            }
            output.sync_all().await.map_err(|_| STORE)?;
            if seen != image.bytes || hex::encode(hash.finalize()) != image.sha256 {
                return Err(ARTIFACT);
            }
            completed += seen;
        }
        slot.write("manifest.json", &offer.manifest_bytes)
            .map_err(|_| STORE)?;
        slot.write("manifest.sig", &offer.signature_bytes)
            .map_err(|_| STORE)?;
        Ok(())
    }
}

fn github_asset_url(version: &Version, name: &str) -> UpdateResult<Url> {
    if !matches!(name, GUI | DAEMON) || !version.pre.is_empty() || !version.build.is_empty() {
        return Err(FORMAT);
    }
    Url::parse(&format!(
        "https://github.com/TsukimiTeam/Tsukim/releases/download/v{version}/{name}"
    ))
    .map_err(|_| FORMAT)
}

fn allowed_asset_redirect(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.port_or_known_default() == Some(443)
        && matches!(
            url.host_str(),
            Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
        )
}

impl Manifest {
    fn images(&self) -> [(&'static str, &Image); 2] {
        [(GUI, &self.desktop), (DAEMON, &self.daemon)]
    }

    pub(crate) fn total(&self) -> u64 {
        self.desktop.bytes + self.daemon.bytes
    }

    pub(crate) fn pin(&self, slot: &DesktopUpdateStorage) -> UpdateResult<Vec<File>> {
        self.images()
            .into_iter()
            .map(|(name, image)| {
                let mut file = slot.pin(name).map_err(|_| STORE)?;
                let mut magic = [0; 2];
                if file.metadata().map_err(|_| STORE)?.len() != image.bytes {
                    return Err(ARTIFACT);
                }
                file.read_exact(&mut magic).map_err(|_| ARTIFACT)?;
                let mut hash = Sha256::new();
                hash.update(magic);
                if magic != *b"MZ"
                    || io::copy(&mut file.by_ref().take(image.bytes - 1), &mut hash)
                        .map_err(|_| ARTIFACT)?
                        != image.bytes - 2
                    || hex::encode(hash.finalize()) != image.sha256
                {
                    return Err(ARTIFACT);
                }
                Ok(file)
            })
            .collect()
    }
}

fn decode<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return None;
    }
    let mut result = [0; N];
    hex::decode_to_slice(text, &mut result).ok()?;
    Some(result)
}

#[cfg(test)]
mod github_tests {
    use super::*;

    #[test]
    fn asset_paths_are_fixed_to_the_authorized_repository_and_pair() {
        let version = Version::parse("0.1.1").unwrap();
        assert_eq!(
            github_asset_url(&version, GUI).unwrap().as_str(),
            "https://github.com/TsukimiTeam/Tsukim/releases/download/v0.1.1/tsukimi-desktop.exe"
        );
        assert!(github_asset_url(&version, "../untrusted.exe").is_err());
        assert!(github_asset_url(&Version::parse("0.1.1-test").unwrap(), GUI).is_err());
        let repositories: serde_json::Value =
            serde_json::from_str(include_str!("../../../distribution/repositories.json")).unwrap();
        assert_eq!(
            repositories["application"],
            "https://github.com/TsukimiTeam/Tsukim"
        );
    }

    #[test]
    fn redirect_policy_rejects_downgrades_credentials_and_lookalike_hosts() {
        assert!(allowed_asset_redirect(
            &Url::parse("https://release-assets.githubusercontent.com/path?signature=value")
                .unwrap()
        ));
        for raw in [
            "http://release-assets.githubusercontent.com/file",
            "https://release-assets.githubusercontent.com.evil.test/file",
            "https://user@objects.githubusercontent.com/file",
            "https://objects.githubusercontent.com:8443/file",
            "https://127.0.0.1/file",
            "https://github.com/another/repo/file",
            "https://objects.githubusercontent.com/file#fragment",
        ] {
            assert!(!allowed_asset_redirect(&Url::parse(raw).unwrap()), "{raw}");
        }
    }
}
