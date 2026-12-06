//! Resolve local package imports using directories pinned under the caller's read grant.
use super::{TargetList, files::ProjectFiles, identifier, parse_manifest, validate_manifest};
use crate::modules::ProjectInput;
use cap_fs_ext::MetadataExt;
use cap_std::fs::{Dir, OpenOptions};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::File,
    io,
    path::{Path, PathBuf},
};

pub(super) mod git_archive;
pub(super) use lock::digest;
mod bundle;
pub(super) mod catalog;
mod lock;

struct Package {
    name: String,
    version: Option<String>,
    manifest_sha256: String,
    files: Files,
    libraries: BTreeMap<String, PathBuf>,
    dependencies: BTreeMap<String, ResolvedDependency>,
}

enum Files {
    Directory(ProjectFiles),
    Packed(bundle::PackedSources),
}

impl Package {
    fn directory(&self) -> io::Result<&ProjectFiles> {
        match &self.files {
            Files::Directory(files) => Ok(files),
            Files::Packed(_) => Err(io::Error::other("expected project directory")),
        }
    }
}

struct ResolvedDependency {
    location: PathBuf,
    expected_package: Option<String>,
    expected_version: Option<String>,
}

impl ResolvedDependency {
    fn new(location: PathBuf, dependency: &super::LocalDependency) -> Self {
        Self {
            location,
            expected_package: dependency.package.clone(),
            expected_version: dependency.version.clone(),
        }
    }
}

pub(super) struct ProjectSources {
    // Keys and source names are relative to the selected manifest for relocatable build records.
    packages: BTreeMap<PathBuf, Package>,
    archives: BTreeMap<PathBuf, (super::GitSource, tempfile::TempDir)>,
    bundles: BTreeMap<PathBuf, String>,
    catalogs: catalog::Resolver,
    archive_budget: u64,
    snapshot: Option<lock::Snapshot>,
    pub(super) lock_sha256: Option<String>,
}

fn directory_id(dir: &Dir) -> io::Result<(u64, u64)> {
    let metadata = dir.dir_metadata()?;
    Ok((metadata.dev(), metadata.ino()))
}

fn ancestor_ids(parent: &Dir, path: &Path) -> io::Result<HashSet<(u64, u64)>> {
    path.ancestors()
        .map(|part| {
            if part.as_os_str().is_empty() {
                directory_id(parent)
            } else {
                directory_id(&parent.open_dir(part)?)
            }
        })
        .collect()
}

pub(super) fn open_metadata(dir: &Dir, path: &str, limit: u64) -> io::Result<File> {
    if !dir.metadata(path)?.is_file() {
        return Err(io::Error::other(format!("{path} must be a regular file")));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    let file = dir.open_with(path, &options)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.nlink() != 1 || metadata.len() > limit {
        return Err(io::Error::other(format!(
            "expected a regular {path} of at most {limit} bytes with one hard link"
        )));
    }
    Ok(file.into_std())
}

fn read_archive(
    dir: &Dir,
    path: &str,
    expected_hash: &str,
    kind: &str,
    budget: &mut u64,
) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let file = open_metadata(dir, path, *budget)?;
    let mut bytes = Vec::new();
    file.take(*budget + 1).read_to_end(&mut bytes)?;
    *budget = budget
        .checked_sub(bytes.len() as u64)
        .ok_or_else(|| io::Error::other("dependency archives exceed 64 MiB per project"))?;
    if lock::digest(&bytes) != expected_hash {
        return Err(io::Error::other(format!("{kind} SHA-256 mismatch: {path}")));
    }
    Ok(bytes)
}

fn read_dependency(dir: &Dir) -> io::Result<TargetList> {
    parse_manifest(
        open_metadata(dir, "Cerune.toml", super::MAX_BYTES)?,
        "dependency project",
    )
    .and_then(validate_manifest)
    .map_err(io::Error::other)
}

impl ProjectSources {
    pub(super) fn new(directory: &Path, list: &TargetList, use_lock: bool) -> io::Result<Self> {
        let root = Dir::open_ambient_dir(directory, cap_std::ambient_authority())?;
        let expected = use_lock.then(|| lock::read(&root)).transpose()?;
        let mut sources = Self {
            packages: BTreeMap::new(),
            archives: BTreeMap::new(),
            bundles: BTreeMap::new(),
            catalogs: catalog::Resolver::new(expected.as_ref().map(|(record, _)| record))?,
            archive_budget: git_archive::LIMIT,
            snapshot: None,
            lock_sha256: None,
        };
        let mut seen = HashMap::from([(directory_id(&root)?, PathBuf::new())]);
        let mut pending = Vec::new();
        sources.register(PathBuf::new(), root, list, &mut seen, &mut pending)?;
        while let Some((base, dir)) = pending.pop() {
            let list = read_dependency(&dir)
                .map_err(|e| io::Error::other(format!("dependency {}: {e}", base.display())))?;
            sources.register(base, dir, &list, &mut seen, &mut pending)?;
        }
        for parent in sources.packages.values() {
            for (alias, edge) in &parent.dependencies {
                let actual = &sources.packages[&edge.location];
                if let Some(expected) = &edge.expected_package
                    && expected != &actual.name
                {
                    return Err(io::Error::other(format!(
                        "project {} dependency {alias} at {} requires package {expected:?}, found {:?}",
                        parent.name,
                        edge.location.display(),
                        actual.name
                    )));
                }
                if let Some(expected) = &edge.expected_version
                    && actual.version.as_ref() != Some(expected)
                {
                    let found = actual
                        .version
                        .as_ref()
                        .map_or_else(|| "no declared version".to_owned(), |v| format!("{v:?}"));
                    return Err(io::Error::other(format!(
                        "project {} dependency {alias} at {} requires version {expected:?}, found {found}",
                        parent.name,
                        edge.location.display()
                    )));
                }
            }
        }
        if let Some((record, hash)) = expected {
            sources
                .verify_lock(record, hash)
                .map_err(io::Error::other)?;
        }
        Ok(sources)
    }

    fn register(
        &mut self,
        base: PathBuf,
        dir: Dir,
        list: &TargetList,
        seen: &mut HashMap<(u64, u64), PathBuf>,
        pending: &mut Vec<(PathBuf, Dir)>,
    ) -> io::Result<()> {
        let mut files = ProjectFiles::new(dir, &list.roots, list.targets.iter())?;
        let mut dependencies = BTreeMap::new();
        if !list.dependencies.is_empty() {
            let mut root_ids = HashSet::new();
            let mut source_ancestors = HashSet::new();
            for (path, root) in &files.roots {
                root_ids.insert(directory_id(root)?);
                source_ancestors.extend(ancestor_ids(&files.directory, path)?);
            }
            for (alias, dependency) in &list.dependencies {
                let resolved;
                let dependency = if let Some(catalog) = &dependency.catalog {
                    resolved = self.catalogs.resolve(
                        &files.directory,
                        &base,
                        alias,
                        catalog,
                        dependency,
                    )?;
                    &resolved
                } else {
                    dependency
                };
                let path = files.directory.canonicalize(&dependency.path)?;
                let location = base.join(&path);
                let parent = path.parent().unwrap_or(Path::new(""));
                if !root_ids.is_disjoint(&ancestor_ids(&files.directory, parent)?) {
                    return Err(io::Error::other(format!(
                        "dependency {alias} overlaps a source root"
                    )));
                }
                if let Some(hash) = &dependency.sha256 {
                    let location = self.mount_bundle(
                        &files.directory,
                        &dependency.path,
                        location,
                        hash,
                        seen,
                    )?;
                    dependencies
                        .insert(alias.clone(), ResolvedDependency::new(location, dependency));
                    continue;
                }
                let (location, child) = if let Some(pin) = &dependency.git {
                    self.git_directory(&files.directory, &dependency.path, location, pin)?
                } else {
                    (location, files.directory.open_dir(&path)?)
                };
                let child_id = directory_id(&child)?;
                if source_ancestors.contains(&child_id) {
                    return Err(io::Error::other(format!(
                        "dependency {alias} overlaps a source root"
                    )));
                }
                if let Some(existing) = seen.get(&child_id) {
                    if existing != &location || existing == &base {
                        return Err(io::Error::other("cyclic or aliased dependency directory"));
                    }
                } else {
                    if seen.len() + self.bundles.len() >= 128 {
                        return Err(io::Error::other(
                            "project dependency graph exceeds 128 packages",
                        ));
                    }
                    if self.bundles.contains_key(&location)
                        || seen.values().any(|known| *known == location)
                    {
                        return Err(io::Error::other(
                            "dependency directory changed during resolution",
                        ));
                    }
                    seen.insert(child_id, location.clone());
                    pending.push((location.clone(), child));
                }
                dependencies.insert(alias.clone(), ResolvedDependency::new(location, dependency));
            }
        }
        self.packages.insert(
            base,
            Package {
                name: list.project.name.clone(),
                version: list.project.version.clone(),
                manifest_sha256: lock::digest(&serde_json::to_vec(list)?),
                libraries: std::mem::take(&mut files.libraries),
                files: Files::Directory(files),
                dependencies,
            },
        );
        Ok(())
    }

    fn git_directory(
        &mut self,
        parent: &Dir,
        path: &str,
        location: PathBuf,
        pin: &super::GitSource,
    ) -> io::Result<(PathBuf, Dir)> {
        if self.bundles.contains_key(&location) {
            return Err(io::Error::other(
                "conflicting dependency sources at one location",
            ));
        }
        let open = |temp: &tempfile::TempDir| {
            Dir::open_ambient_dir(
                temp.path().join(pin.subdir.as_deref().unwrap_or("")),
                cap_std::ambient_authority(),
            )
        };
        if let Some((previous, dir)) = self.archives.get(&location) {
            if previous != pin {
                return Err(io::Error::other("conflicting Git pins for one archive"));
            }
            return Ok((location, open(dir)?));
        }
        // A second cache path for the same package still has to supply the approved bytes.
        let bytes = read_archive(
            parent,
            path,
            &pin.sha256,
            "Git archive",
            &mut self.archive_budget,
        )?;
        if let Some((first, (previous, dir))) = self
            .archives
            .iter()
            .find(|(_, (p, _))| p.url == pin.url && p.subdir == pin.subdir)
        {
            if previous != pin {
                return Err(io::Error::other("conflicting versions of one Git library"));
            }
            return Ok((first.clone(), open(dir)?));
        }
        let temp = git_archive::unpack(&bytes, &pin.rev)?;
        let dir = open(&temp)?;
        self.archives.insert(location.clone(), (pin.clone(), temp));
        Ok((location, dir))
    }

    fn owner(&self, path: &Path) -> io::Result<(&Path, &Package)> {
        path.ancestors()
            .find_map(|part| {
                self.packages
                    .get_key_value(part)
                    .map(|(key, p)| (key.as_path(), p))
            })
            .ok_or_else(|| io::Error::other("unknown source project"))
    }
}

impl ProjectInput for ProjectSources {
    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        let (base, package) = self.owner(path)?;
        let local = path.strip_prefix(base).unwrap();
        match &package.files {
            Files::Directory(files) => Ok(base.join(files.resolve(local)?)),
            Files::Packed(files) => files.resolve(local).map(|p| base.join(p)),
        }
    }

    fn resolve_import(&self, from: &Path, import: &str) -> io::Result<PathBuf> {
        let (base, package) = self.owner(from)?;
        if !base.as_os_str().is_empty()
            && let Some(snapshot) = &self.snapshot
        {
            return snapshot.resolve_import(from, import);
        }
        if let Files::Packed(files) = &package.files {
            return files
                .resolve_import(from.strip_prefix(base).unwrap(), import)
                .map(|p| base.join(p));
        }
        if let Some(name) = import.strip_prefix("pkg:") {
            let (alias, library) = name
                .split_once("::")
                .filter(|(alias, library)| identifier(alias) && identifier(library))
                .ok_or_else(|| io::Error::other("expected pkg:dependency::library"))?;
            let edge = package
                .dependencies
                .get(alias)
                .ok_or_else(|| io::Error::other(format!("undeclared dependency {alias}")))?;
            let dep = &self.packages[&edge.location];
            let entry = dep.libraries.get(library).ok_or_else(|| {
                io::Error::other(format!(
                    "dependency {alias} has no library target {library}"
                ))
            })?;
            return Ok(edge.location.join(entry));
        }
        let local = from.strip_prefix(base).unwrap();
        let resolved = package.directory()?.resolve_import(local, import)?;
        let path = base.join(resolved);
        if self.owner(&path)?.0 != base {
            return Err(io::Error::other(
                "use pkg:dependency::library to import from a dependency",
            ));
        }
        Ok(path)
    }

    fn open(&self, path: &Path, entry: bool) -> io::Result<File> {
        let (base, package) = self.owner(path)?;
        package
            .directory()?
            .open(path.strip_prefix(base).unwrap(), entry)
    }

    fn reader(&self, path: &Path, entry: bool) -> io::Result<Box<dyn io::Read>> {
        if self.owner(path)?.0 != Path::new("")
            && let Some(snapshot) = &self.snapshot
        {
            return snapshot.reader(path);
        }
        let (base, package) = self.owner(path)?;
        let local = path.strip_prefix(base).unwrap();
        match &package.files {
            Files::Directory(files) => files.reader(local, entry),
            Files::Packed(files) => files.reader(local),
        }
    }
}
