use super::Workspace;
use serde_json::Value;
use std::path::Path;

const PROJECT: &str = r#"schema=1
[project]
name="suite"
[sources]
roots=["src"]
[targets.product]
kind="application"
entry="src/main.ceru"
"#;

fn case(name: &str, route: &str, expected: &str) -> String {
    format!(
        r#"[tests.{name}]
target="product"
route="{route}"
args=["-2"]
stdin="桜\u0000\r\n"
[tests.{name}.expect]
termination="normal"
stdout="{expected}"
"#
    )
}

fn run(w: &Workspace, cases: &str, grant: &str) -> std::process::Output {
    w.put("tests.toml", &format!("schema=1\n{cases}"));
    w.cli(
        "project",
        Path::new("test"),
        &[
            "--manifest",
            "Cerune.toml",
            "--tests",
            "tests.toml",
            "--allow-read",
            grant,
            "--json",
        ],
    )
}

#[test]
fn worker_rejects_changed_inputs_before_running_the_loaded_program() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    w.put("src/main.ceru", "fn main() -> void { print(1); }");
    let out = run(&w, &case("first", "hir", "1\\n"), ".");
    assert!(out.status.success(), "{out:?}");
    let suite: Value = serde_json::from_slice(&out.stdout).unwrap();
    let inputs = serde_json::json!({
        "test_plan_sha256": suite["plan_sha256"],
        "source_sha256": suite["tests"]["first"]["result"]["source_sha256"],
        "dependency_lock_sha256": null
    });
    assert!(inputs["source_sha256"].is_string());
    let worker = |expected: &Value| {
        let out = w.cli(
            "project",
            Path::new("test"),
            &[
                "--case-worker",
                "--manifest",
                "Cerune.toml",
                "--tests",
                "tests.toml",
                "--allow-read",
                ".",
                "first",
                "hir",
                &expected.to_string(),
            ],
        );
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    assert_eq!(worker(&inputs)["status"], "PASS");
    let mut other_lock = inputs.clone();
    other_lock["dependency_lock_sha256"] = "a".repeat(64).into();
    let lock_error = worker(&other_lock);
    assert_eq!(lock_error["status"], "ERROR");
    assert!(lock_error["stdout_bytes"].is_null());
    assert!(
        lock_error["diagnostic"]
            .as_str()
            .unwrap()
            .contains("dependency lock changed")
    );
    w.put("src/main.ceru", "fn main() -> void { print(999); }");
    let result = worker(&inputs);
    assert_eq!(result["status"], "ERROR");
    assert!(result["stdout_bytes"].is_null());
    assert!(result["termination"].is_null());
    assert!(
        result["diagnostic"]
            .as_str()
            .unwrap()
            .contains("different sources")
    );
    assert!(!result.to_string().contains("999);"));
}

#[test]
fn registered_routes_read_the_same_bytes_and_argument() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    w.put(
        "src/main.ceru",
        r#"import "std:io" as io;
import "std:env" as env;
fn main() -> void {
    match io::read_line(16) {
        io::ReadLine::Line { text: text } => { print(text); },
        io::ReadLine::End {} => { print("unexpected EOF"); },
    }
    match env::arg(0) {
        env::Argument::Value { text: text } => { print(text); },
        env::Argument::Missing {} => { print("missing"); },
    }
}"#,
    );
    let cases = case("echo", "hir", r"桜\u0000\r\n\n-2\n")
        .replace("route=\"hir\"", r#"routes=["vm","ssa","hir","mir"]"#);
    let out = run(&w, &cases, ".");
    assert!(
        out.status.success(),
        "{} {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["schema"], "cerune-project-test-result-v2");
    let echo = &report["tests"]["echo"];
    assert_eq!(echo["passed"], true);
    let runs = echo["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 4);
    for (route, t) in ["vm", "ssa", "hir", "mir"].into_iter().zip(runs) {
        assert_eq!(t["route"], route);
        assert_eq!(t["result"]["status"], "PASS");
        assert_eq!(t["result"]["stdout_bytes"], 10);
        assert_eq!(t["result"]["termination"], "normal");
    }
}

fn stop_case(name: &str, route: &str) -> String {
    let normal = case(name, route, r"桜\u0000\r\n\n");
    normal.replace(
        "termination=\"normal\"",
        r#"termination="runtime-stop"
stop={family="runtime-v1",code="division-by-zero",source="src/math.ceru",line=2,column=12}"#,
    )
}

#[test]
fn stop_requires_exact_reason_source_location_and_prior_output() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    w.put(
        "src/main.ceru",
        r#"import "math.ceru" as math;
fn main() -> void { print("桜\0\r\n"); print(math::divide(0)); }"#,
    );
    let math = "pub fn divide(n: i64) -> i64 {\r\n    return 7 / n;\r\n}";
    w.put("src/math.ceru", math);
    let routes = super::project_routes();
    let mut cases = stop_case("all", "hir").replace("route=\"hir\"", &format!("routes={routes:?}"));
    for (name, from, to) in [
        ("family", "runtime-v1", "file-v1"),
        ("reason", "division-by-zero", "integer-overflow"),
        ("file", "src/math.ceru", "src/main.ceru"),
        ("line", "line=2", "line=1"),
        ("column", "column=12", "column=13"),
        ("output", r#"stdout="桜"#, r#"stdout="松"#),
    ] {
        let mut wrong = stop_case(name, "vm").replace(from, to);
        if name == "output" {
            wrong = wrong.replace("route=\"vm\"", r#"routes=["vm","ssa"]"#);
        }
        cases.push_str(&wrong);
    }
    let out = run(&w, &cases, ".");
    assert!(!out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let matched = &report["tests"]["all"];
    assert_eq!(matched["passed"], true);
    let runs = matched["runs"].as_array().unwrap();
    assert_eq!(runs.len(), routes.len());
    for (run, route) in runs.iter().zip(routes) {
        assert_eq!(run["route"], route);
        assert_eq!(run["result"]["status"], "PASS", "{run}");
        let origin = &run["result"]["stop_origin"];
        assert!(origin["node_id"].is_u64() && origin["source_id"].is_u64());
        let start = math.find("7 / n").unwrap();
        assert_eq!(origin["byte_start"], start);
        assert_eq!(origin["byte_end"], start + "7 / n".len());
        assert_eq!(origin, &runs[0]["result"]["stop_origin"]);
        assert_eq!(run["result"]["stop"], matched["expected_stop"]);
        assert_eq!(run["result"]["stdout_bytes"], 7);
    }
    for name in ["family", "reason", "file", "line", "column", "output"] {
        assert_eq!(report["tests"][name]["passed"], false, "{name}");
        assert_eq!(
            report["tests"][name]["runs"][0]["result"]["status"], "FAIL",
            "{name}"
        );
    }
    let failed_runs = report["tests"]["output"]["runs"].as_array().unwrap();
    assert_eq!(failed_runs.len(), 2);
    for run in failed_runs {
        assert_eq!(run["result"]["status"], "FAIL");
        assert!(run["result"]["first_difference"].is_number());
    }
    w.put(
        "src/main.ceru",
        r#"fn main() -> void { print("桜\0\r\n"); }"#,
    );
    let normal = run(&w, &stop_case("a", "ssa"), ".");
    let report: Value = serde_json::from_slice(&normal.stdout).unwrap();
    assert!(!normal.status.success());
    assert_eq!(report["tests"]["a"]["result"]["status"], "FAIL");
    assert_eq!(report["schema"], "cerune-project-test-result-v1");
    assert_eq!(report["tests"]["a"]["result"]["termination"], "normal");
}

#[test]
fn input_stop_points_to_the_bundled_module_and_single_file_columns_count_characters() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    w.put(
        "src/main.ceru",
        r#"import "std:io" as io;
fn main() -> void { line: io::ReadLine = io::read_line(1); }"#,
    );
    let io_cases = ["hir", "mir", "ssa", "vm"]
        .map(|r| {
            stop_case(r, r)
                .replace("runtime-v1", "io-v1")
                .replace("division-by-zero", "limit-exceeded")
                .replace("src/math.ceru", "std:io")
                .replace("line=2,column=12", "line=8,column=20")
                .replace(r#"stdout="桜\u0000\r\n\n""#, r#"stdout="""#)
        })
        .concat();
    let run_io = run(&w, &io_cases, ".");
    assert!(
        run_io.status.success(),
        "{}",
        String::from_utf8_lossy(&run_io.stdout)
    );

    let entry = "fn main() -> void {\r\n    print(\"桜\"); print(7 / 0);\r\n}";
    w.put("src/main.ceru", entry);
    let case = stop_case("unicode", "vm")
        .replace("src/math.ceru", "src/main.ceru")
        .replace("column=12", "column=23")
        .replace(r#"stdout="桜\u0000\r\n\n""#, r#"stdout="桜\n""#);
    let out = run(&w, &case, ".");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn output_reports_first_changed_extra_or_missing_byte_and_continues() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    w.put("src/main.ceru", r#"fn main() -> void { print("桜"); }"#);
    let cases = [
        ("a", "桜"),
        ("b", r"桜\n\n"),
        ("c", r"桜\r"),
        ("d", r"桜\n"),
    ]
    .map(|(n, s)| case(n, "vm", s))
    .concat();
    let out = run(&w, &cases, ".");
    assert!(!out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    for (n, offset) in [("a", 3), ("b", 4), ("c", 3)] {
        let result = &report["tests"][n]["result"];
        assert_eq!(result["status"], "FAIL");
        assert_eq!(result["first_difference"], offset);
        assert!(result.get("stdout_line_ending").is_none());
    }
    assert_eq!(report["tests"]["d"]["result"]["status"], "PASS");
}

#[test]
fn output_identifies_the_first_line_ending_change_without_printing_the_text() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    w.put(
        "src/main.ceru",
        r#"fn main() -> void { print("桜\0"); print("private"); }"#,
    );
    let cases = case("line", "hir", r"桜\u0000\nprivate\r\n")
        .replace("route=\"hir\"", r#"routes=["hir","mir","ssa","vm"]"#);
    let out = run(&w, &cases, ".");
    assert!(!out.status.success());
    assert!(!String::from_utf8_lossy(&out.stdout).contains("private"));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let runs = report["tests"]["line"]["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 4);
    for run in runs {
        let result = &run["result"];
        assert_eq!(result["status"], "FAIL");
        assert_eq!(result["termination"], "normal");
        assert_eq!(result["stdout_bytes"], 13);
        assert_eq!(result["first_difference"], 12);
        assert_eq!(
            result["stdout_line_ending"],
            serde_json::json!({
                "line": 2, "expected": "CRLF", "actual": "LF"
            })
        );
        assert!(result["diagnostic"].is_null());
    }
    let text = w.cli(
        "project",
        Path::new("test"),
        &[
            "--manifest",
            "Cerune.toml",
            "--tests",
            "tests.toml",
            "--allow-read",
            ".",
            "--route",
            "vm",
        ],
    );
    assert!(!text.status.success());
    let stdout = String::from_utf8(text.stdout).unwrap();
    assert!(stdout.contains("stdout differs at byte 12"), "{stdout}");
    assert!(stdout.contains("line 2, expected CRLF, got LF"), "{stdout}");
    assert!(!stdout.contains("private"));

    w.put(
        "src/main.ceru",
        r#"import "math.ceru" as math;
fn main() -> void { print("桜\0\r"); print(math::divide(0)); }"#,
    );
    w.put(
        "src/math.ceru",
        "pub fn divide(n: i64) -> i64 {\n    return 7 / n;\n}",
    );
    let good = stop_case("match", "vm").replace(r"\r\n\n", r"\r\n");
    let bad = stop_case("wrong", "vm").replace(r"\r\n\n", r"\n");
    let out = run(&w, &(good + &bad), ".");
    assert!(!out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let matched = &report["tests"]["match"]["result"];
    let failed = &report["tests"]["wrong"]["result"];
    assert_eq!(matched["status"], "PASS");
    assert!(matched.get("stdout_line_ending").is_none());
    assert_eq!(failed["status"], "FAIL");
    assert_eq!(failed["termination"], "runtime-stop");
    assert_eq!(failed["first_difference"], 4);
    assert_eq!(
        failed["stdout_line_ending"],
        serde_json::json!({
            "line": 1, "expected": "LF", "actual": "CRLF"
        })
    );
    for field in ["stop", "stop_origin", "diagnostic"] {
        assert_eq!(failed[field], matched[field]);
    }
}

#[test]
fn distinguishes_runtime_stop_prior_output_compile_errors_and_denied_source_reads() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    let cases = ["hir", "mir", "ssa", "vm"]
        .map(|r| case(r, r, r"7\n"))
        .concat();
    w.put(
        "src/main.ceru",
        "fn div(n: i64) -> i64 { return 7 / n; } fn main() -> void { print(7); print(div(0)); }",
    );
    let out = run(&w, &cases, ".");
    assert!(!out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    for r in ["hir", "mir", "ssa", "vm"] {
        let result = &report["tests"][r]["result"];
        assert_eq!(result["termination"], "runtime-stop");
        assert_eq!(result["status"], "FAIL");
        assert_eq!(result["stdout_bytes"], 2);
        assert!(result["first_difference"].is_null());
        assert_eq!(result["stop"]["source"], "src/main.ceru");
        let record = result["diagnostic"].as_str().unwrap();
        assert!(
            record.contains("code=division-by-zero")
                && record.contains("node=")
                && record.contains("bytes="),
            "{record}"
        );
    }
    let denied = run(&w, &cases, "src");
    assert!(!denied.status.success());
    assert!(denied.stdout.is_empty());
    w.put("src/main.ceru", "print(123);");
    let out = run(&w, &stop_case("bad", "hir"), ".");
    assert!(!out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["tests"]["bad"]["result"]["status"], "ERROR");
    assert!(report["tests"]["bad"]["result"]["termination"].is_null());
}

#[test]
fn source_read_permission_does_not_connect_program_file_io() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    w.put(
        "src/main.ceru",
        r#"import "std:fs" as fs;
fn main() -> void { fs::write_new("out.txt","hello",16); }"#,
    );
    let cases = ["hir", "mir", "ssa", "vm"]
        .map(|route| case(route, route, ""))
        .concat();
    let out = run(&w, &cases, ".");
    assert!(!out.status.success());
    assert!(!w.0.join("out.txt").exists());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    for route in ["hir", "mir", "ssa", "vm"] {
        let result = &report["tests"][route]["result"];
        assert_eq!(result["termination"], "runtime-stop");
        assert!(
            result["diagnostic"]
                .as_str()
                .unwrap()
                .contains("operation=write-new")
        );
    }
}

#[test]
fn times_out_loop_then_executes_next_case_and_rejects_empty_suite() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    w.put(
        "src/main.ceru",
        r#"import "std:env" as env;
fn main() -> void { while env::arg_count() == 1 {} print(1); }"#,
    );
    let cases = stop_case("a", "vm") + &case("b", "vm", r"1\n").replace("args=[\"-2\"]", "args=[]");
    let out = run(&w, &cases, ".");
    assert!(!out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["tests"]["a"]["result"]["status"], "TIMEOUT");
    assert_eq!(report["tests"]["b"]["result"]["status"], "PASS");
    let empty = run(&w, "[tests]\n", ".");
    assert!(!empty.status.success());
    assert!(String::from_utf8_lossy(&empty.stderr).contains("no registered test"));
}

#[test]
fn selected_cases_and_routes_are_reported_as_partial_verification() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    w.put("src/main.ceru", "fn main() -> void { print(1); }");
    let good = case("good", "vm", "1\\n").replace("route=\"vm\"", "routes=[\"vm\",\"hir\"]");
    let bad = case("bad", "hir", "2\\n");
    w.put("tests.toml", &format!("schema=1\n{good}{bad}"));
    let run = |filters: &[&str]| {
        let mut args = vec![
            "--manifest",
            "Cerune.toml",
            "--tests",
            "tests.toml",
            "--allow-read",
            ".",
        ];
        args.extend_from_slice(filters);
        args.push("--json");
        w.cli("project", Path::new("test"), &args)
    };
    let full = run(&[]);
    assert!(!full.status.success());
    let full: Value = serde_json::from_slice(&full.stdout).unwrap();
    for (filters, routes) in [
        (vec!["--case", "good"], vec!["vm", "hir"]),
        (vec!["--route", "vm"], vec!["vm"]),
        (vec!["--route", "hir", "--case", "good"], vec!["hir"]),
    ] {
        let out = run(&filters);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["schema"], "cerune-project-test-selection-v1");
        assert_eq!(report["plan_sha256"], full["plan_sha256"]);
        assert_eq!(report["registered_runs"], 3);
        assert_eq!(report["selected_runs"], routes.len());
        assert_eq!(report["tests"].as_object().unwrap().len(), 1);
        let runs = report["tests"]["good"]["runs"].as_array().unwrap();
        assert_eq!(
            runs.iter()
                .map(|r| r["route"].as_str().unwrap())
                .collect::<Vec<_>>(),
            routes
        );
    }
    for filters in [
        vec!["--case", "bad"],
        vec!["--case", "missing"],
        vec!["--route", "native"],
        vec!["--case", "bad", "--route", "vm"],
        vec!["--route", "vm", "--route", "hir"],
        vec!["--case"],
    ] {
        assert!(!run(&filters).status.success(), "{filters:?}");
    }
}

#[test]
fn a_shared_test_directory_executes_only_registered_cases_and_their_imports() {
    let w = Workspace::new();
    w.put(
        "Cerune.toml",
        &PROJECT
            .replace("src", "tests")
            .replace("application", "test"),
    );
    w.put("tests/helper.ceru", "pub fn count() -> i64 { return 1; }");
    w.put(
        "tests/main.ceru",
        r#"import "helper.ceru" as helper;
fn main() -> void { print(helper::count()); }"#,
    );
    let cases = case("count", "hir", "1\\n");
    let before = run(&w, &cases, ".");
    assert!(before.status.success(), "{before:?}");
    w.put("tests/main.test.mjs", "throw new Error('Node only');");
    w.put("tests/pending.ceru", "not valid Cerune");
    let mixed = run(&w, &cases, ".");
    assert!(mixed.status.success(), "{mixed:?}");
    assert_eq!(before.stdout, mixed.stdout);
    w.put("tests/helper.ceru", "pub fn count() -> i64 { return 2; }");
    let changed = run(&w, &cases, ".");
    assert!(!changed.status.success());
    let report: Value = serde_json::from_slice(&changed.stdout).unwrap();
    assert_eq!(report["tests"]["count"]["result"]["status"], "FAIL");
}

#[test]
fn attached_case_names_select_registered_tests_even_when_they_look_like_flags() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    w.put("src/main.ceru", "fn main() -> void { print(1); }");
    let names = [
        "good",
        "-edge",
        "-",
        "--",
        "--json",
        "--case-worker",
        "--route",
    ];
    let suite: String = names.iter().map(|name| case(name, "vm", "1\\n")).collect();
    let full = run(&w, &suite, ".");
    assert!(full.status.success(), "{full:?}");
    let full: Value = serde_json::from_slice(&full.stdout).unwrap();
    let common = [
        "--manifest",
        "Cerune.toml",
        "--tests",
        "tests.toml",
        "--allow-read",
        ".",
    ];
    let invoke = |args: &[&str]| w.cli("project", Path::new("test"), &[&common[..], args].concat());
    for name in names {
        let arg = format!("--case={name}");
        let out = invoke(&[&arg, "--route", "vm", "--json"]);
        assert!(out.status.success(), "{name}: {out:?}");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["plan_sha256"], full["plan_sha256"]);
        assert_eq!(report["selection"]["case"], name);
        assert_eq!(report["registered_runs"], names.len());
        assert_eq!(report["selected_runs"], 1);
        assert_eq!(report["tests"].as_object().unwrap().len(), 1);
        assert_eq!(
            report["tests"][name]["runs"][0]["result"],
            full["tests"][name]["result"]
        );
    }
    let text = invoke(&["--case=--json"]);
    assert!(text.status.success(), "{text:?}");
    assert!(String::from_utf8_lossy(&text.stdout).contains("1 of 7 registered runs selected"));
    for (args, message) in [
        (&["--case="][..], "--case needs a value"),
        (&["--case", "--json"], "--case needs a value"),
        (&["--case", "--route", "vm"], "--case needs a value"),
        (&["--case=good", "--case", "good"], "duplicate --case"),
        (&["--case", "good", "--case=-edge"], "duplicate --case"),
        (&["--case=-edge", "--case=-edge"], "duplicate --case"),
    ] {
        let out = invoke(args);
        assert!(!out.status.success(), "{args:?}");
        assert!(out.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(message),
            "{out:?}"
        );
    }
}

#[test]
fn shared_project_flags_work_in_either_order_and_still_require_the_grant() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    w.put("src/main.ceru", "fn main() -> void { print(1); }");
    let suite = case("first", "vm", "1\\n") + &case("second", "hir", "1\\n");
    let canonical = run(&w, &suite, ".");
    assert!(canonical.status.success());
    let invoke = |args: &[&str]| w.cli("project", Path::new("test"), args);
    let common = [
        "--manifest",
        "Cerune.toml",
        "--allow-read",
        ".",
        "--tests",
        "tests.toml",
    ];
    let reordered = invoke(&[&common[..], &["--json"]].concat());
    assert!(reordered.status.success(), "{reordered:?}");
    assert_eq!(canonical.stdout, reordered.stdout);

    let selected = invoke(&[
        "--route",
        "vm",
        "--tests",
        "tests.toml",
        "--case",
        "first",
        "--allow-read",
        ".",
        "--manifest",
        "Cerune.toml",
        "--json",
    ]);
    assert!(selected.status.success(), "{selected:?}");
    let report: Value = serde_json::from_slice(&selected.stdout).unwrap();
    assert_eq!(report["registered_runs"], 2);
    assert_eq!(report["selected_runs"], 1);
    assert_eq!(report["tests"]["first"]["runs"][0]["route"], "vm");

    for extra in ["--allow-read", "--manifest", "--tests"] {
        let bad = invoke(&[&common[..], &[extra, "."]].concat());
        assert!(!bad.status.success());
        assert!(String::from_utf8_lossy(&bad.stderr).contains(&format!("duplicate {extra}")));
        assert!(bad.stdout.is_empty());
    }
    for args in [
        &["--tests", "tests.toml", "--manifest", "Cerune.toml"][..],
        &[
            "--manifest",
            "Cerune.toml",
            "--allow-read",
            "--tests",
            "tests.toml",
        ],
        &[
            "--allow-read",
            "",
            "--manifest",
            "Cerune.toml",
            "--tests",
            "tests.toml",
        ],
        &[
            "--manifest",
            "Cerune.toml",
            "--tests",
            "tests.toml",
            "--allow-read",
            "src",
        ],
        &[
            "--manifest",
            "Cerune.toml",
            "--tests",
            "tests.toml",
            "--allow-read",
            ".",
            "--unknown",
            "a",
        ],
    ] {
        let bad = invoke(args);
        assert!(!bad.status.success(), "{args:?}");
    }
}
