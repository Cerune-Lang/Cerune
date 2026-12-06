//! Resolve local package imports using directories pinned under the caller's read grant.
use super::{TargetList, files::ProjectFiles, identifier, parse_manifest, validate_manifest};
use cap_fs_ext::MetadataExt;
use cap_std::fs::{Dir, OpenOptions};
use cerune_lang::modules::ProjectInput;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::File,
    io,
    path::{Path, PathBuf},
};

struct Package {
    files: ProjectFiles,
    dependencies: BTreeMap<String, PathBuf>,
}

pub(super) struct ProjectSources {
    // Keys and source names are relative to the selected manifest for relocatable build records.
    packages: BTreeMap<PathBuf, Package>,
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

fn read_dependency(dir: &Dir) -> io::Result<TargetList> {
    let path = "Cerune.toml";
    if !dir.metadata(path)?.is_file() {
        return Err(io::Error::other(
            "dependency manifest must be a regular file",
        ));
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
    if !metadata.is_file() || metadata.nlink() != 1 || metadata.len() > super::MAX_BYTES {
        return Err(io::Error::other(
            "expected a regular dependency manifest of at most 65536 bytes with one hard link",
        ));
    }
    parse_manifest(file.into_std(), "dependency project")
        .and_then(validate_manifest)
        .map_err(io::Error::other)
}

impl ProjectSources {
    pub(super) fn new(directory: &Path, list: &TargetList) -> io::Result<Self> {
        let root = Dir::open_ambient_dir(directory, cap_std::ambient_authority())?;
        let mut sources = Self {
            packages: BTreeMap::new(),
        };
        let mut seen = HashMap::from([(directory_id(&root)?, PathBuf::new())]);
        let mut pending = Vec::new();
        sources.register(PathBuf::new(), root, list, &mut seen, &mut pending)?;
        while let Some((base, dir)) = pending.pop() {
            let list = read_dependency(&dir)
                .map_err(|e| io::Error::other(format!("dependency {}: {e}", base.display())))?;
            sources.register(base, dir, &list, &mut seen, &mut pending)?;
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
        let files = ProjectFiles::new(dir, &list.roots, list.targets.iter())?;
        let mut dependencies = BTreeMap::new();
        if !list.dependencies.is_empty() {
            let mut root_ids = HashSet::new();
            let mut source_ancestors = HashSet::new();
            for (path, root) in &files.roots {
                root_ids.insert(directory_id(root)?);
                source_ancestors.extend(ancestor_ids(&files.directory, path)?);
            }
            for (alias, dependency) in &list.dependencies {
                let path = files.directory.canonicalize(&dependency.path)?;
                let child = files.directory.open_dir(&path)?;
                let child_id = directory_id(&child)?;
                if source_ancestors.contains(&child_id)
                    || !root_ids.is_disjoint(&ancestor_ids(&files.directory, &path)?)
                {
                    return Err(io::Error::other(format!(
                        "dependency {alias} overlaps a source root"
                    )));
                }
                let location = base.join(&path);
                if let Some(existing) = seen.get(&child_id) {
                    if existing != &location || existing == &base {
                        return Err(io::Error::other("cyclic or aliased dependency directory"));
                    }
                } else {
                    if seen.len() >= 128 {
                        return Err(io::Error::other(
                            "project dependency graph exceeds 128 packages",
                        ));
                    }
                    if seen.values().any(|known| *known == location) {
                        return Err(io::Error::other(
                            "dependency directory changed during resolution",
                        ));
                    }
                    seen.insert(child_id, location.clone());
                    pending.push((location.clone(), child));
                }
                dependencies.insert(alias.clone(), location);
            }
        }
        self.packages.insert(
            base,
            Package {
                files,
                dependencies,
            },
        );
        Ok(())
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
        self.packages[Path::new("")].files.resolve(path)
    }

    fn resolve_import(&self, from: &Path, import: &str) -> io::Result<PathBuf> {
        let (base, package) = self.owner(from)?;
        if let Some(name) = import.strip_prefix("pkg:") {
            let (alias, library) = name
                .split_once("::")
                .filter(|(alias, library)| identifier(alias) && identifier(library))
                .ok_or_else(|| io::Error::other("expected pkg:dependency::library"))?;
            let location = package
                .dependencies
                .get(alias)
                .ok_or_else(|| io::Error::other(format!("undeclared dependency {alias}")))?;
            let dep = &self.packages[location];
            let entry = dep.files.libraries.get(library).ok_or_else(|| {
                io::Error::other(format!(
                    "dependency {alias} has no library target {library}"
                ))
            })?;
            return Ok(location.join(entry));
        }
        let local = from.strip_prefix(base).unwrap();
        let resolved = package.files.resolve_import(local, import)?;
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
        package.files.open(path.strip_prefix(base).unwrap(), entry)
    }
}
