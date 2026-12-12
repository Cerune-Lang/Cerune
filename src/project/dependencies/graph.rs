//! Inspect the packages selected for the project and the imports used by one target.
use super::lock;
use crate::{
    modules::{ProjectChecker, ResolvedImport},
    project::{self, CheckedSources, FileKind},
};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

#[derive(Serialize)]
pub struct ProjectGraph {
    pub schema: &'static str,
    pub project: String,
    pub target: String,
    pub kind: String,
    pub entry: usize,
    pub sources: CheckedSources,
    pub imports: Vec<ResolvedImport>,
    pub packages: BTreeMap<String, PackageInfo>,
    pub catalog_selections: BTreeMap<String, project::CatalogSelection>,
}

#[derive(Serialize)]
pub struct PackageInfo {
    pub name: String,
    pub version: Option<String>,
    pub manifest_sha256: String,
    pub dependencies: BTreeMap<String, String>,
    pub source_ids: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archive_sha256: Option<String>,
}

fn location(path: &Path) -> Result<String, String> {
    if path.as_os_str().is_empty() {
        Ok(".".to_owned())
    } else {
        lock::key(path).map_err(|e| e.to_string())
    }
}

/// Read and type-check the selected target once. No code is executed or fetched.
pub fn project_graph(manifest: &Path, grant: &Path, name: &str) -> Result<ProjectGraph, String> {
    let list = project::read_targets(manifest)?;
    let target = list
        .targets
        .get(name)
        .ok_or_else(|| format!("unknown project target: {name}"))?;
    let files = project::authorized_files(manifest, grant, &list)?;
    let mut imports = Vec::new();
    let source = project::check_one(
        &mut ProjectChecker::new(&files),
        name,
        target,
        &files,
        Some(&mut imports),
    )?;
    let sources = CheckedSources::from(&source);
    let mut packages = BTreeMap::new();
    for (base, pkg) in &files.packages {
        let git = files.archives.get(base).map(|(pin, _)| pin);
        packages.insert(
            location(base)?,
            PackageInfo {
                name: pkg.name.clone(),
                version: pkg.version.clone(),
                manifest_sha256: pkg.manifest_sha256.clone(),
                dependencies: lock::locations(&pkg.dependencies).map_err(|e| e.to_string())?,
                source_ids: Vec::new(),
                git_revision: git.map(|pin| pin.rev.clone()),
                archive_sha256: git
                    .map(|pin| pin.sha256.clone())
                    .or_else(|| files.bundles.get(base).cloned()),
            },
        );
    }
    for file in &sources.files {
        if matches!(file.kind, FileKind::User) {
            let (base, _) = files
                .owner(Path::new(&file.name))
                .map_err(|e| e.to_string())?;
            packages
                .get_mut(&location(base)?)
                .expect("registered package")
                .source_ids
                .push(file.id);
        }
    }
    Ok(ProjectGraph {
        schema: "cerune-project-graph-v1",
        project: list.project.name,
        target: name.to_owned(),
        kind: target.kind.clone(),
        entry: sources.files[0].id,
        sources,
        imports,
        packages,
        catalog_selections: files.catalog_selections,
    })
}
