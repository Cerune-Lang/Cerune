use super::{LoadLimits, SourceAccess, SourceBudget, load_file};
use crate::{
    ast::{Item, ReturnTypeRef},
    diagnostic::Diagnostic,
    parser::Module,
};
use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
};

/// Resolve and open only files authorized for this project invocation.
pub trait ProjectInput {
    /// Spelling rule for a resolved user source. Custom loaders accept both by default.
    fn let_policy(&self, _path: &Path) -> crate::project::LetPolicy {
        crate::project::LetPolicy::Optional
    }
    /// Whether to write `infer` in bindings with an inferred type.
    fn infer_policy(&self, _path: &Path) -> crate::project::LetPolicy {
        crate::project::LetPolicy::Optional
    }
    fn resolve(&self, path: &Path) -> io::Result<PathBuf>;
    fn resolve_import(&self, from: &Path, path: &str) -> io::Result<PathBuf> {
        if path.starts_with("pkg:") {
            return Err(io::Error::other("no package dependencies configured"));
        }
        self.resolve(&from.parent().unwrap_or(Path::new("")).join(path))
    }
    fn open(&self, path: &Path, entry: bool) -> io::Result<File>;
    fn reader(&self, path: &Path, entry: bool) -> io::Result<Box<dyn io::Read>> {
        Ok(Box::new(self.open(path, entry)?))
    }
}

/// One import declaration, with the SourceIds selected by the module loader.
#[derive(Debug, serde::Serialize)]
pub struct ResolvedImport {
    pub from: usize,
    pub to: usize,
    pub path: String,
    pub alias: String,
    pub public: bool,
    pub byte_start: usize,
    pub byte_end: usize,
}

#[derive(Clone, Copy)]
pub(crate) enum ProjectRoot {
    Executable,
    Library,
}

pub struct ProjectChecker<'a> {
    files: &'a dyn ProjectInput,
    budget: SourceBudget,
}
impl<'a> ProjectChecker<'a> {
    pub fn new(files: &'a dyn ProjectInput) -> Self {
        Self {
            files,
            budget: SourceBudget::new(LoadLimits::default()),
        }
    }
    pub fn check(&mut self, entry: &Path) -> Result<(), String> {
        self.load_checked(entry).map(|_| ())
    }

    pub fn check_library(&mut self, entry: &Path) -> Result<(), String> {
        self.load_library(entry).map(|_| ())
    }

    pub fn load_library(&mut self, entry: &Path) -> Result<super::Compilation, String> {
        self.load_root(entry, ProjectRoot::Library, None)
    }

    pub fn load_checked(&mut self, entry: &Path) -> Result<super::Compilation, String> {
        self.load_root(entry, ProjectRoot::Executable, None)
    }

    pub(crate) fn load_root(
        &mut self,
        entry: &Path,
        root: ProjectRoot,
        imports: Option<&mut Vec<ResolvedImport>>,
    ) -> Result<super::Compilation, String> {
        self.analyze_root(entry, root, imports)
            .map_err(|e| e.render())
    }

    pub(crate) fn analyze_root(
        &mut self,
        entry: &Path,
        root: ProjectRoot,
        imports: Option<&mut Vec<ResolvedImport>>,
    ) -> Result<super::Compilation, super::LoadError> {
        let c = load_file(
            entry,
            SourceAccess::Project(self.files, root),
            &mut self.budget,
            imports,
        )?;
        if let Err(diagnostic) = crate::semantic::check(&c.program) {
            return Err(super::LoadError {
                diagnostic,
                sources: c.sources,
                entry: Some(c.entry),
            });
        }
        Ok(c)
    }
}

pub(super) fn validate_module(module: &Module, entry: bool) -> Result<(), Diagnostic> {
    let mut found = false;
    for item in &module.program.items {
        match item {
            Item::Statement(s) => {
                return Err(Diagnostic::new(
                    if entry {
                        "project entry cannot contain top-level statements"
                    } else {
                        "project library cannot contain top-level statements"
                    },
                    s.span,
                ));
            }
            Item::FunctionDefinition(f) if f.name == "main" => {
                if !entry {
                    return Err(Diagnostic::new(
                        "project library cannot declare main",
                        f.name_span,
                    ));
                }
                if found
                    || module.exports.iter().any(|(name, _)| name == "main")
                    || !f.generic_parameters.is_empty()
                    || !f.parameters.is_empty()
                    || !matches!(f.return_type, ReturnTypeRef::Void(_))
                {
                    return Err(Diagnostic::new(
                        "project entry requires one private fn main() -> void",
                        f.name_span,
                    ));
                }
                found = true;
            }
            _ => {}
        }
    }
    if entry && !found {
        return Err(Diagnostic::without_span(
            "project entry requires one private fn main() -> void",
        ));
    }
    Ok(())
}
