//! Inspect local update candidates before writing a new lock.
use super::Record;
use crate::project;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Serialize)]
pub struct DependencyLockDiff {
    pub schema: &'static str,
    pub locked_sha256: String,
    pub candidate_sha256: String,
    pub changes: Vec<DependencyChange>,
}

#[derive(Serialize)]
pub struct DependencyChange {
    pub section: &'static str,
    pub key: String,
    pub action: &'static str,
    pub old_version: Option<String>,
    pub new_version: Option<String>,
}

/// Resolve the local declarations as for `project lock -o`. The installed
/// lock is the comparison input, not a source of permissions or package paths.
pub fn dependency_lock_diff(manifest: &Path, grant: &Path) -> Result<DependencyLockDiff, String> {
    let list = project::read_targets(manifest)?;
    let files = project::project_sources(manifest, grant, &list, false)?;
    let root = files.packages[Path::new("")]
        .directory()
        .map_err(|e| e.to_string())?;
    let (before, locked_sha256) = super::read(&root.directory).map_err(|e| e.to_string())?;
    let old: Record =
        serde_json::from_value(before).map_err(|_| "invalid dependency record in Cerune.lock")?;
    let snapshot = files.snapshot().map_err(|e| e.to_string())?;
    let new = snapshot.record;
    if old.schema != new.schema {
        return Err("unsupported Cerune.lock schema".into());
    }
    let candidate_sha256 = super::digest(&new.bytes()?);
    let mut changes = Vec::new();
    macro_rules! compare {
        ($section:ident, $version:expr) => {
            compare_section(
                &mut changes,
                stringify!($section),
                &old.$section,
                &new.$section,
                $version,
            )
        };
    }
    compare!(dependencies, |_| None);
    compare!(packages, |p| p.version.clone());
    compare!(catalog_selections, |p| Some(p.release.version.to_string()));
    compare!(source_packages, |_| None);
    compare!(git, |_| None);
    compare!(sources, |_| None);
    compare!(imports, |_| None);
    Ok(DependencyLockDiff {
        schema: "cerune-dependency-lock-diff-v1",
        locked_sha256,
        candidate_sha256,
        changes,
    })
}

fn compare_section<T: PartialEq>(
    changes: &mut Vec<DependencyChange>,
    section: &'static str,
    old: &BTreeMap<String, T>,
    new: &BTreeMap<String, T>,
    version: impl Fn(&T) -> Option<String>,
) {
    for key in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
        let previous = old.get(key);
        let current = new.get(key);
        let action = match (previous, current) {
            (None, Some(_)) => "added",
            (Some(_), None) => "removed",
            (Some(a), Some(b)) if a != b => "changed",
            _ => continue,
        };
        changes.push(DependencyChange {
            section,
            key: key.clone(),
            action,
            old_version: previous.and_then(&version),
            new_version: current.and_then(&version),
        });
    }
}
