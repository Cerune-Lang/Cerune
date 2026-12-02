//! Execute registered cases sequentially with a wall-clock deadline for each worker.
use super::{
    TargetList, authorized_files, read_targets,
    testing::{TestPlan, plan_for},
};
use cerune_lang::modules::ProjectChecker;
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

const CASE_TIME: Duration = Duration::from_secs(10);
const SUITE_TIME: Duration = Duration::from_secs(120);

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

#[derive(Serialize, Deserialize)]
struct Outcome {
    status: Status,
    source_sha256: Option<String>,
    termination: Option<String>,
    stdout_bytes: Option<u64>,
    first_difference: Option<u64>,
    diagnostic: Option<String>,
    stop: Option<super::testing::Stop>,
}

impl Outcome {
    fn incomplete(status: Status, reason: impl Into<String>) -> Self {
        Self {
            status,
            source_sha256: None,
            termination: None,
            stdout_bytes: None,
            first_difference: None,
            diagnostic: Some(reason.into()),
            stop: None,
        }
    }
}

fn settings(manifest: &Path, tests: &Path) -> Result<(TargetList, TestPlan, String), String> {
    let list = read_targets(manifest)?;
    let plan = plan_for(&list, tests)?;
    let bytes = serde_json::to_vec(&(&list, &plan)).map_err(|e| e.to_string())?;
    let digest = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((list, plan, digest))
}

pub fn worker(
    manifest: &Path,
    tests: &Path,
    grant: &Path,
    name: &str,
    digest: &str,
) -> Result<(), String> {
    let run = || {
        let (list, plan, current) = settings(manifest, tests)?;
        if current != digest {
            return Err("test plan changed before case execution".into());
        }
        let planned = plan.tests.get(name).ok_or("unknown test case")?;
        let files = authorized_files(manifest, grant, &list)?;
        let source = ProjectChecker::new(&files).load_checked(Path::new(&planned.entry))?;
        let mut hasher = Sha256::new();
        for file in source.sources.files() {
            for field in [file.name(), file.text()] {
                hasher.update((field.len() as u64).to_le_bytes());
                hasher.update(field.as_bytes());
            }
        }
        let mut outcome = execute::run(&source, &planned.case)?;
        outcome.source_sha256 = Some(
            hasher
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        );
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

pub fn suite(manifest: &Path, tests: &Path, grant: &Path, json: bool) -> Result<(), String> {
    let (list, plan, digest) = settings(manifest, tests)?;
    if plan.tests.is_empty() {
        return Err("no registered test cases".into());
    }
    authorized_files(manifest, grant, &list)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let until = Instant::now() + SUITE_TIME;
    let mut results = BTreeMap::new();
    let mut passed = true;
    let mut sources = BTreeMap::new();
    for (name, planned) in &plan.tests {
        let start = Instant::now();
        let mut outcome = if start >= until {
            Outcome::incomplete(
                Status::Cancelled,
                "suite deadline reached before case start",
            )
        } else {
            let mut cmd = Command::new(&exe);
            cmd.args(["project", "test", "--case-worker", "--manifest"])
                .arg(manifest)
                .arg("--tests")
                .arg(tests)
                .arg("--allow-read")
                .arg(grant)
                .arg(name)
                .arg(&digest);
            supervise(&mut cmd, until.min(start + CASE_TIME))
                .unwrap_or_else(|e| Outcome::incomplete(Status::Error, e.to_string()))
        };
        if let Some(stamp) = &outcome.source_sha256
            && sources
                .entry(&planned.case.target)
                .or_insert_with(|| stamp.clone())
                != stamp
        {
            outcome.status = Status::Error;
            outcome.diagnostic = Some("target sources changed between cases".into());
        }
        passed &= outcome.status == Status::Pass;
        if !json {
            println!("{}\t{name}\t{}", outcome.status.label(), planned.entry);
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
        }
        results.insert(
            name,
            serde_json::json!({
                "route":planned.case.route,"target":planned.case.target,"entry":planned.entry,
                "expected_stdout_bytes":planned.case.expect.stdout.len(),"expected_stop":planned.case.expect.stop,"result":outcome
            }),
        );
    }
    if json {
        println!(
            "{}",
            serde_json::json!({"schema":"cerune-project-test-result-v1","project":plan.project,
            "plan_sha256":digest,"tests":results})
        );
    }
    if passed {
        Ok(())
    } else {
        Err("project tests did not all pass".into())
    }
}
