use std::{
    fs::File,
    io,
    path::{Component, PathBuf},
};

use crate::{ErrorKind, NetworkError, Result};

pub(crate) struct CacheRoot {
    pub(crate) path: PathBuf,
    directory: File,
    #[cfg(windows)]
    _ancestry: Vec<File>,
    #[cfg(windows)]
    _guard: File,
}

impl CacheRoot {
    pub(crate) fn new(path: PathBuf) -> Result<Self> {
        if !path.is_absolute()
            || path
                .components()
                .any(|component| matches!(component, Component::ParentDir | Component::CurDir))
        {
            return Err(unsafe_path());
        }
        Self::open_root(path)
    }

    pub(crate) fn lock(&self, name: &str) -> Result<File> {
        let lock = self
            .open_file(name, true, true, true)?
            .ok_or_else(unsafe_path)?;
        lock.try_lock().map_err(|error| match error {
            std::fs::TryLockError::WouldBlock => NetworkError::new(
                ErrorKind::Busy,
                "The requested artifact is already downloading",
            ),
            std::fs::TryLockError::Error(error) => error.into(),
        })?;
        Ok(lock)
    }

    pub(crate) fn read(&self, name: &str) -> Result<Option<File>> {
        self.open_file(name, false, false, false)
    }

    #[cfg(unix)]
    pub(crate) fn staged(&self, name: &str) -> Result<Option<File>> {
        self.read(name)
    }

    pub(crate) fn write(&self, name: &str) -> Result<File> {
        self.open_file(name, true, true, false)?
            .ok_or_else(unsafe_path)
    }

    pub(crate) fn available_space(&self) -> Result<u64> {
        Ok(fs2::available_space(&self.path)?)
    }

    pub(crate) fn sync(&self) -> Result<()> {
        #[cfg(unix)]
        self.directory.sync_all()?;
        #[cfg(windows)]
        let _ = &self.directory;
        Ok(())
    }
}

fn validate_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 100
        || !name.bytes().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == b'.'
        })
        || name.starts_with('.')
        || name.contains("..")
    {
        Err(unsafe_path())
    } else {
        Ok(())
    }
}

fn unsafe_path() -> NetworkError {
    NetworkError::new(
        ErrorKind::UnsafePath,
        "The private download cache contains an unsafe path or linked file",
    )
}

#[cfg(windows)]
impl CacheRoot {
    fn open_root(path: PathBuf) -> Result<Self> {
        use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt};
        use windows_sys::Win32::{
            Foundation::GENERIC_READ,
            Storage::FileSystem::{
                FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY,
                FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
            },
        };

        let mut current = PathBuf::new();
        let mut ancestry = Vec::new();
        for component in path.components() {
            current.push(component);
            if matches!(component, Component::Prefix(_)) {
                continue;
            }
            if !current.exists() {
                match std::fs::create_dir(&current) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error.into()),
                }
            }
            let directory = OpenOptions::new()
                .access_mode(FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY)
                .share_mode(FILE_SHARE_READ | if current == path { 0 } else { FILE_SHARE_WRITE })
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&current)?;
            validate_windows_file(&directory, true)?;
            ancestry.push(directory);
        }
        let guard = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .access_mode(GENERIC_READ)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path.join("cache.guard"))?;
        validate_windows_file(&guard, false)?;
        let final_directory = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&path)?;
        validate_windows_file(&final_directory, true)?;
        *ancestry.last_mut().ok_or_else(unsafe_path)? = final_directory;
        let directory = ancestry.last().ok_or_else(unsafe_path)?.try_clone()?;
        Ok(Self {
            path,
            directory,
            _ancestry: ancestry,
            _guard: guard,
        })
    }

    fn open_file(
        &self,
        name: &str,
        writable: bool,
        create: bool,
        shared_write: bool,
    ) -> Result<Option<File>> {
        use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };

        validate_name(name)?;
        let result = OpenOptions::new()
            .read(true)
            .write(writable)
            .create(create)
            .share_mode(FILE_SHARE_READ | if shared_write { FILE_SHARE_WRITE } else { 0 })
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(self.path.join(name));
        match result {
            Ok(file) => {
                validate_windows_file(&file, false)?;
                Ok(Some(file))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound && !create => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) fn remove(&self, name: &str) -> Result<()> {
        validate_name(name)?;
        match std::fs::remove_file(self.path.join(name)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) fn staged(&self, name: &str) -> Result<Option<File>> {
        use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt};
        use windows_sys::Win32::{
            Foundation::GENERIC_READ,
            Storage::FileSystem::{DELETE, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ},
        };

        validate_name(name)?;
        match OpenOptions::new()
            .access_mode(GENERIC_READ | DELETE)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(self.path.join(name))
        {
            Ok(file) => {
                validate_windows_file(&file, false)?;
                Ok(Some(file))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) fn commit(&self, file: &File, from: &str, to: &str) -> Result<()> {
        use std::os::windows::{ffi::OsStrExt, io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_RENAME_INFO, FileRenameInfo, SetFileInformationByHandle,
        };

        validate_name(from)?;
        validate_name(to)?;
        validate_windows_file(file, false)?;
        let destination: Vec<u16> = self.path.join(to).as_os_str().encode_wide().collect();
        let bytes = std::mem::offset_of!(FILE_RENAME_INFO, FileName) + destination.len() * 2;
        let mut storage = vec![0_u64; bytes.div_ceil(8)];
        let information = storage.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        unsafe {
            (*information).Anonymous.ReplaceIfExists = false;
            (*information).RootDirectory = std::ptr::null_mut();
            (*information).FileNameLength = (destination.len() * 2) as u32;
            std::ptr::copy_nonoverlapping(
                destination.as_ptr(),
                (*information).FileName.as_mut_ptr(),
                destination.len(),
            );
            if SetFileInformationByHandle(
                file.as_raw_handle(),
                FileRenameInfo,
                information.cast(),
                bytes as u32,
            ) == 0
            {
                return Err(io::Error::last_os_error().into());
            }
        }
        self.sync()
    }
}

#[cfg(windows)]
fn validate_windows_file(file: &File, directory: bool) -> Result<()> {
    use std::{mem::MaybeUninit, os::windows::io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        GetFileInformationByHandle,
    };

    let mut information = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::zeroed();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), information.as_mut_ptr()) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    let information = unsafe { information.assume_init() };
    if information.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || (information.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) != directory
        || (!directory && information.nNumberOfLinks != 1)
    {
        return Err(unsafe_path());
    }
    Ok(())
}

#[cfg(unix)]
impl CacheRoot {
    fn open_root(path: PathBuf) -> Result<Self> {
        use std::{
            ffi::CString,
            os::unix::{
                ffi::OsStrExt,
                io::{AsRawFd, FromRawFd},
            },
        };

        let mut directory = File::open(std::path::Path::new("/"))?;
        for component in path.components() {
            let Component::Normal(name) = component else {
                continue;
            };
            let name = CString::new(name.as_bytes()).map_err(|_| unsafe_path())?;
            let descriptor = unsafe {
                libc::openat(
                    directory.as_raw_fd(),
                    name.as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                )
            };
            let descriptor = if descriptor == -1 {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::NotFound {
                    return Err(unix_open_error(error));
                }
                if unsafe { libc::mkdirat(directory.as_raw_fd(), name.as_ptr(), 0o700) } == -1 {
                    let error = io::Error::last_os_error();
                    if error.kind() != io::ErrorKind::AlreadyExists {
                        return Err(error.into());
                    }
                }
                let descriptor = unsafe {
                    libc::openat(
                        directory.as_raw_fd(),
                        name.as_ptr(),
                        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                    )
                };
                if descriptor == -1 {
                    return Err(unix_open_error(io::Error::last_os_error()));
                }
                descriptor
            } else {
                descriptor
            };
            directory = unsafe { File::from_raw_fd(descriptor) };
        }
        Ok(Self { path, directory })
    }

    fn open_file(
        &self,
        name: &str,
        writable: bool,
        create: bool,
        _shared_write: bool,
    ) -> Result<Option<File>> {
        use std::{
            ffi::CString,
            os::unix::{
                fs::MetadataExt,
                io::{AsRawFd, FromRawFd},
            },
        };

        validate_name(name)?;
        let name = CString::new(name).map_err(|_| unsafe_path())?;
        let flags = libc::O_NOFOLLOW
            | libc::O_CLOEXEC
            | if writable {
                libc::O_RDWR
            } else {
                libc::O_RDONLY
            }
            | if create { libc::O_CREAT } else { 0 };
        let descriptor =
            unsafe { libc::openat(self.directory.as_raw_fd(), name.as_ptr(), flags, 0o600) };
        if descriptor == -1 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::NotFound && !create {
                return Ok(None);
            }
            return Err(unix_open_error(error));
        }
        let file = unsafe { File::from_raw_fd(descriptor) };
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.nlink() != 1 {
            return Err(unsafe_path());
        }
        Ok(Some(file))
    }

    pub(crate) fn remove(&self, name: &str) -> Result<()> {
        use std::{ffi::CString, os::unix::io::AsRawFd};

        validate_name(name)?;
        let name = CString::new(name).map_err(|_| unsafe_path())?;
        if unsafe { libc::unlinkat(self.directory.as_raw_fd(), name.as_ptr(), 0) } == -1 {
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::NotFound {
                return Err(error.into());
            }
        }
        Ok(())
    }

    pub(crate) fn commit(&self, file: &File, from: &str, to: &str) -> Result<()> {
        use std::{
            ffi::CString,
            os::unix::{fs::MetadataExt, io::AsRawFd},
        };

        validate_name(from)?;
        validate_name(to)?;
        let original = CString::new(from).map_err(|_| unsafe_path())?;
        let destination = CString::new(to).map_err(|_| unsafe_path())?;
        if unsafe {
            libc::linkat(
                self.directory.as_raw_fd(),
                original.as_ptr(),
                self.directory.as_raw_fd(),
                destination.as_ptr(),
                0,
            )
        } == -1
        {
            return Err(io::Error::last_os_error().into());
        }
        let metadata = file.metadata()?;
        let linked = self.open_linked(to)?;
        let linked_metadata = linked.metadata()?;
        if metadata.dev() != linked_metadata.dev() || metadata.ino() != linked_metadata.ino() {
            self.remove(to)?;
            return Err(unsafe_path());
        }
        self.remove(from)?;
        self.sync()
    }

    fn open_linked(&self, name: &str) -> Result<File> {
        use std::{
            ffi::CString,
            os::unix::io::{AsRawFd, FromRawFd},
        };
        let name = CString::new(name).map_err(|_| unsafe_path())?;
        let descriptor = unsafe {
            libc::openat(
                self.directory.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if descriptor == -1 {
            return Err(unix_open_error(io::Error::last_os_error()));
        }
        Ok(unsafe { File::from_raw_fd(descriptor) })
    }
}

#[cfg(unix)]
fn unix_open_error(error: io::Error) -> NetworkError {
    if matches!(error.raw_os_error(), Some(libc::ELOOP | libc::ENOTDIR)) {
        unsafe_path()
    } else {
        error.into()
    }
}
