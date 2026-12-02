use super::{identifier, read_manifest, read_targets};
use cerune_lang::runtime::arguments::{Arguments, Limits};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    tests: BTreeMap<String, Case>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub target: String,
    #[serde(default)]
    pub route: Route,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub stdin: String,
    pub expect: Expectation,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Route {
    #[default]
    Hir,
    Mir,
    Ssa,
    Vm,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Expectation {
    pub termination: Termination,
    pub stdout: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<Stop>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Termination {
    Normal,
    RuntimeStop,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    pub family: Family,
    pub code: String,
    pub source: String,
    pub line: std::num::NonZeroUsize,
    pub column: std::num::NonZeroUsize,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Family {
    #[serde(rename = "runtime-v1")]
    Runtime,
    #[serde(rename = "arguments-v1")]
    Arguments,
    #[serde(rename = "call-v1")]
    Call,
    #[serde(rename = "file-v1")]
    File,
    #[serde(rename = "io-v1")]
    Io,
}

impl Expectation {
    fn validate(&self) -> Result<(), &'static str> {
        match (&self.termination, &self.stop) {
            (Termination::Normal, None) => Ok(()),
            (Termination::Normal, Some(_)) => Err("normal termination cannot specify a stop"),
            (Termination::RuntimeStop, None) => {
                Err("runtime-stop requires a stop reason and source position")
            }
            (Termination::RuntimeStop, Some(stop)) => {
                let virtual_name = stop
                    .source
                    .strip_prefix("std:")
                    .is_some_and(|s| s.split("::").all(identifier));
                if !identifier(&stop.code)
                    || !(super::portable_relative(&stop.source) || virtual_name)
                {
                    return Err(
                        "expected a stop code and a project-relative or virtual source name",
                    );
                }
                Ok(())
            }
        }
    }
}

#[derive(Serialize)]
pub struct PlannedCase {
    pub entry: String,
    #[serde(flatten)]
    pub case: Case,
}

#[derive(Serialize)]
pub struct TestPlan {
    pub schema: &'static str,
    pub project: String,
    pub tests: BTreeMap<String, PlannedCase>,
}

pub fn plan(project_file: &Path, tests_file: &Path) -> Result<TestPlan, String> {
    let project = read_targets(project_file)?;
    plan_for(&project, tests_file)
}

pub(super) fn plan_for(project: &super::TargetList, tests_file: &Path) -> Result<TestPlan, String> {
    let manifest: Manifest = read_manifest(tests_file, "test")?;
    if manifest.schema != 1 {
        return Err("unsupported test schema (expected 1)".into());
    }
    let mut tests = BTreeMap::new();
    for (name, case) in manifest.tests {
        if !identifier(&name) {
            return Err("invalid test name".into());
        }
        let target = project
            .targets
            .get(&case.target)
            .ok_or_else(|| format!("test {name} refers to an undeclared target"))?;
        if !matches!(target.kind.as_str(), "application" | "test") {
            return Err(format!("test {name} requires a test or application target"));
        }
        case.expect
            .validate()
            .map_err(|e| format!("test {name}: {e}"))?;
        let args: Vec<_> = case.args.iter().map(String::as_bytes).collect();
        Arguments::capture(&args, Limits::default()).map_err(|e| format!("test {name}: {e}"))?;
        tests.insert(
            name,
            PlannedCase {
                entry: target.entry.clone(),
                case,
            },
        );
    }
    Ok(TestPlan {
        schema: "cerune-project-test-plan-v1",
        project: project.project.name.clone(),
        tests,
    })
}
