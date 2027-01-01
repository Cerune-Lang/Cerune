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
        assert_eq!(report["syntax"]["infer"], "optional");
        w.put(
            "Cerune.toml",
            &format!("{MANIFEST}\n[syntax]\ninfer = \"{policy}\"\n"),
        );
        let report: serde_json::Value = serde_json::from_slice(&list().stdout).unwrap();
        assert_eq!(report["syntax"]["let"], "optional");
        assert_eq!(report["syntax"]["infer"], policy);
    }
    w.put("Cerune.toml", &format!("{MANIFEST}\n[syntax]\n"));
    let report: serde_json::Value = serde_json::from_slice(&list().stdout).unwrap();
    assert_eq!(report["syntax"]["let"], "optional");
    assert_eq!(report["syntax"]["infer"], "optional");
    assert_eq!(report["syntax"]["blocks"], "either");
    assert_eq!(report["syntax"]["conditions"], "either");
    assert_eq!(report["syntax"]["function_bodies"], "either");
    for bodies in ["block", "expression", "either"] {
        w.put(
            "Cerune.toml",
            &format!("{MANIFEST}\n[syntax]\nfunction_bodies = '{bodies}'\n"),
        );
        let report: serde_json::Value = serde_json::from_slice(&list().stdout).unwrap();
        assert_eq!(report["syntax"]["function_bodies"], bodies);
    }
    for conditions in ["parenthesized", "bare", "either"] {
        w.put(
            "Cerune.toml",
            &format!("{MANIFEST}\n[syntax]\nconditions = '{conditions}'\n"),
        );
        let report: serde_json::Value = serde_json::from_slice(&list().stdout).unwrap();
        assert_eq!(report["syntax"]["conditions"], conditions);
    }
    for blocks in ["braces", "indent", "either"] {
        w.put(
            "Cerune.toml",
            &format!("{MANIFEST}\n[syntax]\nblocks = '{blocks}'\n"),
        );
        let report: serde_json::Value = serde_json::from_slice(&list().stdout).unwrap();
        assert_eq!(report["syntax"]["blocks"], blocks);
    }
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
        "[syntax]\nblocks = 'optional'",
        "[syntax]\nblocks = 'braces'\nblocks = 'indent'",
        "[syntax]\nblocks = { indent = {} }",
        "[syntax]\nblocks = false",
        "[syntax]\nconditions = 'preserve'",
        "[syntax]\nconditions = 'bare'\nconditions = 'either'",
        "[syntax]\nconditions = { bare = {} }",
        "[syntax]\nconditions = true",
        "[syntax]\nfunction_bodies = 'preserve'",
        "[syntax]\nfunction_bodies = 'expression'\nfunction_bodies = 'block'",
        "[syntax]\nfunction_bodies = { block = {} }",
        "[syntax]\nfunction_bodies = false",
        "[syntax]\ninfer = { required = {} }",
        "[syntax.infer.forbidden]",
        "[syntax]\ninfer = \"show\"",
        "[syntax]\ninfer = true",
        "[syntax]\ninfer = \"required\"\ninfer = \"optional\"",
        "[syntax]\nlet = \"required\"\nlet = \"forbidden\"",
    ] {
        reject(&format!("{MANIFEST}\n{invalid}\n"));
    }
}

#[test]
fn project_spelling_checks_both_words_and_preserves_each_division_site() {
    let w = project();
    let policies = ["optional", "required", "forbidden"];
    for prefix in policies {
        for inference in policies {
            w.put(
                "Cerune.toml",
                &format!("{MANIFEST}\n[syntax]\nlet = \"{prefix}\"\ninfer = \"{inference}\"\n"),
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
                match (
                    prefix,
                    binding.starts_with("let "),
                    inference,
                    binding.contains("infer"),
                ) {
                    ("required", false, _, _) => rejected(
                        out,
                        "project requires 'let'",
                        "--let show",
                        "src/main.ceru:2:5",
                    ),
                    ("forbidden", true, _, _) => rejected(
                        out,
                        "project forbids 'let'",
                        "--let hide",
                        "src/main.ceru:2:5",
                    ),
                    (_, _, "required", false) => rejected(
                        out,
                        "project requires 'infer'",
                        "--infer show",
                        &format!("src/main.ceru:2:{}", line.find(':').unwrap() + 1),
                    ),
                    (_, _, "forbidden", true) => rejected(
                        out,
                        "project forbids 'infer'",
                        "--infer hide",
                        &format!("src/main.ceru:2:{}", line.find("infer").unwrap() + 1),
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
}

#[test]
fn function_body_policy_points_to_the_first_edit_in_the_imported_source() {
    let w = project();
    w.put(
        "src/main.ceru",
        "import \"math.ceru\" as math;\nfn main() -> void:\n    print(math::answer());\n",
    );
    for (policy, form, reason) in [
        (
            "expression",
            "{ return 42; }",
            "requires an expression body",
        ),
        (
            "expression",
            ":\n    return 42;",
            "requires an expression body",
        ),
        ("block", "=> 42;", "requires a return block"),
    ] {
        let source = format!("pub fn answer() -> i64 {form}\n");
        let file = w.put("src/math.ceru", &source);
        w.put(
            "Cerune.toml",
            &format!("{MANIFEST}\n[syntax]\nfunction_bodies = '{policy}'\nblocks = 'indent'\n"),
        );
        rejected(
            run(&w, "count"),
            reason,
            &format!("--function-bodies {policy}"),
            "src/math.ceru:1:24",
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), source);
        let out = w.cli(
            "project",
            Path::new("fmt"),
            &[
                "src/math.ceru",
                "--manifest",
                "Cerune.toml",
                "--allow-read",
                ".",
                "--write",
            ],
        );
        assert!(out.status.success(), "{out:?}");
        let out = run(&w, "count");
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"42\n");
    }
}

#[test]
fn condition_policy_selects_the_first_conflict_and_allows_required_grouping() {
    let w = project();
    for (policy, test, reason) in [
        ("parenthesized", "(true) && (false)", "requires parentheses"),
        ("bare", "((true))", "requires a bare condition"),
    ] {
        w.put(
            "Cerune.toml",
            &format!("{MANIFEST}\n[syntax]\nconditions = '{policy}'\nlet = 'required'\n"),
        );
        let input = w.put(
            "src/main.ceru",
            &format!("fn main() -> void {{\n    if {test} {{ a: = 1; }}\n}}"),
        );
        rejected(
            run(&w, "count"),
            reason,
            &format!("--conditions {policy}"),
            "src/main.ceru:2:8",
        );
        assert!(w.cli("run", &input, &[]).status.success());
        w.put(
            "src/main.ceru",
            "type Flag { yes: bool }\nfn main() -> void { if (Flag { yes: true }.yes) { print(7); } }",
        );
        assert_eq!(run(&w, "count").stdout, b"7\n");
    }
}

#[test]
fn project_requires_the_selected_blocks_only_in_its_own_sources() {
    let w = project();
    let code =
        "import \"counter.ceru\" as counter;\nfn main() -> void:\n    print(counter::next(4));\n";
    w.put("src/main.ceru", code);
    w.put(
        "src/counter.ceru",
        "pub fn next(x: i64) -> i64 { if true { print(0); } return x + 1; }\n",
    );
    for (policy, reason, fix, at) in [
        (
            "indent",
            "requires indentation",
            "--blocks indent",
            "src/counter.ceru:1:28",
        ),
        (
            "braces",
            "requires braces",
            "--blocks braces",
            "src/main.ceru:2:18",
        ),
    ] {
        w.put(
            "Cerune.toml",
            &format!("{MANIFEST}\n[syntax]\nblocks = '{policy}'\n"),
        );
        rejected(run(&w, "count"), reason, fix, at);
        let standalone = w.cli("run", Path::new("src/main.ceru"), &[]);
        assert_eq!(standalone.stdout, b"0\n5\n", "{standalone:?}");
    }
    w.put(
        "Cerune.toml",
        &format!("{MANIFEST}\n[syntax]\nblocks = 'either'\n"),
    );
    assert_eq!(run(&w, "count").stdout, b"0\n5\n");
    w.put(
        "Cerune.toml",
        &format!("{MANIFEST}\n[syntax]\nblocks = 'indent'\nlet = 'required'\n"),
    );
    w.put(
        "src/main.ceru",
        "fn main() -> void:\n    for (v: in [1, 2]) { print(v); }\n",
    );
    rejected(
        run(&w, "count"),
        "requires 'let'",
        "--let show",
        "src/main.ceru:2:10",
    );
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
fn infer_policy_checks_outer_tuple_and_each_loop_declaration() {
    let w = project();
    let explicit = r#"import "std:num" as num;
fn main() -> void {
    let num::ParseI64::Value { value: n } = num::parse_i64("2") else { return; };
    let infer: i64 = n;
    (a, (_, b)): infer = (infer, (false, 3));
    let values: [i64] = array_copy([a + b]);
    for (mut i: infer = 0; i < 1; i = i + 1) {
        for (index: infer, reading: infer in borrow values[0 .. 1]) { print(index + reading); }
    }
}"#;
    let compact = explicit.replace(": infer", ":");
    for (policy, source, written, replacement, reason, hint) in [
        (
            "required",
            explicit,
            ": infer",
            ":",
            "project requires 'infer'",
            "--infer show",
        ),
        (
            "forbidden",
            compact.as_str(),
            ":",
            ": infer",
            "project forbids 'infer'",
            "--infer hide",
        ),
    ] {
        w.put(
            "Cerune.toml",
            &format!("{MANIFEST}\n[syntax]\ninfer = \"{policy}\"\n"),
        );
        w.put("src/main.ceru", source);
        let out = run(&w, "count");
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"5\n");

        for binding in ["(a, (_, b))", "mut i", "index", "reading"] {
            let header = format!("{binding}{written}");
            let prefix = &source[..source.find(&header).unwrap() + binding.len()];
            let bad = source.replace(&header, &format!("{binding}{replacement}"));
            w.put("src/main.ceru", &bad);
            let line = prefix.lines().count();
            let column = prefix.rsplit('\n').next().unwrap().len()
                + if policy == "required" { 1 } else { 3 };
            rejected(
                run(&w, "count"),
                reason,
                hint,
                &format!("src/main.ceru:{line}:{column} "),
            );
        }
    }
}

#[test]
fn first_spelling_error_follows_source_order_and_standalone_accepts_both() {
    let w = project();
    w.put(
        "Cerune.toml",
        &format!("{MANIFEST}\n[syntax]\nlet='required'\ninfer='required'\n"),
    );
    let source = "fn main() -> void {\n    let x: = 2; y: infer = x; print(y);\n}";
    let file = w.put("src/main.ceru", source);
    rejected(
        w.cli("project", Path::new("check"), &ACCESS),
        "project requires 'infer'",
        "--infer show",
        "src/main.ceru:2:10 (file=1)",
    );
    let out = w.cli("run", &file, &[]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"2\n");
    assert_eq!(fs::read_to_string(file).unwrap(), source);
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
        &format!("{manifest}\n[syntax]\nlet = \"forbidden\"\ninfer = \"forbidden\"\nblocks = \"indent\"\n"),
    );
    let main =
        "import \"pkg:units::degrees\" as d;\nfn main() -> void:\n    n: = d::read(); print(n);\n";
    w.put("src/main.ceru", main);
    w.put(
        "packages/temperature/Cerune.toml",
        include_str!("../../examples/project_dependencies/packages/temperature/Cerune.toml"),
    );
    w.put("packages/temperature/src/degrees.ceru", "import \"sensor.ceru\" as sensor; pub fn read() -> i64 { let n: infer = sensor::read(); return n; }");
    w.put(
        "packages/temperature/src/sensor.ceru",
        "pub fn read() -> i64 { let value: infer = 20; return value; }",
    );
    let out = run(&w, "report");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"20\n");

    let locked = manifest.replace("[project]", "[project]\nlock-dependencies = true");
    let path = w.put(
        "Cerune.toml",
        &format!(
            "{locked}\n[syntax]\nlet = \"forbidden\"\ninfer = \"forbidden\"\nblocks = \"indent\"\n"
        ),
    );
    let mut args = ACCESS.to_vec();
    args.extend(["-o", "Cerune.lock"]);
    // The lock contains dependency libraries. Only the subsequent app run
    // reads the entry and enforces its block spelling.
    w.put(
        "src/main.ceru",
        &format!("{} }}", main.replace("void:", "void {")),
    );
    let lock = w.cli("project", Path::new("lock"), &args);
    assert!(lock.status.success(), "{lock:?}");
    rejected(
        run(&w, "report"),
        "requires indentation",
        "--blocks indent",
        "src/main.ceru:2:19",
    );
    w.put("src/main.ceru", main);
    let out = run(&w, "report");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"20\n");

    let list = cerune_lang::project::read_targets(&path).unwrap();
    let edited = main.replace("n: =", "n: infer =");
    let mut revisions = std::collections::BTreeMap::from([(
        "packages/temperature/src/sensor.ceru".into(),
        "unsaved dependency",
    )]);
    let (_, error) = list
        .diagnose_target(&path, &w.0, "report", &revisions)
        .unwrap();
    assert!(error.is_none(), "{error:?}");
    revisions.insert("src/main.ceru".into(), edited.as_str());
    let (sources, error) = list
        .diagnose_target(&path, &w.0, "report", &revisions)
        .unwrap();
    let error = error.unwrap();
    assert!(error.message().contains("--infer hide"));
    let span = error.primary_span().unwrap();
    let text = sources.get(span.source_id()).unwrap().text();
    assert_eq!(text, edited);
    assert_eq!(&text[span.start()..span.end()], "infer");
    assert_eq!(fs::read_to_string(w.0.join("src/main.ceru")).unwrap(), main);

    w.put("src/main.ceru", &main.replace("n: =", "let n: ="));
    rejected(
        run(&w, "report"),
        "project forbids 'let'",
        "--let hide",
        "src/main.ceru:3:5 (file=1)",
    );
}
