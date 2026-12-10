use std::{
    env,
    ffi::CString,
    fs::{File, Metadata},
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{FileTypeExt, MetadataExt, PermissionsExt},
        io::{AsRawFd, FromRawFd, RawFd},
        process::CommandExt,
    },
    path::{Component, Path, PathBuf},
    process::Command,
};

use tokio::net::{UnixListener, UnixStream};

use super::{denied, invalid, random_hex};

fn name(value: &std::ffi::OsStr) -> io::Result<CString> {
    CString::new(value.as_bytes()).map_err(|_| invalid("path contains a NUL"))
}

fn own(descriptor: RawFd) -> io::Result<File> {
    if descriptor == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { File::from_raw_fd(descriptor) })
    }
}

fn checked(result: i32) -> io::Result<()> {
    if result == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn private(metadata: &Metadata, directory: bool) -> io::Result<()> {
    if metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o077 != 0
        || metadata.is_dir() != directory
        || (!directory && (!metadata.is_file() || metadata.nlink() != 1))
    {
        return Err(denied(
            "private data requires current-user ownership and 0700/0600 permissions",
        ));
    }
    Ok(())
}

pub(crate) fn is_link(metadata: &Metadata) -> bool {
    metadata.file_type().is_symlink()
}

pub(crate) fn default_root() -> io::Result<PathBuf> {
    let home = env::var_os("HOME").ok_or_else(|| invalid("HOME is not available"))?;
    if cfg!(target_os = "macos") {
        Ok(PathBuf::from(home).join("Library/Application Support/Tsukimi"))
    } else {
        Ok(env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(home).join(".local/share"))
            .join("tsukimi"))
    }
}

pub(crate) struct SecureRoot {
    path: PathBuf,
    directory: File,
}

impl SecureRoot {
    pub(crate) fn open(path: &Path, create: bool) -> io::Result<Self> {
        let mut directory = own(unsafe {
            libc::open(
                c"/".as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
            )
        })?;
        for component in path.components() {
            let metadata = directory.metadata()?;
            if ![0, unsafe { libc::geteuid() }].contains(&metadata.uid())
                || (metadata.mode() & 0o022 != 0 && metadata.mode() & 0o1000 == 0)
            {
                return Err(denied("data root ancestor permits untrusted replacement"));
            }
            match component {
                Component::RootDir => continue,
                Component::Normal(part) => {
                    let part = name(part)?;
                    let flags =
                        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW;
                    let mut descriptor =
                        unsafe { libc::openat(directory.as_raw_fd(), part.as_ptr(), flags) };
                    if descriptor == -1
                        && create
                        && io::Error::last_os_error().kind() == io::ErrorKind::NotFound
                    {
                        let result =
                            unsafe { libc::mkdirat(directory.as_raw_fd(), part.as_ptr(), 0o700) };
                        if result == -1
                            && io::Error::last_os_error().kind() != io::ErrorKind::AlreadyExists
                        {
                            return Err(io::Error::last_os_error());
                        }
                        descriptor =
                            unsafe { libc::openat(directory.as_raw_fd(), part.as_ptr(), flags) };
                    }
                    directory = own(descriptor)?;
                }
                _ => return Err(invalid("unsupported data root path component")),
            }
        }
        private(&directory.metadata()?, true)?;
        Ok(Self {
            path: path.to_owned(),
            directory,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn open_file(&self, filename: &str, create: bool) -> io::Result<File> {
        let filename = name(filename.as_ref())?;
        let flags = libc::O_CLOEXEC
            | libc::O_NOFOLLOW
            | if create {
                libc::O_RDWR | libc::O_CREAT
            } else {
                libc::O_RDONLY
            };
        let file = own(unsafe {
            libc::openat(self.directory.as_raw_fd(), filename.as_ptr(), flags, 0o600)
        })?;
        private(&file.metadata()?, false)?;
        Ok(file)
    }

    pub(crate) fn write_atomic(&self, filename: &str, bytes: &[u8]) -> io::Result<()> {
        match self.open_file(filename, false) {
            Ok(file) => drop(file),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let temporary =
            CString::new(format!(".write-{}", random_hex(16)?)).map_err(io::Error::other)?;
        let filename = name(filename.as_ref())?;
        let descriptor = self.directory.as_raw_fd();
        let mut output = own(unsafe {
            libc::openat(
                descriptor,
                temporary.as_ptr(),
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                0o600,
            )
        })?;
        let result = (|| {
            output.write_all(bytes)?;
            output.sync_all()?;
            checked(unsafe {
                libc::renameat(
                    descriptor,
                    temporary.as_ptr(),
                    descriptor,
                    filename.as_ptr(),
                )
            })?;
            self.directory.sync_all()
        })();
        if result.is_err() {
            unsafe { libc::unlinkat(descriptor, temporary.as_ptr(), 0) };
        }
        result
    }

    pub(crate) fn remove_file(&self, filename: &str) -> io::Result<()> {
        match self.open_file(filename, false) {
            Ok(file) => drop(file),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        }
        checked(unsafe {
            libc::unlinkat(
                self.directory.as_raw_fd(),
                name(filename.as_ref())?.as_ptr(),
                0,
            )
        })
    }
}

pub(crate) struct Listener {
    endpoint: String,
    listener: UnixListener,
}

impl Listener {
    pub(crate) fn bind(root: &SecureRoot, _nonce: &str) -> io::Result<Self> {
        let path = root.path.join("ipc.sock");
        if path.as_os_str().as_bytes().len() > 100 {
            return Err(invalid(
                "Unix IPC data root is too long; select a shorter private data root",
            ));
        }
        match std::fs::symlink_metadata(&path) {
            Ok(metadata) => {
                if !metadata.file_type().is_socket()
                    || metadata.uid() != unsafe { libc::geteuid() }
                    || metadata.mode() & 0o077 != 0
                {
                    return Err(denied("refusing an unexpected existing IPC path"));
                }
                std::fs::remove_file(&path)?;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let listener = UnixListener::bind(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        let endpoint = path
            .to_str()
            .ok_or_else(|| invalid("IPC data root must use UTF-8"))?
            .to_owned();
        Ok(Self { endpoint, listener })
    }

    pub(crate) fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub(crate) async fn accept(&self) -> io::Result<UnixStream> {
        loop {
            let (stream, _) = self.listener.accept().await?;
            if stream.peer_cred()?.uid() == unsafe { libc::geteuid() } {
                return Ok(stream);
            }
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.endpoint);
    }
}

pub(crate) fn valid_endpoint(root: &SecureRoot, endpoint: &str) -> bool {
    root.path.join("ipc.sock") == Path::new(endpoint)
}

pub(crate) async fn connect(endpoint: &str, expected_pid: u32) -> io::Result<UnixStream> {
    let metadata = std::fs::symlink_metadata(endpoint)?;
    if !metadata.file_type().is_socket()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o077 != 0
    {
        return Err(denied("IPC socket is not private"));
    }
    let stream = UnixStream::connect(endpoint).await?;
    if stream.peer_cred()?.uid() != unsafe { libc::geteuid() } {
        return Err(denied("Unix peer belongs to another user"));
    }
    #[cfg(target_os = "linux")]
    if stream.peer_cred()?.pid().map(|pid| pid as u32) != Some(expected_pid) {
        return Err(denied("Unix socket server identity changed"));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = expected_pid;
    Ok(stream)
}

pub(crate) fn detach(command: &mut Command) {
    unsafe { command.pre_exec(|| checked(libc::setsid())) };
}
