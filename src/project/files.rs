use cap_fs_ext::MetadataExt;
use cap_std::fs::{Dir, OpenOptions};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io,
    path::{Path, PathBuf},
};

use cerune_lang::modules::ProjectInput;
struct RegisteredEntry {
    path: PathBuf,
    library: bool,
}

pub(super) struct ProjectFiles {
    directory: Dir,
    roots: Vec<(PathBuf, Dir)>,
    entries: HashMap<(u64, u64), RegisteredEntry>,
}

impl ProjectFiles {
    /// The directory is supplied by the caller. Manifest roots can only narrow access.
    pub fn new<'a>(
        directory: &Path,
        roots: &[String],
        targets: impl Iterator<Item = &'a super::Target>,
    ) -> io::Result<Self> {
        let directory = Dir::open_ambient_dir(directory, cap_std::ambient_authority())?;
        let mut files = ProjectFiles {
            directory,
            roots: Vec::new(),
            entries: HashMap::new(),
        };
        let mut root_ids = HashSet::new();
        for root in roots {
            let path = files.directory.canonicalize(root)?;
            let dir = files.directory.open_dir(&path)?;
            let meta = dir.dir_metadata()?;
            if !root_ids.insert((meta.dev(), meta.ino())) {
                return Err(io::Error::other("duplicate physical source root"));
            }
            files.roots.push((path, dir));
        }
        for target in targets {
            let entry = &target.entry;
            let path = files.directory.canonicalize(entry)?;
            let (_, id) = files.open_regular(&path)?;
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
            (true, registered) if registered.is_none_or(|registered| registered.path != path) => {
                Err(io::Error::other("project entry changed since registration"))
            }
            _ => Ok(file),
        }
    }
}
