//! A source package contains the import decisions and UTF-8 text loaded from its public libraries.
use super::{Files, Package, ProjectSources, git_archive::LIMIT, lock, read_archive};
use crate::{
    modules::{LoadLimits, ProjectChecker},
    project,
    source::SourceKind,
};
use cap_std::fs::Dir;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    io::{self, Cursor, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

const SCHEMA: &str = "cerune-source-package-v1";
type Imports = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    schema: String,
    name: String,
    version: Option<String>,
    manifest_sha256: String,
    libraries: BTreeMap<String, String>,
    sources: BTreeMap<String, String>,
    imports: Imports,
}

impl Archive {
    fn decode(bytes: &[u8]) -> io::Result<Self> {
        let archive: Self = serde_json::from_slice(bytes)?;
        archive.validate()?;
        Ok(archive)
    }

    fn validate(&self) -> io::Result<()> {
        let limits = LoadLimits::default();
        if self.schema != SCHEMA
            || !project::identifier(&self.name)
            || self.manifest_sha256.len() != 64
            || !project::lowercase_hex(&self.manifest_sha256)
            || self.libraries.is_empty()
            || self.sources.len() > limits.max_files
        {
            return Err(io::Error::other(
                "invalid source package header or file count",
            ));
        }
        for (path, source) in &self.sources {
            if !project::valid_archive_path(path)
                || !path.ends_with(".ceru")
                || source.len() > limits.max_file_bytes
            {
                return Err(io::Error::other("invalid source package file name or size"));
            }
        }
        for (name, path) in &self.libraries {
            if !project::identifier(name) || !self.sources.contains_key(path) {
                return Err(io::Error::other("invalid source package library entry"));
            }
        }
        for (source, imports) in &self.imports {
            if !self.sources.contains_key(source)
                || imports
                    .values()
                    .any(|path| !self.sources.contains_key(path))
            {
                return Err(io::Error::other(
                    "source package import points outside its files",
                ));
            }
        }
        Ok(())
    }
}

pub(super) fn identity(bytes: &[u8]) -> io::Result<(String, semver::Version)> {
    let archive = Archive::decode(bytes)?;
    let version = archive
        .version
        .as_deref()
        .and_then(|v| semver::Version::parse(v).ok())
        .ok_or_else(|| {
            io::Error::other("a catalog release needs a full semantic version in its package")
        })?;
    Ok((archive.name, version))
}

pub(super) struct PackedSources {
    sources: BTreeMap<String, Arc<[u8]>>,
    imports: Imports,
}

impl PackedSources {
    pub(super) fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        if self.sources.contains_key(&lock::key(path)?) {
            Ok(path.to_owned())
        } else {
            Err(io::Error::other("unknown source package file"))
        }
    }

    pub(super) fn resolve_import(&self, from: &Path, name: &str) -> io::Result<PathBuf> {
        self.imports
            .get(&lock::key(from)?)
            .and_then(|edges| edges.get(name))
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::other("unknown import in source package"))
    }

    pub(super) fn reader(&self, path: &Path) -> io::Result<Box<dyn Read>> {
        let bytes = self
            .sources
            .get(&lock::key(path)?)
            .ok_or_else(|| io::Error::other("unknown source package file"))?;
        Ok(Box::new(Cursor::new(Arc::clone(bytes))))
    }
}

impl ProjectSources {
    pub(in crate::project) fn pack(&self) -> io::Result<Vec<u8>> {
        let root = &self.packages[Path::new("")];
        if root.libraries.is_empty() {
            return Err(io::Error::other("project pack requires a library target"));
        }
        let recorder = lock::Recorder {
            files: self,
            imports: Default::default(),
        };
        let mut checker = ProjectChecker::new(&recorder);
        let mut archive = Archive {
            schema: SCHEMA.into(),
            name: root.name.clone(),
            version: root.version.clone(),
            manifest_sha256: root.manifest_sha256.clone(),
            libraries: BTreeMap::new(),
            sources: BTreeMap::new(),
            imports: BTreeMap::new(),
        };
        for (name, path) in &root.libraries {
            archive.libraries.insert(name.clone(), lock::key(path)?);
            let compilation = checker.load_library(path).map_err(io::Error::other)?;
            for source in compilation
                .sources
                .files()
                .filter(|f| f.kind() == SourceKind::User)
            {
                let path = lock::key(Path::new(source.name()))?;
                if let Some(previous) = archive.sources.get(&path) {
                    if previous != source.text() {
                        return Err(io::Error::other(format!(
                            "source changed while packing {path}"
                        )));
                    }
                } else {
                    archive.sources.insert(path, source.text().to_owned());
                }
            }
        }
        archive.imports = recorder.imports.into_inner();
        archive.validate()?;
        let bytes = serde_json::to_vec(&archive)?;
        if bytes.len() as u64 > LIMIT {
            return Err(io::Error::other("source package exceeds 64 MiB"));
        }
        Ok(bytes)
    }

    pub(super) fn mount_bundle(
        &mut self,
        directory: &Dir,
        path: &str,
        location: PathBuf,
        hash: &str,
        seen: &HashMap<(u64, u64), PathBuf>,
    ) -> io::Result<PathBuf> {
        if let Some(previous) = self.bundles.get(&location) {
            if hash != previous {
                return Err(io::Error::other(
                    "conflicting SHA-256 for one source package",
                ));
            }
            return Ok(location);
        }
        if self.archives.contains_key(&location) || seen.values().any(|base| base == &location) {
            return Err(io::Error::other(
                "conflicting dependency sources at one location",
            ));
        }
        let bytes = read_archive(
            directory,
            path,
            hash,
            "source package",
            &mut self.archive_budget,
        )?;
        if let Some((first, _)) = self
            .bundles
            .iter()
            .find(|(_, digest)| digest.as_str() == hash)
        {
            return Ok(first.clone());
        }
        if seen.len() + self.bundles.len() >= 128 {
            return Err(io::Error::other(
                "project dependency graph exceeds 128 packages",
            ));
        }
        let archive = Archive::decode(&bytes)?;
        self.packages.insert(
            location.clone(),
            Package {
                name: archive.name,
                version: archive.version,
                manifest_sha256: archive.manifest_sha256,
                libraries: archive
                    .libraries
                    .into_iter()
                    .map(|(name, path)| (name, path.into()))
                    .collect(),
                files: Files::Packed(PackedSources {
                    sources: archive
                        .sources
                        .into_iter()
                        .map(|(path, text)| (path, Arc::from(text.into_bytes())))
                        .collect(),
                    imports: archive.imports,
                }),
                dependencies: BTreeMap::new(),
            },
        );
        self.bundles.insert(location.clone(), hash.to_owned());
        Ok(location)
    }
}
