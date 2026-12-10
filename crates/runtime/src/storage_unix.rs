use std::{
    ffi::{CString, OsStr},
    fs::File,
    io,
    os::unix::{
        ffi::OsStrExt,
        fs::MetadataExt,
        io::{AsRawFd, FromRawFd},
    },
    path::{Component, Path, PathBuf},
};

fn name(value: &OsStr) -> io::Result<CString> {
    CString::new(value.as_bytes()).map_err(|_| denied())
}
fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Runtime filesystem object is linked, nonprivate or unsafe",
    )
}
fn own(descriptor: i32) -> io::Result<File> {
    if descriptor == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { File::from_raw_fd(descriptor) })
    }
}
fn check(result: i32) -> io::Result<()> {
    if result == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
fn private(file: &File, directory: bool) -> io::Result<()> {
    let info = file.metadata()?;
    if info.uid() != unsafe { libc::geteuid() }
        || info.mode() & 0o077 != 0
        || info.is_dir() != directory
        || (!directory && (!info.is_file() || info.nlink() != 1))
    {
        Err(denied())
    } else {
        Ok(())
    }
}
pub(super) struct Directory {
    path: PathBuf,
    file: File,
}
impl Directory {
    pub(super) fn open(path: &Path, create: bool) -> io::Result<Self> {
        let mut directory = own(unsafe {
            libc::open(
                c"/".as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
            )
        })?;
        for part in path.components() {
            let info = directory.metadata()?;
            if ![0, unsafe { libc::geteuid() }].contains(&info.uid())
                || (info.mode() & 0o022 != 0 && info.mode() & 0o1000 == 0)
            {
                return Err(denied());
            }
            match part {
                Component::RootDir => {}
                Component::Normal(component) => {
                    let component = name(component)?;
                    let flags =
                        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW;
                    let mut descriptor =
                        unsafe { libc::openat(directory.as_raw_fd(), component.as_ptr(), flags) };
                    if descriptor == -1
                        && create
                        && io::Error::last_os_error().kind() == io::ErrorKind::NotFound
                    {
                        let result = unsafe {
                            libc::mkdirat(directory.as_raw_fd(), component.as_ptr(), 0o700)
                        };
                        if result == -1
                            && io::Error::last_os_error().kind() != io::ErrorKind::AlreadyExists
                        {
                            return Err(io::Error::last_os_error());
                        }
                        descriptor = unsafe {
                            libc::openat(directory.as_raw_fd(), component.as_ptr(), flags)
                        };
                    }
                    directory = own(descriptor)?;
                }
                _ => return Err(denied()),
            }
        }
        private(&directory, true)?;
        Ok(Self {
            path: path.to_owned(),
            file: directory,
        })
    }
    pub(super) fn child(&self, filename: &str, create: bool, _movable: bool) -> io::Result<Self> {
        let component = name(filename.as_ref())?;
        if create {
            let result = unsafe { libc::mkdirat(self.file.as_raw_fd(), component.as_ptr(), 0o700) };
            if result == -1 && io::Error::last_os_error().kind() != io::ErrorKind::AlreadyExists {
                return Err(io::Error::last_os_error());
            }
        }
        let file = own(unsafe {
            libc::openat(
                self.file.as_raw_fd(),
                component.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
            )
        })?;
        private(&file, true)?;
        Ok(Self {
            path: self.path.join(filename),
            file,
        })
    }
    pub(super) fn file(&self, filename: &str, create: bool) -> io::Result<File> {
        let flags = libc::O_CLOEXEC
            | libc::O_NOFOLLOW
            | if create {
                libc::O_RDWR | libc::O_CREAT | libc::O_EXCL
            } else {
                libc::O_RDONLY
            };
        let file = own(unsafe {
            libc::openat(
                self.file.as_raw_fd(),
                name(filename.as_ref())?.as_ptr(),
                flags,
                0o600,
            )
        })?;
        private(&file, false)?;
        Ok(file)
    }
    pub(super) fn entries(&self) -> io::Result<Vec<String>> {
        let duplicate = unsafe { libc::fcntl(self.file.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 0) };
        if duplicate == -1 {
            return Err(io::Error::last_os_error());
        }
        let directory = unsafe { libc::fdopendir(duplicate) };
        if directory.is_null() {
            unsafe { libc::close(duplicate) };
            return Err(io::Error::last_os_error());
        }
        let result = (|| {
            let mut entries = Vec::new();
            loop {
                let entry = unsafe { libc::readdir(directory) };
                if entry.is_null() {
                    break;
                }
                let filename = unsafe { std::ffi::CStr::from_ptr((*entry).d_name.as_ptr()) }
                    .to_str()
                    .map_err(|_| denied())?;
                if filename != "." && filename != ".." {
                    entries.push(filename.to_owned());
                }
            }
            Ok(entries)
        })();
        unsafe { libc::closedir(directory) };
        result
    }
    pub(super) fn rename_file(&self, source: &str, destination: &str) -> io::Result<()> {
        match self.file(destination, false) {
            Ok(file) => drop(file),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        check(unsafe {
            libc::renameat(
                self.file.as_raw_fd(),
                name(source.as_ref())?.as_ptr(),
                self.file.as_raw_fd(),
                name(destination.as_ref())?.as_ptr(),
            )
        })?;
        self.file.sync_all()
    }
    pub(super) fn rename_to(&self, parent: &Self, destination: &str) -> io::Result<()> {
        let old_parent = Self::open(self.path.parent().ok_or_else(denied)?, false)?;
        let source = name(self.path.file_name().ok_or_else(denied)?)?;
        let before = self.file.metadata()?;
        let observed = old_parent
            .child(
                self.path
                    .file_name()
                    .ok_or_else(denied)?
                    .to_str()
                    .ok_or_else(denied)?,
                false,
                false,
            )?
            .file
            .metadata()?;
        if (before.dev(), before.ino()) != (observed.dev(), observed.ino()) {
            return Err(denied());
        }
        match parent.child(destination, false, false) {
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "Generation already exists",
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        check(unsafe {
            libc::renameat(
                old_parent.file.as_raw_fd(),
                source.as_ptr(),
                parent.file.as_raw_fd(),
                name(destination.as_ref())?.as_ptr(),
            )
        })?;
        let after = parent.child(destination, false, false)?.file.metadata()?;
        if (before.dev(), before.ino()) != (after.dev(), after.ino()) {
            return Err(denied());
        }
        parent.file.sync_all()
    }
    pub(super) fn remove_file(&self, filename: &str) -> io::Result<()> {
        drop(self.file(filename, false)?);
        check(unsafe {
            libc::unlinkat(self.file.as_raw_fd(), name(filename.as_ref())?.as_ptr(), 0)
        })
    }
    pub(super) fn remove_directory(&self, filename: &str) -> io::Result<()> {
        check(unsafe {
            libc::unlinkat(
                self.file.as_raw_fd(),
                name(filename.as_ref())?.as_ptr(),
                libc::AT_REMOVEDIR,
            )
        })
    }

    pub(super) fn remove_generated_entry(&self, filename: &str) -> io::Result<()> {
        let component = name(filename.as_ref())?;
        let file = own(unsafe {
            libc::openat(
                self.file.as_raw_fd(),
                component.as_ptr(),
                libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            )
        })?;
        let info = file.metadata()?;
        if info.uid() != unsafe { libc::geteuid() }
            || (!info.is_dir() && (!info.is_file() || info.nlink() != 1))
        {
            return Err(denied());
        }
        let directory = info.is_dir();
        if directory {
            let child = Self {
                path: self.path.join(filename),
                file,
            };
            for entry in child.entries()? {
                child.remove_generated_entry(&entry)?;
            }
        }
        check(unsafe {
            libc::unlinkat(
                self.file.as_raw_fd(),
                component.as_ptr(),
                if directory { libc::AT_REMOVEDIR } else { 0 },
            )
        })
    }
}
pub(super) struct ExternalFile {
    _held: Vec<File>,
}

pub(super) fn external_file(path: &Path) -> io::Result<ExternalFile> {
    let parent = path.parent().ok_or_else(denied)?;
    let mut directory = own(unsafe {
        libc::open(
            c"/".as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
        )
    })?;
    let mut held = Vec::new();
    for part in parent.components() {
        match part {
            Component::RootDir => {}
            Component::Normal(component) => {
                let next = own(unsafe {
                    libc::openat(
                        directory.as_raw_fd(),
                        name(component)?.as_ptr(),
                        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                    )
                })?;
                held.push(directory);
                directory = next;
            }
            _ => return Err(denied()),
        }
    }
    let file = own(unsafe {
        libc::openat(
            directory.as_raw_fd(),
            name(path.file_name().ok_or_else(denied)?)?.as_ptr(),
            libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
        )
    })?;
    let info = file.metadata()?;
    if !info.is_file() || info.nlink() != 1 {
        return Err(denied());
    }
    held.push(directory);
    held.push(file);
    Ok(ExternalFile { _held: held })
}
