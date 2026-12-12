use std::{fs::File, io, path::Path};

use crate::{
    Result, RuntimeError,
    storage::{SecureDir, random_id},
};

const MANIFEST_LIMIT: u64 = 32 * 1024 * 1024;

pub struct InstanceArchive(SecureDir);

pub struct InstanceStage {
    parent: SecureDir,
    directory: Option<SecureDir>,
    temporary: String,
    target: String,
    published: bool,
}

impl InstanceArchive {
    pub fn open(root: &Path, id: &str) -> Result<Self> {
        validate_id(id)?;
        Ok(Self(archive_parent(root, false)?.child(id, false, false)?))
    }

    pub fn manifest(&self) -> Result<Vec<u8>> {
        self.0.read_small("manifest.json", MANIFEST_LIMIT)
    }

    pub fn file(&self, relative: &str) -> Result<File> {
        self.0.read_file(relative)
    }

    pub fn prepare_migration_inbox(root: &Path) -> Result<()> {
        migration_parent(root, "in", true)?;
        Ok(())
    }

    pub fn migration_in(root: &Path, id: &str) -> Result<Self> {
        validate_id(id)?;
        Ok(Self(
            migration_parent(root, "in", false)?.child(id, false, false)?,
        ))
    }
}

impl InstanceStage {
    pub fn prepare_project_parent(root: &Path) -> Result<()> {
        SecureDir::open(root, false)?.child("instances", true, false)?;
        Ok(())
    }

    pub fn backup(root: &Path, id: &str) -> Result<Self> {
        Self::new(archive_parent(root, true)?, id)
    }

    pub fn migration_out(root: &Path, id: &str) -> Result<Self> {
        Self::new(migration_parent(root, "out", true)?, id)
    }

    pub fn project(root: &Path, id: &str) -> Result<Self> {
        Self::new(
            SecureDir::open(root, false)?.child("instances", true, false)?,
            id,
        )
    }

    pub fn database(root: &Path, id: &str) -> Result<Self> {
        Self::new(
            SecureDir::open(root, false)?.child("databases", true, false)?,
            id,
        )
    }

    fn new(parent: SecureDir, id: &str) -> Result<Self> {
        validate_id(id)?;
        absent(&parent, id)?;
        let temporary = format!(".snapshot-{}", random_id()?);
        absent(&parent, &temporary)?;
        let directory = parent.child(&temporary, true, true)?;
        Ok(Self {
            parent,
            directory: Some(directory),
            temporary,
            target: id.into(),
            published: false,
        })
    }

    fn directory(&self) -> Result<&SecureDir> {
        self.directory.as_ref().ok_or_else(invalid)
    }

    pub fn available_space(&self) -> Result<u64> {
        Ok(fs2::available_space(&self.parent.path)?)
    }

    pub fn target_path(&self) -> std::path::PathBuf {
        self.parent.path.join(&self.target)
    }

    pub fn project_identity(&self) -> Result<String> {
        #[cfg(windows)]
        return self.directory()?.identity();
        #[cfg(not(windows))]
        Err(invalid())
    }

    pub fn create_directory(&self, relative: &str) -> Result<()> {
        self.directory()?.directory(relative, true)?;
        Ok(())
    }

    pub fn create_file(&self, relative: &str) -> Result<File> {
        self.directory()?.create_file(relative)
    }

    pub fn write_manifest(&self, bytes: &[u8]) -> Result<()> {
        use std::io::Write;
        if bytes.len() as u64 > MANIFEST_LIMIT {
            return Err(invalid());
        }
        let mut manifest = self.create_file("manifest.json")?;
        manifest.write_all(bytes)?;
        Ok(manifest.sync_all()?)
    }

    pub fn publish(&mut self) -> Result<()> {
        if self.published {
            return Err(invalid());
        }
        self.directory()?.rename_to(&self.parent, &self.target)?;
        self.published = true;
        Ok(())
    }

    pub fn keep(mut self) {
        self.directory.take();
    }

    fn discard(&mut self) -> Result<()> {
        let Some(directory) = self.directory.take() else {
            return Ok(());
        };
        if self.published {
            directory.rename_to(&self.parent, &self.temporary)?;
        }
        drop(directory);
        self.parent.remove_child(&self.temporary)
    }
}

impl Drop for InstanceStage {
    fn drop(&mut self) {
        let _ = self.discard();
    }
}

pub fn instance_redis_snapshot(root: &Path, id: &str) -> Result<Option<File>> {
    validate_id(id)?;
    let relative = format!("databases/{id}/data/dump.rdb");
    match SecureDir::open(root, false)?.read_file(&relative) {
        Ok(file) => Ok(Some(file)),
        Err(error)
            if error.detail.get("kind").and_then(serde_json::Value::as_str) == Some("NotFound") =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn archive_parent(root: &Path, create: bool) -> Result<SecureDir> {
    SecureDir::open(root, false)?
        .child("backups", create, false)?
        .child("instances", create, false)
}

fn migration_parent(root: &Path, direction: &str, create: bool) -> Result<SecureDir> {
    SecureDir::open(root, false)?
        .child("backups", create, false)?
        .child("migrations", create, false)?
        .child(direction, create, false)
}

fn absent(parent: &SecureDir, name: &str) -> Result<()> {
    match std::fs::symlink_metadata(parent.path.join(name)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(_) => Err(RuntimeError::new(
            "INSTANCE_SNAPSHOT_EXISTS",
            "A snapshot or restore destination is already occupied",
        )),
    }
}

fn validate_id(id: &str) -> Result<()> {
    if id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Ok(());
    }
    Err(invalid())
}

fn invalid() -> RuntimeError {
    RuntimeError::new(
        "INSTANCE_SNAPSHOT_INVALID",
        "Invalid private instance snapshot storage",
    )
}
