use super::{Path, Workspace};
use serde_json::{Value, json};

const PROJECT: &str = include_str!("../../examples/project_line_size/Cerune.toml");
const CASES: &str = include_str!("../../examples/project_line_size/Cerune.test.toml");
const RELEASE: &str = include_str!("../../examples/project_line_size/Cerune.release.toml");

fn invoke(w: &Workspace, target: &str) -> std::process::Output {
    w.cli(
        "project",
        Path::new("release"),
        &[
            "plan",
            "--manifest",
            "inputs/product.toml",
            "--tests",
            "inputs/cases.toml",
            "--release",
            "inputs/distribution.toml",
            "--target",
            target,
            "--json",
        ],
    )
}

#[test]
fn plans_from_named_manifests_without_sources_or_build_files() {
    let w = Workspace::new();
    w.put("inputs/product.toml", PROJECT);
    w.put("inputs/cases.toml", CASES);
    w.put("inputs/distribution.toml", RELEASE);
    for target in ["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"] {
        let out = invoke(&w, target);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.stderr.is_empty());
        let plan: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(plan["schema"], "cerune-project-release-plan-v1");
        assert_eq!(plan["target"], target);
        assert_eq!(plan["application"], "line-size");
        assert_eq!(plan["entry"], "app/measure.ceru");
        assert_eq!(
            plan["source_read"],
            json!({"directory":"inputs","roots":["app"]})
        );
        assert_eq!(plan["required_tests"][0]["routes"], json!(["hir", "vm"]));
        assert_eq!(plan["required_tests"][1]["case"], "eof");
        assert_eq!(
            plan["candidate"],
            json!({
                "case":"utf8-line", "args":[], "stdin":"桜\r\n",
                "expect":{"termination":"normal","exit_code":0,"stdout":"5\n","stderr":""}
            })
        );
        assert_eq!(w.0.join("inputs").read_dir().unwrap().count(), 3);
    }
    assert!(!invoke(&w, "unknown-target").status.success());
}

#[cfg(any(unix, windows))]
#[test]
fn release_plan_records_the_same_candidate_bytes_for_all_stdout_forms() {
    let w = Workspace::new();
    w.put("inputs/product.toml", PROJECT);
    w.put("inputs/distribution.toml", RELEASE);
    w.put("inputs/cases.toml", CASES);
    let plan = || -> Value {
        let out = invoke(&w, "x86_64-unknown-linux-gnu");
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let original = plan();
    w.put("inputs/expected/line.stdout", "5\n");
    for expectation in [
        r#"stdout_lines = ["5"]"#,
        r#"stdout_file = "expected/line.stdout""#,
    ] {
        w.put(
            "inputs/cases.toml",
            &CASES.replace(r#"stdout = "5\n""#, expectation),
        );
        assert_eq!(plan(), original, "{expectation}");
    }

    // 候補の実行と必須テストの再実行には、同じ改行を含む期待値を記録します。
    w.put("inputs/expected/line.stdout", "5\r\n");
    let mut changed = original;
    changed["candidate"]["expect"]["stdout"] = json!("5\r\n");
    changed["required_tests"][0]["expect"]["stdout"] = json!("5\r\n");
    assert_eq!(plan(), changed);
}

#[test]
fn rejects_invalid_or_unrelated_release_declarations_before_reporting_a_plan() {
    let w = Workspace::new();
    w.put(
        "inputs/product.toml",
        &format!("{PROJECT}\n[targets.helper]\nkind=\"test\"\nentry=\"app/helper.ceru\""),
    );
    w.put("inputs/cases.toml", &format!("{CASES}\n[tests.other]\ntarget=\"helper\"\n[tests.other.expect]\ntermination=\"normal\"\nstdout=\"\""));
    for (from, to, diagnostic) in [
        ("schema = 1", "schema = 2", "unsupported release schema"),
        (
            "application =",
            "applications =",
            "invalid release manifest",
        ),
        ("\"line-size\"", "\"missing\"", "unknown project target"),
        ("\"line-size\"", "\"helper\"", "expected application"),
        ("\"eof\"", "\"absent\"", "unknown required test"),
        ("\"eof\"", "\"utf8-line\"", "duplicate required test"),
        ("[\"utf8-line\", \"eof\"]", "[]", "candidate-test must name"),
        (
            "candidate-test = \"utf8-line\"",
            "candidate-test = \"other\"",
            "candidate-test must name",
        ),
        (
            "utf8-line",
            "other",
            "candidate-test must run the selected application",
        ),
        ("utf8-line", "missing", "unknown candidate test"),
    ] {
        w.put("inputs/distribution.toml", &RELEASE.replace(from, to));
        let out = invoke(&w, "x86_64-unknown-linux-gnu");
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(diagnostic),
            "{out:?}"
        );
    }
    w.put("inputs/distribution.toml", RELEASE);
    let stop = r#"termination = "runtime-stop"
stop = {family="runtime-v1",code="integer-overflow",source="app/measure.ceru",line=1,column=1}"#;
    w.put(
        "inputs/cases.toml",
        &CASES.replacen("termination = \"normal\"", stop, 1),
    );
    let out = invoke(&w, "x86_64-unknown-linux-gnu");
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("requires normal termination"));
}
