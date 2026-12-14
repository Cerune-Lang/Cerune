//! Read the named application's requested connections before loading its code.
use super::TargetList;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path};

pub const FILENAME: &str = "Cerune.permissions.toml";

#[derive(Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Requests {
    #[serde(deserialize_with = "unique")]
    pub file_read: BTreeSet<String>,
    #[serde(deserialize_with = "unique")]
    pub file_create: BTreeSet<String>,
    #[serde(deserialize_with = "unique")]
    pub process_targets: BTreeSet<String>,
    #[serde(
        deserialize_with = "unique",
        skip_serializing_if = "BTreeSet::is_empty"
    )]
    pub ffi_targets: BTreeSet<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<crate::runtime::db::Permissions>,
    #[serde(deserialize_with = "unique")]
    pub tcp_targets: BTreeSet<String>,
    #[serde(
        deserialize_with = "unique",
        skip_serializing_if = "BTreeSet::is_empty"
    )]
    pub tcp_listeners: BTreeSet<String>,
}

fn unique<'de, D: serde::Deserializer<'de>>(reader: D) -> Result<BTreeSet<String>, D::Error> {
    let mut names = BTreeSet::new();
    for name in Vec::<String>::deserialize(reader)? {
        if !names.insert(name) {
            return Err(serde::de::Error::custom("duplicate permission name"));
        }
    }
    Ok(names)
}

#[derive(Serialize)]
pub struct Plan {
    pub sha256: String,
    #[serde(flatten)]
    pub requests: Requests,
}

impl TargetList {
    pub fn run_permissions(&self, manifest: &Path, target: &str) -> Result<Option<Plan>, String> {
        self.application(target)?;
        if !self.project.run_permissions {
            return Ok(None);
        }
        #[cfg(any(unix, windows))]
        {
            use cap_std::fs::Dir;
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Policy {
                schema: u32,
                #[serde(default)]
                run: std::collections::BTreeMap<String, Requests>,
            }
            let file = Dir::open_ambient_dir(
                super::manifest_directory(manifest),
                cap_std::ambient_authority(),
            )
            .and_then(|dir| super::dependencies::open_metadata(&dir, FILENAME, super::MAX_BYTES))
            .map_err(|e| format!("{FILENAME}: {e}"))?;
            let bytes = super::read_manifest_bytes(file)?;
            let mut policy: Policy = super::parse_manifest_bytes(&bytes, "run permissions")?;
            if policy.schema != 1 {
                return Err("unsupported run permissions schema (expected 1)".into());
            }
            for (name, request) in &policy.run {
                self.application(name)?;
                if request
                    .file_read
                    .iter()
                    .chain(&request.file_create)
                    .any(|n| crate::runtime::files::validate_name(n).is_err())
                {
                    return Err(format!("{FILENAME}: invalid runtime file name for {name}"));
                }
                if request
                    .tcp_targets
                    .iter()
                    .chain(&request.tcp_listeners)
                    .any(|n| !crate::runtime::net::valid_name(n))
                {
                    return Err(format!("{FILENAME}: invalid TCP target name for {name}"));
                }
                for (kind, names) in [
                    ("process", &request.process_targets),
                    ("FFI", &request.ffi_targets),
                ] {
                    if names
                        .iter()
                        .any(|n| n.is_empty() || n.len() > 256 || n.chars().any(char::is_control))
                    {
                        return Err(format!("{FILENAME}: invalid {kind} target name for {name}"));
                    }
                }
            }
            let requests = policy.run.remove(target).unwrap_or_default();
            Ok(Some(Plan {
                sha256: super::dependencies::digest(&bytes),
                requests,
            }))
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = manifest;
            Err("project run permissions require a supported host filesystem".into())
        }
    }
}
