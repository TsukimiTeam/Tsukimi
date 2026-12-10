pub mod dependencies;
mod git;
mod inspect;
mod install;
mod managed_launch;
mod native_addon;
pub mod plugins;
mod project;
mod types;

#[cfg(all(test, windows))]
mod native_lifecycle;
#[cfg(all(test, windows))]
mod native_runtime;

pub use git::{GitExecutable, transient_fetch_failure};
pub use inspect::inspect_project;
pub use install::{
    InstallTarget, create_install_plan, execute_clone, execute_dependencies,
    execute_frozen_dependencies, execute_pinned_dependencies, review_pinned_dependencies,
};
pub use managed_launch::{MANAGED_BOOTSTRAP, verify_managed_launch};
pub use native_addon::{MiaoSqliteArtifact, install_miao_sqlite, review_miao_sqlite};
pub use project::{FileContent, FileEntry, ProjectFile, ProjectRoot};
pub use types::*;

pub type Result<Value> = std::result::Result<Value, FrameworkError>;

#[derive(Debug)]
pub struct FrameworkError {
    pub code: &'static str,
    pub message: String,
}

impl FrameworkError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for FrameworkError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for FrameworkError {}

impl From<std::io::Error> for FrameworkError {
    fn from(error: std::io::Error) -> Self {
        let code = match error.kind() {
            std::io::ErrorKind::NotFound => "NOT_FOUND",
            std::io::ErrorKind::PermissionDenied => "UNSAFE_PATH",
            std::io::ErrorKind::AlreadyExists => "ALREADY_EXISTS",
            _ => "IO_ERROR",
        };
        Self::new(code, error.to_string())
    }
}
