use super::{
    FileEntry, conflict, digest_matches, list_error, temporary_name, unsafe_path, valid_component,
};
use std::{
    ffi::{CStr, CString, OsStr},
    fs::{File, Metadata},
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::MetadataExt,
        io::{AsRawFd, FromRawFd},
    },
    path::{Component, Path, PathBuf},
    sync::Arc,
};

struct Lease {
    file: File,
    parent: Option<Arc<Lease>>,
}

pub(super) struct Directory {
    path: PathBuf,
    lease: Arc<Lease>,
}

impl Directory {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        let file = own(unsafe { libc::open(c"/".as_ptr(), directory_flags()) })?;
        let mut directory = Self {
            path: PathBuf::from("/"),
            lease: Arc::new(Lease { file, parent: None }),
        };
        for part in path.components() {
            match part {
                Component::RootDir => {}
                Component::Normal(name) => {
                    directory = directory.open_parts(&[name.to_str().ok_or_else(unsafe_path)?])?
                }
                _ => return Err(unsafe_path()),
            }
        }
        Ok(directory)
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn move_child_directory(
        &self,
        name: &str,
        identity: &str,
        target: &Self,
        new_name: &str,
    ) -> crate::Result<()> {
        let child = self.open_parts(&[name])?;
        if child.identity()? != identity {
            return Err(super::conflict());
        }
        let name = c_name(name)?;
        let new_name = c_name(new_name)?;
        #[cfg(target_os = "linux")]
        let result = unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                self.lease.file.as_raw_fd(),
                name.as_ptr(),
                target.lease.file.as_raw_fd(),
                new_name.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        #[cfg(target_os = "macos")]
        let result = unsafe {
            libc::renameatx_np(
                self.lease.file.as_raw_fd(),
                name.as_ptr(),
                target.lease.file.as_raw_fd(),
                new_name.as_ptr(),
                libc::RENAME_EXCL,
            )
        };
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Exclusive directory publication is unavailable",
        )
        .into());
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if result != 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(())
    }
    pub(super) fn identity(&self) -> io::Result<String> {
        let metadata = self.lease.file.metadata()?;
        Ok(format!("unix:{:x}:{:x}", metadata.dev(), metadata.ino()))
    }

    pub(super) fn open_parts(&self, parts: &[&str]) -> io::Result<Self> {
        let mut path = self.path.clone();
        let mut lease = self.lease.clone();
        for part in parts {
            let name = c_name(part)?;
            let file = open_at(&lease.file, &name, directory_flags(), 0)?;
            lease = Arc::new(Lease {
                file,
                parent: Some(lease),
            });
            path.push(part);
        }
        Ok(Self { path, lease })
    }

    pub(super) fn file(&self, name: &str) -> io::Result<File> {
        let file = open_at(
            &self.lease.file,
            &c_name(name)?,
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
            0,
        )?;
        regular(&file)?;
        Ok(file)
    }

    pub(super) fn has_competing_file_lock(&self, name: &str) -> io::Result<bool> {
        let file = self.file(name)?;
        let mut lock: libc::flock = unsafe { std::mem::zeroed() };
        lock.l_type = libc::F_WRLCK as _;
        lock.l_whence = libc::SEEK_SET as _;
        if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETLK, &mut lock) } == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(i32::from(lock.l_type) != libc::F_UNLCK)
    }

    pub(super) fn entries(&self, limit: usize) -> io::Result<Vec<FileEntry>> {
        let file = open_at(&self.lease.file, c".", directory_flags(), 0)?;
        let directory = unsafe { libc::fdopendir(file.as_raw_fd()) };
        if directory.is_null() {
            return Err(io::Error::last_os_error());
        }
        std::mem::forget(file);
        let directory = DirectoryStream(directory);
        let mut entries = Vec::new();
        loop {
            unsafe { *errno_pointer() = 0 };
            let entry = unsafe { libc::readdir(directory.0) };
            if entry.is_null() {
                if unsafe { *errno_pointer() } == 0 {
                    break;
                }
                return Err(io::Error::last_os_error());
            }
            let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) };
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            if entries.len() == limit {
                return Err(list_error());
            }
            let text = name.to_str().map_err(|_| unsafe_path())?;
            let mut status = std::mem::MaybeUninit::<libc::stat>::uninit();
            check(unsafe {
                libc::fstatat(
                    self.lease.file.as_raw_fd(),
                    name.as_ptr(),
                    status.as_mut_ptr(),
                    libc::AT_SYMLINK_NOFOLLOW,
                )
            })?;
            let status = unsafe { status.assume_init() };
            let (kind, bytes) = match status.st_mode & libc::S_IFMT {
                libc::S_IFDIR if valid_component(text) => ("directory", None),
                libc::S_IFREG if valid_component(text) && status.st_nlink == 1 => {
                    ("file", u64::try_from(status.st_size).ok())
                }
                _ => ("unsupported", None),
            };
            entries.push(FileEntry {
                name: text.into(),
                kind: kind.into(),
                bytes,
            });
        }
        Ok(entries)
    }

    pub(super) fn create_child(&self, name: &str) -> io::Result<Self> {
        let component = c_name(name)?;
        check(unsafe { libc::mkdirat(self.lease.file.as_raw_fd(), component.as_ptr(), 0o700) })?;
        self.open_parts(&[name])
    }

    pub(super) fn create_file(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.write_parent_safe()?;
        let name = c_name(name)?;
        let mut file = self.temporary_file(&name)?;
        if let Err(error) = file.write_all(bytes).and_then(|()| file.sync_all()) {
            self.remove_created(&name, &file);
            return Err(error);
        }
        self.lease.file.sync_all()
    }

    pub(super) fn replace(&self, name: &str, expected: &str, content: &[u8]) -> crate::Result<()> {
        self.write_parent_safe()?;
        let existing = self.file(name)?;
        check(unsafe { libc::flock(existing.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) })?;
        let existing_metadata = regular(&existing)?;
        digest_matches(&existing, expected)?;
        let temp_name = c_name(temporary_name()?)?;
        let mut file = self.temporary_file(&temp_name)?;
        let result = (|| {
            file.write_all(content)?;
            preserve_permissions(&existing, &existing_metadata, &file)?;
            file.sync_all()?;
            let observed = self.file(name)?;
            let observed_metadata = regular(&observed)?;
            if !same_file(&existing_metadata, &observed_metadata) {
                return Err(conflict());
            }
            digest_matches(&observed, expected)?;
            let destination = c_name(name)?;
            let parent = self.lease.file.as_raw_fd();
            check(unsafe {
                libc::renameat(parent, temp_name.as_ptr(), parent, destination.as_ptr())
            })?;
            self.lease.file.sync_all()?;
            Ok(())
        })();
        if result.is_err() {
            self.remove_created(&temp_name, &file);
        }
        result
    }

    fn write_parent_safe(&self) -> io::Result<()> {
        let current_user = unsafe { libc::geteuid() };
        let mut chain = Some(self.lease.as_ref());
        let mut target = true;
        while let Some(lease) = chain {
            let metadata = lease.file.metadata()?;
            if (target && metadata.uid() != current_user)
                || ![0, current_user].contains(&metadata.uid())
                || (metadata.mode() & 0o022 != 0 && (target || metadata.mode() & 0o1000 == 0))
            {
                return Err(unsafe_path());
            }
            chain = lease.parent.as_deref();
            target = false;
        }
        Ok(())
    }

    fn temporary_file(&self, filename: &CStr) -> io::Result<File> {
        open_at(
            &self.lease.file,
            filename,
            libc::O_RDWR | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            0o600,
        )
    }

    fn remove_created(&self, name: &CStr, original: &File) {
        if let (Ok(expected), Ok(observed)) = (
            original.metadata(),
            open_at(
                &self.lease.file,
                name,
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
                0,
            )
            .and_then(|file| regular(&file)),
        ) {
            if same_file(&expected, &observed) {
                unsafe { libc::unlinkat(self.lease.file.as_raw_fd(), name.as_ptr(), 0) };
            }
        }
    }
}

struct DirectoryStream(*mut libc::DIR);
impl Drop for DirectoryStream {
    fn drop(&mut self) {
        unsafe { libc::closedir(self.0) };
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
unsafe fn errno_pointer() -> *mut libc::c_int {
    unsafe { libc::__errno_location() }
}

#[cfg(target_os = "macos")]
unsafe fn errno_pointer() -> *mut libc::c_int {
    unsafe { libc::__error() }
}

fn directory_flags() -> libc::c_int {
    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW
}

fn own(descriptor: libc::c_int) -> io::Result<File> {
    if descriptor < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { File::from_raw_fd(descriptor) })
    }
}

fn check(result: libc::c_int) -> io::Result<()> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn c_name(name: impl AsRef<OsStr>) -> io::Result<CString> {
    CString::new(name.as_ref().as_bytes()).map_err(|_| unsafe_path())
}

fn open_at(parent: &File, name: &CStr, flags: libc::c_int, mode: libc::mode_t) -> io::Result<File> {
    own(unsafe { libc::openat(parent.as_raw_fd(), name.as_ptr(), flags, mode) })
}

fn regular(file: &File) -> io::Result<Metadata> {
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(unsafe_path());
    }
    Ok(metadata)
}

fn same_file(left: &Metadata, right: &Metadata) -> bool {
    (left.dev(), left.ino()) == (right.dev(), right.ino())
}

fn preserve_permissions(source: &File, metadata: &Metadata, destination: &File) -> io::Result<()> {
    let metadata_copy = destination.metadata()?;
    if (metadata.uid(), metadata.gid()) != (metadata_copy.uid(), metadata_copy.gid()) {
        check(unsafe { libc::fchown(destination.as_raw_fd(), metadata.uid(), metadata.gid()) })?;
    }
    check(unsafe {
        libc::fchmod(
            destination.as_raw_fd(),
            (metadata.mode() & 0o7777) as libc::mode_t,
        )
    })?;
    copy_acl(source, destination)
}

#[cfg(target_os = "linux")]
fn copy_acl(source: &File, destination: &File) -> io::Result<()> {
    let mut bytes = vec![0u8; 65536];
    let name = c"system.posix_acl_access";
    let length = unsafe {
        libc::fgetxattr(
            source.as_raw_fd(),
            name.as_ptr(),
            bytes.as_mut_ptr().cast(),
            bytes.len(),
        )
    };
    if length < 0 {
        let error = io::Error::last_os_error();
        return match error.raw_os_error() {
            Some(libc::ENODATA) => {
                let result = unsafe { libc::fremovexattr(destination.as_raw_fd(), name.as_ptr()) };
                if result == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::ENODATA) {
                    Ok(())
                } else {
                    Err(io::Error::last_os_error())
                }
            }
            Some(libc::ENOTSUP) => Ok(()),
            _ => Err(error),
        };
    }
    check(unsafe {
        libc::fsetxattr(
            destination.as_raw_fd(),
            name.as_ptr(),
            bytes.as_ptr().cast(),
            length as usize,
            0,
        )
    })
}

#[cfg(not(target_os = "linux"))]
fn copy_acl(_source: &File, _destination: &File) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Atomic replacement requires native ACL preservation verified on this platform",
    ))
}
