//! Keep the names and digests of exactly the sources used by the checker.
use crate::{modules::Compilation, source::SourceMap};
use sha2::{Digest, Sha256};

pub(super) fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
use serde::Serialize;

/// Same input order and length prefixes as project tests and Native builds.
pub fn source_sha256(source: &Compilation) -> String {
    sources_sha256(&source.sources)
}

fn sources_sha256(sources: &SourceMap) -> String {
    let mut hasher = Sha256::new();
    for file in sources.files() {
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

#[derive(Serialize)]
pub struct CheckedSources {
    pub source_sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependency_lock_sha256: Option<String>,
    pub files: Vec<CheckedFile>,
}

#[derive(Serialize)]
pub struct CheckedFile {
    pub id: usize,
    pub name: String,
    pub utf8_bytes: usize,
    pub sha256: String,
    pub kind: FileKind,
}

#[derive(Serialize)]
pub enum FileKind {
    #[serde(rename = "user")]
    User,
    #[serde(untagged)]
    Standard { module: &'static str, version: u32 },
}

#[cfg(any(unix, windows))]
impl From<&Compilation> for CheckedSources {
    fn from(source: &Compilation) -> Self {
        let mut result = Self::from(&source.sources);
        if !source.modular {
            for file in &mut result.files {
                file.id = 0;
            }
        }
        result
            .dependency_lock_sha256
            .clone_from(&source.dependency_lock_sha256);
        result
    }
}

/// Use the identifiers and bytes in a loaded image. Images carry no lock file.
impl From<&SourceMap> for CheckedSources {
    fn from(sources: &SourceMap) -> Self {
        use crate::source::SourceKind;
        let files = sources
            .files()
            .map(|file| CheckedFile {
                id: file.id().index(),
                name: file.name().to_owned(),
                utf8_bytes: file.text().len(),
                sha256: digest(file.text().as_bytes()),
                kind: match file.kind() {
                    SourceKind::User => FileKind::User,
                    SourceKind::Standard {
                        identifier,
                        version,
                    } => FileKind::Standard {
                        module: identifier,
                        version,
                    },
                },
            })
            .collect();
        Self {
            dependency_lock_sha256: None,
            source_sha256: sources_sha256(sources),
            files,
        }
    }
}
