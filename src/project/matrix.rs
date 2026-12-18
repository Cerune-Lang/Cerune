//! Run an ordered list of registered (test case, route) pairs using isolated test workers.
use super::{read_manifest, runner, testing::Route};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{collections::BTreeSet, path::Path};

const MAX_JOBS: usize = 128;
const USAGE: &str = "usage: cerune project matrix <plan|run> --manifest <path> --tests <path> --matrix <path> [--allow-read <project-directory> [--plan-sha256 <digest>]] [--json]";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Matrix {
    schema: u32,
    jobs: Vec<Job>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Job {
    case: String,
    route: Route,
}

#[derive(Serialize)]
struct PlannedJob<'a> {
    case: &'a str,
    route: Route,
    target: &'a str,
    entry: &'a str,
    args: &'a [String],
    stdin: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    clock_samples_ns: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    array_heap_limit: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    string_heap_limit: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sqlite: Option<&'a super::testing::SqliteFixture>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tcp: Option<&'a super::tcp_fixture::TcpFixture>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permissions_sha256: Option<&'a str>,
    expect: &'a super::testing::Expectation,
}

#[derive(Serialize)]
struct Omitted<'a> {
    case: &'a str,
    route: Route,
    reason: &'static str,
}

pub fn command(args: &[String], as_json: bool) -> Result<(), String> {
    let [
        action,
        manifest_flag,
        manifest,
        tests_flag,
        tests,
        matrix_flag,
        matrix,
        rest @ ..,
    ] = args
    else {
        return Err(USAGE.into());
    };
    if manifest_flag != "--manifest" || tests_flag != "--tests" || matrix_flag != "--matrix" {
        return Err(USAGE.into());
    }
    let (grant, pin) = match (action.as_str(), rest) {
        ("plan", []) => (None, None),
        ("run", [flag, dir, options @ ..]) if flag == "--allow-read" && !dir.is_empty() => {
            let pin = match options {
                [] => None,
                [flag, digest] if flag == "--plan-sha256" => Some(digest.as_str()),
                _ => return Err(USAGE.into()),
            };
            (Some(Path::new(dir)), pin)
        }
        _ => return Err(USAGE.into()),
    };
    let manifest = Path::new(manifest);
    let tests = Path::new(tests);
    let (targets, cases, digest) = runner::settings(manifest, tests)?;
    let matrix: Matrix = read_manifest(Path::new(matrix), "test matrix")?;
    let (jobs, omitted) = resolve(&matrix, &cases)?;
    let plan = json!({"schema":"cerune-project-test-matrix-plan-v1","project":cases.project,
        "test_plan_sha256":digest,"jobs":jobs,"omitted":omitted,"parallel_jobs":1,"max_jobs":MAX_JOBS,
        "job_timeout_seconds":runner::CASE_TIME.as_secs(),"suite_timeout_seconds":runner::SUITE_TIME.as_secs()});
    let plan_sha256 =
        crate::native_release::hash(&serde_json::to_vec(&plan).map_err(|e| e.to_string())?);
    if pin.is_some_and(|expected| expected != plan_sha256) {
        return Err("test matrix plan differs from --plan-sha256".into());
    }
    let Some(grant) = grant else {
        if as_json {
            println!("{}", json!({"plan_sha256":plan_sha256,"plan":plan}));
        } else {
            for job in jobs {
                println!("{}\t{}\t{}", job.case, job.route.name(), job.entry);
            }
            for job in omitted {
                println!(
                    "omitted\t{}\t{}\t{}",
                    job.case,
                    job.route.name(),
                    job.reason
                );
            }
            println!("plan-sha256\t{plan_sha256}");
        }
        return Ok(());
    };
    let mut workers = runner::Workers::new(manifest, tests, grant, &digest, &targets)?;
    let mut passed = true;
    let mut results = Vec::new();
    for job in &matrix.jobs {
        let test = &cases.tests[&job.case];
        let result = workers.run(&job.case, job.route, &test.case);
        passed &= result.passed();
        if !as_json {
            runner::print_outcome(&job.case, test, job.route, &result, true)?;
        }
        results.push(json!({"case":job.case,"route":job.route,"result":result}));
    }
    if as_json {
        println!(
            "{}",
            json!({"schema":"cerune-project-test-matrix-result-v1","plan_sha256":plan_sha256,
            "plan":plan,"passed":passed,"jobs":results})
        );
    }
    if passed {
        Ok(())
    } else {
        Err("project matrix jobs did not all pass".into())
    }
}

fn resolve<'a>(
    matrix: &'a Matrix,
    cases: &'a super::testing::TestPlan,
) -> Result<(Vec<PlannedJob<'a>>, Vec<Omitted<'a>>), String> {
    if matrix.schema != 1 {
        return Err("unsupported test matrix schema (expected 1)".into());
    }
    if matrix.jobs.is_empty() || matrix.jobs.len() > MAX_JOBS {
        return Err(format!("test matrix requires 1 through {MAX_JOBS} jobs"));
    }
    let mut selected = BTreeSet::new();
    let mut jobs = Vec::new();
    for job in &matrix.jobs {
        let test = cases
            .tests
            .get(&job.case)
            .ok_or_else(|| format!("unregistered matrix case {}", job.case))?;
        if !test.case.planned_routes().contains(&job.route) {
            return Err(format!(
                "route {} is not registered for case {}",
                job.route.name(),
                job.case
            ));
        }
        if !selected.insert((job.case.as_str(), job.route.name())) {
            return Err(format!(
                "duplicate matrix job {} on {}",
                job.case,
                job.route.name()
            ));
        }
        jobs.push(PlannedJob {
            case: &job.case,
            route: job.route,
            target: &test.case.target,
            entry: &test.entry,
            args: &test.case.args,
            stdin: &test.case.stdin,
            clock_samples_ns: test.case.clock_samples_ns.as_deref(),
            array_heap_limit: test.case.array_heap_limit,
            string_heap_limit: test.case.string_heap_limit,
            sqlite: test.case.sqlite.as_ref(),
            tcp: test.case.tcp.as_ref(),
            permissions_sha256: test.permissions_sha256.as_deref(),
            expect: &test.case.expect,
        });
    }
    let mut omitted = Vec::new();
    for (name, test) in &cases.tests {
        for route in test.case.planned_routes() {
            if !selected.contains(&(name.as_str(), route.name())) {
                omitted.push(Omitted {
                    case: name,
                    route: *route,
                    reason: "not-listed",
                });
            }
        }
    }
    Ok((jobs, omitted))
}
