use super::{identifier, read_manifest, read_targets};
use crate::ssa_cli::SsaMode;
use cerune_lang::mir::ssa::Pass;
use cerune_lang::runtime::arguments::{Arguments, Limits};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

mod expected_files;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    tests: BTreeMap<String, Case<ManifestExpectation>>,
}

// The manifest accepts three ways to specify the same UTF-8 output.
// Plans, workers and verification receipts all use Expectation.stdout.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestExpectation {
    termination: Termination,
    stdout: Option<String>,
    stdout_lines: Option<Vec<String>>,
    stdout_file: Option<String>,
    stop: Option<Stop>,
}

impl ManifestExpectation {
    fn resolve(
        self,
        outputs: &mut expected_files::Outputs,
        tests_file: &Path,
    ) -> Result<Expectation, String> {
        let stdout = match (self.stdout, self.stdout_lines, self.stdout_file) {
            (Some(text), None, None) => text,
            (None, Some(lines), None) => {
                let mut text = String::new();
                for (index, line) in lines.into_iter().enumerate() {
                    if line.contains(['\r', '\n']) {
                        return Err(format!(
                            "expect.stdout_lines[{index}] contains CR or LF, use expect.stdout for embedded line breaks"
                        ));
                    }
                    text.push_str(&line);
                    text.push('\n');
                }
                text
            }
            (None, None, Some(path)) => outputs.read(tests_file, &path)?,
            _ => return Err(
                "specify exactly one of expect.stdout, expect.stdout_lines or expect.stdout_file"
                    .into(),
            ),
        };
        Ok(Expectation {
            termination: self.termination,
            stdout,
            stop: self.stop,
        })
    }
}

pub use super::sqlite_fixture::SqliteFixture;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Case<E = Expectation> {
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route: Option<Route>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routes: Option<Vec<Route>>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub stdin: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock_samples_ns: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub array_heap_limit: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub string_heap_limit: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sqlite: Option<SqliteFixture>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tcp: Option<super::tcp_fixture::TcpFixture>,
    pub expect: E,
}

impl Case<ManifestExpectation> {
    fn resolve(
        self,
        outputs: &mut expected_files::Outputs,
        tests_file: &Path,
    ) -> Result<Case, String> {
        Ok(Case {
            target: self.target,
            route: self.route,
            routes: self.routes,
            args: self.args,
            stdin: self.stdin,
            clock_samples_ns: self.clock_samples_ns,
            array_heap_limit: self.array_heap_limit,
            string_heap_limit: self.string_heap_limit,
            sqlite: self.sqlite,
            tcp: self.tcp,
            expect: self.expect.resolve(outputs, tests_file)?,
        })
    }
}

// A test may exercise a smaller allocation limit without raising the worker's defaults.
pub(super) fn validate_heap_limits(array: Option<u64>, string: Option<u64>) -> Result<(), String> {
    use cerune_lang::ir::{DEFAULT_ARRAY_HEAP_LIMIT, DEFAULT_STRING_HEAP_LIMIT};
    for (key, requested, max) in [
        ("array_heap_limit", array, DEFAULT_ARRAY_HEAP_LIMIT),
        ("string_heap_limit", string, DEFAULT_STRING_HEAP_LIMIT),
    ] {
        if requested.is_some_and(|bytes| bytes > max) {
            return Err(format!("{key} expects 0 through {max} bytes"));
        }
    }
    Ok(())
}

impl<E> Case<E> {
    pub fn planned_routes(&self) -> &[Route] {
        self.routes.as_deref().unwrap_or(self.route.as_slice())
    }

    fn resolve_routes(&mut self, expanded: bool) -> Result<(), &'static str> {
        if let Some(routes) = &self.routes {
            if self.route.is_some() {
                return Err("choose either route or routes");
            }
            if routes.is_empty() {
                return Err("routes requires at least one route");
            }
            for (i, route) in routes.iter().enumerate() {
                if routes[..i].contains(route) {
                    return Err("duplicate route");
                }
            }
        } else {
            let route = self.route.unwrap_or_default();
            if expanded {
                self.routes = Some(vec![route]);
                self.route = None;
            } else {
                self.route = Some(route);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(try_from = "String", into = "&'static str")]
pub enum Route {
    #[default]
    Hir,
    Mir(SsaMode),
    Vm,
}

impl Route {
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "hir" => Ok(Self::Hir),
            "mir" => Ok(Self::Mir(SsaMode::Off)),
            "ssa" => Ok(Self::Mir(SsaMode::Plain)),
            "vm" => Ok(Self::Vm),
            _ => SsaMode::new(true, Some(name)).map(Self::Mir).map_err(|_| {
                format!(
                    "expected a project execution route: hir, mir, ssa, vm, or {}",
                    Pass::ALL.map(Pass::name).join(", ")
                )
            }),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Hir => "hir",
            Self::Mir(SsaMode::Off) => "mir",
            Self::Mir(SsaMode::Plain) => "ssa",
            Self::Mir(SsaMode::Optimize(pass)) => pass.name(),
            Self::Vm => "vm",
        }
    }
}

impl TryFrom<String> for Route {
    type Error = String;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<Route> for &'static str {
    fn from(value: Route) -> Self {
        value.name()
    }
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
    pub(super) fn validate(&self) -> Result<(), &'static str> {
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permissions_sha256: Option<String>,
    #[serde(flatten)]
    pub case: Case,
}

impl PlannedCase {
    pub(super) fn record_fixture(&self, record: &mut serde_json::Value) {
        if let Some(bytes) = self.case.array_heap_limit {
            record["array_heap_limit"] = bytes.into();
        }
        if let Some(bytes) = self.case.string_heap_limit {
            record["string_heap_limit"] = bytes.into();
        }
        if let Some(samples) = &self.case.clock_samples_ns {
            record["clock_samples_ns"] = samples.as_str().into();
        }
        if let Some(sqlite) = &self.case.sqlite {
            record["sqlite"] = serde_json::json!(sqlite);
        }
        if let Some(tcp) = &self.case.tcp {
            record["tcp"] = serde_json::json!(tcp);
        }
        if let Some(digest) = &self.permissions_sha256 {
            record["permissions_sha256"] = digest.as_str().into();
        }
    }
}

#[derive(Serialize)]
pub struct TestPlan {
    pub schema: &'static str,
    pub project: String,
    pub tests: BTreeMap<String, PlannedCase>,
}

pub fn plan(project_file: &Path, tests_file: &Path) -> Result<TestPlan, String> {
    let project = read_targets(project_file)?;
    plan_for(&project, project_file, tests_file)
}

pub(super) fn plan_for(
    project: &super::TargetList,
    project_file: &Path,
    tests_file: &Path,
) -> Result<TestPlan, String> {
    let manifest: Manifest = read_manifest(tests_file, "test")?;
    if manifest.schema != 1 {
        return Err("unsupported test schema (expected 1)".into());
    }
    let mut tests = BTreeMap::new();
    let mut outputs = expected_files::Outputs::default();
    let expanded = manifest.tests.values().any(|case| case.routes.is_some());
    for (name, mut case) in manifest.tests {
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
        if let Some(fixture) = &case.sqlite {
            fixture
                .validate()
                .map_err(|e| format!("test {name}: {e}"))?;
        }
        if let Some(tcp) = &case.tcp {
            tcp.validate()?;
        }
        let permissions_sha256 = if (case.sqlite.is_some() || case.tcp.is_some())
            && target.kind == "application"
        {
            let policy = project
                .run_permissions(project_file, &case.target)?
                .ok_or_else(|| {
                    format!("test {name}: application requires a fixture permission declaration")
                })?;
            if let Some(tcp) = &case.tcp
                && !policy.requests.tcp_targets.contains(&tcp.target)
            {
                return Err(format!(
                    "test {name}: TCP fixture target is not declared by the application"
                ));
            }
            if let Some(fixture) = &case.sqlite {
                let app = policy.requests.database.ok_or_else(|| {
                    format!("test {name}: application requests no database connection")
                })?;
                let rights = fixture.permissions;
                if (rights.read && !app.read)
                    || (rights.write && !app.write)
                    || (rights.ddl && !app.ddl)
                {
                    return Err(format!(
                        "test {name}: SQLite fixture exceeds the application's database permissions"
                    ));
                }
            }
            Some(policy.sha256)
        } else {
            None
        };
        validate_heap_limits(case.array_heap_limit, case.string_heap_limit)
            .map_err(|e| format!("test {name}: {e}"))?;
        if let Some(samples) = &case.clock_samples_ns {
            cerune_lang::runtime::clock::Clock::parse_replay(samples)
                .map_err(|e| format!("test {name}: clock_samples_ns: {e}"))?;
        }
        case.resolve_routes(expanded)
            .map_err(|e| format!("test {name}: {e}"))?;
        let case = case
            .resolve(&mut outputs, tests_file)
            .map_err(|e| format!("test {name}: {e}"))?;
        case.expect
            .validate()
            .map_err(|e| format!("test {name}: {e}"))?;
        let args: Vec<_> = case.args.iter().map(String::as_bytes).collect();
        Arguments::capture(&args, Limits::default()).map_err(|e| format!("test {name}: {e}"))?;
        tests.insert(
            name,
            PlannedCase {
                permissions_sha256,
                entry: target.entry.clone(),
                case,
            },
        );
    }
    Ok(TestPlan {
        schema: if expanded {
            "cerune-project-test-plan-v2"
        } else {
            "cerune-project-test-plan-v1"
        },
        project: project.project.name.clone(),
        tests,
    })
}
