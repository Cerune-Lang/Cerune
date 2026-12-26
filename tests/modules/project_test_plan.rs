use super::Workspace;
use serde_json::Value;
use std::{path::Path, process::Output};

const PROJECT: &str = include_str!("../../examples/project/Cerune.toml");
const TESTS: &str = include_str!("../../examples/project/Cerune.test.toml");

fn invoke(w: &Workspace, action: &str) -> Output {
    w.cli(
        "project",
        Path::new("test"),
        &[
            action,
            "--manifest",
            "Cerune.toml",
            "--tests",
            "cases.toml",
            "--json",
        ],
    )
}

#[test]
fn resolves_cases_from_two_explicit_files_without_opening_any_source() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    w.put("cases.toml", TESTS);
    let list = invoke(&w, "list");
    let plan = invoke(&w, "plan");
    for out in [&list, &plan] {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let list: Value = serde_json::from_slice(&list.stdout).unwrap();
    let plan: Value = serde_json::from_slice(&plan.stdout).unwrap();
    assert_eq!(list["schema"], "cerune-project-test-list-v1");
    assert_eq!(plan["schema"], "cerune-project-test-plan-v2");
    assert_eq!(
        plan["tests"]["next-overflow"]["routes"],
        serde_json::json!(["hir", "mir", "ssa", "vm"])
    );
    assert_eq!(
        list["tests"]["next-negative"],
        serde_json::json!({"target":"count","entry":"src/main.ceru"})
    );
    assert_eq!(
        plan["tests"]["next-negative"]["args"],
        serde_json::json!(["-2"])
    );
    assert_eq!(plan["tests"]["next-negative"]["expect"]["stdout"], "-1\n");
    assert_eq!(
        plan["tests"]["count-unit"]["routes"],
        serde_json::json!(["hir"])
    );
    assert_eq!(
        plan["tests"]["next-negative"]["routes"],
        serde_json::json!(["vm"])
    );
    assert_eq!(plan["tests"]["count-unit"]["stdin"], "");
    assert_eq!(plan["tests"]["count-unit"]["args"], serde_json::json!([]));
}

#[test]
fn plan_preserves_input_and_expectation_as_written() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    let cases = r#"schema=1
[tests.bytes]
target="count-test"
route="ssa"
stdin="桜\u0000\r\n"
args=["","a b"]
[tests.bytes.expect]
termination="normal"
stdout="e\u0301\r\n"
"#;
    w.put("cases.toml", cases);
    let out = invoke(&w, "plan");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let plan: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(plan["schema"], "cerune-project-test-plan-v1");
    assert_eq!(plan["tests"]["bytes"]["route"], "ssa");
    let case = &plan["tests"]["bytes"];
    assert_eq!(case["args"], serde_json::json!(["", "a b"]));
    assert_eq!(case["stdin"], "桜\0\r\n");
    assert_eq!(case["expect"]["stdout"], "e\u{0301}\r\n");
}

#[test]
fn stop_expectations_require_a_reason_and_one_based_source_position() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    let start = r#"schema=1
[tests.stop]
target="count"
[tests.stop.expect]
termination="runtime-stop"
stdout=""
"#;
    let fields = r#"stop={family="runtime-v1",code="division-by-zero",source="src/test.ceru",line=1,column=2}"#;
    for invalid in [
        start.to_owned(),
        start.replace("runtime-stop", "normal") + fields,
        format!("{start}{}", fields.replace("column=2", "column=0")),
        format!("{start}{}", fields.replace("line=1", "line=-1")),
        format!(
            "{start}{}",
            fields.replace("src/test.ceru", "../outside.ceru")
        ),
        format!("{start}{}", fields.replace("runtime-v1", "typo")),
        format!(
            "{start}{}",
            fields.replace("code=\"division-by-zero\",", "")
        ),
    ] {
        w.put("cases.toml", &invalid);
        let out = invoke(&w, "plan");
        assert!(!out.status.success(), "{invalid}");
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn invalid_cases_fail_before_any_listing_or_plan_is_printed() {
    let w = Workspace::new();
    w.put(
        "Cerune.toml",
        &PROJECT.replace("kind = \"test\"", "kind = \"experiment\""),
    );
    let valid = TESTS
        .replace("target = \"count-test\"", "target = \"count\"")
        .replace("target = \"count-overflow\"", "target = \"count\"");
    for (cases, reason) in [
        (TESTS.to_owned(), "test or application"),
        (
            valid.replace("route = \"vm\"", "routes = []"),
            "at least one route",
        ),
        (
            valid.replace("route = \"vm\"", "routes = [\"vm\", \"hir\", \"vm\"]"),
            "duplicate route",
        ),
        (
            valid.replace("route = \"vm\"", "route = \"vm\"\nroutes = [\"ssa\"]"),
            "either route or routes",
        ),
        (
            valid.replace("schema = 1", "schema = 2"),
            "unsupported test schema",
        ),
        (
            valid.replace("target = \"count\"", "target = \"missing\""),
            "undeclared target",
        ),
        (valid.replace("\"vm\"", "\"auto\""), "invalid test manifest"),
        (
            valid.replace("termination = \"normal\"", "termination = \"crash\""),
            "invalid test manifest",
        ),
        (
            valid.replace("args = [\"-2\"]", r#"args = ["\u0000"]"#),
            "embedded-nul",
        ),
        (
            valid.replace("[tests.next-negative]", "[tests.count-unit]"),
            "invalid test manifest",
        ),
        (
            valid.replace("stdout =", "unexpected ="),
            "invalid test manifest",
        ),
        ("#".repeat(65537), "65536"),
    ] {
        w.put("cases.toml", &cases);
        for action in ["list", "plan"] {
            let out = invoke(&w, action);
            assert!(!out.status.success());
            assert!(out.stdout.is_empty());
            assert!(
                String::from_utf8_lossy(&out.stderr).contains(reason),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
}

#[test]
fn inspection_accepts_either_file_first_and_never_starts_a_suite() {
    let w = Workspace::new();
    w.put("Cerune.toml", PROJECT);
    w.put("cases.toml", TESTS);
    for action in ["list", "plan"] {
        let opts = [action, "--tests", "cases.toml", "--manifest", "Cerune.toml"];
        let check =
            |tail: &[&str]| w.cli("project", Path::new("test"), &[&opts[..], tail].concat());
        let reordered = check(&["--json"]);
        assert!(reordered.status.success(), "{reordered:?}");
        assert_eq!(reordered.stdout, invoke(&w, action).stdout);
        let selected = check(&["--case=--json"]);
        assert!(!selected.status.success());
        assert!(selected.stdout.is_empty());
        for option in [
            "--allow-read",
            "--case",
            "--route",
            "--target",
            "--plan-sha256",
        ] {
            let out = check(&[option, "."]);
            assert!(!out.status.success());
            assert!(out.stdout.is_empty());
        }
    }
}
