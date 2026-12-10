use std::{
    fs::File,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use crate::{Result, RuntimeError};

#[cfg(windows)]
#[path = "storage_windows.rs"]
mod native;
#[cfg(unix)]
#[path = "storage_unix.rs"]
mod native;

pub(crate) fn random_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| {
        RuntimeError::new(
            "ENTROPY_UNAVAILABLE",
            "Operating system randomness is unavailable",
        )
    })?;
    Ok(hex::encode(bytes))
}

pub(crate) fn valid_relative(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 4096
        || value.contains(['\\', ':', '\0'])
        || value.starts_with('/')
        || value.chars().any(char::is_control)
    {
        return Err(RuntimeError::new(
            "UNSAFE_PATH",
            "Runtime path must be a bounded relative resource path",
        ));
    }
    for component in value.split('/') {
        let basename = component
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        if component.is_empty()
            || component == "."
            || component == ".."
            || component.ends_with(['.', ' '])
            || component
                .chars()
                .any(|character| matches!(character, '<' | '>' | '"' | '|' | '?' | '*'))
            || ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&basename.as_str())
            || ["COM", "LPT"].iter().any(|prefix| {
                basename.strip_prefix(prefix).is_some_and(|number| {
                    ["1", "2", "3", "4", "5", "6", "7", "8", "9", "¹", "²", "³"].contains(&number)
                })
            })
        {
            return Err(RuntimeError::new(
                "UNSAFE_PATH",
                "Runtime path contains a traversal or reserved filesystem component",
            ));
        }
    }
    Ok(())
}

pub(crate) fn absolute(path: &Path) -> Result<()> {
    if !path.is_absolute()
        || path.to_str().is_none_or(|text| {
            text.contains('\0')
                || text
                    .split(['/', '\\'])
                    .any(|part| part == "." || part == "..")
        })
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir | Component::CurDir))
    {
        return Err(RuntimeError::new(
            "UNSAFE_PATH",
            "Runtime root must be an absolute normalized path",
        ));
    }
    Ok(())
}

pub(crate) fn join_relative(root: &Path, relative: &str) -> Result<PathBuf> {
    valid_relative(relative)?;
    Ok(relative
        .split('/')
        .fold(root.to_owned(), |path, component| path.join(component)))
}

#[derive(Clone)]
pub(crate) struct SecureDir {
    pub(crate) path: PathBuf,
    native: Arc<native::Directory>,
}

impl SecureDir {
    pub(crate) fn open(path: &Path, create: bool) -> Result<Self> {
        absolute(path)?;
        Ok(Self {
            path: path.to_owned(),
            native: Arc::new(native::Directory::open(path, create)?),
        })
    }

    pub(crate) fn child(&self, name: &str, create: bool, movable: bool) -> Result<Self> {
        valid_relative(name)?;
        if name.contains('/') {
            return Err(RuntimeError::new(
                "UNSAFE_PATH",
                "Directory child must have exactly one component",
            ));
        }
        Ok(Self {
            path: self.path.join(name),
            native: Arc::new(self.native.child(name, create, movable)?),
        })
    }

    pub(crate) fn directory(&self, relative: &str, create: bool) -> Result<Self> {
        valid_relative(relative)?;
        let mut current = self.clone();
        for component in relative.split('/') {
            current = current.child(component, create, false)?;
        }
        Ok(current)
    }

    fn file_parent(&self, relative: &str, create: bool) -> Result<(Self, String)> {
        valid_relative(relative)?;
        match relative.rsplit_once('/') {
            Some((parent, name)) => Ok((self.directory(parent, create)?, name.to_owned())),
            None => Ok((self.clone(), relative.to_owned())),
        }
    }

    pub(crate) fn create_file(&self, relative: &str) -> Result<File> {
        let (parent, name) = self.file_parent(relative, true)?;
        Ok(parent.native.file(&name, true)?)
    }

    pub(crate) fn read_file(&self, relative: &str) -> Result<File> {
        let (parent, name) = self.file_parent(relative, false)?;
        Ok(parent.native.file(&name, false)?)
    }

    pub(crate) fn write_atomic(&self, name: &str, bytes: &[u8]) -> Result<()> {
        valid_relative(name)?;
        if name.contains('/') {
            return Err(RuntimeError::new(
                "UNSAFE_PATH",
                "Atomic file must be a direct child",
            ));
        }
        let temporary = format!(".write-{}", random_id()?);
        let mut file = self.create_file(&temporary)?;
        let result = (|| {
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            self.native
                .rename_file(&temporary, name)
                .map_err(|error| RuntimeError::from(error).with_operation("atomic_file_rename"))?;
            Ok(())
        })();
        if result.is_err() {
            let _ = self.native.remove_file(&temporary);
        }
        result
    }

    pub(crate) fn read_small(&self, name: &str, maximum: u64) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.read_file(name)?
            .take(maximum + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > maximum {
            return Err(RuntimeError::new(
                "FILE_SIZE_LIMIT",
                "Runtime metadata exceeded its size limit",
            ));
        }
        Ok(bytes)
    }

    pub(crate) fn entries(&self) -> Result<Vec<String>> {
        Ok(self.native.entries()?)
    }

    pub(crate) fn remove_file(&self, name: &str) -> Result<()> {
        valid_relative(name)?;
        if name.contains('/') {
            return Err(RuntimeError::new(
                "UNSAFE_PATH",
                "Removal must name a direct child",
            ));
        }
        self.native.remove_file(name)?;
        Ok(())
    }

    pub(crate) fn rename_to(&self, parent: &Self, name: &str) -> Result<()> {
        valid_relative(name)?;
        if name.contains('/') {
            return Err(RuntimeError::new(
                "UNSAFE_PATH",
                "Generation name must be a direct child",
            ));
        }
        self.native.rename_to(&parent.native, name)?;
        Ok(())
    }

    #[cfg(windows)]
    pub(crate) fn identity(&self) -> Result<String> {
        Ok(self.native.identity()?)
    }

    pub(crate) fn remove_contents(&self) -> Result<()> {
        for name in self.entries()? {
            valid_relative(&name)?;
            match self.child(&name, false, false) {
                Ok(child) => {
                    child.remove_contents()?;
                    drop(child);
                    self.native.remove_directory(&name)?;
                }
                Err(directory_error) => match self.read_file(&name) {
                    Ok(file) => {
                        drop(file);
                        self.native.remove_file(&name)?;
                    }
                    Err(_) => return Err(directory_error),
                },
            }
        }
        Ok(())
    }

    pub(crate) fn remove_child(&self, name: &str) -> Result<()> {
        let child = self.child(name, false, false)?;
        child.remove_contents()?;
        drop(child);
        self.native.remove_directory(name)?;
        Ok(())
    }

    pub(crate) fn remove_generated_contents(&self) -> Result<()> {
        for name in self.entries()? {
            valid_relative(&name)?;
            self.native.remove_generated_entry(&name)?;
        }
        Ok(())
    }

    pub(crate) fn remove_generated_child(&self, name: &str) -> Result<()> {
        let child = self.child(name, false, false)?;
        child.remove_generated_contents()?;
        drop(child);
        self.native.remove_directory(name)?;
        Ok(())
    }
}

/// Holds a validated external file and its parent directories during execution.
pub struct ExternalFile {
    _native: native::ExternalFile,
}

pub fn external_file(path: &Path) -> Result<ExternalFile> {
    absolute(path)?;
    Ok(ExternalFile {
        _native: native::external_file(path)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_paths_reject_traversal_devices_and_windows_aliases() {
        for path in [
            "../escape",
            "a/../escape",
            "/absolute",
            "C:/absolute",
            "a\\escape",
            "a//b",
            "a/./b",
            "NUL.txt",
            "COM1",
            "x.",
            "x ",
            "a:b",
            "a\0b",
            "AUX/child",
        ] {
            assert!(
                valid_relative(path).is_err(),
                "unexpected safe path: {path:?}"
            );
        }
        assert!(valid_relative("月见 环境/bin/node.exe").is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn canonical_root_paths_keep_native_separators() {
        let root = Path::new(r"\\?\C:\月见 runtime");
        let result = join_relative(root, "runtimes/node/24/node.exe").unwrap();
        assert_eq!(
            result,
            Path::new(r"\\?\C:\月见 runtime\runtimes\node\24\node.exe")
        );
        assert!(join_relative(root, "../outside").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn private_native_files_support_deep_nonverbatim_chinese_paths() {
        use std::os::windows::ffi::OsStrExt;

        let temporary = tempfile::Builder::new()
            .prefix("月见 long path ")
            .tempdir()
            .unwrap();
        let mut root = SecureDir::open(&temporary.path().join("private"), true).unwrap();
        for index in 0..9 {
            root = root
                .child(
                    &format!("月见依赖目录-{index}-{}", "directory".repeat(3)),
                    true,
                    false,
                )
                .unwrap();
        }
        assert!(root.path.as_os_str().encode_wide().count() > 350);
        for content in [b"original".as_slice(), b"replacement".as_slice()] {
            root.write_atomic("field_behavior.js", content).unwrap();
            assert_eq!(root.read_small("field_behavior.js", 1024).unwrap(), content);
        }
        let held = external_file(&root.path.join("field_behavior.js")).unwrap();
        assert!(std::fs::remove_file(root.path.join("field_behavior.js")).is_err());
        drop(held);
        root.remove_file("field_behavior.js").unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn external_execution_holds_parent_against_rename() {
        let temporary = tempfile::tempdir().unwrap();
        let directory = temporary.path().join("月见 executable");
        std::fs::create_dir(&directory).unwrap();
        let executable = directory.join("probe.exe");
        std::fs::write(&executable, b"path guard fixture").unwrap();
        let held = external_file(&executable).unwrap();
        let replacement = temporary.path().join("renamed");
        assert!(std::fs::rename(&directory, &replacement).is_err());
        assert!(std::fs::remove_file(&executable).is_err());
        drop(held);
        std::fs::rename(&directory, &replacement).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn canonical_atomic_replacements_keep_terminated_native_names() {
        let temporary = tempfile::Builder::new()
            .prefix("月见 atomic ")
            .tempdir()
            .unwrap();
        let root = SecureDir::open(
            &temporary.path().canonicalize().unwrap().join("私有 数据"),
            true,
        )
        .unwrap();
        for width in 0..16 {
            let name = format!("owned-{}.json", "x".repeat(width));
            for expected in [
                b"old".as_slice(),
                b"replacement".as_slice(),
                b"final".as_slice(),
            ] {
                root.write_atomic(&name, expected).unwrap();
                assert_eq!(root.read_small(&name, 1024).unwrap(), expected);
            }
        }
    }
}
