use std::{
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
};

use crate::{Result, RuntimeError, storage::SecureDir};

pub const MAX_SQLITE_BACKUPS: usize = 128;
const MAX_MANIFEST_BYTES: u64 = 4096;
const MANIFEST: &str = "manifest.json";
const SNAPSHOT: &str = "snapshot.sqlite";

#[derive(Clone)]
pub struct SqliteArchive(SecureDir);

pub struct SqliteArchiveStage {
    archive: SqliteArchive,
    directory: Option<SecureDir>,
    temporary: String,
    id: String,
    snapshot_created: bool,
    manifest_created: bool,
    published: bool,
}

impl SqliteArchive {
    pub fn open(root: &Path, instance: &str, create: bool) -> Result<Self> {
        check_id(instance)?;
        let directory = SecureDir::open(root, false)?
            .child("backups", create, false)?
            .child("instance-sqlite", create, false)?
            .child(instance, create, false)?;
        Ok(Self(directory))
    }

    pub fn path(&self) -> &Path {
        &self.0.path
    }

    pub fn ids(&self) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        for (count, entry) in std::fs::read_dir(self.path())?.enumerate() {
            if count >= MAX_SQLITE_BACKUPS * 2 {
                return Err(archive_limit());
            }
            let name = entry?.file_name();
            if let Some(id) = name.to_str().filter(|name| valid_id(name)) {
                ids.push(id.to_owned());
                if ids.len() > MAX_SQLITE_BACKUPS {
                    return Err(archive_limit());
                }
            }
        }
        ids.sort_unstable();
        Ok(ids)
    }

    pub fn manifest(&self, id: &str) -> Result<Vec<u8>> {
        check_id(id)?;
        self.0
            .child(id, false, false)?
            .read_small(MANIFEST, MAX_MANIFEST_BYTES)
    }

    pub fn snapshot(&self, id: &str) -> Result<File> {
        check_id(id)?;
        self.0.child(id, false, false)?.read_file(SNAPSHOT)
    }

    pub fn stage(&self, id: &str, nonce: &str) -> Result<SqliteArchiveStage> {
        check_id(id)?;
        check_id(nonce)?;
        let ids = self.ids()?;
        if ids.len() >= MAX_SQLITE_BACKUPS {
            return Err(archive_limit());
        }
        if ids.iter().any(|existing| existing == id) {
            return Err(archive_collision());
        }
        let temporary = format!("pending-{id}-{nonce}");
        match std::fs::symlink_metadata(self.path().join(&temporary)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
            Ok(_) => return Err(archive_collision()),
        }
        let directory = self.0.child(&temporary, true, true)?;
        let mut stage = SqliteArchiveStage {
            archive: self.clone(),
            directory: Some(directory),
            temporary,
            id: id.into(),
            snapshot_created: false,
            manifest_created: false,
            published: false,
        };
        drop(stage.directory()?.create_file(SNAPSHOT)?);
        stage.snapshot_created = true;
        Ok(stage)
    }
}

impl SqliteArchiveStage {
    pub fn snapshot_path(&self) -> Result<PathBuf> {
        Ok(self.directory()?.path.join(SNAPSHOT))
    }

    pub fn snapshot(&self) -> Result<File> {
        self.directory()?.read_file(SNAPSHOT)
    }

    pub fn publish(&mut self, manifest: &[u8]) -> Result<()> {
        if self.published || manifest.is_empty() || manifest.len() as u64 > MAX_MANIFEST_BYTES {
            return Err(invalid());
        }
        let directory = self.directory()?.clone();
        if directory.entries()?.as_slice() != [SNAPSHOT] {
            return Err(invalid());
        }
        let mut file = directory.create_file(MANIFEST)?;
        self.manifest_created = true;
        file.write_all(manifest)?;
        file.sync_all()?;
        drop(file);
        directory.rename_to(&self.archive.0, &self.id)?;
        self.published = true;
        Ok(())
    }

    pub fn commit(mut self) {
        self.directory.take();
    }

    pub fn rollback(mut self) -> Result<()> {
        self.discard()
    }

    fn directory(&self) -> Result<&SecureDir> {
        self.directory.as_ref().ok_or_else(invalid)
    }

    fn discard(&mut self) -> Result<()> {
        let Some(directory) = self.directory.take() else {
            return Ok(());
        };
        if self.published {
            directory.rename_to(&self.archive.0, &self.temporary)?;
        }
        if self.manifest_created {
            directory.remove_file(MANIFEST)?;
        }
        if self.snapshot_created {
            directory.remove_file(SNAPSHOT)?;
        }
        drop(directory);
        std::fs::remove_dir(self.archive.path().join(&self.temporary))?;
        Ok(())
    }
}

impl Drop for SqliteArchiveStage {
    fn drop(&mut self) {
        let _ = self.discard();
    }
}

fn check_id(value: &str) -> Result<()> {
    if valid_id(value) {
        Ok(())
    } else {
        Err(invalid())
    }
}

fn valid_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn archive_limit() -> RuntimeError {
    RuntimeError::new(
        "SQLITE_BACKUP_LIMIT",
        "Private SQLite archive has reached its capacity; no snapshots were removed",
    )
}

fn archive_collision() -> RuntimeError {
    RuntimeError::new(
        "SQLITE_BACKUP_EXISTS",
        "The SQLite backup path already exists and was not overwritten",
    )
}

fn invalid() -> RuntimeError {
    RuntimeError::new(
        "SQLITE_ARCHIVE_INVALID",
        "Invalid private SQLite archive record or file layout",
    )
}
