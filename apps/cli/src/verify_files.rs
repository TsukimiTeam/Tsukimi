use std::{
    fs::File,
    io,
    path::{Component, Path},
};

fn unsafe_file() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Unsafe update verification input",
    )
}

pub(crate) fn portable_filename(name: &str) -> bool {
    name.starts_with("tsukimi-")
        && (10..=128).contains(&name.len())
        && !name.ends_with('.')
        && !name.contains("..")
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte)
        })
}

fn directory_path(path: &Path) -> io::Result<()> {
    if !path.is_absolute() || path.as_os_str().len() > 16_384 {
        return Err(unsafe_file());
    }
    for component in path.components() {
        match component {
            Component::RootDir => {}
            #[cfg(windows)]
            Component::Prefix(prefix)
                if matches!(
                    prefix.kind(),
                    std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)
                ) => {}
            Component::Normal(name)
                if name.to_str().is_some_and(|name| {
                    !name.ends_with(['.', ' ']) && !name.contains([':', '\\'])
                }) => {}
            _ => return Err(unsafe_file()),
        }
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) struct Bundle {
    directory: File,
}

#[cfg(unix)]
impl Bundle {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        use rustix::fs::{Mode, OFlags, open, openat};

        directory_path(path)?;
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let mut directory = open("/", flags, Mode::empty())?;
        for part in path.components() {
            if let Component::Normal(name) = part {
                directory = openat(&directory, name, flags, Mode::empty())?;
            }
        }
        Ok(Self {
            directory: directory.into(),
        })
    }

    pub(crate) fn file(&self, name: &str) -> io::Result<File> {
        use rustix::fs::{Mode, OFlags, openat};
        use std::os::unix::fs::MetadataExt;

        if !portable_filename(name) {
            return Err(unsafe_file());
        }
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        let file = File::from(openat(&self.directory, name, flags, Mode::empty())?);
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.nlink() != 1 {
            return Err(unsafe_file());
        }
        Ok(file)
    }
}

#[cfg(windows)]
pub(crate) struct Bundle {
    path: std::path::PathBuf,
    _chain: Vec<File>,
}

#[cfg(windows)]
impl Bundle {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        use std::fs::OpenOptions;
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };

        directory_path(path)?;
        let mut current = std::path::PathBuf::new();
        let mut chain = Vec::new();
        for component in path.components() {
            current.push(component.as_os_str());
            if matches!(component, Component::Prefix(_)) {
                continue;
            }
            let directory = OpenOptions::new()
                .access_mode(FILE_READ_ATTRIBUTES)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&current)?;
            let metadata = directory.metadata()?;
            if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            {
                return Err(unsafe_file());
            }
            chain.push(directory);
        }
        Ok(Self {
            path: current,
            _chain: chain,
        })
    }

    pub(crate) fn file(&self, name: &str) -> io::Result<File> {
        use std::{
            fs::OpenOptions,
            mem::MaybeUninit,
            os::windows::{
                fs::{MetadataExt, OpenOptionsExt},
                io::AsRawHandle,
            },
        };
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
            GetFileInformationByHandle,
        };

        if !portable_filename(name) {
            return Err(unsafe_file());
        }
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(self.path.join(name))?;
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(unsafe_file());
        }
        let mut information = MaybeUninit::uninit();
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), information.as_mut_ptr()) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        if unsafe { information.assume_init() }.nNumberOfLinks != 1 {
            return Err(unsafe_file());
        }
        Ok(file)
    }
}
