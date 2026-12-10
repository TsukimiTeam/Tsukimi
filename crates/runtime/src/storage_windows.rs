use std::{
    ffi::{OsStr, c_void},
    fs::File,
    io,
    mem::{offset_of, size_of},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Component, Path, PathBuf, Prefix},
    ptr::{null, null_mut},
    sync::Arc,
};

use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
    System::{SystemServices::ACCESS_ALLOWED_ACE_TYPE, Threading::*},
};

fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain(Some(0)).collect()
}
fn wide_path(path: &Path) -> Vec<u16> {
    let mut encoded: Vec<u16> = path.as_os_str().encode_wide().collect();
    if matches!(path.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_)))
        && path.is_absolute()
    {
        for character in &mut encoded {
            if *character == u16::from(b'/') {
                *character = u16::from(b'\\');
            }
        }
        let mut extended: Vec<u16> = r"\\?\".encode_utf16().collect();
        extended.extend(encoded);
        encoded = extended;
    }
    encoded.push(0);
    encoded
}
fn check(result: i32) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
fn own(handle: HANDLE) -> io::Result<File> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { File::from_raw_handle(handle) })
    }
}
fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Runtime filesystem object is linked, nonprivate or unsafe",
    )
}
struct Allocation(*mut c_void);
impl Drop for Allocation {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

fn current_user() -> io::Result<Vec<usize>> {
    unsafe {
        let mut token = null_mut();
        check(OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY,
            &mut token,
        ))?;
        let token = own(token)?;
        let mut length = 0;
        GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut length);
        if GetLastError() != ERROR_INSUFFICIENT_BUFFER || length == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut bytes = vec![0usize; (length as usize).div_ceil(size_of::<usize>())];
        check(GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            bytes.as_mut_ptr().cast(),
            length,
            &mut length,
        ))?;
        Ok(bytes)
    }
}
fn sid(bytes: &[usize]) -> PSID {
    unsafe { (*bytes.as_ptr().cast::<TOKEN_USER>()).User.Sid }
}
fn security(directory: bool) -> io::Result<Allocation> {
    unsafe {
        let user = current_user()?;
        let mut text = null_mut();
        check(ConvertSidToStringSidW(sid(&user), &mut text))?;
        let _text = Allocation(text.cast());
        let mut length = 0;
        while *text.add(length) != 0 {
            length += 1;
        }
        let identifier = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        let flags = if directory { "OICI" } else { "" };
        let mut descriptor = null_mut();
        check(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide(format!("O:{identifier}D:P(A;{flags};FA;;;{identifier})")).as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        ))?;
        Ok(Allocation(descriptor))
    }
}
fn attributes(descriptor: &Allocation) -> SECURITY_ATTRIBUTES {
    SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    }
}
fn inspect(file: &File, directory: bool, private: bool) -> io::Result<()> {
    inspect_file(file, directory, private, false)
}

fn inspect_file(file: &File, directory: bool, private: bool, external: bool) -> io::Result<()> {
    unsafe {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        check(GetFileInformationByHandle(file.as_raw_handle(), &mut info))?;
        if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) != directory
            || (!directory && !external && info.nNumberOfLinks != 1)
        {
            return Err(denied());
        }
        if !private {
            return Ok(());
        }
        let user = current_user()?;
        let mut descriptor = null_mut();
        let mut owner = null_mut();
        let mut acl = null_mut();
        let status = GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut descriptor,
        );
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let _descriptor = Allocation(descriptor);
        if owner.is_null()
            || EqualSid(owner, sid(&user)) == 0
            || acl.is_null()
            || IsValidAcl(acl) == 0
            || (*acl).AceCount != 1
        {
            return Err(denied());
        }
        let mut pointer = null_mut();
        check(GetAce(acl, 0, &mut pointer))?;
        let ace = &*pointer.cast::<ACCESS_ALLOWED_ACE>();
        if u32::from(ace.Header.AceType) != ACCESS_ALLOWED_ACE_TYPE
            || EqualSid((&raw const ace.SidStart).cast_mut().cast(), sid(&user)) == 0
            || u32::from(ace.Header.AceFlags) & INHERIT_ONLY_ACE != 0
            || (directory
                && u32::from(ace.Header.AceFlags) & (OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE)
                    != (OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE))
        {
            return Err(denied());
        }
        Ok(())
    }
}

struct Lease {
    file: File,
    _parent: Option<Arc<Lease>>,
}
pub(super) struct Directory {
    path: PathBuf,
    lease: Arc<Lease>,
    movable: bool,
}
impl Directory {
    pub(super) fn identity(&self) -> io::Result<String> {
        let mut information = FILE_ID_INFO::default();
        check(unsafe {
            GetFileInformationByHandleEx(
                self.lease.file.as_raw_handle(),
                FileIdInfo,
                (&raw mut information).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            )
        })?;
        Ok(format!(
            "windows:{:016x}:{}",
            information.VolumeSerialNumber,
            hex::encode(information.FileId.Identifier)
        ))
    }

    pub(super) fn open(path: &Path, create: bool) -> io::Result<Self> {
        if !matches!(path.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        {
            return Err(denied());
        }
        let descriptor = security(true)?;
        let mut parent = None;
        let mut current = PathBuf::new();
        for part in path.components() {
            current.push(part);
            if matches!(part, Component::Prefix(_)) {
                continue;
            }
            let mut handle = unsafe {
                CreateFileW(
                    wide_path(&current).as_ptr(),
                    FILE_READ_ATTRIBUTES | READ_CONTROL,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                    null_mut(),
                )
            };
            if handle == INVALID_HANDLE_VALUE
                && create
                && io::Error::last_os_error().kind() == io::ErrorKind::NotFound
            {
                let result = unsafe {
                    CreateDirectoryW(wide_path(&current).as_ptr(), &attributes(&descriptor))
                };
                if result == 0 && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
                    return Err(io::Error::last_os_error());
                }
                handle = unsafe {
                    CreateFileW(
                        wide_path(&current).as_ptr(),
                        FILE_READ_ATTRIBUTES | READ_CONTROL,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        null(),
                        OPEN_EXISTING,
                        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                        null_mut(),
                    )
                };
            }
            let file = own(handle)?;
            inspect(&file, true, false)?;
            parent = Some(Arc::new(Lease {
                file,
                _parent: parent,
            }));
        }
        let lease = parent.ok_or_else(denied)?;
        inspect(&lease.file, true, true)?;
        Ok(Self {
            path: path.to_owned(),
            lease,
            movable: false,
        })
    }
    pub(super) fn child(&self, name: &str, create: bool, movable: bool) -> io::Result<Self> {
        let path = self.path.join(name);
        let descriptor = security(true)?;
        if create {
            let result =
                unsafe { CreateDirectoryW(wide_path(&path).as_ptr(), &attributes(&descriptor)) };
            if result == 0 && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
                return Err(io::Error::last_os_error());
            }
        }
        let access = FILE_READ_ATTRIBUTES | READ_CONTROL | if movable { DELETE } else { 0 };
        let file = own(unsafe {
            CreateFileW(
                wide_path(&path).as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                null_mut(),
            )
        })?;
        inspect(&file, true, true)?;
        Ok(Self {
            path,
            lease: Arc::new(Lease {
                file,
                _parent: Some(self.lease.clone()),
            }),
            movable,
        })
    }
    pub(super) fn file(&self, name: &str, create: bool) -> io::Result<File> {
        let descriptor = security(false)?;
        let file = own(unsafe {
            CreateFileW(
                wide_path(&self.path.join(name)).as_ptr(),
                GENERIC_READ | READ_CONTROL | if create { GENERIC_WRITE } else { 0 },
                FILE_SHARE_READ,
                &attributes(&descriptor),
                if create { CREATE_NEW } else { OPEN_EXISTING },
                FILE_FLAG_OPEN_REPARSE_POINT,
                null_mut(),
            )
        })?;
        inspect(&file, false, true)?;
        Ok(file)
    }
    pub(super) fn entries(&self) -> io::Result<Vec<String>> {
        std::fs::read_dir(&self.path)?
            .map(|entry| entry?.file_name().into_string().map_err(|_| denied()))
            .collect()
    }
    pub(super) fn rename_file(&self, source: &str, destination: &str) -> io::Result<()> {
        match self.file(destination, false) {
            Ok(file) => drop(file),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let file = own(unsafe {
            CreateFileW(
                wide_path(&self.path.join(source)).as_ptr(),
                DELETE | FILE_READ_ATTRIBUTES | READ_CONTROL,
                FILE_SHARE_READ,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT,
                null_mut(),
            )
        })?;
        inspect(&file, false, true)?;
        rename(&file, &self.path.join(destination), true)
    }
    pub(super) fn rename_to(&self, parent: &Self, destination: &str) -> io::Result<()> {
        if !self.movable {
            return Err(denied());
        }
        rename(&self.lease.file, &parent.path.join(destination), false)
    }
    pub(super) fn remove_file(&self, name: &str) -> io::Result<()> {
        drop(self.file(name, false)?);
        std::fs::remove_file(self.path.join(name))
    }
    pub(super) fn remove_directory(&self, name: &str) -> io::Result<()> {
        std::fs::remove_dir(self.path.join(name))
    }

    pub(super) fn remove_generated_entry(&self, name: &str) -> io::Result<()> {
        let path = self.path.join(name);
        let file = own(unsafe {
            CreateFileW(
                wide_path(&path).as_ptr(),
                DELETE | FILE_READ_ATTRIBUTES | READ_CONTROL,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                null_mut(),
            )
        })?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe {
            check(GetFileInformationByHandle(file.as_raw_handle(), &mut info))?;
        }
        let directory = info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
        inspect(&file, directory, false)?;
        let user = current_user()?;
        let mut owner = null_mut();
        let mut descriptor = null_mut();
        let status = unsafe {
            GetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION,
                &mut owner,
                null_mut(),
                null_mut(),
                null_mut(),
                &mut descriptor,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let _descriptor = Allocation(descriptor);
        if owner.is_null() || unsafe { EqualSid(owner, sid(&user)) } == 0 {
            return Err(denied());
        }
        let child = Self {
            path,
            lease: Arc::new(Lease {
                file,
                _parent: Some(self.lease.clone()),
            }),
            movable: false,
        };
        if directory {
            for entry in child.entries()? {
                child.remove_generated_entry(&entry)?;
            }
        }
        let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
        unsafe {
            check(SetFileInformationByHandle(
                child.lease.file.as_raw_handle(),
                FileDispositionInfo,
                (&raw const disposition).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as u32,
            ))
        }
    }
}

fn rename(file: &File, destination: &Path, replace: bool) -> io::Result<()> {
    let destination = wide_path(destination);
    let filename = &destination[..destination.len() - 1];
    let length =
        offset_of!(FILE_RENAME_INFO, FileName) + std::mem::size_of_val(destination.as_slice());
    let mut storage = vec![0u64; length.div_ceil(size_of::<u64>())];
    unsafe {
        let info = storage.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        (*info).Anonymous.ReplaceIfExists = replace;
        (*info).RootDirectory = null_mut();
        (*info).FileNameLength = std::mem::size_of_val(filename) as u32;
        std::ptr::copy_nonoverlapping(
            destination.as_ptr(),
            (&raw mut (*info).FileName).cast(),
            destination.len(),
        );
        check(SetFileInformationByHandle(
            file.as_raw_handle(),
            FileRenameInfo,
            info.cast(),
            length as u32,
        ))
    }
}

pub(super) struct ExternalFile {
    _held: Vec<File>,
}

pub(super) fn external_file(path: &Path) -> io::Result<ExternalFile> {
    let mut current = PathBuf::new();
    let mut held = Vec::new();
    let components: Vec<_> = path.components().collect();
    for (index, part) in components.iter().enumerate() {
        current.push(part);
        if matches!(part, Component::Prefix(_)) {
            continue;
        }
        let directory = index + 1 != components.len();
        let file = own(unsafe {
            CreateFileW(
                wide_path(&current).as_ptr(),
                FILE_READ_ATTRIBUTES | READ_CONTROL | if directory { 0 } else { GENERIC_READ },
                if directory {
                    FILE_SHARE_READ | FILE_SHARE_WRITE
                } else {
                    FILE_SHARE_READ
                },
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT
                    | if directory {
                        FILE_FLAG_BACKUP_SEMANTICS
                    } else {
                        0
                    },
                null_mut(),
            )
        })?;
        // External programs (not writable manager/project data) may be hard-linked,
        // as in Git for Windows. The opened name is pinned and file writes are
        // denied. Windows can still unlink other names for the same file.
        // Reparse points remain forbidden.
        inspect_file(&file, directory, false, true)?;
        held.push(file);
    }
    if held.is_empty() {
        return Err(denied());
    }
    Ok(ExternalFile { _held: held })
}

#[cfg(test)]
mod external_tests {
    #[test]
    fn external_hard_link_is_read_only_while_private_files_stay_strict() {
        let root = tempfile::tempdir().unwrap();
        let program = root.path().join("git.exe");
        let alias = root.path().join("git-alias.exe");
        std::fs::write(&program, b"read-only executable fixture").unwrap();
        std::fs::hard_link(&program, &alias).unwrap();
        let held = super::external_file(&program).unwrap();
        assert!(
            std::fs::OpenOptions::new()
                .write(true)
                .open(&alias)
                .is_err()
        );
        let file = std::fs::File::open(&program).unwrap();
        assert!(super::inspect(&file, false, false).is_err());
        drop(file);
        assert!(std::fs::remove_file(&program).is_err());
        assert_eq!(
            std::fs::read(&program).unwrap(),
            b"read-only executable fixture"
        );
        drop(held);
        std::fs::remove_file(&alias).unwrap();
    }
}
