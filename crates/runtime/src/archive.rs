use std::{
    collections::BTreeSet,
    io::{Cursor, Read, Write},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256, Sha512};
use tokio_util::sync::CancellationToken;

use crate::{
    ArchiveFormat, Manifest, ProgressCallback, Result, RuntimeError, RuntimeProgress, Stage,
    storage::{SecureDir, valid_relative},
};

const XZ_MEMORY_KIB: u32 = 128 * 1024;

pub(crate) fn snapshot(
    mut file: std::fs::File,
    manifest: &Manifest,
    cancel: &CancellationToken,
    progress: &ProgressCallback,
) -> Result<Vec<u8>> {
    if file.metadata()?.len() != manifest.archive_bytes {
        return Err(RuntimeError::new(
            "ARCHIVE_SIZE_MISMATCH",
            "Archive length differs from its trusted manifest",
        ));
    }
    let mut bytes = Vec::with_capacity(manifest.archive_bytes as usize);
    let mut buffer = [0u8; 65536];
    loop {
        if cancel.is_cancelled() {
            return Err(RuntimeError::cancelled());
        }
        let length = file.read(&mut buffer)?;
        if length == 0 {
            break;
        }
        if bytes.len() as u64 + length as u64 > manifest.archive_bytes {
            return Err(RuntimeError::new(
                "ARCHIVE_SIZE_MISMATCH",
                "Archive grew while being verified",
            ));
        }
        bytes.extend_from_slice(&buffer[..length]);
        progress(RuntimeProgress {
            stage: Stage::Verify,
            bytes: bytes.len() as u64,
            total_bytes: Some(manifest.archive_bytes),
            files: 0,
            total_files: None,
        });
    }
    if bytes.len() as u64 != manifest.archive_bytes
        || hex::encode(Sha256::digest(&bytes)) != manifest.integrity.sha256
    {
        return Err(RuntimeError::new(
            "ARCHIVE_CHECKSUM_MISMATCH",
            "Archive SHA-256 differs from its trusted manifest",
        ));
    }
    if let Some(expected) = &manifest.integrity.sha512_sri
        && format!("sha512-{}", STANDARD.encode(Sha512::digest(&bytes))) != *expected
    {
        return Err(RuntimeError::new(
            "ARCHIVE_CHECKSUM_MISMATCH",
            "Archive does not match the npm registry SHA-512 integrity",
        ));
    }
    Ok(bytes)
}

fn rejected(message: &str) -> RuntimeError {
    RuntimeError::new("UNSAFE_ARCHIVE", message)
}

struct Extraction<'a> {
    root: &'a SecureDir,
    manifest: &'a Manifest,
    cancel: &'a CancellationToken,
    progress: &'a ProgressCallback,
    count: u32,
    expanded: u64,
    paths: BTreeSet<String>,
}

impl Extraction<'_> {
    fn entry(
        &mut self,
        original: &str,
        directory: bool,
        length: u64,
        executable: bool,
        mut input: impl Read,
    ) -> Result<()> {
        if self.cancel.is_cancelled() {
            return Err(RuntimeError::cancelled());
        }
        self.count = self
            .count
            .checked_add(1)
            .ok_or_else(|| rejected("Archive entry count overflow"))?;
        if self.count > self.manifest.max_files {
            return Err(rejected("Archive exceeds its entry limit"));
        }
        let name = if directory {
            original.trim_end_matches('/')
        } else {
            original
        };
        valid_relative(name)?;
        if !self.paths.insert(name.to_lowercase()) {
            return Err(rejected("Archive has duplicate or case-colliding paths"));
        }
        let relative = match &self.manifest.strip_prefix {
            Some(prefix) if name == prefix && directory => return Ok(()),
            Some(prefix) => name
                .strip_prefix(&format!("{prefix}/"))
                .ok_or_else(|| rejected("Archive entry is outside its reviewed prefix"))?,
            None => name,
        };
        valid_relative(relative)?;
        if directory {
            if length != 0 {
                return Err(rejected("Archive directory has a nonempty payload"));
            }
            self.root.directory(relative, true)?;
        } else {
            self.expanded = self
                .expanded
                .checked_add(length)
                .ok_or_else(|| rejected("Expanded archive size overflow"))?;
            if self.expanded > self.manifest.max_expanded_bytes {
                return Err(rejected("Archive exceeds its expanded-byte limit"));
            }
            let mut output = self.root.create_file(relative)?;
            let mut copied = 0u64;
            let mut buffer = [0u8; 65536];
            loop {
                if self.cancel.is_cancelled() {
                    return Err(RuntimeError::cancelled());
                }
                let read = input
                    .read(&mut buffer)
                    .map_err(|_| rejected("Archive compressed data or CRC is invalid"))?;
                if read == 0 {
                    break;
                }
                copied += read as u64;
                if copied > length {
                    return Err(rejected("Archive entry exceeded its declared length"));
                }
                output.write_all(&buffer[..read])?;
            }
            if copied != length {
                return Err(rejected("Archive entry was truncated"));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                output.set_permissions(std::fs::Permissions::from_mode(if executable {
                    0o700
                } else {
                    0o600
                }))?;
            }
            #[cfg(windows)]
            let _ = executable;
            output.sync_all()?;
        }
        (self.progress)(RuntimeProgress {
            stage: Stage::Extract,
            bytes: self.expanded,
            total_bytes: Some(self.manifest.expanded_bytes),
            files: self.count,
            total_files: None,
        });
        Ok(())
    }
}

pub(crate) fn extract(
    bytes: &[u8],
    root: &SecureDir,
    manifest: &Manifest,
    cancel: &CancellationToken,
    progress: &ProgressCallback,
) -> Result<()> {
    let mut extraction = Extraction {
        root,
        manifest,
        cancel,
        progress,
        count: 0,
        expanded: 0,
        paths: BTreeSet::new(),
    };
    match manifest.archive_format {
        ArchiveFormat::Zip => {
            let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
                .map_err(|_| rejected("Invalid ZIP archive"))?;
            if archive.len() > manifest.max_files as usize {
                return Err(rejected("ZIP entry count exceeds the manifest limit"));
            }
            for index in 0..archive.len() {
                let entry = archive
                    .by_index(index)
                    .map_err(|_| rejected("Invalid ZIP entry"))?;
                if entry.encrypted() {
                    return Err(rejected("Encrypted ZIP entries are not supported"));
                }
                let mode = entry.unix_mode().unwrap_or(0);
                let kind = mode & 0o170000;
                if !matches!(kind, 0 | 0o100000 | 0o040000) {
                    return Err(rejected(
                        "ZIP symlinks, devices and special entries are forbidden",
                    ));
                }
                let name = std::str::from_utf8(entry.name_raw())
                    .map_err(|_| rejected("ZIP member names must be UTF-8"))?
                    .to_owned();
                extraction.entry(
                    &name,
                    entry.is_dir(),
                    entry.size(),
                    mode & 0o111 != 0,
                    entry,
                )?;
            }
        }
        ArchiveFormat::TarGz | ArchiveFormat::TarXz => {
            let reader: Box<dyn Read + '_> = match manifest.archive_format {
                ArchiveFormat::TarGz => Box::new(flate2::read::GzDecoder::new(bytes)),
                ArchiveFormat::TarXz => Box::new(lzma_rust2::XzReader::new_mem_limit(
                    bytes,
                    false,
                    XZ_MEMORY_KIB,
                )),
                _ => unreachable!(),
            };
            let mut archive = tar::Archive::new(reader);
            for entry in archive
                .entries()
                .map_err(|_| rejected("Invalid TAR archive"))?
            {
                let entry = entry.map_err(|_| rejected("Invalid TAR entry"))?;
                let kind = entry.header().entry_type();
                if !kind.is_file() && !kind.is_dir() {
                    return Err(rejected(
                        "TAR links, devices, sparse files and special entries are forbidden",
                    ));
                }
                let name = std::str::from_utf8(&entry.path_bytes())
                    .map_err(|_| rejected("TAR names must be UTF-8"))?
                    .to_owned();
                let executable = entry
                    .header()
                    .mode()
                    .map_err(|_| rejected("Invalid TAR mode"))?
                    & 0o111
                    != 0;
                extraction.entry(&name, kind.is_dir(), entry.size(), executable, entry)?;
            }
        }
    }
    if extraction.expanded != manifest.expanded_bytes {
        return Err(rejected(
            "Expanded archive byte count differs from the reviewed manifest",
        ));
    }
    for entry in manifest.entrypoints.values() {
        root.read_file(entry)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn fixture(format: ArchiveFormat) -> Manifest {
        let mut manifest = crate::bundled_catalog().unwrap().remove(0);
        manifest.archive_format = format;
        manifest.strip_prefix = None;
        manifest.entrypoints.clear();
        manifest.expanded_bytes = 4;
        manifest.max_expanded_bytes = 8;
        manifest.max_files = 3;
        manifest
    }

    fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in entries {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn attempt(bytes: &[u8], manifest: &Manifest) -> Result<()> {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary
            .path()
            .canonicalize()
            .unwrap()
            .join("私有 extraction");
        let root = SecureDir::open(&path, true).unwrap();
        extract(
            bytes,
            &root,
            manifest,
            &CancellationToken::new(),
            &(Arc::new(|_| {}) as ProgressCallback),
        )
    }

    #[test]
    fn zip_traversal_case_collision_count_and_size_limits_are_enforced() {
        let manifest = fixture(ArchiveFormat::Zip);
        for entries in [
            vec![("../outside", b"data".as_slice())],
            vec![("A", b"ab".as_slice()), ("a", b"cd".as_slice())],
            vec![("a", b"0123456789".as_slice())],
            vec![
                ("1", b"a".as_slice()),
                ("2", b"b".as_slice()),
                ("3", b"c".as_slice()),
                ("4", b"d".as_slice()),
            ],
        ] {
            assert!(attempt(&zip(&entries), &manifest).is_err());
        }
        attempt(&zip(&[("月见 path/file", b"data")]), &manifest).unwrap();
    }

    #[test]
    fn xz_tar_preserves_unicode_and_rejects_a_byte_budget_violation() {
        let writer =
            lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::with_preset(3)).unwrap();
        let mut archive = tar::Builder::new(writer);
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o644);
        header.set_size(4);
        header.set_cksum();
        archive
            .append_data(&mut header, "月见 path/item", b"data".as_slice())
            .unwrap();
        let bytes = archive.into_inner().unwrap().finish().unwrap();
        let manifest = fixture(ArchiveFormat::TarXz);
        attempt(&bytes, &manifest).unwrap();
        let mut bounded = manifest;
        bounded.expanded_bytes = 3;
        assert!(attempt(&bytes, &bounded).is_err());
        let mut decoder = lzma_rust2::XzReader::new_mem_limit(bytes.as_slice(), false, 1);
        assert!(decoder.read(&mut [0; 16]).is_err());
    }

    #[test]
    fn tar_symlinks_and_hardlinks_are_rejected_before_writing_targets() {
        for kind in [tar::EntryType::Symlink, tar::EntryType::Link] {
            let compressor =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            let mut archive = tar::Builder::new(compressor);
            let mut header = tar::Header::new_gnu();
            header.set_mode(0o777);
            header.set_size(0);
            header.set_entry_type(kind);
            header.set_link_name("../../outside").unwrap();
            header.set_cksum();
            archive
                .append_data(&mut header, "link", std::io::empty())
                .unwrap();
            let bytes = archive.into_inner().unwrap().finish().unwrap();
            assert!(attempt(&bytes, &fixture(ArchiveFormat::TarGz)).is_err());
        }
    }
}
