//! Read the explicitly selected CPS manifest. Listing declarations never opens an entry file.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;

const MAX_BYTES: u64 = 65536;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    project: Project,
    sources: Sources,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Project {
    pub name: String,
    pub version: Option<String>,
    pub default_target: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sources {
    roots: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub kind: String,
    pub entry: String,
}

#[derive(Serialize)]
pub struct TargetList {
    pub schema: &'static str,
    pub project: Project,
    pub roots: Vec<String>,
    pub targets: BTreeMap<String, Target>,
}

fn portable_relative(value: &str) -> bool {
    !value.contains(['\\', ':'])
        && !value.chars().any(char::is_control)
        && value.split('/').all(|s| !matches!(s, "" | "." | ".."))
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

pub fn read_targets(path: &Path) -> Result<TargetList, String> {
    let metadata = path.metadata().map_err(|e| format!("manifest: {e}"))?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return Err("manifest must be a regular file of at most 65536 bytes".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("manifest: {e}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("manifest exceeds 65536 bytes".into());
    }
    let source = std::str::from_utf8(&bytes).map_err(|_| "manifest must be UTF-8")?;
    let manifest: Manifest = toml::from_str(source).map_err(|e: toml::de::Error| {
        let at = e.span().map(|s| s.start).unwrap_or(0);
        // Report the location without echoing the configuration text.
        format!("invalid project manifest at byte {at} (expected schema 1 fields and types)")
    })?;
    if manifest.schema != 1 {
        return Err("unsupported project schema (expected 1)".into());
    }
    if !identifier(&manifest.project.name) || manifest.targets.is_empty() {
        return Err("expected a project name and at least one target".into());
    }
    if manifest
        .project
        .default_target
        .as_ref()
        .is_some_and(|name| !manifest.targets.contains_key(name))
    {
        return Err("default-target must name a declared target".into());
    }
    let roots = manifest.sources.roots;
    let mut seen = BTreeSet::new();
    if roots.is_empty()
        || roots
            .iter()
            .any(|r| (r != "." && !portable_relative(r)) || !seen.insert(r))
    {
        return Err("expected distinct relative source roots".into());
    }
    let mut entries = BTreeSet::new();
    for (name, target) in &manifest.targets {
        if !identifier(name) {
            return Err("invalid target name".into());
        }
        if !matches!(
            target.kind.as_str(),
            "application" | "example" | "test" | "experiment"
        ) {
            return Err(format!("unsupported kind for target {name}"));
        }
        if !portable_relative(&target.entry)
            || !target.entry.ends_with(".ceru")
            || !roots.iter().any(|root| {
                root == "." || (&target.entry != root && Path::new(&target.entry).starts_with(root))
            })
        {
            return Err(format!(
                "target {name} needs a relative .ceru entry under a declared root"
            ));
        }
        if !entries.insert(&target.entry) {
            return Err(format!("duplicate entry for target {name}"));
        }
    }
    Ok(TargetList {
        schema: "cerune-project-list-v1",
        project: manifest.project,
        roots,
        targets: manifest.targets,
    })
}
