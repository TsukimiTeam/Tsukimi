use std::{
    ffi::{OsStr, c_void},
    fs, io,
    mem::size_of,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Component, Path, PathBuf, Prefix},
    ptr::{null, null_mut},
};

use windows_sys::Win32::{
    Foundation::{
        ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE,
        LocalFree, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    Security::{
        ACCESS_ALLOWED_ACE,
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            GetSecurityInfo, SDDL_REVISION_1, SE_FILE_OBJECT, SE_KERNEL_OBJECT, SE_OBJECT_TYPE,
        },
        CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetTokenInformation,
        INHERIT_ONLY_ACE, IsValidAcl, OBJECT_INHERIT_ACE, OWNER_SECURITY_INFORMATION, PSID,
        SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_DIRECTORY,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_ID_INFO, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, FileIdInfo,
        GetFileInformationByHandle, GetFileInformationByHandleEx, OPEN_EXISTING, READ_CONTROL,
    },
    System::{
        SystemServices::ACCESS_ALLOWED_ACE_TYPE,
        Threading::{
            CreateEventW, CreateMutexW, GetCurrentProcess, OpenProcessToken, ReleaseMutex,
            SetEvent, WaitForSingleObject,
        },
    },
    UI::{
        Shell::ShellExecuteW,
        WindowsAndMessaging::{
            IDNO, IDYES, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND,
            MB_YESNO, MessageBoxW, SW_SHOWNORMAL,
        },
    },
};

fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain(Some(0)).collect()
}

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

struct Allocation(*mut c_void);

impl Drop for Allocation {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

fn private_security(identifier: &str, directory: bool) -> io::Result<Allocation> {
    let ace = if directory { "OICI;FA" } else { ";GA" };
    let sddl = wide(format!("O:{identifier}D:P(A;{ace};;;{identifier})"));
    let mut descriptor = null_mut();
    check(unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    })?;
    Ok(Allocation(descriptor))
}

fn security_attributes(descriptor: &Allocation) -> SECURITY_ATTRIBUTES {
    SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    }
}

struct CurrentUser(Vec<usize>);

impl CurrentUser {
    fn open() -> io::Result<Self> {
        unsafe {
            let mut token = null_mut();
            check(OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_QUERY,
                &mut token,
            ))?;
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
            Ok(Self(bytes))
        }
    }

    fn sid(&self) -> PSID {
        unsafe { (*self.0.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }

    fn identifier(&self) -> io::Result<String> {
        unsafe {
            let mut text = null_mut();
            check(ConvertSidToStringSidW(self.sid(), &mut text))?;
            let _allocation = Allocation(text.cast());
            let mut count = 0;
            while *text.add(count) != 0 {
                count += 1;
            }
            String::from_utf16(std::slice::from_raw_parts(text, count)).map_err(io::Error::other)
        }
    }

    fn verify_access(&self, handle: &OwnedHandle, object: SE_OBJECT_TYPE) -> io::Result<()> {
        let denied = || {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "desktop requires current-user-only ACL and owner",
            )
        };
        unsafe {
            let mut descriptor = null_mut();
            let mut owner = null_mut();
            let mut acl = null_mut();
            let status = GetSecurityInfo(
                handle.as_raw_handle(),
                object,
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
                || EqualSid(owner, self.sid()) == 0
                || acl.is_null()
                || IsValidAcl(acl) == 0
                || (*acl).AceCount != 1
            {
                return Err(denied());
            }
            let mut pointer = null_mut();
            check(GetAce(acl, 0, &mut pointer))?;
            let ace = &*pointer.cast::<ACCESS_ALLOWED_ACE>();
            let flags = u32::from(ace.Header.AceFlags);
            let inheritance = OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE;
            if u32::from(ace.Header.AceType) != ACCESS_ALLOWED_ACE_TYPE
                || flags & INHERIT_ONLY_ACE != 0
                || (object == SE_FILE_OBJECT && flags & inheritance != inheritance)
                || EqualSid((&raw const ace.SidStart).cast_mut().cast(), self.sid()) == 0
            {
                return Err(denied());
            }
        }
        Ok(())
    }
}

pub struct DirectoryPin(Vec<OwnedHandle>);

impl DirectoryPin {
    pub fn open(path: &Path) -> io::Result<Self> {
        if !path.is_absolute()
            || path
                .components()
                .any(|component| matches!(component, Component::ParentDir | Component::CurDir))
            || !matches!(path.components().next(), Some(Component::Prefix(prefix))
                if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "desktop requires a local disk directory",
            ));
        }
        let mut handles = Vec::new();
        let mut current = PathBuf::new();
        for component in path.components() {
            current.push(component);
            if matches!(component, Component::Prefix(_)) {
                continue;
            }
            let handle = own(unsafe {
                CreateFileW(
                    wide(&current).as_ptr(),
                    FILE_READ_ATTRIBUTES | READ_CONTROL,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                    null_mut(),
                )
            })?;
            let mut metadata = BY_HANDLE_FILE_INFORMATION::default();
            check(unsafe { GetFileInformationByHandle(handle.as_raw_handle(), &mut metadata) })?;
            if metadata.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
                || metadata.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0
            {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "desktop directory is re-parsed or not a directory",
                ));
            }
            handles.push(handle);
        }
        Ok(Self(handles))
    }

    pub fn profile(path: &Path) -> io::Result<Self> {
        let user = CurrentUser::open()?;
        let descriptor = private_security(&user.identifier()?, true)?;
        match check(unsafe {
            CreateDirectoryW(wide(path).as_ptr(), &security_attributes(&descriptor))
        }) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let profile = Self::open(path)?;
        user.verify_access(profile.handle()?, SE_FILE_OBJECT)?;
        Ok(profile)
    }

    fn handle(&self) -> io::Result<&OwnedHandle> {
        self.0
            .last()
            .ok_or_else(|| io::Error::other("missing desktop root handle"))
    }

    fn identity(&self) -> io::Result<String> {
        let root = self.handle()?;
        let mut data = FILE_ID_INFO::default();
        check(unsafe {
            GetFileInformationByHandleEx(
                root.as_raw_handle(),
                FileIdInfo,
                (&raw mut data).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            )
        })?;
        let identifier: String = data
            .FileId
            .Identifier
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Ok(format!("{:016x}.{identifier}", data.VolumeSerialNumber))
    }
}

struct MutexLease(OwnedHandle);

impl Drop for MutexLease {
    fn drop(&mut self) {
        unsafe { ReleaseMutex(self.0.as_raw_handle()) };
    }
}

pub struct Activation {
    signal: OwnedHandle,
    _lease: MutexLease,
    _root: DirectoryPin,
}

impl Activation {
    pub fn acquire(root: &Path) -> io::Result<Option<Self>> {
        let directory = DirectoryPin::open(root)?;
        let user = CurrentUser::open()?;
        user.verify_access(directory.handle()?, SE_FILE_OBJECT)?;
        let identifier = user.identifier()?;
        let name = format!(
            r"Local\Tsukimi.Desktop.{identifier}.{}",
            directory.identity()?
        );
        let descriptor = private_security(&identifier, false)?;
        let security = security_attributes(&descriptor);
        let signal =
            own(unsafe { CreateEventW(&security, 0, 0, wide(format!("{name}.event")).as_ptr()) })?;
        user.verify_access(&signal, SE_KERNEL_OBJECT)?;
        let mutex =
            own(unsafe { CreateMutexW(&security, 0, wide(format!("{name}.mutex")).as_ptr()) })?;
        user.verify_access(&mutex, SE_KERNEL_OBJECT)?;
        match unsafe { WaitForSingleObject(mutex.as_raw_handle(), 0) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Some(Self {
                signal,
                _lease: MutexLease(mutex),
                _root: directory,
            })),
            WAIT_TIMEOUT => {
                check(unsafe { SetEvent(signal.as_raw_handle()) })?;
                Ok(None)
            }
            _ => Err(io::Error::last_os_error()),
        }
    }

    pub fn take_request(&self) -> io::Result<bool> {
        match unsafe { WaitForSingleObject(self.signal.as_raw_handle(), 0) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

pub fn show_startup_failure(message: &str) {
    let caption = wide("Tsukimi · 启动失败 / Startup failed");
    let message = wide(message);
    // A launch can fail before the main window exists.
    unsafe {
        MessageBoxW(
            null_mut(),
            message.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

pub fn confirm_stop(parent: HWND) -> io::Result<bool> {
    let message = wide(
        "停止此本机数据目录负责的实例与后台？正在执行的任务可能中断。远程主机不受影响。\n\nStop the managed instances and daemon for this local data directory? Active tasks may be interrupted. Remote hosts are unaffected.",
    );
    let caption = wide("Tsukimi · 确认停止 / Confirm shutdown");
    match unsafe {
        MessageBoxW(
            parent,
            message.as_ptr(),
            caption.as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        )
    } {
        IDYES => Ok(true),
        IDNO => Ok(false),
        _ => Err(io::Error::last_os_error()),
    }
}

pub fn open_data_directory(parent: HWND, root: &Path) -> io::Result<()> {
    let _pin = DirectoryPin::open(root)?;
    let operation = wide("explore");
    let path = wide(root);
    let result = unsafe {
        ShellExecuteW(
            parent,
            operation.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        return Err(io::Error::other("could not open the local data directory"));
    }
    Ok(())
}

pub fn pick_path(parent: HWND, directory: bool) -> io::Result<Option<String>> {
    use windows::Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        },
        UI::Shell::{
            FOS_DONTADDTORECENT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NODEREFERENCELINKS,
            FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
        },
    };

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(io::Error::other)?;
        let _apartment = Apartment;
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(io::Error::other)?;
        let kind = if directory {
            FOS_PICKFOLDERS
        } else {
            FOS_FILEMUSTEXIST
        };
        dialog
            .SetOptions(
                kind | FOS_DONTADDTORECENT
                    | FOS_FORCEFILESYSTEM
                    | FOS_NODEREFERENCELINKS
                    | FOS_PATHMUSTEXIST,
            )
            .map_err(io::Error::other)?;
        match dialog.Show(Some(HWND(parent))) {
            Ok(()) => {}
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            Err(error) => return Err(io::Error::other(error)),
        }
        let display = dialog
            .GetResult()
            .and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH))
            .map_err(io::Error::other)?;
        let path = display.to_string();
        CoTaskMemFree(Some(display.0.cast()));
        let path = path.map_err(io::Error::other)?;
        let path_ref = Path::new(&path);
        let _pin = DirectoryPin::open(if directory {
            path_ref
        } else {
            path_ref
                .parent()
                .ok_or_else(|| io::Error::other("missing file directory"))?
        })?;
        if !directory {
            use std::os::windows::fs::MetadataExt;
            let meta = fs::symlink_metadata(path_ref)?;
            if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(io::Error::other(
                    "selected file is not a regular local file",
                ));
            }
        }
        Ok(Some(path))
    }
}

pub fn load_close_behavior(root: &Path) -> io::Result<crate::shell::CloseBehavior> {
    use std::{
        io::Read,
        os::windows::fs::{MetadataExt, OpenOptionsExt},
    };

    let path = root.join("desktop-close.json");
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(crate::shell::CloseBehavior::default());
        }
        Err(error) => return Err(error),
    };
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || metadata.len() > 32
    {
        return Err(io::Error::other("invalid close preference file"));
    }
    let mut text = Vec::new();
    file.take(33).read_to_end(&mut text)?;
    serde_json::from_slice(&text).map_err(io::Error::other)
}

pub fn save_close_behavior(root: &Path, behavior: crate::shell::CloseBehavior) -> io::Result<()> {
    use std::{
        io::Write,
        time::{SystemTime, UNIX_EPOCH},
    };

    let content = serde_json::to_vec(&behavior).map_err(io::Error::other)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let pending = root.join(format!("desktop-close-{}-{nonce}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&pending)?;
    let result = file.write_all(&content).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::rename(&pending, root.join("desktop-close.json")));
    if result.is_err() {
        let _ = fs::remove_file(pending);
    }
    result
}

#[cfg(test)]
mod tests {
    use tauri::utils::config::{BundleConfig, BundleType, NSISInstallerMode, WebviewInstallMode};

    #[test]
    fn nsis_overlay_is_current_user_without_dependency_install() {
        let value: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.nsis.conf.json")).unwrap();
        let bundle: BundleConfig = serde_json::from_value(value["bundle"].clone()).unwrap();
        assert!(bundle.active);
        assert_eq!(bundle.targets.to_vec(), vec![BundleType::Nsis]);
        assert_eq!(
            bundle.windows.webview_install_mode,
            WebviewInstallMode::Skip
        );
        assert!(!bundle.windows.allow_downgrades);
        assert_eq!(
            bundle.windows.nsis.unwrap().install_mode,
            NSISInstallerMode::CurrentUser
        );
        assert_eq!(
            bundle.external_bin.unwrap(),
            ["target/nsis/sidecars/tsukimi-daemon"]
        );
    }
}
