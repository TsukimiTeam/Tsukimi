use std::{
    io::Write,
    path::{Path, PathBuf},
};

use crate::{Result, RuntimeError, storage::SecureDir};

pub const MAX_CONFIG_BYTES: u64 = 8192;

pub struct ConfigArchive(SecureDir);

pub fn dependency_state(root: &Path) -> Result<PathBuf> {
    Ok(SecureDir::open(root, false)?
        .child("cache", true, false)?
        .child("project-dependencies", true, false)?
        .path)
}

impl ConfigArchive {
    pub fn open(root: &Path, instance: &str, create: bool) -> Result<Self> {
        if !valid_id(instance) {
            return Err(invalid_archive());
        }
        let directory = SecureDir::open(root, false)?
            .child("backups", create, false)?
            .child("config-files", create, false)?
            .child(instance, create, false)?;
        Ok(Self(directory))
    }

    pub fn store(&self, id: &str, bytes: &[u8]) -> Result<()> {
        if !valid_id(id) || bytes.len() as u64 > MAX_CONFIG_BYTES {
            return Err(invalid_archive());
        }
        let name = format!("{id}.txt");
        let mut file = self.0.create_file(&name)?;
        let result = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        if result.is_err() {
            let _ = self.0.remove_file(&name);
        }
        Ok(result?)
    }

    pub fn read(&self, id: &str) -> Result<Vec<u8>> {
        if !valid_id(id) {
            return Err(invalid_archive());
        }
        self.0.read_small(&format!("{id}.txt"), MAX_CONFIG_BYTES)
    }
}

fn valid_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn invalid_archive() -> RuntimeError {
    RuntimeError::new("CONFIG_ARCHIVE_INVALID", "Invalid bounded config archive")
}
