//! Resolve a Native distribution plan using only the three named manifests.
#[cfg(any(unix, windows))]
pub mod package;
#[cfg(any(unix, windows))]
pub mod verify;

use super::{manifest_directory, read_manifest, read_targets, testing};
use cerune_lang::codegen::x86_64::Target;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    native: Native,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Native {
    application: String,
    profile: Option<String>,
    required_tests: Vec<String>,
    candidate_test: String,
}

const HEAP_KEYS: [&str; 2] = ["array_heap_limit", "string_heap_limit"];

fn fixture_version(cases: &[Value]) -> u8 {
    if cases
        .iter()
        .any(|case| HEAP_KEYS.iter().any(|key| case.get(*key).is_some()))
    {
        6
    } else if cases
        .iter()
        .any(|case| case.get("clock_samples_ns").is_some())
    {
        5
    } else if cases
        .iter()
        .any(|case| case["sqlite"]["initial"] == "tables")
    {
        4
    } else if cases.iter().any(|case| case.get("tcp").is_some()) {
        3
    } else if cases.iter().any(|case| case.get("sqlite").is_some()) {
        2
    } else {
        1
    }
}

pub fn plan(project: &Path, tests: &Path, release: &Path, target: Target) -> Result<Value, String> {
    let targets = read_targets(project)?;
    let test_plan = testing::plan_for(&targets, project, tests)?;
    resolve(project, tests, release, target, &targets, &test_plan).map(|(_, plan)| plan)
}

fn resolve(
    project: &Path,
    tests: &Path,
    release: &Path,
    target: Target,
    targets: &super::TargetList,
    test_plan: &testing::TestPlan,
) -> Result<(Native, Value), String> {
    let manifest: Manifest = read_manifest(release, "release")?;
    if manifest.schema != 1 {
        return Err("unsupported release schema (expected 1)".into());
    }
    let native = manifest.native;
    let app = targets.application(&native.application)?;
    if !native.required_tests.contains(&native.candidate_test) {
        return Err("candidate-test must name one of the required-tests".into());
    }
    let candidate = test_plan
        .tests
        .get(&native.candidate_test)
        .ok_or_else(|| format!("unknown candidate test: {}", native.candidate_test))?;
    if candidate.case.target != native.application {
        return Err("candidate-test must run the selected application".into());
    }
    if !matches!(
        candidate.case.expect.termination,
        testing::Termination::Normal
    ) {
        return Err("candidate-test requires normal termination".into());
    }
    let mut candidate_run = json!({
        "case": native.candidate_test, "args": candidate.case.args, "stdin": candidate.case.stdin,
        "expect": { "termination": "normal", "exit_code": 0, "stdout": candidate.case.expect.stdout, "stderr": "" }
    });
    candidate.record_fixture(&mut candidate_run);
    let mut required = Vec::new();
    let mut seen = BTreeSet::new();
    for name in &native.required_tests {
        if !seen.insert(name) {
            return Err(format!("duplicate required test: {name}"));
        }
        let planned = test_plan
            .tests
            .get(name)
            .ok_or_else(|| format!("unknown required test: {name}"))?;
        let mut item = json!({
            "case": name, "target": planned.case.target, "entry": planned.entry,
            "routes": planned.case.planned_routes(), "args": planned.case.args,
            "stdin": planned.case.stdin, "expect": planned.case.expect,
        });
        planned.record_fixture(&mut item);
        required.push(item);
    }
    let version = fixture_version(&required);
    let mut plan = json!({
        "schema": format!("cerune-project-release-plan-v{version}"), "route": "native", "target": target.triple(),
        "project": targets.project.name, "application": native.application, "entry": app.entry,
        "manifests": { "project": project, "tests": tests, "release": release },
        "source_read": { "directory": manifest_directory(project), "roots": targets.roots },
        "required_tests": required, "candidate": candidate_run
    });
    if let Some(name) = &native.profile {
        plan["profile"] = targets.native_profile(name)?.record(name);
    }
    targets.record_dependencies(&mut plan["source_read"]);
    Ok((native, plan))
}

#[cfg(any(unix, windows))]
fn check_build_settings(plan: &Value, manifest: &Value) -> Result<(), String> {
    // The candidate and its extracted copy use the limits compiled into the executable.
    for key in HEAP_KEYS {
        if let Some(expected) = plan["candidate"].get(key)
            && manifest.get(key) != Some(expected)
        {
            return Err(format!(
                "native build {key} differs from the candidate test"
            ));
        }
    }
    let built = &manifest["project"]["plan"];
    if built["profile"] != plan["profile"] {
        return Err("build profile differs from the release plan".into());
    }
    if let Some(profile) = plan.get("profile") {
        let transforms = &profile["transformations"];
        if profile["backend"] != "native"
            || !profile["name"].as_str().is_some_and(super::identifier)
            || !(transforms == &json!([]) || transforms == &json!(["ssa"]))
            || built["ssa"] != (transforms == &json!(["ssa"]))
            || manifest["ssa"] != built["ssa"]
        {
            return Err("native build transformations differ from the release profile".into());
        }
    }
    Ok(())
}
