//! A saved approval belongs to one reviewed application and one open file connection.
use super::{Application, FileRoot, Loaded};
use crate::{
    native_release::{hash, hash_reader},
    project::{self, testing::Route},
};
use cerune_lang::{
    modules::Compilation, project::permissions::Requests, runtime::files::Directory,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
#[path = "saved_grants/store.rs"]
mod store;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    schema: String,
    issued_at: u64,
    expires_at: u64,
    approval: Approval,
}

#[derive(PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    manifest: PathBuf,
    project_directory_id: (u64, u64),
    target: String,
    route: Route,
    manifest_sha256: String,
    permissions_sha256: String,
    source_sha256: String,
    dependency_lock_sha256: Option<String>,
    compiler_sha256: String,
    file_root: PathBuf,
    file_root_id: (u64, u64),
    file_read: BTreeSet<String>,
    file_create: BTreeSet<String>,
}

struct Prepared {
    approval: Approval,
    source: Compilation,
    requests: Requests,
    directory: Directory,
}

const SCHEMA: &str = "cerune-saved-file-grant-v1";
const USAGE: &str = "usage: cerune project grant create <name> --manifest <path> --target <app> --route <hir|mir|ssa|vm> --allow-read <project-directory> --file-root <directory> --permissions-sha256 <digest> --valid-for <seconds> | cerune project grant show <name> | cerune project grant revoke <name>";

fn now() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|t| t.as_secs())
        .map_err(|e| e.to_string())
}

fn prepare(
    manifest: &Path,
    grant: &Path,
    target: &str,
    route: Route,
    root: &Path,
    reviewed: &str,
) -> Result<Prepared, String> {
    let list = project::read_targets(manifest)?;
    let policy = list
        .run_permissions(manifest, target)?
        .ok_or("saved grant requires a declared file policy")?;
    if policy.sha256 != reviewed {
        return Err("project run permissions differ from the approved SHA-256".into());
    }
    if policy.requests.file_read.is_empty() && policy.requests.file_create.is_empty() {
        return Err("application requests no runtime files".into());
    }
    if !list.dependencies.is_empty() && !list.project.lock_dependencies {
        return Err("saved grant requires locked project dependencies".into());
    }
    let source = list.load_application(manifest, grant, target)?;
    let directory = Directory::open(root).map_err(|e| e.record())?;
    let canonical = |p: &Path| p.canonicalize().map_err(|e| e.to_string());
    let id = |d: &Directory| d.identity().map_err(|e| e.to_string());
    let project_dir = canonical(project::manifest_directory(manifest))?;
    let project_directory_id = id(&Directory::open(&project_dir).map_err(|e| e.record())?)?;
    #[cfg(target_os = "linux")]
    let exe = PathBuf::from("/proc/self/exe");
    #[cfg(windows)]
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let approval = Approval {
        manifest: project_dir.join(manifest.file_name().ok_or("missing manifest name")?),
        project_directory_id,
        target: target.to_owned(),
        route,
        manifest_sha256: hash(&serde_json::to_vec(&list).map_err(|e| e.to_string())?),
        permissions_sha256: policy.sha256,
        source_sha256: project::source_sha256(&source),
        dependency_lock_sha256: source.dependency_lock_sha256.clone(),
        compiler_sha256: fs::File::open(exe)
            .and_then(hash_reader)
            .map_err(|e| e.to_string())?,
        file_root: canonical(root)?,
        file_root_id: id(&directory)?,
        file_read: policy.requests.file_read.clone(),
        file_create: policy.requests.file_create.clone(),
    };
    Ok(Prepared {
        approval,
        source,
        requests: policy.requests,
        directory,
    })
}

pub(super) fn command(args: &[String]) -> Result<(), String> {
    let [operation, name, rest @ ..] = args else {
        return Err(USAGE.into());
    };
    let key = store::key(name)?;
    match (operation.as_str(), rest) {
        ("show", []) => {
            let record = store::open(store::Access::Read)?.read(&key)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&record).map_err(|e| e.to_string())?
            );
        }
        ("revoke", []) => store::open(store::Access::Revoke)?.revoke(&key)?,
        ("create", options) => {
            let mut values = std::collections::BTreeMap::new();
            for pair in options.chunks(2) {
                let [flag, value] = pair else {
                    return Err(USAGE.into());
                };
                if !matches!(
                    flag.as_str(),
                    "--manifest"
                        | "--target"
                        | "--route"
                        | "--allow-read"
                        | "--file-root"
                        | "--permissions-sha256"
                        | "--valid-for"
                ) || values.insert(flag.as_str(), value.as_str()).is_some()
                {
                    return Err(format!("unknown or repeated grant option: {flag}"));
                }
            }
            let required = |flag: &str| {
                values
                    .get(flag)
                    .copied()
                    .ok_or_else(|| format!("missing grant option: {flag}"))
            };
            let seconds = required("--valid-for")?
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or("grant lifetime must be positive seconds")?;
            let Prepared { approval, .. } = prepare(
                Path::new(required("--manifest")?),
                Path::new(required("--allow-read")?),
                required("--target")?,
                Route::parse(required("--route")?)?,
                Path::new(required("--file-root")?),
                required("--permissions-sha256")?,
            )?;
            let store = store::open(store::Access::Create(&approval))?;
            let issued_at = now()?;
            let expires_at = issued_at
                .checked_add(seconds)
                .ok_or("grant lifetime overflow")?;
            store.create(
                &key,
                &Record {
                    schema: SCHEMA.into(),
                    issued_at,
                    expires_at,
                    approval,
                },
            )?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

pub(super) fn run(
    name: &str,
    app: &Application,
    root: Option<&Path>,
    processes: bool,
) -> Result<Loaded, String> {
    if processes {
        return Err("saved file grants cannot connect child processes".into());
    }
    let root = root.ok_or("--saved-grant requires --file-root")?;
    let key = store::key(name)?;
    let store = store::open(store::Access::Read)?;
    let record = store.read(&key)?;
    let prepared = prepare(
        &app.manifest,
        &app.grant,
        &app.name,
        app.route,
        root,
        &record.approval.permissions_sha256,
    )?;
    if prepared.approval != record.approval {
        return Err(
            "saved grant differs from this application, route, compiler or file connection".into(),
        );
    }
    store.check_paths(&prepared.approval)?;
    let current = now()?;
    if !(record.issued_at..record.expires_at).contains(&current) {
        return Err("saved grant is outside its approved time interval".into());
    }
    Ok(Loaded {
        source: prepared.source,
        requests: Some(prepared.requests),
        files: FileRoot::Approved(prepared.directory),
    })
}
