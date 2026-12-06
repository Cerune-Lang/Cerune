//! Select an explicitly listed source package for each dependency alias.
use super::{lock, open_metadata};
use crate::project::{
    LocalDependency, MAX_BYTES, identifier, lowercase_hex, read_manifest_bytes, valid_archive_path,
};
use cap_std::fs::Dir;
use semver::{BuildMetadata, Version, VersionReq};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    schema: String,
    releases: Vec<Release>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    package: String,
    version: Version,
    file: String,
    sha256: String,
}

impl Release {
    fn validate(&self) -> io::Result<()> {
        if !identifier(&self.package)
            || !valid_archive_path(&self.file)
            || self.sha256.len() != 64
            || !lowercase_hex(&self.sha256)
        {
            return Err(io::Error::other(
                "invalid catalog release name, file or SHA-256",
            ));
        }
        Ok(())
    }
}

impl Catalog {
    fn load(dir: &Dir, file: &str) -> io::Result<Self> {
        let bytes =
            read_manifest_bytes(open_metadata(dir, file, MAX_BYTES)?).map_err(io::Error::other)?;
        let catalog: Self = serde_json::from_slice(&bytes)
            .map_err(|_| io::Error::other("invalid package catalog JSON"))?;
        catalog.validate()?;
        Ok(catalog)
    }

    fn validate(&self) -> io::Result<()> {
        if self.schema != "cerune-source-catalog-v1" {
            return Err(io::Error::other("unsupported package catalog schema"));
        }
        let mut versions = BTreeSet::new();
        let mut files = BTreeSet::new();
        for release in &self.releases {
            release.validate()?;
            let mut precedence = release.version.clone();
            precedence.build = BuildMetadata::EMPTY;
            if !versions.insert((&release.package, precedence))
                || !files.insert(release.file.to_lowercase())
            {
                return Err(io::Error::other(
                    "ambiguous catalog release version or file",
                ));
            }
        }
        Ok(())
    }

    fn select(&self, package: &str, require: &VersionReq) -> io::Result<&Release> {
        self.releases
            .iter()
            .filter(|r| r.package == package && require.matches(&r.version))
            .max_by(|a, b| a.version.cmp_precedence(&b.version))
            .ok_or_else(|| {
                io::Error::other(format!("no catalog release of {package} matches {require}"))
            })
    }
}

pub(in crate::project) fn publish(directory: &Path, files: &[String]) -> io::Result<Vec<u8>> {
    if files.is_empty() {
        return Err(io::Error::other(
            "a package catalog requires source package files",
        ));
    }
    let dir = Dir::open_ambient_dir(directory, cap_std::ambient_authority())?;
    let mut releases = Vec::new();
    let mut bytes = Vec::new();
    for file in files {
        if !valid_archive_path(file) {
            return Err(io::Error::other(
                "expected a portable relative package file name",
            ));
        }
        bytes.clear();
        let limit = super::git_archive::LIMIT;
        open_metadata(&dir, file, limit)?
            .take(limit + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limit {
            return Err(io::Error::other("source package exceeds 64 MiB"));
        }
        let (package, version) = super::bundle::identity(&bytes)
            .map_err(|e| io::Error::other(format!("{file}: {e}")))?;
        releases.push(Release {
            package,
            version,
            file: file.clone(),
            sha256: lock::digest(&bytes),
        });
    }
    releases.sort_by(|a, b| (&a.package, &a.version).cmp(&(&b.package, &b.version)));
    let catalog = Catalog {
        schema: "cerune-source-catalog-v1".into(),
        releases,
    };
    catalog.validate()?;
    let mut json = serde_json::to_vec_pretty(&catalog)?;
    json.push(b'\n');
    if json.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("package catalog exceeds 64 KiB"));
    }
    Ok(json)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pin {
    catalog: String,
    require: String,
    release: Release,
}

pub(super) struct Resolver {
    indexes: BTreeMap<PathBuf, Catalog>,
    locked: Option<BTreeMap<String, Pin>>,
    pub(super) selected: BTreeMap<String, Pin>,
}

impl Resolver {
    pub(super) fn new(lock: Option<&serde_json::Value>) -> io::Result<Self> {
        let locked = lock
            .map(|value| match value.get("catalog_selections") {
                None => Ok(BTreeMap::new()),
                Some(pins) => serde_json::from_value(pins.clone())
                    .map_err(|_| io::Error::other("invalid catalog selections in Cerune.lock")),
            })
            .transpose()?;
        Ok(Self {
            indexes: BTreeMap::new(),
            locked,
            selected: BTreeMap::new(),
        })
    }

    pub(super) fn resolve(
        &mut self,
        dir: &Dir,
        base: &Path,
        alias: &str,
        catalog: &str,
        dep: &LocalDependency,
    ) -> io::Result<LocalDependency> {
        let package = dep
            .package
            .as_deref()
            .ok_or_else(|| io::Error::other("missing catalog package"))?;
        let requirement = dep
            .require
            .as_deref()
            .ok_or_else(|| io::Error::other("missing catalog requirement"))?;
        let range = VersionReq::parse(requirement).map_err(io::Error::other)?;
        let key = lock::key(&base.join(alias))?;
        let selected = if let Some(pins) = &self.locked {
            let pin = pins.get(&key).ok_or_else(|| {
                io::Error::other(format!(
                    "missing catalog selection for {key} in Cerune.lock"
                ))
            })?;
            pin.release.validate()?;
            if pin.catalog != catalog
                || pin.require != requirement
                || pin.release.package != package
                || !range.matches(&pin.release.version)
            {
                return Err(io::Error::other(format!(
                    "Cerune.lock catalog selection differs from declaration for {key}"
                )));
            }
            pin.release.clone()
        } else {
            let index = base.join(dir.canonicalize(catalog)?);
            if !self.indexes.contains_key(&index) && self.indexes.len() >= 128 {
                return Err(io::Error::other(
                    "project dependency graph exceeds 128 catalogs",
                ));
            }
            let catalog = match self.indexes.entry(index) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    e.insert(Catalog::load(dir, catalog)?)
                }
            };
            catalog.select(package, &range)?.clone()
        };
        let parent = Path::new(catalog).parent().unwrap_or(Path::new(""));
        let folder = if parent.as_os_str().is_empty() {
            dir.try_clone()?
        } else {
            dir.open_dir(parent)?
        };
        let file = folder.canonicalize(&selected.file)?;
        let path = lock::key(&parent.join(file))?;
        let resolved = LocalDependency {
            path,
            package: Some(package.to_owned()),
            version: Some(selected.version.to_string()),
            sha256: Some(selected.sha256.clone()),
            git: None,
            catalog: None,
            require: None,
        };
        self.selected.insert(
            key,
            Pin {
                catalog: catalog.to_owned(),
                require: requirement.to_owned(),
                release: selected,
            },
        );
        Ok(resolved)
    }
}
