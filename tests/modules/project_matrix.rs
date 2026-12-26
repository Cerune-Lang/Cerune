use super::Workspace;
use serde_json::{Value, json};
use std::{path::Path, process::Output};

const JOBS: &str = include_str!("../../examples/project/Cerune.matrix.toml");
const CASES: &str = include_str!("../../examples/project/Cerune.test.toml");

fn project() -> Workspace {
    let w = Workspace::new();
    w.put(
        "project.toml",
        include_str!("../../examples/project/Cerune.toml"),
    );
    w.put("cases.toml", CASES);
    w.put("jobs.toml", JOBS);
    w
}

fn invoke(w: &Workspace, action: &str, flags: &[&str]) -> Output {
    let mut args = vec![
        action,
        "--manifest",
        "project.toml",
        "--tests",
        "cases.toml",
        "--matrix",
        "jobs.toml",
    ];
    args.extend_from_slice(flags);
    args.push("--json");
    w.cli("project", Path::new("matrix"), &args)
}

fn report(output: Output, success: bool) -> Value {
    assert_eq!(output.status.success(), success, "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn rejected(output: Output, expected: &str) {
    assert!(
        !output.status.success() && output.stdout.is_empty(),
        "{output:?}"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(expected),
        "{output:?}"
    );
}

#[test]
fn matrix_previews_jobs_without_sources_and_pins_inputs_and_order() {
    let w = project();
    let preview = report(invoke(&w, "plan", &[]), true);
    let plan = &preview["plan"];
    assert_eq!(
        plan["jobs"][0],
        json!({"case":"next-overflow","route":"ssa","entry":"tests/overflow.ceru","target":"count-overflow",
            "args":[],"stdin":"","expect":{"termination":"runtime-stop","stdout":"counting\n","stop":{
                "family":"runtime-v1","code":"integer-overflow","source":"src/counter.ceru","line":1,"column":41}}})
    );
    assert_eq!(plan["omitted"].as_array().unwrap().len(), 3);
    assert_eq!(plan["parallel_jobs"], 1);
    let pin = preview["plan_sha256"].as_str().unwrap();
    assert_eq!(pin.len(), 64);
    w.put("cases.toml", &CASES.replace("-2", "-3"));
    rejected(
        invoke(&w, "run", &["--allow-read", ".", "--plan-sha256", pin]),
        "differs from",
    );
    w.put("cases.toml", CASES);
    w.put("jobs.toml", &JOBS.replace("\"ssa\"", "\"mir\""));
    rejected(
        invoke(&w, "run", &["--allow-read", ".", "--plan-sha256", pin]),
        "differs from",
    );
    let swapped = JOBS
        .replace("\"ssa\"", "\"SWAP\"")
        .replace("\"hir\"", "\"ssa\"")
        .replace("\"SWAP\"", "\"hir\"");
    w.put("jobs.toml", &swapped);
    rejected(
        invoke(&w, "run", &["--allow-read", ".", "--plan-sha256", pin]),
        "differs from",
    );
}

#[test]
fn matrix_executes_the_example_and_records_every_selected_case_even_after_a_failure() {
    let w = project();
    for (path, source) in [
        (
            "src/main.ceru",
            include_str!("../../examples/project/src/main.ceru"),
        ),
        (
            "src/counter.ceru",
            include_str!("../../examples/project/src/counter.ceru"),
        ),
        (
            "tests/count.ceru",
            include_str!("../../examples/project/tests/count.ceru"),
        ),
        (
            "tests/overflow.ceru",
            include_str!("../../examples/project/tests/overflow.ceru"),
        ),
    ] {
        w.put(path, source);
    }
    let plan = report(invoke(&w, "plan", &[]), true);
    let run = report(
        invoke(
            &w,
            "run",
            &[
                "--allow-read",
                ".",
                "--plan-sha256",
                plan["plan_sha256"].as_str().unwrap(),
            ],
        ),
        true,
    );
    assert_eq!(run["plan_sha256"], plan["plan_sha256"]);
    assert_eq!(run["plan"], plan["plan"]);
    assert_eq!(run["passed"], true);
    let jobs = run["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), 3);
    for (job, route) in jobs.iter().zip(["ssa", "vm", "hir"]) {
        assert_eq!(job["route"], route);
        assert_eq!(job["result"]["status"], "PASS");
    }
    assert_eq!(jobs[0]["result"]["stop"]["code"], "integer-overflow");
    assert_eq!(jobs[0]["result"]["stop"]["source"], "src/counter.ceru");
    assert_eq!(
        jobs[0]["result"]["source_sha256"],
        jobs[2]["result"]["source_sha256"]
    );
    w.put("cases.toml", &CASES.replace("counting\\n", "missing\\n"));
    let failed = report(invoke(&w, "run", &["--allow-read", "."]), false);
    assert_eq!(failed["passed"], false);
    assert_eq!(failed["jobs"][0]["result"]["first_difference"], 0);
    assert_eq!(failed["jobs"][1]["result"]["status"], "PASS");
    assert_eq!(failed["jobs"][2]["result"]["status"], "FAIL");

    w.put(
        "cases.toml",
        &CASES.replace("counting\\n", "counting\\r\\n"),
    );
    let failed = report(invoke(&w, "run", &["--allow-read", "."]), false);
    for i in [0, 2] {
        let result = &failed["jobs"][i]["result"];
        assert_eq!(result["first_difference"], 8);
        assert_eq!(result["stdout_line_ending"]["expected"], "CRLF");
        assert_eq!(result["stop"], jobs[i]["result"]["stop"]);
    }
}

#[test]
fn matrix_checks_all_jobs_before_the_first_worker_starts() {
    let w = project();
    for (text, reason) in [
        ("schema=1\njobs=[]".to_owned(), "1 through"),
        (JOBS.replace("schema = 1", "schema = 7"), "schema"),
        (JOBS.replace("next-negative", "unlisted"), "unregistered"),
        (JOBS.replace("\"vm\"", "\"ssa\""), "not registered"),
        (JOBS.replace("\"vm\"", "\"native\""), "invalid test matrix"),
        (JOBS.replace("\"ssa\"", "\"hir\""), "duplicate"),
        (
            format!(
                "schema=1\n{}",
                "[[jobs]]\ncase='count-unit'\nroute='hir'\n".repeat(129)
            ),
            "1 through",
        ),
    ] {
        w.put("jobs.toml", &text);
        rejected(invoke(&w, "run", &["--allow-read", "missing"]), reason);
    }
}

#[test]
fn matrix_pins_the_clock_and_the_selected_ssa_pass_before_launch() {
    let w = Workspace::new();
    w.put(
        "project.toml",
        include_str!("../../examples/project_timing/Cerune.toml"),
    );
    let cases = include_str!("../../examples/project_timing/Cerune.test.toml");
    let jobs = include_str!("../../examples/project_timing/Cerune.matrix.toml");
    w.put("jobs.toml", jobs);
    for invalid in ["", "5", "0,3,1", "0,", "0,18446744073709551616", "0,--"] {
        w.put("cases.toml", &cases.replace("0,77", invalid));
        rejected(invoke(&w, "plan", &[]), "clock_samples_ns");
    }
    w.put("cases.toml", cases);
    let preview = report(invoke(&w, "plan", &[]), true);
    let pin = preview["plan_sha256"].as_str().unwrap();
    assert_eq!(preview["plan"]["jobs"][0]["clock_samples_ns"], "0,77");
    assert_eq!(preview["plan"]["jobs"][1]["route"], "ssa-sccp-v1");
    let flags = ["--allow-read", ".", "--plan-sha256", pin];
    w.put("cases.toml", &cases.replace("0,77", "0,78"));
    rejected(invoke(&w, "run", &flags), "differs from --plan-sha256");
    w.put("cases.toml", cases);
    w.put(
        "jobs.toml",
        &jobs.replace("ssa-sccp-v1", "ssa-const-fold-v1"),
    );
    rejected(invoke(&w, "run", &flags), "differs from --plan-sha256");
    w.put("jobs.toml", &jobs.replace("ssa-sccp-v1", "ssa-unknown-v1"));
    rejected(invoke(&w, "plan", &[]), "invalid test matrix");
    w.put("jobs.toml", jobs);
    w.put(
        "src/main.ceru",
        include_str!("../../examples/project_timing/src/main.ceru"),
    );
    let actual = report(invoke(&w, "run", &flags), true);
    assert_eq!(actual["plan"], preview["plan"]);
    let jobs = actual["jobs"].as_array().unwrap();
    assert!(jobs.iter().all(|j| j["result"]["status"] == "PASS"));
    assert_eq!(jobs[2]["result"]["stop"]["code"], "clock-samples-exhausted");
    assert_eq!(jobs[2]["result"]["stdout_bytes"], 4);
    assert_eq!(
        jobs[2]["result"]["stop_origin"],
        jobs[3]["result"]["stop_origin"]
    );
}

#[test]
fn matrix_pins_test_heap_limits_and_records_allocation_stops() {
    let w = Workspace::new();
    w.put(
        "project.toml",
        include_str!("../../examples/project_limits/Cerune.toml"),
    );
    w.put(
        "jobs.toml",
        include_str!("../../examples/project_limits/Cerune.matrix.toml"),
    );
    let cases = include_str!("../../examples/project_limits/Cerune.test.toml");
    for key in ["array_heap_limit", "string_heap_limit"] {
        let original = if key == "array_heap_limit" { 16 } else { 3 };
        for value in ["-1", "1.5", "\"3\"", "67108865", "9223372036854775807"] {
            w.put(
                "cases.toml",
                &cases.replace(&format!("{key} = {original}"), &format!("{key} = {value}")),
            );
            assert!(!invoke(&w, "plan", &[]).status.success(), "{key} = {value}");
        }
    }
    w.put("cases.toml", cases);
    let preview = report(invoke(&w, "plan", &[]), true);
    let pin = preview["plan_sha256"].as_str().unwrap();
    let jobs = &preview["plan"]["jobs"];
    assert_eq!(jobs[0]["array_heap_limit"], 15);
    assert!(jobs[0].get("string_heap_limit").is_none());
    assert_eq!(jobs[1]["array_heap_limit"], 16);
    assert_eq!(jobs[1]["string_heap_limit"], 3);
    assert_eq!(jobs[2]["string_heap_limit"], 2);
    let flags = ["--allow-read", ".", "--plan-sha256", pin];
    for (key, from, to) in [
        ("array_heap_limit", 16, 0),
        ("string_heap_limit", 3, 67108864),
    ] {
        w.put(
            "cases.toml",
            &cases.replace(&format!("{key} = {from}"), &format!("{key} = {to}")),
        );
        let changed = report(invoke(&w, "plan", &[]), true);
        assert_eq!(changed["plan"]["jobs"][1][key], to);
        assert_ne!(
            changed["plan"]["test_plan_sha256"],
            preview["plan"]["test_plan_sha256"]
        );
        rejected(invoke(&w, "run", &flags), "differs from");
    }
    w.put("cases.toml", cases);
    w.put(
        "src/main.ceru",
        include_str!("../../examples/project_limits/src/main.ceru"),
    );
    let ran = report(invoke(&w, "run", &flags), true);
    assert_eq!(ran["plan"], preview["plan"]);
    assert_eq!(ran["jobs"][0]["result"]["stop"]["column"], 21);
    assert_eq!(ran["jobs"][2]["result"]["stop"]["column"], 11);
    let tests = report(
        w.cli(
            "project",
            Path::new("test"),
            &[
                "--manifest",
                "project.toml",
                "--tests",
                "cases.toml",
                "--allow-read",
                ".",
                "--json",
            ],
        ),
        true,
    );
    assert_eq!(tests["plan_sha256"], preview["plan"]["test_plan_sha256"]);
    for (name, field, value) in [
        ("short-array", "array_heap_limit", 15),
        ("short-string", "string_heap_limit", 2),
    ] {
        let test = &tests["tests"][name];
        assert_eq!(test[field], value);
        let runs = test["runs"].as_array().unwrap();
        assert_eq!(runs.len(), 8);
        let origin = &runs[0]["result"]["stop_origin"];
        assert!(origin.is_object());
        assert!(runs.iter().all(|r| r["result"]["stop_origin"] == *origin));
    }

    // An explicit zero stops the operation. Omitting the same field lets it run.
    let zero = cases
        .replace("\r\n", "\n")
        .replace("array_heap_limit = 15", "array_heap_limit = 0")
        .replace("string_heap_limit = 2", "string_heap_limit = 0")
        .replace("array_heap_limit = 16\n", "")
        .replace("string_heap_limit = 3\n", "");
    w.put("cases.toml", &zero);
    let rerun = report(invoke(&w, "run", &["--allow-read", "."]), true);
    let jobs = &rerun["plan"]["jobs"];
    assert_eq!(jobs[0]["array_heap_limit"], 0);
    assert_eq!(jobs[2]["string_heap_limit"], 0);
    assert!(jobs[1].get("array_heap_limit").is_none());
    assert!(jobs[1].get("string_heap_limit").is_none());
}
