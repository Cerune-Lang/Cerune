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
    let cases = ["hir", "mir", "ssa", "vm"]
        .map(|r| case(r, r, r"桜\u0000\r\n\n-2\n"))
        .concat();
    let out = run(&w, &cases, ".");
    assert!(
        out.status.success(),
        "{} {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["schema"], "cerune-project-test-result-v1");
    for route in ["hir", "mir", "ssa", "vm"] {
        let t = &report["tests"][route];
        assert_eq!(t["route"], route);
        assert_eq!(t["result"]["status"], "PASS");
        assert_eq!(t["result"]["stdout_bytes"], 10);
        assert_eq!(t["result"]["termination"], "normal");
    }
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
    }
    assert_eq!(report["tests"]["d"]["result"]["status"], "PASS");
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
    let out = run(&w, &case("bad", "hir", ""), ".");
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
    let cases = case("a", "vm", "") + &case("b", "vm", r"1\n").replace("args=[\"-2\"]", "args=[]");
    let out = run(&w, &cases, ".");
    assert!(!out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["tests"]["a"]["result"]["status"], "TIMEOUT");
    assert_eq!(report["tests"]["b"]["result"]["status"], "PASS");
    let empty = run(&w, "[tests]\n", ".");
    assert!(!empty.status.success());
    assert!(String::from_utf8_lossy(&empty.stderr).contains("no registered test"));
}
