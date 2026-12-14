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
    releases: Vec<CatalogRelease>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogRelease {
    pub package: String,
    pub version: Version,
    pub file: String,
    pub sha256: String,
}

impl CatalogRelease {
    /// Choose a package from the same catalog format and version rules used by the project loader.
    pub fn select(bytes: &[u8], package: &str, range: &VersionReq) -> io::Result<(Self, String)> {
        let catalog = Catalog::decode(bytes)?;
        let selected = catalog
            .highest(package, |version| range.matches(version))
            .cloned()
            .ok_or_else(|| {
                io::Error::other(format!("no catalog release of {package} matches {range}"))
            })?;
        Ok((selected, lock::digest(bytes)))
    }

    pub fn save_new(&self, bytes: &[u8], output: &Path) -> Result<(), String> {
        self.validate().map_err(|e| e.to_string())?;
        if bytes.len() as u64 > super::git_archive::LIMIT {
            return Err("source package exceeds 64 MiB".into());
        }
        if lock::digest(bytes) != self.sha256 {
            return Err("downloaded source package SHA-256 mismatch".into());
        }
        let (package, version) = super::bundle::identity(bytes).map_err(|e| e.to_string())?;
        if package != self.package || version != self.version {
            return Err("downloaded package name or version differs from catalog".into());
        }
        crate::project::write_new_project_file(output, bytes, "source package")
    }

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
        Self::decode(&bytes)
    }

    fn highest(
        &self,
        package: &str,
        matches: impl Fn(&Version) -> bool,
    ) -> Option<&CatalogRelease> {
        self.releases
            .iter()
            .filter(|r| r.package == package && matches(&r.version))
            .max_by(|a, b| a.version.cmp_precedence(&b.version))
    }

    fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::Error::other("package catalog exceeds 64 KiB"));
        }
        let catalog: Self = serde_json::from_slice(bytes)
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
        releases.push(CatalogRelease {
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

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub catalog: String,
    pub require: String,
    pub release: CatalogRelease,
}

struct Request {
    alias: String,
    catalog: String,
    require: String,
    range: VersionReq,
}

#[derive(Default)]
pub(super) struct Resolver {
    indexes: BTreeMap<PathBuf, Catalog>,
    requests: BTreeMap<(PathBuf, String), Vec<Request>>,
}

impl Resolver {
    pub(super) fn request(
        &mut self,
        dir: &Dir,
        base: &Path,
        alias: &str,
        catalog: &str,
        dep: &LocalDependency,
        locked: bool,
    ) -> io::Result<()> {
        let package = dep
            .package
            .as_ref()
            .ok_or_else(|| io::Error::other("missing catalog package"))?;
        let require = dep
            .require
            .as_ref()
            .ok_or_else(|| io::Error::other("missing catalog requirement"))?;
        let range = VersionReq::parse(require).map_err(io::Error::other)?;
        let path = Path::new(catalog);
        let parent = path.parent().unwrap_or(Path::new(""));
        let folder = if parent.as_os_str().is_empty() {
            base.to_owned()
        } else {
            base.join(dir.canonicalize(parent)?)
        };
        let index = folder.join(
            path.file_name()
                .ok_or_else(|| io::Error::other("missing catalog file name"))?,
        );
        if !locked {
            if !self.indexes.contains_key(&index) && self.indexes.len() >= 128 {
                return Err(io::Error::other(
                    "project dependency graph exceeds 128 catalogs",
                ));
            }
            if let std::collections::btree_map::Entry::Vacant(entry) =
                self.indexes.entry(index.clone())
            {
                entry.insert(Catalog::load(dir, catalog)?);
            } else {
                // Each declaring directory must be able to reach the same catalog under its grant.
                dir.canonicalize(catalog)?;
            }
        }
        self.requests
            .entry((index, package.clone()))
            .or_default()
            .push(Request {
                alias: lock::key(&base.join(alias))?,
                catalog: catalog.into(),
                require: require.clone(),
                range,
            });
        Ok(())
    }

    pub(super) fn select(
        self,
        lock: Option<&serde_json::Value>,
    ) -> io::Result<BTreeMap<String, Pin>> {
        let locked: Option<BTreeMap<String, Pin>> = lock
            .map(|value| match value.get("catalog_selections") {
                None => Ok(BTreeMap::new()),
                Some(pins) => serde_json::from_value(pins.clone())
                    .map_err(|_| io::Error::other("invalid catalog selections in Cerune.lock")),
            })
            .transpose()?;
        let mut selections = BTreeMap::new();
        for ((index, package), requests) in self.requests {
            let selected = if let Some(pins) = &locked {
                let mut common = None;
                for request in &requests {
                    let pin = pins.get(&request.alias).ok_or_else(|| {
                        io::Error::other(format!(
                            "missing catalog selection for {} in Cerune.lock",
                            request.alias
                        ))
                    })?;
                    pin.release.validate()?;
                    if pin.catalog != request.catalog
                        || pin.require != request.require
                        || pin.release.package != package
                        || !request.range.matches(&pin.release.version)
                    {
                        return Err(io::Error::other(format!(
                            "Cerune.lock catalog selection differs from declaration for {}",
                            request.alias
                        )));
                    }
                    if common.is_some_and(|release| release != &pin.release) {
                        return Err(io::Error::other(format!(
                            "conflicting locked releases of {package} from {}",
                            index.display()
                        )));
                    }
                    common = Some(&pin.release);
                }
                common.expect("group has a request")
            } else {
                self.indexes[&index]
                    .highest(&package, |v| requests.iter().all(|q| q.range.matches(v)))
                    .ok_or_else(|| {
                        let terms = requests
                            .iter()
                            .map(|q| format!("{} requires {}", q.alias, q.require))
                            .collect::<Vec<_>>()
                            .join(", ");
                        io::Error::other(format!(
                            "no catalog release of {package} in {} satisfies {terms}",
                            index.display()
                        ))
                    })?
            };
            for request in requests {
                selections.insert(
                    request.alias,
                    Pin {
                        catalog: request.catalog,
                        require: request.require,
                        release: selected.clone(),
                    },
                );
            }
        }
        Ok(selections)
    }
}

impl Pin {
    pub(super) fn dependency(&self, dir: &Dir) -> io::Result<LocalDependency> {
        let parent = Path::new(&self.catalog).parent().unwrap_or(Path::new(""));
        let folder = if parent.as_os_str().is_empty() {
            dir.try_clone()?
        } else {
            dir.open_dir(parent)?
        };
        let file = folder.canonicalize(&self.release.file)?;
        Ok(LocalDependency {
            path: lock::key(&parent.join(file))?,
            package: Some(self.release.package.clone()),
            version: Some(self.release.version.to_string()),
            sha256: Some(self.release.sha256.clone()),
            git: None,
            catalog: None,
            require: None,
        })
    }
}
