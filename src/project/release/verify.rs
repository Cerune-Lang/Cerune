//! Run required routes against one set of declarations, then replay the native case.
use super::super::runner;
use crate::native_release;
use cerune_lang::codegen::x86_64::Target;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

pub(super) mod execute;

pub(super) fn require_host(target: Target) -> Result<(), String> {
    let host_matches = match target {
        Target::X86_64PcWindowsMsvc => cfg!(all(target_arch = "x86_64", target_os = "windows")),
        Target::X86_64UnknownLinuxGnu => cfg!(all(target_arch = "x86_64", target_os = "linux")),
    };
    if !host_matches {
        return Err(format!(
            "candidate verification requires a host for {}",
            target.triple()
        ));
    }
    Ok(())
}

pub fn run(
    project: &Path,
    tests: &Path,
    release: &Path,
    target: Target,
    grant: &Path,
    build: &Path,
    receipt: &Path,
) -> Result<Value, String> {
    require_host(target)?;
    let (targets, test_plan, digest) = runner::settings(project, tests)?;
    let (native, plan) = super::resolve(project, tests, release, target, &targets, &test_plan)?;
    let metadata = fs::symlink_metadata(build).map_err(|e| e.to_string())?;
    if !metadata.is_dir() || native_release::is_link(&metadata) {
        return Err("expected a regular native build directory".into());
    }
    let build = build.canonicalize().map_err(|e| e.to_string())?;
    let parent = super::manifest_directory(receipt)
        .canonicalize()
        .map_err(|e| format!("receipt directory: {e}"))?;
    if parent.starts_with(&build) {
        return Err("receipt must be outside the native build directory".into());
    }
    if fs::symlink_metadata(receipt).is_ok() {
        return Err("receipt already exists".into());
    }

    let mut remaining = native_release::JSON_LIMIT as u64;
    let manifest_bytes = native_release::read(&build.join("manifest.json"), &mut remaining)?;
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| format!("invalid build manifest: {e}"))?;
    let (built_target, executable, _) = native_release::validate_manifest(&manifest)?;
    super::check_profile(&plan, &manifest)?;
    let record = &manifest["project"];
    let built = &record["plan"];
    if built_target != target
        || built["schema"] != "cerune-project-native-build-plan-v1"
        || ["project", "application", "entry", "route", "target"]
            .iter()
            .any(|k| built[*k] != plan[*k])
        || built["roots"] != plan["source_read"]["roots"]
        || built["dependencies"] != plan["source_read"]["dependencies"]
        || built["dependency_lock"] != plan["source_read"]["dependency_lock"]
    {
        return Err(
            "build does not match the planned project, application, entry, roots and target".into(),
        );
    }
    let source_hash = record["source_sha256"]
        .as_str()
        .ok_or("missing project source SHA-256")?;
    let executable_hash = record["executable_sha256"].as_str().ok_or(
        "missing executable SHA-256; rebuild the project application to verify this candidate",
    )?;
    let original = build.join(executable);
    crate::native_build::link::validate(&original, target)?;
    let mut remaining = native_release::FILE_LIMIT;
    let bytes = native_release::read(&original, &mut remaining)?;
    if native_release::hash(&bytes) != executable_hash {
        return Err("candidate executable differs from the linked executable SHA-256".into());
    }

    let workers = runner::Workers::new(project, tests, grant, &digest, &targets)?;
    let mut observations = Vec::new();
    let mut sources = BTreeMap::new();
    for name in &native.required_tests {
        let case = &test_plan.tests[name];
        for &route in case.case.planned_routes() {
            let result = workers.run(name, route);
            if !result.passed() {
                return Err(format!(
                    "required case {name} on {}: {}",
                    route.name(),
                    json!(result)
                ));
            }
            if result.dependency_lock_sha256.as_deref() != record["dependency_lock_sha256"].as_str()
            {
                return Err(format!(
                    "dependency lock differs from native build during {name}"
                ));
            }
            let stamp = result
                .source_sha256
                .as_deref()
                .ok_or("missing tested source SHA-256")?;
            if case.case.target == native.application && stamp != source_hash {
                return Err(format!(
                    "candidate was built from different sources than {name}"
                ));
            }
            if sources
                .insert(&case.case.target, stamp.to_owned())
                .is_some_and(|prior| prior != stamp)
            {
                return Err(format!(
                    "target sources changed during verification: {}",
                    case.case.target
                ));
            }
            let mut observation = json!({"case":name,"target":case.case.target,"entry":case.entry,"route":route,"result":result});
            case.record_fixture(&mut observation);
            observations.push(observation);
        }
    }
    let current = targets.load_application(project, grant, &native.application)?;
    if current.dependency_lock_sha256.as_deref() != record["dependency_lock_sha256"].as_str() {
        return Err("dependency lock changed before native execution".into());
    }
    if super::super::source_sha256(&current) != source_hash {
        return Err("candidate sources changed before native execution".into());
    }
    if plan["schema"] == "cerune-project-release-plan-v2"
        && runner::settings(project, tests)?.2 != digest
    {
        return Err("test inputs changed before native execution".into());
    }
    let case = &test_plan.tests[&native.candidate_test].case;
    let outcome = execute::candidate(&bytes, executable, target, &manifest, case)?;
    let schema = if plan["schema"] == "cerune-project-release-plan-v2" {
        "cerune-project-release-verification-v2"
    } else {
        "cerune-project-release-verification-v1"
    };
    let mut result = json!({"schema":schema,"plan":plan,"test_plan_sha256":digest,
        "required_runs":observations, "candidate":{"case":native.candidate_test,"application":native.application,
        "target":target.triple(),"executable":executable,"sha256":executable_hash,"source_sha256":source_hash,
        "build_manifest_sha256":native_release::hash(&manifest_bytes),"args":case.args,"stdin":case.stdin,"observed":outcome}});
    test_plan.tests[&native.candidate_test].record_fixture(&mut result["candidate"]);
    if let Some(hash) = current.dependency_lock_sha256 {
        result["candidate"]["dependency_lock_sha256"] = hash.into();
    }
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(&mut file, &result).map_err(|e| e.to_string())?;
    file.write_all(b"\n")
        .and_then(|()| file.flush())
        .map_err(|e| e.to_string())?;
    file.persist_noclobber(receipt)
        .map_err(|e| format!("could not save new receipt: {e}"))?;
    Ok(result)
}
