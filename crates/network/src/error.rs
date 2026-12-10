use std::{fmt, io};

use serde::{Deserialize, Serialize};

pub type Result<Value> = std::result::Result<Value, NetworkError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    InvalidRequest,
    Cancelled,
    Busy,
    Certificate,
    Unauthorized,
    Forbidden,
    NotFound,
    RateLimited,
    Server,
    Timeout,
    Connection,
    ConnectionReset,
    ChecksumMismatch,
    SizeMismatch,
    DiskFull,
    PermissionDenied,
    UnsafePath,
    Io,
    InvalidResume,
    Protocol,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkError {
    pub kind: ErrorKind,
    pub message: String,
    pub retryable: bool,
    pub attempts: u8,
    pub suggested_actions: Vec<String>,
}

impl NetworkError {
    pub(crate) fn new(kind: ErrorKind, message: &str) -> Self {
        let retryable = matches!(
            kind,
            ErrorKind::RateLimited
                | ErrorKind::Server
                | ErrorKind::Timeout
                | ErrorKind::Connection
                | ErrorKind::ConnectionReset
        );
        Self {
            kind,
            message: message.to_owned(),
            retryable,
            attempts: 0,
            suggested_actions: if retryable {
                ["checkNetwork", "checkProxy", "checkMirror", "retry"]
                    .map(str::to_owned)
                    .to_vec()
            } else {
                match kind {
                    ErrorKind::Certificate => vec!["checkCertificateAndClock".to_owned()],
                    ErrorKind::ChecksumMismatch | ErrorKind::SizeMismatch => {
                        vec!["checkTrustedCatalogAndSource".to_owned()]
                    }
                    ErrorKind::DiskFull => vec!["checkFreeSpace".to_owned()],
                    ErrorKind::PermissionDenied | ErrorKind::UnsafePath => {
                        vec!["checkPrivateCachePermissions".to_owned()]
                    }
                    _ => vec!["checkSettings".to_owned()],
                }
            },
        }
    }

    pub(crate) fn attempts(mut self, attempts: u8) -> Self {
        self.attempts = attempts;
        self
    }

    pub(crate) fn cancelled() -> Self {
        Self::new(ErrorKind::Cancelled, "The download was cancelled")
    }
}

impl fmt::Display for NetworkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for NetworkError {}

impl From<io::Error> for NetworkError {
    fn from(error: io::Error) -> Self {
        let kind = match error.kind() {
            io::ErrorKind::PermissionDenied => ErrorKind::PermissionDenied,
            io::ErrorKind::StorageFull => ErrorKind::DiskFull,
            _ => ErrorKind::Io,
        };
        Self::new(kind, "A private download cache filesystem operation failed")
    }
}

pub(crate) fn request_error(error: reqwest::Error) -> NetworkError {
    use std::error::Error;

    let mut cause: Option<&(dyn Error + 'static)> = Some(&error);
    let mut certificate = false;
    let mut reset = false;
    while let Some(current) = cause {
        let description = current.to_string().to_ascii_lowercase();
        certificate |= description.contains("certificate")
            || description.contains("unknownissuer")
            || description.contains("invalid peer")
            || description.contains("tls")
            || description.contains("ssl");
        if let Some(io_error) = current.downcast_ref::<io::Error>() {
            reset |= matches!(
                io_error.kind(),
                io::ErrorKind::ConnectionReset
                    | io::ErrorKind::ConnectionAborted
                    | io::ErrorKind::UnexpectedEof
                    | io::ErrorKind::BrokenPipe
            );
        }
        cause = current.source();
    }
    let kind = if certificate {
        ErrorKind::Certificate
    } else if error.is_timeout() {
        ErrorKind::Timeout
    } else if error.is_connect() {
        ErrorKind::Connection
    } else if reset || error.is_body() {
        ErrorKind::ConnectionReset
    } else {
        ErrorKind::Protocol
    };
    NetworkError::new(kind, "The source request failed; secrets are redacted")
}

pub(crate) fn status_error(status: reqwest::StatusCode) -> NetworkError {
    let kind = match status.as_u16() {
        401 | 407 => ErrorKind::Unauthorized,
        403 => ErrorKind::Forbidden,
        404 => ErrorKind::NotFound,
        429 => ErrorKind::RateLimited,
        500..=599 => ErrorKind::Server,
        _ => ErrorKind::Protocol,
    };
    NetworkError::new(
        kind,
        &format!("The source returned HTTP {}", status.as_u16()),
    )
}
