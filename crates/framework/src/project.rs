use crate::{FrameworkError, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read},
    path::{Component, Path},
    sync::Mutex,
};

#[cfg_attr(windows, path = "project_windows.rs")]
#[cfg_attr(unix, path = "project_unix.rs")]
mod platform;

pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_LIST_ENTRIES: usize = 4096;
static FILE_WRITES: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub content: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    pub kind: String,
    pub bytes: Option<u64>,
}

pub struct ProjectRoot {
    directory: platform::Directory,
    identity: String,
}

pub struct ProjectFile {
    file: File,
    _parent: platform::Directory,
}

impl Read for ProjectFile {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer)
    }
}

impl ProjectRoot {
    pub fn open(path: &Path) -> Result<Self> {
        validate_absolute(path)?;
        let directory = platform::Directory::open(path)?;
        let identity = directory.identity()?;
        Ok(Self {
            directory,
            identity,
        })
    }

    pub fn path(&self) -> &Path {
        self.directory.path()
    }

    pub fn identity(&self) -> &str {
        &self.identity
    }

    pub fn ensure_current(&self) -> Result<()> {
        let observed = Self::open(self.path())?;
        if observed.identity == self.identity {
            Ok(())
        } else {
            Err(FrameworkError::new(
                "PROJECT_CHANGED",
                "Project directory identity changed",
            ))
        }
    }

    pub fn read(&self, relative: &str, maximum: u64) -> Result<FileContent> {
        file_content(self.read_bytes(relative, maximum)?)
    }

    pub fn read_bytes(&self, relative: &str, maximum: u64) -> Result<Vec<u8>> {
        read_bounded(&self.hold_file(relative)?.file, maximum.min(MAX_FILE_BYTES))
    }

    pub fn has_competing_file_lock(&self, relative: &str) -> Result<bool> {
        let (parent, filename) = self.file_parent(relative)?;
        Ok(parent.has_competing_file_lock(filename)?)
    }

    pub fn list(&self, relative: &str, limit: usize) -> Result<Vec<FileEntry>> {
        if !(1..=MAX_LIST_ENTRIES).contains(&limit) {
            return Err(FrameworkError::new(
                "INVALID_LIMIT",
                "Directory list limit must be between 1 and 4096",
            ));
        }
        let parts = if relative.is_empty() {
            Vec::new()
        } else {
            relative_parts(relative)?
        };
        let mut entries = self.directory.open_parts(&parts)?.entries(limit)?;
        entries.sort_unstable_by(|left, right| left.name.cmp(&right.name));
        Ok(entries)
    }

    pub fn atomic_write(
        &self,
        relative: &str,
        expected_sha256: &str,
        bytes: &[u8],
    ) -> Result<FileContent> {
        if expected_sha256.len() != 64
            || !expected_sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(FrameworkError::new(
                "INVALID_DIGEST",
                "Expected a SHA-256 digest",
            ));
        }
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(size_error());
        }
        let result = file_content(bytes.to_owned())?;
        let _guard = FILE_WRITES
            .lock()
            .map_err(|_| FrameworkError::new("IO_ERROR", "File writer is unavailable"))?;
        let (parent, filename) = self.file_parent(relative)?;
        parent.replace(filename, expected_sha256, bytes)?;
        Ok(result)
    }

    pub fn subdirectory(&self, relative: &str) -> Result<Self> {
        let directory = self.directory.open_parts(&relative_parts(relative)?)?;
        let identity = directory.identity()?;
        Ok(Self {
            directory,
            identity,
        })
    }

    pub(crate) fn create_directory(&self, relative: &str) -> Result<Self> {
        let (parent, filename) = self.file_parent(relative)?;
        let directory = parent.create_child(filename)?;
        let identity = directory.identity()?;
        Ok(Self {
            directory,
            identity,
        })
    }

    pub(crate) fn create_file(&self, relative: &str, bytes: &[u8]) -> Result<()> {
        let (parent, filename) = self.file_parent(relative)?;
        parent.create_file(filename, bytes)?;
        Ok(())
    }

    pub fn hold_file(&self, relative: &str) -> Result<ProjectFile> {
        let (parent, filename) = self.file_parent(relative)?;
        let file = parent.file(filename)?;
        Ok(ProjectFile {
            file,
            _parent: parent,
        })
    }

    pub(crate) fn hold_digest(&self, relative: &str, sha256: &str) -> Result<ProjectFile> {
        let held = self.hold_file(relative)?;
        digest_matches(&held.file, sha256)?;
        Ok(held)
    }

    pub(crate) fn move_directory(
        &self,
        relative: &str,
        expected_identity: &str,
        destination: &Self,
        destination_relative: &str,
    ) -> Result<()> {
        #[cfg(windows)]
        {
            let (source, source_name) = self.file_parent(relative)?;
            let (target, target_name) = destination.file_parent(destination_relative)?;
            source.move_child_directory(source_name, expected_identity, &target, target_name)
        }
        #[cfg(not(windows))]
        {
            let _ = (
                relative,
                expected_identity,
                destination,
                destination_relative,
            );
            Err(FrameworkError::new(
                "PLUGIN_PLATFORM_UNVERIFIED",
                "Managed plugin directory moves have not been verified on this platform",
            ))
        }
    }

    #[cfg(windows)]
    pub(crate) fn move_verified_file(&self, from: &str, to: &str, digest: &str) -> Result<()> {
        let (source, name) = self.file_parent(from)?;
        let (target, dest_name) = self.file_parent(to)?;
        source.move_verified_file(name, &target, dest_name, digest)
    }

    pub(crate) fn publish_directory(
        &self,
        relative: &str,
        identity: &str,
        destination: &Self,
        name: &str,
    ) -> Result<()> {
        let (source, source_name) = self.file_parent(relative)?;
        let (target, target_name) = destination.file_parent(name)?;
        source.move_child_directory(source_name, identity, &target, target_name)
    }

    fn file_parent<'relative>(
        &self,
        relative: &'relative str,
    ) -> Result<(platform::Directory, &'relative str)> {
        let parts = relative_parts(relative)?;
        let (filename, parents) = parts.split_last().ok_or_else(unsafe_path)?;
        Ok((self.directory.open_parts(parents)?, filename))
    }
}

impl std::fmt::Debug for ProjectRoot {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProjectRoot")
            .field("path", &self.path())
            .field("identity", &self.identity)
            .finish()
    }
}

pub(crate) fn validate_absolute(path: &Path) -> Result<()> {
    if !path.is_absolute() || path.as_os_str().len() > 16384 {
        return Err(unsafe_path().into());
    }
    for part in path.components() {
        match part {
            Component::RootDir => {}
            #[cfg(windows)]
            Component::Prefix(prefix)
                if matches!(
                    prefix.kind(),
                    std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)
                ) => {}
            Component::Normal(part) if part.to_str().is_some_and(valid_component) => {}
            _ => return Err(unsafe_path().into()),
        }
    }
    Ok(())
}

fn relative_parts(path: &str) -> Result<Vec<&str>> {
    if path.len() > 4096 {
        return Err(unsafe_path().into());
    }
    let parts: Vec<_> = path.split('/').collect();
    if parts.len() > 64 || !parts.iter().all(|part| valid_component(part)) {
        return Err(unsafe_path().into());
    }
    Ok(parts)
}

pub(super) fn valid_component(name: &str) -> bool {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.ends_with(['.', ' '])
        || name
            .chars()
            .any(|value| value.is_control() || "/\\:<>\"|?*".contains(value))
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}

pub(super) fn unsafe_path() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Path uses an unsafe component, link or non-regular object",
    )
}

pub(super) fn list_error() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Directory exceeds the requested entry limit",
    )
}

pub(super) fn conflict() -> FrameworkError {
    FrameworkError::new("FILE_CONFLICT", "File changed after inspection")
}

pub(super) fn temporary_name() -> io::Result<String> {
    Ok(format!(".tsukimi-write-{}.tmp", nonce()?))
}

pub(super) fn nonce() -> io::Result<String> {
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(hex::encode(nonce))
}

pub(super) fn read_bounded(file: &File, maximum: u64) -> Result<Vec<u8>> {
    if file.metadata()?.len() > maximum {
        return Err(size_error());
    }
    let mut bytes = Vec::new();
    file.take(maximum + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > maximum {
        return Err(size_error());
    }
    Ok(bytes)
}

pub(super) fn digest_matches(file: &File, expected: &str) -> Result<()> {
    if !hex::encode(Sha256::digest(read_bounded(file, MAX_FILE_BYTES)?))
        .eq_ignore_ascii_case(expected)
    {
        return Err(conflict());
    }
    Ok(())
}

fn size_error() -> FrameworkError {
    FrameworkError::new("FILE_TOO_LARGE", "File exceeds the maximum allowed size")
}

fn file_content(bytes: Vec<u8>) -> Result<FileContent> {
    let sha256 = hex::encode(Sha256::digest(&bytes));
    let length = bytes.len() as u64;
    let content = String::from_utf8(bytes)
        .map_err(|_| FrameworkError::new("INVALID_UTF8", "The file is not UTF-8 text"))?;
    Ok(FileContent {
        content,
        bytes: length,
        sha256,
    })
}
