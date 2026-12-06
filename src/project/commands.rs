//! CLI commands for running tests and packaging a checked project application.
pub(crate) use cerune_lang::project::{
    TargetList, check_targets, manifest_directory, read_targets,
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
pub mod tcp_fixture;
pub mod testing;

pub fn source_sha256(source: &cerune_lang::modules::Compilation) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for file in source.sources.files() {
        for field in [file.name(), file.text()] {
            hasher.update((field.len() as u64).to_le_bytes());
            hasher.update(field.as_bytes());
        }
    }
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
