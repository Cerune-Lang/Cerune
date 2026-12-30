//! Type-check one registered target against the editor's unsaved text.
use super::{ProjectInput, ProjectSources, TargetList};
use crate::{
    diagnostic::Diagnostic,
    modules::{Compilation, ProjectChecker, ProjectRoot},
    source::SourceMap,
};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Cursor, Read},
    path::{Path, PathBuf},
};

struct Revisions<'a> {
    files: ProjectSources,
    text: &'a BTreeMap<PathBuf, &'a str>,
}

impl ProjectInput for Revisions<'_> {
    fn syntax_for(&self, path: &Path) -> crate::project::Syntax {
        self.files.syntax_for(path)
    }

    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        self.files.resolve(path)
    }

    fn resolve_import(&self, from: &Path, path: &str) -> io::Result<PathBuf> {
        self.files.resolve_import(from, path)
    }

    fn open(&self, path: &Path, entry: bool) -> io::Result<File> {
        self.files.open(path, entry)
    }

    fn reader(&self, path: &Path, entry: bool) -> io::Result<Box<dyn Read>> {
        // Validate the selected file and its identity before using a revision.
        // Dependency readers keep their verified snapshots, even for local packages.
        let reader = self.files.reader(path, entry)?;
        if self.files.owner(path)?.0 == Path::new("")
            && let Some(text) = self.text.get(path)
        {
            // The normal byte budget inspects at most one byte past its limit.
            let probe = crate::modules::LoadLimits::default().max_file_bytes + 1;
            return Ok(Box::new(Cursor::new(
                text.as_bytes()[..text.len().min(probe)].to_vec(),
            )));
        }
        Ok(reader)
    }
}

impl TargetList {
    /// Check one target without executing it. Keys are resolved paths relative to the
    /// manifest directory. Only files reached by the project loader can use edits.
    /// A source diagnostic retains its exact source map, including unsaved revisions.
    pub fn diagnose_target(
        &self,
        manifest: &Path,
        grant: &Path,
        name: &str,
        revisions: &BTreeMap<PathBuf, &str>,
    ) -> Result<(SourceMap, Option<Diagnostic>), String> {
        self.diagnose_target_with(manifest, grant, name, revisions, |_| {})
    }

    /// Run the same check and let an editor inspect the resolved names on success.
    /// The visitor borrows the exact compilation checked against these revisions.
    pub fn diagnose_target_with(
        &self,
        manifest: &Path,
        grant: &Path,
        name: &str,
        revisions: &BTreeMap<PathBuf, &str>,
        inspect: impl FnOnce(&Compilation),
    ) -> Result<(SourceMap, Option<Diagnostic>), String> {
        let target = self
            .targets
            .get(name)
            .ok_or_else(|| format!("unknown project target: {name}"))?;
        let input = Revisions {
            files: crate::project::authorized_files(manifest, grant, self)?,
            text: revisions,
        };
        let root = if target.kind == "library" {
            ProjectRoot::Library
        } else {
            ProjectRoot::Executable
        };
        Ok(
            match ProjectChecker::new(&input).analyze_root(Path::new(&target.entry), root, None) {
                Ok(unit) => {
                    inspect(&unit);
                    (unit.sources, None)
                }
                Err(error) => (error.sources, Some(error.diagnostic)),
            },
        )
    }
}
