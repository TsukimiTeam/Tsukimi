use std::{fs::File, path::Path};

use crate::{
    Result, RuntimeError,
    storage::{SecureDir, random_id},
};

pub struct DatabaseStorage {
    credential: String,
    _data: SecureDir,
    directory: SecureDir,
    _configuration: File,
}

impl DatabaseStorage {
    pub const LOGICAL_DATABASES: u8 = 16;

    pub fn prepare(root: &Path, instance: &str, port: u16) -> Result<Self> {
        if instance.len() != 32
            || !instance
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            || port == 0
        {
            return Err(RuntimeError::new(
                "INVALID_DATABASE",
                "Invalid private database identity or port",
            ));
        }
        let directory = SecureDir::open(root, false)?
            .child("databases", true, false)?
            .child(instance, true, false)?;
        let data = directory.child("data", true, false)?;
        for entry in data.entries()? {
            if entry == "dump.rdb"
                || entry
                    .strip_prefix("temp-")
                    .and_then(|name| name.strip_suffix(".rdb"))
                    .is_some_and(|number| {
                        !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
                    })
            {
                data.read_file(&entry)?;
            } else {
                return Err(RuntimeError::new(
                    "DATABASE_DIRECTORY_UNEXPECTED",
                    "The private database data directory contains an unrecognized entry",
                ));
            }
        }
        let credential_path = directory.path.join("credential");
        if matches!(std::fs::symlink_metadata(&credential_path), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
        {
            directory.write_atomic("credential", random_id()?.as_bytes())?;
        }
        let credential = String::from_utf8(directory.read_small("credential", 64)?)
            .ok()
            .filter(|value| {
                value.len() == 32
                    && value
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            })
            .ok_or_else(|| {
                RuntimeError::new(
                    "INVALID_DATABASE_SECRET",
                    "The private database credential is not valid",
                )
            })?;
        if std::fs::symlink_metadata(directory.path.join("redis.conf")).is_ok() {
            directory.read_file("redis.conf")?;
        }
        let databases = Self::LOGICAL_DATABASES;
        let configuration = format!(
            "bind 127.0.0.1\nport {port}\nprotected-mode yes\nrequirepass {credential}\ndaemonize no\nloglevel warning\nsave \"\"\nappendonly no\ndatabases {databases}\ndbfilename dump.rdb\ndir \"./data\"\n"
        );
        directory.write_atomic("redis.conf", configuration.as_bytes())?;
        let configuration = directory.read_file("redis.conf")?;
        Ok(Self {
            credential,
            _data: data,
            directory,
            _configuration: configuration,
        })
    }

    pub fn directory(&self) -> &Path {
        &self.directory.path
    }

    pub fn credential(&self) -> &str {
        &self.credential
    }

    #[cfg(windows)]
    pub async fn verify_connection(stream: &tokio::net::TcpStream, pid: u32) -> Result<()> {
        crate::provider::native::verify_tcp(stream, pid).await
    }

    #[cfg(not(windows))]
    pub async fn verify_connection(_stream: &tokio::net::TcpStream, _pid: u32) -> Result<()> {
        Err(RuntimeError::new(
            "DATABASE_OWNER_UNSUPPORTED",
            "Native database socket ownership is not implemented on this platform",
        ))
    }
}
