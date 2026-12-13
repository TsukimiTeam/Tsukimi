use std::{
    env,
    ffi::{OsStr, c_void},
    fs::{File, Metadata},
    io::{self, Write},
    mem::size_of,
    os::windows::{
        ffi::OsStrExt,
        fs::MetadataExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Component, Path, PathBuf, Prefix},
    process::Command,
    ptr::{null, null_mut},
    time::Duration,
};

use tokio::{
    net::windows::named_pipe::{ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions},
    sync::Mutex,
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
    System::{Pipes::*, SystemServices::ACCESS_ALLOWED_ACE_TYPE, Threading::*},
};

use super::{denied, invalid, random_hex};

fn check(result: i32) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn own(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }
}

fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain(Some(0)).collect()
}

struct Allocation(*mut c_void);

impl Drop for Allocation {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

fn token_user(process: HANDLE) -> io::Result<Vec<usize>> {
    unsafe {
        let mut token = null_mut();
        check(OpenProcessToken(process, TOKEN_QUERY, &mut token))?;
        let token = own(token)?;
        let mut needed = 0;
        GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut needed);
        if GetLastError() != ERROR_INSUFFICIENT_BUFFER || needed == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut bytes = vec![0usize; (needed as usize).div_ceil(size_of::<usize>())];
        check(GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            bytes.as_mut_ptr().cast(),
            needed,
            &mut needed,
        ))?;
        Ok(bytes)
    }
}

fn sid(bytes: &[usize]) -> PSID {
    unsafe { (*bytes.as_ptr().cast::<TOKEN_USER>()).User.Sid }
}

fn security(directory: bool) -> io::Result<Allocation> {
    unsafe {
        let user = token_user(GetCurrentProcess())?;
        let mut text = null_mut();
        check(ConvertSidToStringSidW(sid(&user), &mut text))?;
        let _allocation = Allocation(text.cast());
        let mut count = 0;
        while *text.add(count) != 0 {
            count += 1;
        }
        let identifier = String::from_utf16_lossy(std::slice::from_raw_parts(text, count));
        let flags = if directory { "OICI" } else { "" };
        let sddl = wide(format!("O:{identifier}D:P(A;{flags};FA;;;{identifier})"));
        let mut descriptor = null_mut();
        check(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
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

fn private_acl(handle: HANDLE, directory: bool) -> io::Result<()> {
    unsafe {
        let current = token_user(GetCurrentProcess())?;
        let mut descriptor = null_mut();
        let mut owner = null_mut();
        let mut acl = null_mut();
        let result = GetSecurityInfo(
            handle,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut descriptor,
        );
        if result != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
        let _descriptor = Allocation(descriptor);
        if owner.is_null()
            || EqualSid(owner, sid(&current)) == 0
            || acl.is_null()
            || IsValidAcl(acl) == 0
            || (*acl).AceCount != 1
        {
            return Err(denied(
                "data root and secrets require a current-user-only DACL and owner",
            ));
        }
        let mut pointer = null_mut();
        check(GetAce(acl, 0, &mut pointer))?;
        let ace = &*pointer.cast::<ACCESS_ALLOWED_ACE>();
        if u32::from(ace.Header.AceType) != ACCESS_ALLOWED_ACE_TYPE
            || EqualSid((&raw const ace.SidStart).cast_mut().cast(), sid(&current)) == 0
            || u32::from(ace.Header.AceFlags) & INHERIT_ONLY_ACE != 0
            || (directory
                && u32::from(ace.Header.AceFlags) & (OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE)
                    != (OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE))
        {
            return Err(denied("unexpected principal in private DACL"));
        }
        Ok(())
    }
}

fn metadata(handle: HANDLE, directory: bool) -> io::Result<()> {
    let mut information = BY_HANDLE_FILE_INFORMATION::default();
    check(unsafe { GetFileInformationByHandle(handle, &mut information) })?;
    if information.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || (information.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) != directory
        || (!directory && information.nNumberOfLinks != 1)
    {
        return Err(denied(
            "data root rejects links and unexpected filesystem objects",
        ));
    }
    Ok(())
}

pub(crate) fn is_link(metadata: &Metadata) -> bool {
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

pub(crate) fn default_root() -> io::Result<PathBuf> {
    let local =
        env::var_os("LOCALAPPDATA").ok_or_else(|| invalid("LOCALAPPDATA is not available"))?;
    default_root_in(&super::checked_path(Path::new(&local))?)
}

fn default_root_in(local: &Path) -> io::Result<PathBuf> {
    let legacy = local.join("Tsukimi");
    let data = local.join("TsukimiData");
    match std::fs::symlink_metadata(&legacy) {
        Ok(info) if info.is_dir() && !is_link(&info) => {}
        Ok(_) => return Err(denied("legacy data root must be a regular directory")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(data),
        Err(error) => return Err(error),
    }
    // The NSIS default install directory used the old name. Keep using it
    // if there is any manager state, so an upgrade cannot silently start empty.
    for name in ["owner.lock", "state"] {
        match std::fs::symlink_metadata(legacy.join(name)) {
            Ok(_) => return Ok(legacy),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(data)
}

#[cfg(test)]
#[test]
fn installed_default_is_separate_and_keeps_existing_manager_state() {
    let local = tempfile::tempdir().unwrap();
    let data = local.path().join("TsukimiData");
    let legacy = local.path().join("Tsukimi");
    assert_eq!(default_root_in(local.path()).unwrap(), data);

    std::fs::create_dir(&legacy).unwrap();
    std::fs::write(legacy.join("tsukimi-desktop.exe"), b"installer fixture").unwrap();
    assert_eq!(default_root_in(local.path()).unwrap(), data);

    std::fs::create_dir(legacy.join("state")).unwrap();
    assert_eq!(default_root_in(local.path()).unwrap(), legacy);
    std::fs::remove_dir(legacy.join("state")).unwrap();
    std::fs::File::create(legacy.join("owner.lock")).unwrap();
    assert_eq!(default_root_in(local.path()).unwrap(), legacy);
}

pub(crate) struct SecureRoot {
    path: PathBuf,
    _directories: Vec<OwnedHandle>,
}

impl SecureRoot {
    pub(crate) fn open(path: &Path, create: bool) -> io::Result<Self> {
        if !matches!(path.components().next(), Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        {
            return Err(invalid("data root must use a local disk path"));
        }
        let descriptor = security(true)?;
        let mut held = Vec::new();
        let mut current = PathBuf::new();
        for component in path.components() {
            current.push(component);
            if matches!(component, Component::Prefix(_)) {
                continue;
            }
            let mut handle = unsafe {
                CreateFileW(
                    wide(&current).as_ptr(),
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
                let result =
                    unsafe { CreateDirectoryW(wide(&current).as_ptr(), &attributes(&descriptor)) };
                if result == 0 && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
                    return Err(io::Error::last_os_error());
                }
                handle = unsafe {
                    CreateFileW(
                        wide(&current).as_ptr(),
                        FILE_READ_ATTRIBUTES | READ_CONTROL,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        null(),
                        OPEN_EXISTING,
                        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                        null_mut(),
                    )
                };
            }
            let handle = own(handle)?;
            metadata(handle.as_raw_handle(), true)?;
            held.push(handle);
        }
        let root = held
            .last()
            .ok_or_else(|| invalid("missing root directory"))?;
        private_acl(root.as_raw_handle(), true)?;
        Ok(Self {
            path: path.to_owned(),
            _directories: held,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn open_file(&self, name: &str, create: bool) -> io::Result<File> {
        self.open_regular(name, if create { OPEN_ALWAYS } else { OPEN_EXISTING })
    }

    pub(crate) fn create_new_file(&self, name: &str) -> io::Result<File> {
        self.open_regular(name, CREATE_NEW)
    }

    pub(crate) fn pin_file(&self, name: &str) -> io::Result<File> {
        let handle = own(unsafe {
            CreateFileW(
                wide(self.path.join(name)).as_ptr(),
                GENERIC_READ | READ_CONTROL,
                FILE_SHARE_READ,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT,
                null_mut(),
            )
        })?;
        metadata(handle.as_raw_handle(), false)?;
        private_acl(handle.as_raw_handle(), false)?;
        Ok(File::from(handle))
    }

    fn open_regular(&self, name: &str, disposition: u32) -> io::Result<File> {
        let descriptor = security(false)?;
        let path = self.path.join(name);
        let handle = own(unsafe {
            CreateFileW(
                wide(path).as_ptr(),
                GENERIC_READ | GENERIC_WRITE | READ_CONTROL,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                &attributes(&descriptor),
                disposition,
                FILE_FLAG_OPEN_REPARSE_POINT,
                null_mut(),
            )
        })?;
        metadata(handle.as_raw_handle(), false)?;
        private_acl(handle.as_raw_handle(), false)?;
        Ok(File::from(handle))
    }

    pub(crate) fn write_atomic(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        match self.open_file(name, false) {
            Ok(file) => drop(file),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let temporary = format!(".write-{}", random_hex(16)?);
        let descriptor = security(false)?;
        let handle = own(unsafe {
            CreateFileW(
                wide(self.path.join(&temporary)).as_ptr(),
                GENERIC_READ | GENERIC_WRITE | READ_CONTROL,
                0,
                &attributes(&descriptor),
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        })?;
        let mut file = File::from(handle);
        let result = (|| {
            file.write_all(bytes)?;
            file.sync_all()
        })();
        drop(file);
        if let Err(error) = result {
            let _ = std::fs::remove_file(self.path.join(&temporary));
            return Err(error);
        }
        let result = check(unsafe {
            MoveFileExW(
                wide(self.path.join(&temporary)).as_ptr(),
                wide(self.path.join(name)).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        });
        if result.is_err() {
            let _ = std::fs::remove_file(self.path.join(&temporary));
        }
        result
    }

    pub(crate) fn remove_file(&self, name: &str) -> io::Result<()> {
        match self.open_file(name, false) {
            Ok(file) => drop(file),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        }
        std::fs::remove_file(self.path.join(name))
    }
}

fn pipe(endpoint: &str, first: bool) -> io::Result<NamedPipeServer> {
    let descriptor = security(false)?;
    let mut security = attributes(&descriptor);
    unsafe {
        ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .max_instances(64)
            .create_with_security_attributes_raw(endpoint, (&raw mut security).cast())
    }
}

fn peer(pid: u32) -> io::Result<()> {
    let process = own(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) })?;
    let current = token_user(unsafe { GetCurrentProcess() })?;
    let remote = token_user(process.as_raw_handle())?;
    check(unsafe { EqualSid(sid(&current), sid(&remote)) })
        .map_err(|_| denied("named pipe peer belongs to another user"))
}

pub(crate) struct Listener {
    endpoint: String,
    pending: Mutex<NamedPipeServer>,
}

impl Listener {
    pub(crate) fn bind(_root: &SecureRoot, nonce: &str) -> io::Result<Self> {
        let endpoint = format!(r"\\.\pipe\tsukimi-{nonce}");
        let pending = Mutex::new(pipe(&endpoint, true)?);
        Ok(Self { endpoint, pending })
    }

    pub(crate) fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub(crate) async fn accept(&self) -> io::Result<NamedPipeServer> {
        let mut pending = self.pending.lock().await;
        loop {
            pending.connect().await?;
            let ready = std::mem::replace(&mut *pending, pipe(&self.endpoint, false)?);
            let mut pid = 0;
            check(unsafe { GetNamedPipeClientProcessId(ready.as_raw_handle(), &mut pid) })?;
            if peer(pid).is_ok() {
                return Ok(ready);
            }
        }
    }
}

pub(crate) fn valid_endpoint(_root: &SecureRoot, endpoint: &str) -> bool {
    endpoint
        .strip_prefix(r"\\.\pipe\tsukimi-")
        .is_some_and(|nonce| {
            nonce.len() == 32 && nonce.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
}

pub(crate) async fn connect(endpoint: &str, expected_pid: u32) -> io::Result<NamedPipeClient> {
    let pipe = loop {
        match ClientOptions::new().open(endpoint) {
            Ok(pipe) => break pipe,
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Err(error) => return Err(error),
        }
    };
    let mut pid = 0;
    check(unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) })?;
    if pid != expected_pid {
        return Err(denied("named pipe server identity changed"));
    }
    peer(pid)?;
    Ok(pipe)
}

pub(crate) fn detach(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
}
