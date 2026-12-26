use super::{Output, Path, Workspace, fs, project_check::project};

const MANIFEST: &str = include_str!("../../examples/project/Cerune.toml");
const ACCESS: [&str; 4] = ["--manifest", "Cerune.toml", "--allow-read", "."];

fn run(w: &Workspace, name: &str) -> Output {
    let mut args = vec![name];
    args.extend(ACCESS);
    w.cli("project", Path::new("run"), &args)
}

fn rejected(out: Output, reason: &str, fix: &str, position: &str) {
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr).replace('\\', "/");
    for part in [reason, fix, position] {
        assert!(err.contains(part), "expected {part} in {err}");
    }
}

#[test]
fn list_reports_explicit_policy_and_validates_it_without_sources() {
    let w = Workspace::new();
    let list = || {
        w.cli(
            "project",
            Path::new("list"),
            &["--manifest", "Cerune.toml", "--json"],
        )
    };
    w.put("Cerune.toml", MANIFEST);
    let report: serde_json::Value = serde_json::from_slice(&list().stdout).unwrap();
    assert!(report.get("syntax").is_none());

    for policy in ["optional", "required", "forbidden"] {
        w.put(
            "Cerune.toml",
            &format!("{MANIFEST}\n[syntax]\nlet = \"{policy}\"\n"),
        );
        let out = list();
        assert!(out.status.success(), "{out:?}");
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["syntax"]["let"], policy);
    }
    w.put("Cerune.toml", &format!("{MANIFEST}\n[syntax]\n"));
    let report: serde_json::Value = serde_json::from_slice(&list().stdout).unwrap();
    assert_eq!(report["syntax"]["let"], "optional");
    let reject = |text: &str| {
        w.put("Cerune.toml", text);
        let out = list();
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("invalid project manifest"));
    };
    for invalid in ["syntax = []", "syntax = [\"required\"]"] {
        reject(&format!("{invalid}\n{MANIFEST}"));
    }
    for invalid in [
        "[syntax]\nlet = { required = {} }",
        "[syntax.let.required]",
        "[syntax]\nlet = \"show\"",
        "[syntax]\nlet = true",
        "[syntax]\nlett = \"required\"",
        "[syntax]\nlet = \"required\"\nlet = \"forbidden\"",
    ] {
        reject(&format!("{MANIFEST}\n{invalid}\n"));
    }
}

#[test]
fn project_let_checks_the_prefix_and_preserves_each_division_site() {
    let w = project();
    for policy in ["optional", "required", "forbidden"] {
        w.put(
            "Cerune.toml",
            &format!("{MANIFEST}\n[syntax]\nlet = \"{policy}\"\n"),
        );
        for binding in [
            "x: = 0;",
            "x: infer = 0;",
            "let x: = 0;",
            "let x: infer = 0;",
        ] {
            let line = format!("    {binding} print(7); print(1 / x); print(99);");
            let code = format!("fn main() -> void {{\n{line}\n}}\n");
            let input = w.put("src/main.ceru", &code);
            let out = run(&w, "count");
            match (policy, binding.starts_with("let ")) {
                ("required", false) => rejected(
                    out,
                    "project requires 'let'",
                    "--let show",
                    "src/main.ceru:2:5",
                ),
                ("forbidden", true) => rejected(
                    out,
                    "project forbids 'let'",
                    "--let hide",
                    "src/main.ceru:2:5",
                ),
                _ => {
                    assert!(!out.status.success(), "{out:?}");
                    assert_eq!(out.stdout, b"7\n");
                    let column = line.find("1 / x").unwrap() + 1;
                    let err = String::from_utf8_lossy(&out.stderr);
                    assert!(
                        err.contains(&format!("division-by-zero at 2:{column}")),
                        "{err}"
                    );
                }
            }
            assert_eq!(fs::read_to_string(input).unwrap(), code);
        }
    }
}

#[test]
fn relative_import_is_checked_before_execution_or_build_and_only_fmt_changes_it() {
    let w = project();
    let source = "pub fn next(value: i64) -> i64 {\n    mut let: = value;\n    let = let + 1;\n    return let;\n}\n";
    let file = w.put("src/counter.ceru", source);
    w.put(
        "Cerune.toml",
        &format!("{MANIFEST}\n[syntax]\nlet = \"required\"\n"),
    );
    let missing = |out| {
        rejected(
            out,
            "project requires 'let'",
            "--let show",
            "src/counter.ceru:2:5 (file=2)",
        )
    };
    missing(w.cli("project", Path::new("check"), &ACCESS));
    missing(run(&w, "count"));

    // Native validates the linker's file path before loading the application.
    w.put("unused-linker", "");
    for route in ["ir", "vm", "native"] {
        let mut args = vec![route, "count"];
        args.extend(ACCESS);
        if route == "native" {
            args.extend([
                "--target",
                "x86_64-unknown-linux-gnu",
                "--linker",
                "unused-linker",
            ]);
        } else {
            args.push("--include-sources");
        }
        args.extend(["-o", route]);
        missing(w.cli("project", Path::new("build"), &args));
        assert!(!w.0.join(route).exists());
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), source);
    let standalone = w.cli("run", Path::new("src/main.ceru"), &[]);
    assert!(standalone.status.success(), "{standalone:?}");
    assert_eq!(standalone.stdout, b"5\n");

    let fix = |style: &str| {
        let out = w.cli("fmt", &file, &["--let", style, "--write"]);
        assert!(out.status.success(), "{out:?}");
        let out = run(&w, "count");
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, standalone.stdout);
    };
    fix("show");
    w.put(
        "Cerune.toml",
        &format!("{MANIFEST}\n[syntax]\nlet = \"forbidden\"\n"),
    );
    rejected(
        run(&w, "count"),
        "project forbids 'let'",
        "--let hide",
        "src/counter.ceru:2:5 (file=2)",
    );
    fix("hide");
    assert!(fs::read_to_string(&file).unwrap().contains("mut let:"));
}

#[test]
fn loop_bindings_and_binding_else_use_the_same_rule() {
    let w = project();
    w.put(
        "Cerune.toml",
        &format!("{MANIFEST}\n[syntax]\nlet = \"required\"\n"),
    );
    let valid = r#"import "std:num" as num;
fn main() -> void {
    let num::ParseI64::Value { value: n } = num::parse_i64("2") else { return; };
    for (let mut i: i64 = 0; i < 1; i = i + 1) {
        for (let index: i64, let value: infer in [n]) { print(value + index); }
    }
}"#;
    let compact = valid.replace("index: i64, let value: infer", "index:, let value:");
    for (valid, element) in [(valid, "5:30"), (compact.as_str(), "5:26")] {
        w.put("src/main.ceru", valid);
        let out = run(&w, "count");
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"2\n");
        for (binding, position) in [
            ("num::", "3:5"),
            ("mut i", "4:10"),
            ("index:", "5:14"),
            ("value:", element),
        ] {
            w.put(
                "src/main.ceru",
                &valid.replace(&format!("let {binding}"), binding),
            );
            rejected(
                run(&w, "count"),
                "project requires 'let'",
                "--let show",
                &format!("src/main.ceru:{position} (file=1)"),
            );
        }
    }
}

#[test]
fn root_policy_stops_at_package_imports_including_their_relative_imports() {
    let w = Workspace::new();
    let manifest = include_str!("../../examples/project_dependencies/Cerune.toml");
    w.put(
        "Cerune.toml",
        &format!("{manifest}\n[syntax]\nlet = \"forbidden\"\n"),
    );
    let main = "import \"pkg:units::degrees\" as d;\nfn main() -> void {\n    n: = d::read(); print(n);\n}";
    w.put("src/main.ceru", main);
    w.put(
        "packages/temperature/Cerune.toml",
        include_str!("../../examples/project_dependencies/packages/temperature/Cerune.toml"),
    );
    w.put("packages/temperature/src/degrees.ceru", "import \"sensor.ceru\" as sensor; pub fn read() -> i64 { let n: = sensor::read(); return n; }");
    w.put(
        "packages/temperature/src/sensor.ceru",
        "pub fn read() -> i64 { let value: = 20; return value; }",
    );
    let out = run(&w, "report");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"20\n");
    w.put("src/main.ceru", &main.replace("n: =", "let n: ="));
    rejected(
        run(&w, "report"),
        "project forbids 'let'",
        "--let hide",
        "src/main.ceru:3:5 (file=1)",
    );
}
