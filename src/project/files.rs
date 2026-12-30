use cap_fs_ext::MetadataExt;
use cap_std::fs::{Dir, OpenOptions};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::File,
    io,
    path::{Path, PathBuf},
};

use crate::modules::ProjectInput;
struct RegisteredEntry {
    path: PathBuf,
    library: bool,
}

pub(super) struct ProjectFiles {
    pub(super) directory: Dir,
    pub(super) roots: Vec<(PathBuf, Dir)>,
    pub(super) libraries: BTreeMap<String, PathBuf>,
    entries: HashMap<(u64, u64), RegisteredEntry>,
    registered_paths: HashSet<PathBuf>,
}

impl ProjectFiles {
    /// The directory is supplied by the caller. Manifest roots can only narrow access.
    pub fn new(directory: Dir, list: &super::TargetList) -> io::Result<Self> {
        let project = &list.project.name;
        let mut files = ProjectFiles {
            directory,
            roots: Vec::new(),
            libraries: BTreeMap::new(),
            entries: HashMap::new(),
            registered_paths: HashSet::new(),
        };
        let mut root_ids = HashSet::new();
        // Report the names supplied by the manifest. Resolved locations are
        // private to the host, including any temporary checkout directories.
        for root in &list.roots {
            let describe = |error: io::Error| {
                io::Error::new(
                    error.kind(),
                    format!("project {project}, source root {root:?}: {error}"),
                )
            };
            let path = files.directory.canonicalize(root).map_err(describe)?;
            let dir = files.directory.open_dir(&path).map_err(describe)?;
            let meta = dir.dir_metadata().map_err(describe)?;
            if !root_ids.insert((meta.dev(), meta.ino())) {
                return Err(io::Error::other("duplicate physical source root"));
            }
            files.roots.push((path, dir));
        }
        for (name, target) in &list.targets {
            let entry = &target.entry;
            let describe = |error: io::Error| {
                io::Error::new(
                    error.kind(),
                    format!("project {project}, target {name}, entry {entry:?}: {error}"),
                )
            };
            let path = files.directory.canonicalize(entry).map_err(describe)?;
            let (_, id) = files.open_regular(&path).map_err(describe)?;
            if target.kind == "library" {
                files.libraries.insert(name.clone(), path.clone());
            }
            files.registered_paths.insert(path.clone());
            let registered = RegisteredEntry {
                path,
                library: target.kind == "library",
            };
            if let Some(other) = files.entries.insert(id, registered) {
                return Err(io::Error::other(format!(
                    "duplicate physical entry: {entry} and {}",
                    other.path.display()
                )));
            }
        }
        Ok(files)
    }
    fn open_regular(&self, path: &Path) -> io::Result<(File, (u64, u64))> {
        let (relative, dir) = self
            .roots
            .iter()
            .find_map(|(root, dir)| {
                let root = if root == Path::new(".") {
                    Path::new("")
                } else {
                    root
                };
                path.strip_prefix(root).ok().map(|p| (p, dir))
            })
            .ok_or_else(|| io::Error::other("source outside declared roots"))?;
        if !dir.metadata(relative)?.is_file() {
            return Err(io::Error::other("expected a regular source file"));
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use cap_std::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
        }
        let file = dir.open_with(relative, &options)?;
        let meta = file.metadata()?;
        if !meta.is_file() || meta.nlink() != 1 {
            return Err(io::Error::other(
                "expected a regular source with one hard link",
            ));
        }
        Ok((file.into_std(), (meta.dev(), meta.ino())))
    }
}

impl ProjectInput for ProjectFiles {
    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        self.directory.canonicalize(path)
    }
    fn open(&self, path: &Path, entry: bool) -> io::Result<File> {
        let (file, id) = self.open_regular(path)?;
        match (entry, self.entries.get(&id)) {
            (false, Some(registered)) if !registered.library => {
                Err(io::Error::other("cannot import a project entry"))
            }
            (_, registered)
                if (entry || self.registered_paths.contains(path))
                    && registered.is_none_or(|registered| registered.path != path) =>
            {
                Err(io::Error::other("project entry changed since registration"))
            }
            _ => Ok(file),
        }
    }
}

impl super::TargetList {
    /// Match a project-relative editor path before any filesystem access.
    pub fn is_project_source(&self, relative: &Path) -> bool {
        relative.extension().is_some_and(|ext| ext == "ceru")
            && relative
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
            && self
                .roots
                .iter()
                .any(|root| root == "." || relative.starts_with(root))
            && self
                .dependencies
                .values()
                .all(|dep| dep.path.is_empty() || !relative.starts_with(&dep.path))
    }
}
