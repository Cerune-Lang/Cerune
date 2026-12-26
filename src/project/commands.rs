//! CLI commands for running tests and packaging a checked project application.
pub(crate) use cerune_lang::project::{
    TargetList, check_target_sources, check_targets, manifest_directory, read_targets,
    source_sha256,
};
use cerune_lang::project::{identifier, portable_relative, read_manifest};

#[cfg(any(unix, windows))]
mod init;
#[cfg(any(unix, windows))]
pub use init::create_project;

#[cfg(not(any(unix, windows)))]
pub fn create_project(_: &std::path::Path) -> Result<(), String> {
    Err("project creation requires a supported host filesystem".into())
}

#[cfg(any(unix, windows))]
pub mod matrix;
pub mod release;
#[cfg(any(unix, windows))]
pub mod runner;
mod sqlite_fixture;
#[cfg(any(unix, windows))]
mod stdout;
pub mod tcp_fixture;
pub mod testing;
