use std::{
    ffi::{OsStr, OsString},
    fmt,
    fs::File,
    io::{Read, Seek},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::verify_files::{Bundle, portable_filename};

#[cfg(windows)]
pub(crate) const USAGE: &str = "usage: tsukimi health [--data-dir PATH] | tsukimi verify-manager-update --bundle-dir PATH --manager-key HEX --component server|desktop --channel stable|beta --installed-version VERSION [--floor-version VERSION] | tsukimi apply-server-update --install-root PATH [verification options for server] | tsukimi run-updated-server --install-root PATH --data-dir PATH | tsukimi migration --data-dir PATH target|export|ticket|preview|import|activate|task";

#[cfg(not(windows))]
pub(crate) const USAGE: &str = "usage: tsukimi health [--data-dir PATH] | tsukimi verify-manager-update --bundle-dir PATH --manager-key HEX --component server|desktop --channel stable|beta --installed-version VERSION [--floor-version VERSION]";

const DOMAIN: &[u8] = b"tsukimi:manager-update:v1\0";
const MANIFEST_FILE: &str = "tsukimi-manager-update.json";
const SIGNATURE_FILE: &str = "tsukimi-manager-update.sig";
const MANIFEST_LIMIT: usize = 8192;
const ARCHIVE_LIMIT: u64 = 1024 * 1024 * 1024;
const MAX_LIFETIME: u64 = 31 * 24 * 60 * 60;

type Result<T> = std::result::Result<T, Failure>;

#[derive(Debug)]
pub(crate) struct Failure(pub(crate) &'static str, pub(crate) &'static str);

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.0, self.1)
    }
}

impl std::error::Error for Failure {}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Component {
    Server,
    Desktop,
}

impl Component {
    fn prefix(self) -> &'static str {
        match self {
            Self::Server => "tsukimi-server-",
            Self::Desktop => "tsukimi-desktop-",
        }
    }
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Channel {
    Stable,
    Beta,
}

struct Options {
    directory: PathBuf,
    key: VerifyingKey,
    component: Component,
    channel: Channel,
    installed: Version,
    floor: Option<Version>,
}

impl Options {
    fn parse(mut arguments: impl Iterator<Item = OsString>) -> Result<Self> {
        let mut directory = None;
        let mut key = None;
        let mut component = None;
        let mut channel = None;
        let mut installed = None;
        let mut floor = None;
        while let Some(flag) = arguments.next() {
            let value = arguments.next().ok_or_else(options_error)?;
            match flag.to_str() {
                Some("--bundle-dir") if directory.is_none() => {
                    directory = Some(PathBuf::from(value))
                }
                Some("--manager-key") if key.is_none() => {
                    let bytes = parse_hex::<32>(text(&value)?).ok_or_else(key_error)?;
                    key = VerifyingKey::from_bytes(&bytes)
                        .ok()
                        .filter(|key| !key.is_weak());
                    if key.is_none() {
                        return Err(key_error());
                    }
                }
                Some("--component") if component.is_none() => {
                    component = Some(match text(&value)? {
                        "server" => Component::Server,
                        "desktop" => Component::Desktop,
                        _ => return Err(options_error()),
                    });
                }
                Some("--channel") if channel.is_none() => {
                    channel = Some(match text(&value)? {
                        "stable" => Channel::Stable,
                        "beta" => Channel::Beta,
                        _ => return Err(options_error()),
                    });
                }
                Some("--installed-version") if installed.is_none() => {
                    installed = Some(version(text(&value)?).ok_or_else(options_error)?)
                }
                Some("--floor-version") if floor.is_none() => {
                    floor = Some(version(text(&value)?).ok_or_else(options_error)?)
                }
                _ => return Err(options_error()),
            }
        }
        Ok(Self {
            directory: directory.ok_or_else(options_error)?,
            key: key.ok_or_else(key_error)?,
            component: component.ok_or_else(options_error)?,
            channel: channel.ok_or_else(options_error)?,
            installed: installed.ok_or_else(options_error)?,
            floor,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    format: String,
    component: Component,
    channel: Channel,
    target: String,
    version: String,
    issued_at: u64,
    expires_at: u64,
    artifact: Artifact,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Artifact {
    name: String,
    bytes: u64,
    sha256: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Verified {
    status: &'static str,
    installed: bool,
    version: String,
    target: String,
    component: Component,
    channel: Channel,
    expires_at: u64,
    artifact: Artifact,
}

pub(crate) fn verify(arguments: impl Iterator<Item = OsString>) -> Result<Verified> {
    verify_payload(arguments).map(|(verified, _)| verified)
}

pub(crate) fn verify_payload(
    arguments: impl Iterator<Item = OsString>,
) -> Result<(Verified, File)> {
    let options = Options::parse(arguments)?;
    let target = build_target().ok_or(Failure(
        "MANAGER_UPDATE_TARGET",
        "The verifier target is unsupported",
    ))?;
    let bundle = Bundle::open(&options.directory).map_err(|_| file_error())?;
    let manifest = read_small(&bundle, MANIFEST_FILE, MANIFEST_LIMIT)?;
    let signature = read_small(&bundle, SIGNATURE_FILE, 130)?;
    let signature = std::str::from_utf8(&signature).map_err(|_| signature_error())?;
    let signature = signature
        .strip_suffix("\r\n")
        .or_else(|| signature.strip_suffix('\n'))
        .unwrap_or(signature);
    let signature = Signature::from_bytes(&parse_hex::<64>(signature).ok_or_else(signature_error)?);
    let signed = [DOMAIN, manifest.as_slice()].concat();
    options
        .key
        .verify_strict(&signed, &signature)
        .map_err(|_| signature_error())?;
    let manifest: Manifest = serde_json::from_slice(&manifest).map_err(|_| manifest_error())?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| {
            Failure(
                "MANAGER_UPDATE_CLOCK",
                "The system clock is outside the supported range",
            )
        })?
        .as_secs();
    validate_release(&manifest, &options, &target, now)?;
    let file = verify_artifact(&bundle, &manifest.artifact)?;
    Ok((
        Verified {
            status: "verified",
            installed: false,
            version: manifest.version,
            target: manifest.target,
            component: manifest.component,
            channel: manifest.channel,
            expires_at: manifest.expires_at,
            artifact: manifest.artifact,
        },
        file,
    ))
}

#[cfg(windows)]
impl Verified {
    pub(crate) fn server_image(&self) -> bool {
        self.component == Component::Server && self.artifact.name.ends_with(".exe")
    }

    pub(crate) fn version(&self) -> &str {
        &self.version
    }

    pub(crate) fn sha256(&self) -> &str {
        &self.artifact.sha256
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.artifact.bytes
    }
}

fn validate_release(manifest: &Manifest, options: &Options, target: &str, now: u64) -> Result<()> {
    if manifest.format != "tsukimi.manager-update.v1"
        || manifest.component != options.component
        || manifest.channel != options.channel
        || manifest.target != target
    {
        return Err(Failure(
            "MANAGER_UPDATE_SCOPE",
            "The signed manager component, channel, format or target does not match",
        ));
    }
    if manifest.issued_at > now
        || now >= manifest.expires_at
        || !(1..=MAX_LIFETIME).contains(&manifest.expires_at.saturating_sub(manifest.issued_at))
    {
        return Err(Failure(
            "MANAGER_UPDATE_FRESHNESS",
            "The signed release is expired, not yet valid or exceeds its validity window",
        ));
    }
    let candidate = version(&manifest.version).ok_or_else(manifest_error)?;
    let valid_channel = match options.channel {
        Channel::Stable => candidate.pre.is_empty(),
        Channel::Beta => candidate
            .pre
            .as_str()
            .strip_prefix("beta.")
            .is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
            }),
    };
    if !valid_channel {
        return Err(Failure(
            "MANAGER_UPDATE_SCOPE",
            "The release version does not match the selected channel",
        ));
    }
    let cli = version(env!("CARGO_PKG_VERSION")).ok_or_else(manifest_error)?;
    if candidate <= cli
        || candidate <= options.installed
        || options
            .floor
            .as_ref()
            .is_some_and(|floor| &candidate <= floor)
    {
        return Err(Failure(
            "MANAGER_UPDATE_ROLLBACK",
            "The candidate is not newer than the trusted local version floors",
        ));
    }
    let expected_prefix = format!(
        "{}{}-{}",
        manifest.component.prefix(),
        manifest.version,
        target
    );
    let name = &manifest.artifact.name;
    if !portable_filename(name)
        || !matches!(
            name.strip_prefix(&expected_prefix),
            Some("" | ".zip" | ".tar.gz" | ".exe" | ".dmg" | ".deb" | ".rpm" | ".appimage")
        )
        || !(1..=ARCHIVE_LIMIT).contains(&manifest.artifact.bytes)
        || parse_hex::<32>(&manifest.artifact.sha256).is_none()
    {
        return Err(manifest_error());
    }
    Ok(())
}

fn verify_artifact(bundle: &Bundle, artifact: &Artifact) -> Result<File> {
    let mut file = bundle.file(&artifact.name).map_err(|_| file_error())?;
    let prior = file.metadata().map_err(|_| file_error())?;
    if prior.len() != artifact.bytes {
        return Err(artifact_error());
    }
    let mut hasher = Sha256::new();
    let bytes = std::io::copy(&mut file.by_ref().take(artifact.bytes + 1), &mut hasher)
        .map_err(|_| file_error())?;
    let after = file.metadata().map_err(|_| file_error())?;
    if bytes != artifact.bytes
        || after.len() != prior.len()
        || prior.modified().map_err(|_| file_error())?
            != after.modified().map_err(|_| file_error())?
        || hex::encode(hasher.finalize()) != artifact.sha256
    {
        return Err(artifact_error());
    }
    file.rewind().map_err(|_| file_error())?;
    Ok(file)
}

fn read_small(bundle: &Bundle, name: &str, limit: usize) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    bundle
        .file(name)
        .map_err(|_| file_error())?
        .take(limit as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| file_error())?;
    if data.len() > limit {
        return Err(Failure(
            "MANAGER_UPDATE_LIMIT",
            "The verification input exceeds its size limit",
        ));
    }
    Ok(data)
}

fn text(value: &OsStr) -> Result<&str> {
    value.to_str().ok_or_else(options_error)
}

fn parse_hex<const SIZE: usize>(text: &str) -> Option<[u8; SIZE]> {
    if text.len() != SIZE * 2
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return None;
    }
    let mut bytes = [0; SIZE];
    hex::decode_to_slice(text, &mut bytes).ok()?;
    Some(bytes)
}

fn version(text: &str) -> Option<Version> {
    if text.len() > 64 {
        return None;
    }
    Version::parse(text)
        .ok()
        .filter(|version| version.build.is_empty())
}

fn build_target() -> Option<String> {
    let arch = std::env::consts::ARCH;
    if !matches!(arch, "x86_64" | "aarch64") {
        return None;
    }
    let platform = match std::env::consts::OS {
        "windows" if cfg!(target_env = "msvc") => "pc-windows-msvc",
        "linux" if cfg!(target_env = "gnu") => "unknown-linux-gnu",
        "linux" if cfg!(target_env = "musl") => "unknown-linux-musl",
        "macos" => "apple-darwin",
        _ => return None,
    };
    Some(format!("{arch}-{platform}"))
}

fn options_error() -> Failure {
    Failure("MANAGER_UPDATE_OPTIONS", USAGE)
}
fn key_error() -> Failure {
    Failure(
        "MANAGER_UPDATE_TRUST",
        "An independently trusted manager Ed25519 public key is required",
    )
}
fn file_error() -> Failure {
    Failure(
        "MANAGER_UPDATE_FILE",
        "A bundle input is unavailable or did not pass safe file checks",
    )
}
fn signature_error() -> Failure {
    Failure(
        "MANAGER_UPDATE_SIGNATURE",
        "The detached manager signature did not verify",
    )
}
fn manifest_error() -> Failure {
    Failure(
        "MANAGER_UPDATE_MANIFEST",
        "The signed verification manifest is invalid",
    )
}
fn artifact_error() -> Failure {
    Failure(
        "MANAGER_UPDATE_ARTIFACT",
        "The artifact length or SHA-256 does not match the signed manifest",
    )
}
