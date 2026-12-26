use cerune_lang::codegen::x86_64::Target;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
pub(super) struct Candidate {
    pub case: String,
    pub application: String,
    pub executable: String,
    pub target: String,
    pub sha256: String,
    pub source_sha256: String,
    pub build_manifest_sha256: String,
    pub args: Vec<String>,
    pub stdin: String,
    pub clock_samples_ns: Option<String>,
    pub sqlite: Option<crate::project::testing::SqliteFixture>,
    pub tcp: Option<crate::project::tcp_fixture::TcpFixture>,
    pub observed: Observation,
}
#[derive(Deserialize)]
pub(super) struct Observation {
    pub stdout: String,
    sqlite_rows_sha256: Option<String>,
    stderr: String,
    exit_code: i32,
}
impl Candidate {
    pub fn target(&self) -> Result<Target, String> {
        Target::parse(&self.target).ok_or_else(|| "unsupported candidate target".into())
    }
}

fn same_heap_limits(a: &Value, b: &Value) -> bool {
    super::super::HEAP_KEYS
        .iter()
        .all(|key| a.get(*key) == b.get(*key))
}

pub(super) fn validate(receipt: &Value) -> Result<Candidate, String> {
    let plan = &receipt["plan"];
    let required = plan["required_tests"]
        .as_array()
        .ok_or("missing required cases")?;
    let version = super::super::fixture_version(required);
    let receipt_schema = format!("cerune-project-release-verification-v{version}");
    let plan_schema = format!("cerune-project-release-plan-v{version}");
    if receipt["schema"] != receipt_schema
        || plan["schema"] != plan_schema
        || plan["route"] != "native"
    {
        return Err("expected a native project verification receipt".into());
    }
    let lock_hash = &receipt["candidate"]["dependency_lock_sha256"];
    match receipt["plan"]["source_read"]["dependency_lock"].as_str() {
        Some("Cerune.lock") if lock_hash.as_str().is_some_and(is_digest) => (),
        None if lock_hash.is_null() => (),
        _ => return Err("invalid dependency lock in verification receipt".into()),
    }
    let c: Candidate = serde_json::from_value(receipt["candidate"].clone())
        .map_err(|e| format!("invalid recorded candidate: {e}"))?;
    if !receipt["test_plan_sha256"].as_str().is_some_and(is_digest) {
        return Err("missing test plan SHA-256".into());
    }
    if let Some(fixture) = &c.sqlite {
        fixture.validate()?;
    }
    if c.observed.sqlite_rows_sha256 != c.sqlite.as_ref().and_then(|f| f.expected_hash()) {
        return Err("candidate SQLite row verification differs from the test fixture".into());
    }
    let invocation = &plan["candidate"];
    if plan["target"] != c.target
        || plan["application"] != c.application
        || invocation["case"] != c.case
        || invocation["args"] != json!(c.args)
        || invocation["stdin"] != c.stdin
        || c.observed.exit_code != 0
        || !c.observed.stderr.is_empty()
        || !same_heap_limits(invocation, &receipt["candidate"])
        || invocation.get("clock_samples_ns") != receipt["candidate"].get("clock_samples_ns")
        || invocation["tcp"] != receipt["candidate"]["tcp"]
        || invocation["sqlite"] != receipt["candidate"]["sqlite"]
        || invocation["permissions_sha256"] != receipt["candidate"]["permissions_sha256"]
        || invocation["expect"]
            != json!({"termination":"normal","exit_code":0,"stderr":"","stdout":c.observed.stdout})
    {
        return Err("candidate run differs from the recorded plan".into());
    }

    let mut runs = receipt["required_runs"]
        .as_array()
        .ok_or("missing required run results")?
        .iter();
    let mut sources = BTreeMap::new();
    let mut cases = BTreeSet::new();
    for case in required {
        let name = case["case"].as_str().ok_or("missing required case name")?;
        let sqlite = case
            .get("sqlite")
            .cloned()
            .map(serde_json::from_value::<crate::project::testing::SqliteFixture>)
            .transpose()
            .map_err(|e| format!("invalid SQLite fixture for {name}: {e}"))?;
        if let Some(fixture) = &sqlite {
            fixture.validate()?;
        }
        let expected_rows = json!(sqlite.as_ref().and_then(|f| f.expected_hash()));
        let limit = |key: &str| {
            case.get(key)
                .map(|v| {
                    v.as_u64()
                        .ok_or_else(|| format!("invalid {key} for {name}"))
                })
                .transpose()
        };
        crate::project::testing::validate_heap_limits(
            limit("array_heap_limit")?,
            limit("string_heap_limit")?,
        )
        .map_err(|e| format!("test {name}: {e}"))?;
        if let Some(samples) = case.get("clock_samples_ns") {
            let values = samples
                .as_str()
                .ok_or("clock_samples_ns must be a string")?;
            cerune_lang::runtime::clock::Clock::parse_replay(values)
                .map_err(|e| format!("invalid clock_samples_ns for {name}: {e}"))?;
        }
        if let Some(value) = case.get("tcp") {
            serde_json::from_value::<crate::project::tcp_fixture::TcpFixture>(value.clone())
                .map_err(|e| format!("invalid TCP fixture for {name}: {e}"))?
                .validate()?;
        }
        if let Some(pin) = case.get("permissions_sha256")
            && ((case.get("sqlite").is_none() && case.get("tcp").is_none())
                || !pin.as_str().is_some_and(is_digest))
        {
            return Err(format!("invalid fixture permissions SHA-256 for {name}"));
        }
        if name == c.case
            && (c.sqlite.is_some() || c.tcp.is_some())
            && case.get("permissions_sha256").is_none()
        {
            return Err("missing candidate fixture permissions SHA-256".into());
        }
        if !cases.insert(name) {
            return Err("duplicate required case".into());
        }
        if name == c.case
            && (case["target"] != c.application
                || case["entry"] != plan["entry"]
                || !same_heap_limits(case, invocation)
                || case.get("clock_samples_ns") != invocation.get("clock_samples_ns")
                || case["tcp"] != invocation["tcp"]
                || case["sqlite"] != invocation["sqlite"]
                || case["permissions_sha256"] != invocation["permissions_sha256"]
                || case["stdin"] != c.stdin
                || case["args"] != json!(c.args)
                || case["expect"] != json!({"stdout":c.observed.stdout,"termination":"normal"}))
        {
            return Err("candidate inputs or expectation differ from the required case".into());
        }
        let expected = &case["expect"];
        let expectation: crate::project::testing::Expectation =
            serde_json::from_value(expected.clone())
                .map_err(|e| format!("invalid expectation for {name}: {e}"))?;
        expectation.validate()?;
        let bytes = expectation.stdout.len();
        let mut routes = BTreeSet::new();
        let mut first_origin = None;
        for route in case["routes"].as_array().ok_or("missing required routes")? {
            let route = route.as_str().ok_or("invalid route")?;
            if crate::project::testing::Route::parse(route).is_err() || !routes.insert(route) {
                return Err("invalid required route".into());
            }
            let run = runs.next().ok_or("incomplete verification receipt")?;
            let result = &run["result"];
            let target = case["target"]
                .as_str()
                .ok_or("missing required test target")?;
            let source = result["source_sha256"]
                .as_str()
                .filter(|s| is_digest(s))
                .ok_or("invalid required source SHA-256")?;
            if *sources.entry(target).or_insert(source) != source {
                return Err(format!(
                    "inconsistent source SHA-256 for {target} during {name} on {route}"
                ));
            }
            let origin: Option<crate::project::runner::StopOrigin> =
                serde_json::from_value(result["stop_origin"].clone())
                    .map_err(|e| format!("invalid stop origin for {name} on {route}: {e}"))?;
            let stopped = expected["termination"] == "runtime-stop";
            // Older receipts may predate stop origins. Replay receipts always include them.
            if (origin.is_some() && !stopped)
                || (stopped && version >= 5 && origin.is_none())
                || first_origin.get_or_insert(origin) != &origin
            {
                return Err(format!("inconsistent stop origin for {name} on {route}"));
            }
            if run["case"] != name
                || !same_heap_limits(run, case)
                || run.get("clock_samples_ns") != case.get("clock_samples_ns")
                || run["tcp"] != case["tcp"]
                || run["sqlite"] != case["sqlite"]
                || run["permissions_sha256"] != case["permissions_sha256"]
                || run["entry"] != case["entry"]
                || run["target"] != case["target"]
                || run["route"] != route
                || result["sqlite_rows_sha256"] != expected_rows
                || result["status"] != "PASS"
                || result["termination"] != expected["termination"]
                || result["stop"] != expected["stop"]
                || result["stdout_bytes"] != bytes
                || result.get("first_difference") != Some(&Value::Null)
                || result.get("stdout_line_ending").is_some()
                || result["dependency_lock_sha256"]
                    != receipt["candidate"]["dependency_lock_sha256"]
                || (case["target"] == c.application && result["source_sha256"] != c.source_sha256)
            {
                return Err(format!(
                    "required case {name} on {route} lacks matching results"
                ));
            }
        }
        if routes.is_empty() {
            return Err("required case has no routes".into());
        }
    }
    if !cases.contains(c.case.as_str()) || runs.next().is_some() {
        return Err("verification receipt does not match its required cases".into());
    }
    Ok(c)
}

fn is_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
