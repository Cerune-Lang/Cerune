//! Execute registered cases sequentially with a wall-clock deadline for each worker.
use super::{
    TargetList, read_targets,
    testing::{PlannedCase, Route, TestPlan, plan_for},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

mod execute;

pub(super) const CASE_TIME: Duration = Duration::from_secs(10);
pub(super) const SUITE_TIME: Duration = Duration::from_secs(120);

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "UPPERCASE")]
enum Status {
    Pass,
    Fail,
    Error,
    Timeout,
    Cancelled,
}

impl Status {
    fn label(&self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::Error => "ERROR",
            Self::Timeout => "TIMEOUT",
            Self::Cancelled => "CANCELLED",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct StopOrigin {
    node_id: usize,
    source_id: usize,
    byte_start: usize,
    byte_end: usize,
}

impl StopOrigin {
    fn new(node: cerune_lang::ir::NodeId, span: cerune_lang::source::Span) -> Self {
        Self {
            node_id: node.0,
            source_id: span.source_id().index(),
            byte_start: span.start(),
            byte_end: span.end(),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Outcome {
    status: Status,
    pub(super) source_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) dependency_lock_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) sqlite_rows_sha256: Option<String>,
    termination: Option<String>,
    stdout_bytes: Option<u64>,
    first_difference: Option<u64>,
    diagnostic: Option<String>,
    stop: Option<super::testing::Stop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stop_origin: Option<StopOrigin>,
}

impl Outcome {
    pub(super) fn passed(&self) -> bool {
        self.status == Status::Pass
    }

    fn incomplete(status: Status, reason: impl Into<String>) -> Self {
        Self {
            status,
            source_sha256: None,
            dependency_lock_sha256: None,
            sqlite_rows_sha256: None,
            termination: None,
            stdout_bytes: None,
            first_difference: None,
            diagnostic: Some(reason.into()),
            stop: None,
            stop_origin: None,
        }
    }
}

pub(super) fn settings(
    manifest: &Path,
    tests: &Path,
) -> Result<(TargetList, TestPlan, String), String> {
    let list = read_targets(manifest)?;
    let plan = plan_for(&list, manifest, tests)?;
    let bytes = serde_json::to_vec(&(&list, &plan)).map_err(|e| e.to_string())?;
    let digest = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((list, plan, digest))
}

// Passed by the supervisor to a single worker. A new target has no source pin
// until its first run. The lock is known when the supervisor checks the read grant.
#[derive(Serialize, Deserialize)]
struct WorkerInputs<'a> {
    test_plan_sha256: &'a str,
    source_sha256: Option<&'a str>,
    dependency_lock_sha256: Option<&'a str>,
}

pub fn worker(
    manifest: &Path,
    tests: &Path,
    grant: &Path,
    name: &str,
    route_name: &str,
    inputs: &str,
) -> Result<(), String> {
    let run = || {
        let expected: WorkerInputs<'_> =
            serde_json::from_str(inputs).map_err(|_| "invalid test worker inputs")?;
        let (list, plan, current) = settings(manifest, tests)?;
        if current != expected.test_plan_sha256 {
            return Err("test plan changed before case execution".into());
        }
        let planned = plan.tests.get(name).ok_or("unknown test case")?;
        let route = planned
            .case
            .planned_routes()
            .iter()
            .find(|r| r.name() == route_name)
            .ok_or("route is not in this case's test plan")?;
        let source = list.load_target(manifest, grant, &planned.case.target)?;
        let stamp = super::source_sha256(&source);
        // Use the checked compilation directly. Even the test peer and database
        // must wait until the inputs match.
        if source.dependency_lock_sha256.as_deref() != expected.dependency_lock_sha256 {
            return Err("dependency lock changed before case execution".into());
        }
        if let Some(pin) = expected.source_sha256
            && pin != stamp
        {
            return Err(format!(
                "different sources for target {} before case execution: expected {pin}, loaded {stamp}",
                planned.case.target
            ));
        }
        let mut outcome = execute::run(&source, &planned.case, *route)
            .unwrap_or_else(|reason| Outcome::incomplete(Status::Error, reason));
        outcome.source_sha256 = Some(stamp);
        outcome.dependency_lock_sha256 = source.dependency_lock_sha256;
        Ok(outcome)
    };
    let outcome = run().unwrap_or_else(|e: String| Outcome::incomplete(Status::Error, e));
    println!(
        "{}",
        serde_json::to_string(&outcome).map_err(|e| e.to_string())?
    );
    Ok(())
}

fn supervise(command: &mut Command, deadline: Instant) -> std::io::Result<Outcome> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let pipe = child.stdout.take().expect("piped stdout");
    // Only the worker report uses this pipe. Program output goes to the byte comparator.
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.take(131073).read_to_end(&mut bytes)?;
        std::io::Result::Ok(bytes)
    });
    let waited = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(Some(status)),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            other => {
                let _ = child.kill();
                child.wait()?;
                break other;
            }
        }
    };
    let reply = reader
        .join()
        .map_err(|_| std::io::Error::other("could not read worker report"))??;
    Ok(match waited? {
        None => Outcome::incomplete(Status::Timeout, "worker deadline reached"),
        Some(s) if !s.success() => {
            Outcome::incomplete(Status::Error, format!("test worker exited with {s}"))
        }
        Some(_) if reply.len() > 131072 => {
            Outcome::incomplete(Status::Error, "worker report too large")
        }
        Some(_) => serde_json::from_slice(&reply).map_err(std::io::Error::other)?,
    })
}

pub(super) fn print_outcome(
    name: &str,
    planned: &PlannedCase,
    route: Route,
    outcome: &Outcome,
    expanded: bool,
) -> Result<(), String> {
    if expanded {
        println!(
            "{}\t{name}\t{}\t{}",
            outcome.status.label(),
            planned.entry,
            route.name()
        );
    } else {
        println!("{}\t{name}\t{}", outcome.status.label(), planned.entry);
    }
    if outcome.status == Status::Fail
        && let Some(expected) = &planned.case.expect.stop
    {
        println!(
            "  expected stop: {}",
            serde_json::to_string(expected).map_err(|e| e.to_string())?
        );
        if let Some(actual) = &outcome.stop {
            println!(
                "  observed stop: {}",
                serde_json::to_string(actual).map_err(|e| e.to_string())?
            );
        } else if outcome.termination.as_deref() == Some("normal") {
            println!("  observed normal termination");
        }
    }
    if outcome.status == Status::Pass
        && let Some(stop) = &outcome.stop
    {
        println!(
            "  matched {} at {}:{}:{}",
            stop.code, stop.source, stop.line, stop.column
        );
    } else if let Some(reason) = &outcome.diagnostic {
        println!("  {reason}");
    }
    if let Some(offset) = outcome.first_difference {
        println!("  stdout differs at byte {offset}");
    }

    Ok(())
}

#[derive(Default, Serialize)]
pub struct Selection<'a> {
    case: Option<&'a str>,
    route: Option<&'a str>,
}

impl<'a> Selection<'a> {
    pub fn parse(args: &'a [String]) -> Result<Self, String> {
        let mut selection = Self::default();
        let mut args = args.iter();
        while let Some(option) = args.next() {
            let field = match option.as_str() {
                "--case" => &mut selection.case,
                "--route" => &mut selection.route,
                _ => return Err(format!("unknown project test option {option}")),
            };
            let value = args
                .next()
                .filter(|s| !s.is_empty() && !s.starts_with('-'))
                .ok_or_else(|| format!("{option} needs a value"))?;
            if field.replace(value.as_str()).is_some() {
                return Err(format!("duplicate {option}"));
            }
        }
        Ok(selection)
    }
}

pub(super) struct Workers<'a> {
    manifest: &'a Path,
    tests: &'a Path,
    grant: &'a Path,
    digest: &'a str,
    exe: std::path::PathBuf,
    until: Instant,
    compared: ComparedRuns,
}
impl<'a> Workers<'a> {
    pub(super) fn new(
        manifest: &'a Path,
        tests: &'a Path,
        grant: &'a Path,
        digest: &'a str,
        list: &TargetList,
    ) -> Result<Self, String> {
        let lock = list.checked_dependency_lock(manifest, grant)?;
        Ok(Self {
            compared: ComparedRuns {
                dependency_lock: lock,
                ..ComparedRuns::default()
            },
            manifest,
            tests,
            grant,
            digest,
            exe: std::env::current_exe().map_err(|e| e.to_string())?,
            until: Instant::now() + SUITE_TIME,
        })
    }
    pub(super) fn pin_build(
        &mut self,
        application: &str,
        source: &str,
        lock: Option<&str>,
    ) -> Result<(), String> {
        if self.compared.dependency_lock.as_deref() != lock {
            return Err("dependency lock differs from native build before required tests".into());
        }
        self.compared
            .sources
            .insert(application.to_owned(), source.to_owned());
        Ok(())
    }

    pub(super) fn run(&mut self, name: &str, route: Route, case: &super::testing::Case) -> Outcome {
        let mut outcome = self.run_worker(name, route, case);
        self.compared.check(&case.target, name, &mut outcome);
        outcome
    }

    fn run_worker(&self, name: &str, route: Route, case: &super::testing::Case) -> Outcome {
        let start = Instant::now();
        if start >= self.until {
            Outcome::incomplete(
                Status::Cancelled,
                "suite deadline reached before route start",
            )
        } else {
            let mut cmd = Command::new(&self.exe);
            // The supervisor owns the temporary database even if the worker times out.
            let scratch;
            if case.sqlite.as_ref().is_some_and(|f| f.has_tables()) {
                scratch = match super::sqlite_fixture::scratch_directory() {
                    Ok(dir) => dir,
                    Err(e) => return Outcome::incomplete(Status::Error, e.to_string()),
                };
                for key in ["TMPDIR", "TMP", "TEMP"] {
                    cmd.env(key, scratch.path());
                }
            }
            cmd.args(["project", "test", "--case-worker", "--manifest"])
                .arg(self.manifest)
                .arg("--tests")
                .arg(self.tests)
                .arg("--allow-read")
                .arg(self.grant)
                .arg(name)
                .arg(route.name())
                .arg(
                    serde_json::to_string(&WorkerInputs {
                        test_plan_sha256: self.digest,
                        source_sha256: self.compared.sources.get(&case.target).map(String::as_str),
                        dependency_lock_sha256: self.compared.dependency_lock.as_deref(),
                    })
                    .expect("worker inputs contain only SHA-256 strings"),
                );
            supervise(&mut cmd, self.until.min(start + CASE_TIME))
                .unwrap_or_else(|e| Outcome::incomplete(Status::Error, e.to_string()))
        }
    }
}

#[derive(Default)]
struct ComparedRuns {
    stop_origins: BTreeMap<String, StopOrigin>,
    sources: BTreeMap<String, String>,
    dependency_lock: Option<String>,
}

impl ComparedRuns {
    fn check(&mut self, target: &str, case: &str, outcome: &mut Outcome) {
        let Some(stamp) = &outcome.source_sha256 else {
            return;
        };
        let source = self
            .sources
            .entry(target.to_owned())
            .or_insert_with(|| stamp.clone());
        let reason = if self.dependency_lock != outcome.dependency_lock_sha256 {
            Some("dependency lock changed between runs")
        } else if source != stamp {
            Some("target sources changed between runs")
        } else {
            None
        };
        if let Some(reason) = reason {
            outcome.status = Status::Error;
            outcome.diagnostic = Some(reason.into());
        } else if outcome.passed()
            && let Some(origin) = outcome.stop_origin
        {
            let first = self.stop_origins.entry(case.to_owned()).or_insert(origin);
            if *first != origin {
                outcome.status = Status::Fail;
                let record = outcome.diagnostic.take().unwrap_or_default();
                outcome.diagnostic = Some(format!(
                    "{record}\nstop origin differs between routes: first {first:?}, observed {origin:?}"
                ));
            }
        }
    }
}

pub fn suite(
    manifest: &Path,
    tests: &Path,
    grant: &Path,
    selection: Selection,
    json: bool,
) -> Result<(), String> {
    let (list, plan, digest) = settings(manifest, tests)?;
    if plan.tests.is_empty() {
        return Err("no registered test cases".into());
    }
    let mut workers = Workers::new(manifest, tests, grant, &digest, &list)?;
    let mut results = BTreeMap::new();
    let mut passed = true;
    let filtered = selection.case.is_some() || selection.route.is_some();
    let expanded = filtered || plan.tests.values().any(|p| p.case.routes.is_some());
    let registered_runs: usize = plan
        .tests
        .values()
        .map(|p| p.case.planned_routes().len())
        .sum();
    let mut selected_runs = 0;
    if filtered && !json {
        println!("Selected project tests");
    }
    for (name, planned) in &plan.tests {
        if selection.case.is_some_and(|wanted| wanted != name) {
            continue;
        }
        let mut case_passed = true;
        let mut runs = Vec::new();
        let mut report = serde_json::json!({"target":planned.case.target,"entry":planned.entry,
            "expected_stdout_bytes":planned.case.expect.stdout.len(),"expected_stop":planned.case.expect.stop});
        planned.record_fixture(&mut report);
        for &route in planned.case.planned_routes() {
            if selection.route.is_some_and(|wanted| wanted != route.name()) {
                continue;
            }
            selected_runs += 1;
            let outcome = workers.run(name, route, &planned.case);
            case_passed &= outcome.status == Status::Pass;
            if !json {
                print_outcome(name, planned, route, &outcome, expanded)?;
            }
            if expanded {
                runs.push(serde_json::json!({"route":route,"result":outcome}));
            } else {
                report["route"] = serde_json::json!(route);
                report["result"] = serde_json::json!(outcome);
            }
        }
        if expanded && runs.is_empty() {
            continue;
        }
        if expanded {
            report["runs"] = runs.into();
            report["passed"] = case_passed.into();
        }
        passed &= case_passed;
        results.insert(name, report);
    }
    if selected_runs == 0 {
        return Err("no registered case and route match the selection".into());
    }
    if json {
        let mut report = serde_json::json!({
            "schema": if expanded { "cerune-project-test-result-v2" } else { "cerune-project-test-result-v1" },
            "project": plan.project, "plan_sha256": digest, "tests": results
        });
        if filtered {
            report["schema"] = "cerune-project-test-selection-v1".into();
            report["selection"] = serde_json::json!(selection);
            report["selected_runs"] = selected_runs.into();
            report["registered_runs"] = registered_runs.into();
        }
        println!("{report}");
    } else if filtered {
        println!("{selected_runs} of {registered_runs} registered runs selected");
    }
    if passed {
        Ok(())
    } else {
        Err("project tests did not all pass".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_must_identify_the_same_expression_within_each_case() {
        let mut runs = ComparedRuns::default();
        let first = StopOrigin {
            node_id: 3,
            source_id: 1,
            byte_start: 20,
            byte_end: 25,
        };
        let mut observe = |case, origin| {
            let mut result = Outcome::incomplete(Status::Pass, "original runtime diagnostic");
            result.source_sha256 = Some("same source".into());
            result.stop_origin = Some(origin);
            runs.check("app", case, &mut result);
            result
        };
        assert!(observe("division", first).passed());
        for other in [
            StopOrigin {
                node_id: 4,
                ..first
            },
            StopOrigin {
                byte_end: 29,
                ..first
            },
        ] {
            let result = observe("division", other);
            assert_eq!(result.status, Status::Fail);
            let diagnostic = result.diagnostic.unwrap();
            assert!(diagnostic.contains("original runtime diagnostic"));
            assert!(diagnostic.contains("stop origin differs between routes"));
        }
        assert!(
            observe(
                "overflow",
                StopOrigin {
                    node_id: 6,
                    ..first
                }
            )
            .passed()
        );
        assert!(observe("division", first).passed());
    }

    #[test]
    fn compared_runs_require_the_same_lock_and_same_sources_per_target() {
        fn observed(source: &str, lock: Option<&str>) -> Outcome {
            Outcome {
                status: Status::Pass,
                source_sha256: Some(source.into()),
                dependency_lock_sha256: lock.map(str::to_owned),
                sqlite_rows_sha256: None,
                termination: Some("normal".into()),
                stdout_bytes: Some(0),
                first_difference: None,
                diagnostic: None,
                stop: None,
                stop_origin: None,
            }
        }
        for (first, second) in [(None, Some("a")), (Some("a"), None), (Some("a"), Some("b"))] {
            let mut inputs = ComparedRuns {
                dependency_lock: first.map(str::to_owned),
                ..ComparedRuns::default()
            };
            inputs.check("a", "case-a", &mut observed("code-a", first));
            let mut result = observed("code-b", second);
            inputs.check("b", "case-b", &mut result);
            assert_eq!(result.status, Status::Error);
            assert_eq!(
                result.diagnostic.as_deref(),
                Some("dependency lock changed between runs")
            );
        }
        let mut inputs = ComparedRuns::default();
        inputs.check("a", "case-a", &mut observed("code-a", None));
        let mut other = observed("code-b", None);
        inputs.check("b", "case-b", &mut other);
        assert!(other.passed());
        inputs.check("a", "case-a", &mut other);
        assert_eq!(
            other.diagnostic.as_deref(),
            Some("target sources changed between runs")
        );
    }
}
