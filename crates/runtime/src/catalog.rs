use std::{
    collections::BTreeSet,
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::{Manifest, Provider, Result, RuntimeError, storage::valid_relative};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Envelope {
    key_id: String,
    payload: String,
    signature: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Trust {
    schema_version: u32,
    keys: Vec<TrustedKey>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TrustedKey {
    id: String,
    public_key: String,
    first_sequence: u64,
    last_sequence: u64,
    not_before: i64,
    not_after: i64,
    channel: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CatalogVerification {
    pub schema_version: u32,
    pub sequence: u64,
    pub channel: String,
    pub issued_at: i64,
    pub expires_at: i64,
    pub manifests: Vec<Manifest>,
}

fn rejected(message: &str) -> RuntimeError {
    RuntimeError::new("CATALOG_REJECTED", message)
}

pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs() as i64)
}

pub fn verify_catalog(
    bytes: &[u8],
    minimum_sequence: u64,
    timestamp: i64,
) -> Result<CatalogVerification> {
    if bytes.len() > 2 * 1024 * 1024 {
        return Err(rejected("Catalog envelope exceeded its size limit"));
    }
    let envelope: Envelope =
        serde_json::from_slice(bytes).map_err(|_| rejected("Catalog envelope is invalid"))?;
    let trust: Trust = serde_json::from_str(include_str!("../../../manifests/runtimes/trust.json"))
        .map_err(|_| rejected("Embedded trust anchors are invalid"))?;
    if trust.schema_version != 1 {
        return Err(rejected("Unsupported trust schema"));
    }
    let key = trust
        .keys
        .iter()
        .find(|key| key.id == envelope.key_id)
        .ok_or_else(|| rejected("Catalog key is not embedded in this application"))?;
    let payload = STANDARD
        .decode(envelope.payload)
        .map_err(|_| rejected("Catalog payload encoding is invalid"))?;
    if payload.len() > 1024 * 1024 {
        return Err(rejected("Catalog payload exceeded its size limit"));
    }
    let raw_key: [u8; 32] = hex::decode(&key.public_key)
        .map_err(|_| rejected("Trust key encoding is invalid"))?
        .try_into()
        .map_err(|_| rejected("Trust key length is invalid"))?;
    let signature = Signature::from_slice(
        &STANDARD
            .decode(envelope.signature)
            .map_err(|_| rejected("Signature encoding is invalid"))?,
    )
    .map_err(|_| rejected("Signature length is invalid"))?;
    VerifyingKey::from_bytes(&raw_key)
        .map_err(|_| rejected("Trust key is invalid"))?
        .verify_strict(&payload, &signature)
        .map_err(|_| rejected("Catalog signature is invalid"))?;
    let catalog: CatalogVerification =
        serde_json::from_slice(&payload).map_err(|_| rejected("Signed catalog is invalid"))?;
    if catalog.schema_version != 1
        || catalog.sequence == 0
        || catalog.sequence < minimum_sequence
        || catalog.sequence < key.first_sequence
        || catalog.sequence > key.last_sequence
        || catalog.issued_at < key.not_before
        || catalog.expires_at > key.not_after
        || catalog.issued_at > timestamp + 300
        || catalog.expires_at <= timestamp
        || catalog.expires_at <= catalog.issued_at
        || catalog.channel != key.channel
        || catalog.manifests.is_empty()
        || catalog.manifests.len() > 64
    {
        return Err(rejected(
            "Catalog expired, rolled back, or violated its signing-key policy",
        ));
    }
    let mut ids = BTreeSet::new();
    for manifest in &catalog.manifests {
        validate_manifest(manifest)?;
        if !ids.insert(&manifest.id) {
            return Err(rejected("Catalog contains duplicate manifest identifiers"));
        }
    }
    Ok(catalog)
}

pub fn bundled_catalog_checked(minimum_sequence: u64) -> Result<CatalogVerification> {
    verify_catalog(
        include_bytes!("../../../manifests/runtimes/catalog.json"),
        minimum_sequence,
        now(),
    )
}

pub fn bundled_catalog() -> Result<Vec<Manifest>> {
    Ok(bundled_catalog_checked(0)?.manifests)
}

pub(crate) fn trusted(manifest: &Manifest) -> Result<()> {
    if bundled_catalog()?.iter().any(|bundled| bundled == manifest) {
        Ok(())
    } else {
        Err(rejected(
            "Runtime manifest does not match the verified embedded catalog",
        ))
    }
}

fn validate_manifest(manifest: &Manifest) -> Result<()> {
    if manifest.schema_version != 1
        || manifest.id.is_empty()
        || manifest.id.len() > 96
        || !manifest
            .id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        || manifest.version.is_empty()
        || manifest.version.len() > 64
        || !manifest
            .version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
        || manifest.archive_bytes == 0
        || manifest.archive_bytes > 384 * 1024 * 1024
        || manifest.expanded_bytes == 0
        || manifest.expanded_bytes > manifest.max_expanded_bytes
        || manifest.max_expanded_bytes > 2 * 1024 * 1024 * 1024
        || manifest.max_files == 0
        || manifest.max_files > 65536
        || manifest.integrity.sha256.len() != 64
        || !manifest
            .integrity
            .sha256
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
        || manifest.entrypoints.is_empty()
        || manifest.entrypoints.len() > 8
        || !matches!(
            manifest.target.os.as_str(),
            "windows" | "linux" | "macos" | "any"
        )
        || !matches!(
            manifest.target.arch.as_str(),
            "x86_64" | "aarch64" | "x86" | "any"
        )
    {
        return Err(rejected("Manifest schema or safety bounds are invalid"));
    }
    let allowed_prefix = match manifest.provider {
        Provider::Node => "https://nodejs.org/dist/",
        Provider::Git => "https://github.com/git-for-windows/git/releases/download/",
        Provider::Pnpm => "https://registry.npmjs.org/pnpm/-/",
        Provider::RedisWindows => {
            "https://github.com/redis-windows/redis-windows/releases/download/"
        }
        Provider::Browser => "https://storage.googleapis.com/chrome-for-testing-public/",
        Provider::Valkey => "https://github.com/valkey-io/valkey/",
        Provider::Fonts | Provider::Ffmpeg => {
            return Err(rejected(
                "This managed provider has no reviewed release pipeline",
            ));
        }
    };
    if !manifest.source.starts_with(allowed_prefix)
        || manifest.source.contains(['?', '#', '@', '\\'])
        || manifest.source.chars().any(char::is_control)
        || !manifest.mirrors.is_empty()
    {
        return Err(rejected(
            "Manifest source is outside its reviewed provider policy",
        ));
    }
    if let Some(prefix) = &manifest.strip_prefix {
        valid_relative(prefix)?;
        if prefix.contains('/') {
            return Err(rejected(
                "Archive prefix must be a single reviewed directory",
            ));
        }
    }
    for path in manifest.entrypoints.values() {
        valid_relative(path)?;
    }
    let required = match manifest.provider {
        Provider::Node => ("node", "node.exe"),
        Provider::Git => ("git", "cmd/git.exe"),
        Provider::Pnpm => ("pnpm", "bin/pnpm.cjs"),
        Provider::RedisWindows => ("redis_server", "redis-server.exe"),
        Provider::Browser => ("browser", "chrome-headless-shell.exe"),
        _ => {
            return Err(rejected(
                "Managed entrypoint policy has not been reviewed for this provider",
            ));
        }
    };
    if manifest.entrypoints.get(required.0).map(String::as_str) != Some(required.1) {
        return Err(rejected(
            "Manifest cannot replace a provider's fixed execution entrypoint",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_embedded_signature_expiry_and_rollback_are_enforced() {
        let catalog = bundled_catalog_checked(0).unwrap();
        assert_eq!(catalog.manifests.len(), 5);
        assert!(bundled_catalog_checked(catalog.sequence + 1).is_err());
        let bytes = include_bytes!("../../../manifests/runtimes/catalog.json");
        assert!(verify_catalog(bytes, 0, catalog.expires_at).is_err());
        let mut envelope: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        envelope["keyId"] = "untrusted-key".into();
        assert!(verify_catalog(&serde_json::to_vec(&envelope).unwrap(), 0, now()).is_err());
        let mut envelope: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        let mut payload = STANDARD
            .decode(envelope["payload"].as_str().unwrap())
            .unwrap();
        payload[20] ^= 1;
        envelope["payload"] = STANDARD.encode(payload).into();
        assert!(verify_catalog(&serde_json::to_vec(&envelope).unwrap(), 0, now()).is_err());
    }
}
