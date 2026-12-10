use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

use crate::{checked_path, platform::SecureRoot, random_hex};

pub struct ServerInstallation {
    root: SecureRoot,
    _lock: File,
}

impl ServerInstallation {
    pub fn open(root: &Path, create: bool) -> io::Result<Self> {
        let root = SecureRoot::open(&checked_path(root)?, create)?;
        let lock = root.open_file("update.lock", true)?;
        fs2::FileExt::try_lock_exclusive(&lock)?;
        Ok(Self { root, _lock: lock })
    }

    pub fn path(&self) -> &Path {
        self.root.path()
    }

    pub fn active(&self) -> io::Result<Option<Vec<u8>>> {
        let file = match self.root.open_file("active.json", false) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut active = Vec::new();
        file.take(2049).read_to_end(&mut active)?;
        if active.len() > 2048 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid active Server receipt",
            ));
        }
        Ok(Some(active))
    }

    pub fn activate(&self, receipt: &[u8]) -> io::Result<()> {
        if receipt.len() > 2048 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid active Server receipt",
            ));
        }
        self.root.write_atomic("active.json", receipt)
    }

    pub fn new_candidate(&self) -> io::Result<(String, File)> {
        let name = format!("tsukimi-server-{}.exe", random_hex(16)?);
        let file = self.root.create_new_file(&name)?;
        Ok((name, file))
    }

    pub fn new_probe_root(&self) -> io::Result<PathBuf> {
        let path = self.path().join(format!("probe-{}", random_hex(16)?));
        if path.try_exists()? {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Server probe root is occupied",
            ));
        }
        SecureRoot::open(&path, true)?;
        Ok(path)
    }

    pub fn discard_candidate(&self, name: &str) -> io::Result<()> {
        if !name
            .strip_prefix("tsukimi-server-")
            .and_then(|suffix| suffix.strip_suffix(".exe"))
            .is_some_and(|identifier| {
                identifier.len() == 32 && identifier.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid staged Server image",
            ));
        }
        self.root.remove_file(name)
    }
}
