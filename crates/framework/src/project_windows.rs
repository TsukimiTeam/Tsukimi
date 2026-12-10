use super::{
    FileEntry, conflict, digest_matches, list_error, temporary_name, unsafe_path, valid_component,
};
use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Write},
    mem::{offset_of, size_of},
    os::windows::{
        ffi::OsStrExt,
        fs::MetadataExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Component, Path, PathBuf},
    ptr::{null, null_mut},
    sync::Arc,
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

const FILE_RENAME_REPLACE_IF_EXISTS: u32 = 0x0000_0001;
const FILE_RENAME_POSIX_SEMANTICS: u32 = 0x0000_0002;

struct Lease {
    file: File,
    _parent: Option<Arc<Lease>>,
}

pub(super) struct Directory {
    path: PathBuf,
    lease: Arc<Lease>,
}

impl Directory {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        let mut current = PathBuf::new();
        let mut chain = None;
        for part in path.components() {
            current.push(part);
            if matches!(part, Component::Prefix(_)) {
                continue;
            }
            chain = Some(directory_lease(&current, chain)?);
        }
        let lease = chain.ok_or_else(unsafe_path)?;
        let path = final_path(&lease.file)?;
        Ok(Self { path, lease })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn identity(&self) -> io::Result<String> {
        directory_identity(&self.lease.file)
    }

    pub(super) fn open_parts(&self, parts: &[&str]) -> io::Result<Self> {
        let mut path = self.path.clone();
        let mut lease = self.lease.clone();
        for part in parts {
            path.push(part);
            lease = directory_lease(&path, Some(lease))?;
        }
        Ok(Self { path, lease })
    }

    pub(super) fn file(&self, name: &str) -> io::Result<File> {
        self.file_with_sharing(name, FILE_SHARE_READ)
    }

    pub(super) fn has_competing_file_lock(&self, name: &str) -> io::Result<bool> {
        match self.file_with_sharing(name, 0) {
            Ok(_) => Ok(false),
            Err(error) if error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32) => Ok(true),
            Err(error) => Err(error),
        }
    }

    fn file_with_sharing(&self, name: &str, sharing: u32) -> io::Result<File> {
        let file = open(
            &self.path.join(name),
            GENERIC_READ | READ_CONTROL,
            sharing,
            OPEN_EXISTING,
            false,
        )?;
        inspect(&file, false)?;
        Ok(file)
    }

    pub(super) fn entries(&self, limit: usize) -> io::Result<Vec<FileEntry>> {
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(&self.path)? {
            if entries.len() == limit {
                return Err(list_error());
            }
            let entry = entry?;
            let name = entry.file_name().into_string().map_err(|_| unsafe_path())?;
            let metadata = entry.metadata()?;
            let reparse = metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0;
            let (kind, bytes) = if reparse || !valid_component(&name) {
                ("unsupported", None)
            } else if metadata.is_dir() {
                ("directory", None)
            } else if metadata.is_file() {
                ("file", Some(metadata.len()))
            } else {
                ("unsupported", None)
            };
            entries.push(FileEntry {
                name,
                kind: kind.into(),
                bytes,
            });
        }
        Ok(entries)
    }

    pub(super) fn create_child(&self, name: &str) -> io::Result<Self> {
        let path = self.path.join(name);
        let descriptor = private_directory_security()?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        };
        check(unsafe { CreateDirectoryW(native_path(&path).as_ptr(), &attributes) })?;
        self.open_parts(&[name])
    }

    pub(super) fn create_file(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let mut file = open(
            &self.path.join(name),
            GENERIC_WRITE | DELETE,
            FILE_SHARE_READ,
            CREATE_NEW,
            false,
        )?;
        if let Err(error) = file.write_all(bytes).and_then(|()| file.sync_all()) {
            let _ = remove_created(&file);
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn replace(&self, name: &str, expected: &str, content: &[u8]) -> crate::Result<()> {
        let existing = self.file_with_sharing(name, FILE_SHARE_READ | FILE_SHARE_DELETE)?;
        digest_matches(&existing, expected)?;
        let mut temporary = open(
            &self.path.join(temporary_name()?),
            GENERIC_WRITE | DELETE | WRITE_DAC | WRITE_OWNER,
            FILE_SHARE_READ,
            CREATE_NEW,
            false,
        )?;
        let result = (|| {
            copy_security(&existing, &temporary).map_err(|error| {
                crate::FrameworkError::new("PERMISSIONS_PRESERVE_FAILED", error.to_string())
            })?;
            temporary.write_all(content)?;
            temporary.sync_all()?;
            let observed = self.file_with_sharing(name, FILE_SHARE_READ | FILE_SHARE_DELETE)?;
            if file_identity(&observed)? != file_identity(&existing)? {
                return Err(conflict());
            }
            rename_replace(&temporary, &self.path.join(name)).map_err(|error| {
                crate::FrameworkError::new("ATOMIC_REPLACE_FAILED", error.to_string())
            })?;
            Ok(())
        })();
        if result.is_err() {
            let _ = remove_created(&temporary);
        }
        result
    }

    pub(super) fn move_verified_file(
        &self,
        name: &str,
        target: &Self,
        dest_name: &str,
        digest: &str,
    ) -> crate::Result<()> {
        let file = open(
            &self.path.join(name),
            GENERIC_READ | DELETE,
            FILE_SHARE_READ,
            OPEN_EXISTING,
            false,
        )?;
        inspect(&file, false)?;
        digest_matches(&file, digest)?;
        rename_file(&file, &target.path.join(dest_name), 0)?;
        Ok(())
    }

    pub(super) fn move_child_directory(
        &self,
        name: &str,
        expected_identity: &str,
        destination: &Self,
        destination_name: &str,
    ) -> crate::Result<()> {
        let source = open(
            &self.path.join(name),
            FILE_READ_ATTRIBUTES | DELETE,
            FILE_SHARE_READ,
            OPEN_EXISTING,
            true,
        )?;
        inspect(&source, true)?;
        if directory_identity(&source)? != expected_identity {
            return Err(crate::FrameworkError::new(
                "PLUGIN_CHANGED",
                "Plugin directory no longer has the reviewed file identity",
            ));
        }
        rename_file(&source, &destination.path.join(destination_name), 0).map_err(|error| {
            let code = match error.raw_os_error() {
                Some(80 | 183) => "PLUGIN_TARGET_OCCUPIED",
                _ => "PLUGIN_MOVE_FAILED",
            };
            crate::FrameworkError::new(code, format!("Secure plugin move failed: {error}"))
        })
    }
}

fn check(result: i32) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain(Some(0)).collect()
}

fn native_path(path: &Path) -> Vec<u16> {
    if matches!(
        path.components().next(),
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), std::path::Prefix::Disk(_))
    ) {
        let mut native = OsStr::new(r"\\?\").encode_wide().collect::<Vec<_>>();
        native.extend(wide(path));
        native
    } else {
        wide(path)
    }
}

fn open(
    path: &Path,
    access: u32,
    sharing: u32,
    disposition: u32,
    directory: bool,
) -> io::Result<File> {
    let handle = unsafe {
        CreateFileW(
            native_path(path).as_ptr(),
            access,
            sharing,
            null(),
            disposition,
            FILE_FLAG_OPEN_REPARSE_POINT
                | if directory {
                    FILE_FLAG_BACKUP_SEMANTICS
                } else {
                    0
                },
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { File::from_raw_handle(handle) })
    }
}

fn directory_identity(file: &File) -> io::Result<String> {
    let mut identifier = FILE_ID_INFO::default();
    check(unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            (&raw mut identifier).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    })?;
    Ok(format!(
        "windows:{:016x}:{}",
        identifier.VolumeSerialNumber,
        hex::encode(identifier.FileId.Identifier)
    ))
}

fn directory_lease(path: &Path, parent: Option<Arc<Lease>>) -> io::Result<Arc<Lease>> {
    let file = open(
        path,
        FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        OPEN_EXISTING,
        true,
    )?;
    inspect(&file, true)?;
    Ok(Arc::new(Lease {
        file,
        _parent: parent,
    }))
}

fn information(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    check(unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) })?;
    Ok(info)
}

fn inspect(file: &File, directory: bool) -> io::Result<()> {
    let info = information(file)?;
    if unsafe { GetFileType(file.as_raw_handle()) } != FILE_TYPE_DISK
        || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) != directory
        || (!directory && info.nNumberOfLinks != 1)
    {
        return Err(unsafe_path());
    }
    Ok(())
}

fn file_identity(file: &File) -> io::Result<(u32, u32, u32)> {
    let info = information(file)?;
    Ok((
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ))
}

fn final_path(file: &File) -> io::Result<PathBuf> {
    let mut buffer = vec![0u16; 32768];
    let length = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            FILE_NAME_NORMALIZED | VOLUME_NAME_DOS,
        )
    } as usize;
    if length == 0 {
        return Err(io::Error::last_os_error());
    }
    let path = String::from_utf16(buffer.get(..length).ok_or_else(unsafe_path)?)
        .map_err(|_| unsafe_path())?;
    let path = path.strip_prefix(r"\\?\").ok_or_else(unsafe_path)?;
    let path = PathBuf::from(path);
    super::validate_absolute(&path).map_err(|_| unsafe_path())?;
    Ok(path)
}

struct SecurityDescriptor(PSECURITY_DESCRIPTOR);
impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

fn private_directory_security() -> io::Result<SecurityDescriptor> {
    use std::os::windows::io::OwnedHandle;
    unsafe {
        let mut token = null_mut();
        check(OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY,
            &mut token,
        ))?;
        let token = OwnedHandle::from_raw_handle(token);
        let mut length = 0;
        GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut length);
        if GetLastError() != ERROR_INSUFFICIENT_BUFFER || length == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buffer = vec![0usize; (length as usize).div_ceil(size_of::<usize>())];
        check(GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            length,
            &mut length,
        ))?;
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut identifier = null_mut();
        check(ConvertSidToStringSidW(user.User.Sid, &mut identifier))?;
        let _text = SecurityDescriptor(identifier.cast());
        let mut size = 0;
        while *identifier.add(size) != 0 {
            size += 1;
        }
        let account = String::from_utf16_lossy(std::slice::from_raw_parts(identifier, size));
        let mut descriptor = null_mut();
        check(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide(format!("D:P(A;OICI;FA;;;{account})")).as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        ))?;
        Ok(SecurityDescriptor(descriptor))
    }
}

fn copy_security(source: &File, destination: &File) -> io::Result<()> {
    let mut owner = null_mut();
    let mut group = null_mut();
    let mut dacl = null_mut();
    let mut descriptor = null_mut();
    let information =
        OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    let status = unsafe {
        GetSecurityInfo(
            source.as_raw_handle(),
            SE_FILE_OBJECT,
            information,
            &mut owner,
            &mut group,
            &mut dacl,
            null_mut(),
            &mut descriptor,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let descriptor = SecurityDescriptor(descriptor);
    let mut control = 0;
    let mut revision = 0;
    check(unsafe { GetSecurityDescriptorControl(descriptor.0, &mut control, &mut revision) })?;
    let protection = if control & SE_DACL_PROTECTED != 0 {
        PROTECTED_DACL_SECURITY_INFORMATION
    } else {
        UNPROTECTED_DACL_SECURITY_INFORMATION
    };
    let status = unsafe {
        SetSecurityInfo(
            destination.as_raw_handle(),
            SE_FILE_OBJECT,
            information | protection,
            owner,
            group,
            dacl,
            null(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

fn rename_replace(file: &File, destination: &Path) -> io::Result<()> {
    rename_file(
        file,
        destination,
        FILE_RENAME_REPLACE_IF_EXISTS | FILE_RENAME_POSIX_SEMANTICS,
    )
}

fn rename_file(file: &File, destination: &Path, flags: u32) -> io::Result<()> {
    let filename = native_path(destination);
    let length =
        offset_of!(FILE_RENAME_INFO, FileName) + std::mem::size_of_val(filename.as_slice());
    let mut storage = vec![0u64; length.div_ceil(size_of::<u64>())];
    unsafe {
        let info = storage.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        (*info).Anonymous.Flags = flags;
        (*info).RootDirectory = null_mut();
        (*info).FileNameLength = std::mem::size_of_val(&filename[..filename.len() - 1]) as u32;
        std::ptr::copy_nonoverlapping(
            filename.as_ptr(),
            (&raw mut (*info).FileName).cast(),
            filename.len(),
        );
        check(SetFileInformationByHandle(
            file.as_raw_handle(),
            FileRenameInfoEx,
            info.cast(),
            length as u32,
        ))
    }
}

fn remove_created(file: &File) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    check(unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&raw const info).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    })
}
