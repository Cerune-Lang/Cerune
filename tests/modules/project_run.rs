use super::{Workspace, project_check::project};
use std::{path::Path, process::Output};

fn run(w: &Workspace, name: &str, grant: &str, args: &[&str]) -> Output {
    let mut options = vec![name, "--manifest", "Cerune.toml", "--allow-read", grant];
    options.extend_from_slice(args);
    w.cli("project", Path::new("run"), &options)
}

#[test]
fn plan_reads_only_the_manifest_and_resolves_the_same_entry_as_run() {
    let w = Workspace::new();
    w.put(
        "Cerune.toml",
        include_str!("../../examples/project/Cerune.toml"),
    );
    let output = w.cli(
        "project",
        Path::new("plan"),
        &["count", "--manifest", "Cerune.toml", "--json"],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(plan["schema"], "cerune-project-run-plan-v1");
    assert_eq!(plan["target"], "count");
    assert_eq!(plan["entry"], "src/main.ceru");
    assert_eq!(plan["route"], "hir");
    assert_eq!(plan["allow_read"], ".");
    assert_eq!(plan["roots"], serde_json::json!(["src", "tests"]));
}

#[test]
fn named_application_shares_ir_output_trace_and_stopping_location() {
    let w = project();
    for (args, expected) in [(&[][..], &b"5\n"[..]), (&["--", "-2"], &b"-1\n"[..])] {
        let named = run(&w, "count", ".", args);
        let file = w.cli("run", Path::new("src/main.ceru"), args);
        assert!(
            named.status.success(),
            "{}",
            String::from_utf8_lossy(&named.stderr)
        );
        assert!(file.status.success());
        assert_eq!(named.stdout, expected);
        assert_eq!(named.stdout, file.stdout);
        assert!(named.stderr.is_empty());
    }
    w.put(
        "src/main.ceru",
        include_str!("../../examples/project/tests/overflow.ceru")
            .replace("../src/counter.ceru", "counter.ceru")
            .as_str(),
    );
    let stopped = run(&w, "count", ".", &["--trace", "stop.jsonl"]);
    assert!(!stopped.status.success());
    assert_eq!(stopped.stdout, b"counting\n");
    let error = String::from_utf8_lossy(&stopped.stderr).replace('\\', "/");
    assert!(error.contains("src/counter.ceru:1:41"), "{error}");
    let standalone = w.cli(
        "run",
        Path::new("src/main.ceru"),
        &["--trace", "standalone.jsonl"],
    );
    assert!(!standalone.status.success());
    assert_eq!(stopped.stdout, standalone.stdout);
    let trace = std::fs::read_to_string(w.0.join("stop.jsonl")).unwrap();
    assert!(trace.contains("integer-overflow"), "{trace}");
    assert_eq!(
        trace,
        std::fs::read_to_string(w.0.join("standalone.jsonl")).unwrap()
    );
}

#[test]
fn project_run_forwards_option_like_arguments_after_the_separator() {
    let w = project();
    w.put(
        "src/main.ceru",
        r#"import "std:env" as env;
fn main() -> void {
    for (mut i: i64 = 0; i < env::arg_count(); i = i + 1) {
        match env::arg(i) {
            env::Argument::Value { text: text } => { print(text); },
            env::Argument::Missing {} => {},
        }
    }
}"#,
    );
    let out = run(
        &w,
        "count",
        ".",
        &["--", "--", "--json", "--allow-read", "日本語", ""],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        out.stdout,
        "--\n--json\n--allow-read\n日本語\n\n".as_bytes()
    );
}

#[test]
fn requires_a_registered_application_and_checks_its_sources_before_execution() {
    let w = project();
    for (name, grant, message) in [
        ("missing", ".", "unknown project target"),
        ("src/main.ceru", ".", "unknown project target"),
        ("count-test", ".", "expected application"),
        ("count", "src", "--allow-read"),
    ] {
        let out = run(&w, name, grant, &[]);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains(message));
    }
    let missing_grant = w.cli(
        "project",
        Path::new("run"),
        &["count", "--manifest", "Cerune.toml"],
    );
    assert!(!missing_grant.status.success());
    w.put(
        "src/counter.ceru",
        "import \"../tests/count.ceru\" as other;",
    );
    let out = run(&w, "count", ".", &[]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot import a project entry"));
}

#[test]
fn selects_a_second_application_by_name_even_when_a_default_exists() {
    let w = project();
    w.put(
        "Cerune.toml",
        &format!(
            "{}\n[targets.second]\nkind = \"application\"\nentry = \"src/second.ceru\"\n",
            include_str!("../../examples/project/Cerune.toml")
        ),
    );
    w.put("src/second.ceru", "fn main() -> void { print(23); }");
    w.put("src/main.ceru", "invalid source in another application");
    let out = run(&w, "second", ".", &[]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, b"23\n");
}

#[test]
fn compiler_source_access_and_application_file_access_use_their_own_grants() {
    let w = project();
    w.put(
        "src/main.ceru",
        r#"import "std:fs" as fs;
fn main() -> void { fs::write_new("out.txt", "hello", 16); }"#,
    );
    let denied = run(&w, "count", ".", &[]);
    assert!(!denied.status.success());
    assert!(!w.0.join("out.txt").exists());
    let allowed = run(&w, "count", ".", &["--file-root", "."]);
    if cfg!(any(windows, target_os = "linux")) {
        assert!(
            allowed.status.success(),
            "{}",
            String::from_utf8_lossy(&allowed.stderr)
        );
        assert_eq!(std::fs::read(w.0.join("out.txt")).unwrap(), b"hello");
    } else {
        assert_eq!(allowed.status.code(), Some(1));
        assert_eq!(
            String::from_utf8_lossy(&allowed.stderr).trim(),
            "cerune: file-v1 operation=connect phase=open-root code=unsupported-platform origin=host"
        );
        assert!(allowed.stdout.is_empty());
        assert!(!w.0.join("out.txt").exists());
    }
}
