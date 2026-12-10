use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

use crate::{
    OwnerIdentity, OwnerShutdownStatus, checked_path, denied, invalid, platform::SecureRoot,
    random_hex, read_shutdown_receipt,
};

pub struct DesktopUpdateStorage(SecureRoot);

impl DesktopUpdateStorage {
    pub fn open(data: &Path, namespace: &str, create: bool) -> io::Result<Self> {
        if !(namespace == "portable" || namespace.strip_prefix("installed-").is_some_and(valid_id))
        {
            return Err(invalid("invalid desktop update namespace"));
        }
        let root = SecureRoot::open(&checked_path(data)?, false)?;
        Ok(Self(SecureRoot::open(
            &root.path().join("desktop-updates").join(namespace),
            create,
        )?))
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }

    pub fn space(&self) -> io::Result<u64> {
        fs2::available_space(self.path())
    }

    pub fn lock(&self) -> io::Result<File> {
        let file = self.0.open_file("update.lock", true)?;
        fs2::FileExt::try_lock_exclusive(&file)?;
        Ok(file)
    }

    pub fn allocate(&self) -> io::Result<(String, Self)> {
        let id = random_hex(16)?;
        if self.path().join(&id).try_exists()? {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        let stage = Self(SecureRoot::open(&self.path().join(&id), true)?);
        Ok((id, stage))
    }

    pub fn generation(&self, id: &str) -> io::Result<Self> {
        if !valid_id(id) {
            return Err(invalid("invalid desktop update generation"));
        }
        Ok(Self(SecureRoot::open(&self.path().join(id), false)?))
    }

    pub fn create(&self, name: &str) -> io::Result<File> {
        match name {
            "tsukimi-desktop.exe" | "tsukimi-daemon.exe" | "manager-before.sqlite" => {
                self.0.create_new_file(name)
            }
            _ => Err(invalid("invalid desktop payload name")),
        }
    }

    pub fn pin(&self, name: &str) -> io::Result<File> {
        match name {
            "tsukimi-desktop.exe" | "tsukimi-daemon.exe" | "manager-before.sqlite" => {
                self.0.pin_file(name)
            }
            _ => Err(invalid("invalid desktop payload name")),
        }
    }

    pub fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        small(&self.0, name)
    }

    pub fn write(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let limit = metadata_limit(name)?;
        if bytes.len() as u64 > limit {
            return Err(invalid("desktop update metadata exceeds bounds"));
        }
        self.0.write_atomic(name, bytes)
    }

    pub fn probe_copy(&self, source: &mut File) -> io::Result<PathBuf> {
        let probe = self.path().join("probe");
        if probe.try_exists()? {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        let root = SecureRoot::open(&probe, true)?;
        let state = SecureRoot::open(&root.path().join("state"), true)?;
        let mut file = state.create_new_file("manager.sqlite")?;
        let expected = source.metadata()?.len();
        if io::copy(&mut source.take(expected + 1), &mut file)? != expected {
            return Err(denied("probe copy differs from snapshot size"));
        }
        file.sync_all()?;
        root.write_atomic("probe.json", b"tsukimi.desktop-update.probe.v1")?;
        Ok(probe)
    }

    pub fn authorized_test_root(data: &Path) -> io::Result<bool> {
        let root = SecureRoot::open(&checked_path(data)?, false)?;
        Ok(
            small(&root, "test-channel.json")?.as_deref()
                == Some(b"tsukimi.desktop-update.test.v1"),
        )
    }
}

pub struct OfflineOwner {
    root: SecureRoot,
    _lock: File,
}

impl OfflineOwner {
    pub fn acquire(root: &Path, owner: &OwnerIdentity) -> io::Result<Self> {
        let root = SecureRoot::open(&checked_path(root)?, false)?;
        let lock = root.open_file("owner.lock", false)?;
        fs2::FileExt::try_lock_exclusive(&lock)?;
        if root.path().join("discovery.json").try_exists()?
            || read_shutdown_receipt(root.path(), owner)?.status != OwnerShutdownStatus::Succeeded
        {
            return Err(denied(
                "desktop update requires a clean offline owner generation",
            ));
        }
        Ok(Self { root, _lock: lock })
    }

    pub fn database(&self) -> io::Result<File> {
        let state = SecureRoot::open(&self.root.path().join("state"), false)?;
        for name in [
            "manager.sqlite-wal",
            "manager.sqlite-shm",
            "manager.sqlite-journal",
        ] {
            match std::fs::symlink_metadata(state.path().join(name)) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
                Ok(_) => return Err(denied("closed manager database contains an SQLite sidecar")),
            }
        }
        state.pin_file("manager.sqlite")
    }
}

pub fn desktop_probe_root(path: &Path) -> io::Result<()> {
    let root = SecureRoot::open(&checked_path(path)?, false)?;
    let stage = root
        .path()
        .parent()
        .ok_or_else(|| invalid("missing probe generation"))?;
    if root.path().file_name().and_then(|name| name.to_str()) != Some("probe")
        || !stage
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(valid_id)
        || small(&root, "probe.json")?.as_deref() != Some(b"tsukimi.desktop-update.probe.v1")
    {
        return Err(denied("not a Tsukimi desktop update probe directory"));
    }
    Ok(())
}

pub fn mark_desktop_probe_ready(path: &Path, version: &str) -> io::Result<()> {
    desktop_probe_root(path)?;
    if version.is_empty() || version.len() > 64 {
        return Err(invalid("invalid desktop probe version"));
    }
    SecureRoot::open(&checked_path(path)?, false)?.write_atomic("ui-ready.json", version.as_bytes())
}

pub fn desktop_probe_ready(path: &Path, version: &str) -> io::Result<bool> {
    desktop_probe_root(path)?;
    let root = SecureRoot::open(&checked_path(path)?, false)?;
    Ok(small(&root, "ui-ready.json")?.as_deref() == Some(version.as_bytes()))
}

fn small(root: &SecureRoot, name: &str) -> io::Result<Option<Vec<u8>>> {
    let limit = metadata_limit(name)?;
    let file = match root.pin_file(name) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() as u64 > limit {
        return Err(invalid("invalid desktop update metadata size"));
    }
    Ok(Some(bytes))
}

fn metadata_limit(name: &str) -> io::Result<u64> {
    match name {
        "active.json" | "snapshot.json" | "manifest.json" => Ok(8192),
        "manifest.sig" => Ok(130),
        "probe.json" | "test-channel.json" | "ui-ready.json" => Ok(128),
        _ => Err(invalid("invalid desktop update metadata name")),
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
