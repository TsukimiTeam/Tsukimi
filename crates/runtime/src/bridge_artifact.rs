use std::{fs::File, io::Read, path::Path};

use sha2::{Digest, Sha256};

use crate::{Result, RuntimeError, storage::SecureDir};

pub struct BridgeArtifact {
    module_url: String,
    _file: File,
    _directory: SecureDir,
}

impl BridgeArtifact {
    pub fn prepare(root: &Path, digest: &str, bytes: &[u8]) -> Result<Self> {
        if bytes.is_empty()
            || bytes.len() > 256 * 1024
            || digest != hex::encode(Sha256::digest(bytes))
        {
            return Err(RuntimeError::new(
                "BRIDGE_ARTIFACT_INVALID",
                "Bridge artifact must match the pinned bounded SHA-256",
            ));
        }
        let directory = SecureDir::open(root, false)?
            .child("bridge", true, false)?
            .child("artifacts", true, false)?;
        let name = format!("{digest}.mjs");
        if matches!(std::fs::symlink_metadata(directory.path.join(&name)), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
        {
            directory.write_atomic(&name, bytes)?;
        }
        let file = directory.read_file(&name)?;
        let mut observed = Vec::new();
        (&file).take(256 * 1024 + 1).read_to_end(&mut observed)?;
        if observed != bytes {
            return Err(RuntimeError::new(
                "BRIDGE_ARTIFACT_CHANGED",
                "The stored Bridge artifact differs from its pinned content",
            ));
        }
        let path = directory.path.join(name);
        let path_text = path
            .to_str()
            .ok_or_else(|| RuntimeError::new("UNSAFE_PATH", "Bridge path must be Unicode"))?;
        let native_path = path_text.strip_prefix("\\\\?\\").unwrap_or(path_text);
        let module_url = url::Url::from_file_path(native_path)
            .map_err(|()| RuntimeError::new("UNSAFE_PATH", "Bridge file URL is invalid"))?
            .to_string();
        Ok(Self {
            module_url,
            _file: file,
            _directory: directory,
        })
    }

    pub fn module_url(&self) -> &str {
        &self.module_url
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_artifact_refuses_changed_file_and_wrong_digest() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("月见 bridge");
        let directory = SecureDir::open(&root, true).unwrap();
        let bytes = b"export const testOnly = true;";
        let digest = hex::encode(Sha256::digest(bytes));
        let artifact = BridgeArtifact::prepare(&root, &digest, bytes).unwrap();
        assert!(artifact.module_url().starts_with("file:///"));
        assert!(artifact.module_url().contains("%20"));
        assert!(BridgeArtifact::prepare(&root, "../wrong", bytes).is_err());
        drop(artifact);
        let store = directory
            .child("bridge", false, false)
            .unwrap()
            .child("artifacts", false, false)
            .unwrap();
        store
            .write_atomic(&format!("{digest}.mjs"), b"modified")
            .unwrap();
        assert!(
            matches!(BridgeArtifact::prepare(&root, &digest, bytes), Err(error) if error.code == "BRIDGE_ARTIFACT_CHANGED")
        );
    }
}
