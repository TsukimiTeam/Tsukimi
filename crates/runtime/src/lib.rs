mod archive;
mod bridge_artifact;
mod catalog;
mod database_storage;
mod instance_archive;
mod instance_sqlite_archive;
mod launch_storage;
mod manager;
mod platform;
mod provider;
pub mod requirements;
mod storage;
mod types;

pub use bridge_artifact::BridgeArtifact;
pub use catalog::{CatalogVerification, bundled_catalog, bundled_catalog_checked, verify_catalog};
pub use database_storage::DatabaseStorage;
pub use instance_archive::{InstanceArchive, InstanceStage, instance_redis_snapshot};
pub use instance_sqlite_archive::{MAX_SQLITE_BACKUPS, SqliteArchive, SqliteArchiveStage};
pub use launch_storage::ManagedLaunchStorage;
pub use manager::RuntimeManager;
pub use platform::{ReadOnlyHostFacts, detect, inspect_host_read_only};
pub use provider::health_external;
pub use storage::{ExternalFile, external_file};
pub use tokio_util::sync::CancellationToken;
pub use types::*;

mod config_archive;
#[cfg(all(test, windows))]
mod native_tests;
pub use config_archive::{ConfigArchive, MAX_CONFIG_BYTES, dependency_state};
