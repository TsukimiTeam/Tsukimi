mod advisory;
pub use advisory::{Advisory, AdvisoryScope, AdvisoryTarget, Withdrawal};
mod identity;
mod markdown;
mod refs;
mod registry;
mod sources;
pub use sources::PluginSource;
pub mod trust;

pub use identity::{Coordinate, coordinate, public_link, repository, stable_id};
pub use markdown::{Category, Diagnostics, Document, Item, Link, parse};
pub use refs::{References, advertised_refs, main_commit};
pub use registry::{
    Key, Mode, Policy, Record, Registry, RegistryPlugin, Report, Revocation, Scope,
};

pub fn registry_domain() -> &'static [u8] {
    registry::DOMAIN
}
pub use registry::{Compatibility, Metadata};
pub use registry::{git_ref, hex_id, slug};
