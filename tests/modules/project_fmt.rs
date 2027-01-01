use super::{Output, Path, Workspace, fs, project_check::project};

fn run(w: &Workspace, path: &str, grant: &str, options: &[&str]) -> Output {
    let mut args = vec![path, "--manifest", "Cerune.toml", "--allow-read", grant];
    args.extend(options);
    w.cli("project", Path::new("fmt"), &args)
}

fn check_parcel_dispatch(app: &cerune_lang::modules::Compilation) {
    use cerune_lang::ir_executor;
    use std::num::NonZeroU32;

    let mut program = app.to_ir().unwrap();
    program.array_heap_limit = 112;
    let run = |depth| ir_executor::run_with_call_limit(&program, NonZeroU32::new(depth).unwrap());
    assert_eq!(run(2).unwrap(), "1650\n[500, 550, 500]\n1650\n");

    // At depth one the loop has finished, and map_rows is about to call weigh.
    let stop = run(1).unwrap_err();
    assert_eq!(stop.output(), "1650\n");
    let failure = stop.call_failure().unwrap();
    let caller = failure.active()[0].origin.unwrap().span;
    let invoke = failure.attempted().origin.unwrap().span;
    assert_eq!(
        app.sources.slice(caller),
        Some("transform::map_rows(borrow parcels, fn weigh)")
    );
    assert_eq!(
        app.sources.slice(invoke),
        Some("invoke(apply, borrow items[index])")
    );
    assert_eq!(
        app.source_position(invoke).unwrap().0.name(),
        "std:collections::transform"
    );
}

#[test]
fn all_project_syntax_profiles_preserve_call_order() {
    use cerune_lang::{format::format_with_style, ir_executor, modules, project::read_targets};

    const SOURCE: &str = r#"enum Check { Keep { n: i64 }, Skip }
fn record(n: i64) -> i64 { print(n); return n; }
fn add(a: i64, b: i64) -> i64 { return a + b; }
fn keep(n: i64) -> i64 => n;
fn main() -> void:
    let a: = record(1);
    b: infer = (a + 1).record();
    if a < b && (a.record() == 1):
        Check::Keep { n: amount } = Check::Keep { n: b } else { return; };
        print(if (b > a) { keep(add(a, amount)) } else { 0 });
    Check::Keep { n: other } = Check::Skip {} else:
        print(4);
        return;
    print(other);"#;
    let w = project();
    let base = include_str!("../../examples/project/Cerune.toml");
    const PARCELS: &str = include_str!("../../examples/parcel_weights.ceru");
    let mut parcel_sources = std::collections::HashSet::new();
    let words = ["optional", "required", "forbidden"];
    for prefix in words {
        for infer in words {
            for blocks in ["either", "braces", "indent"] {
                for conditions in ["either", "parenthesized", "bare"] {
                    for bodies in ["either", "block", "expression"] {
                        let rules = format!(
                            "[syntax]\nlet = '{prefix}'\ninfer = '{infer}'\nblocks = '{blocks}'\nconditions = '{conditions}'\nfunction_bodies = '{bodies}'\n"
                        );
                        let path = w.put("Cerune.toml", &format!("{base}\n{rules}"));
                        let list = read_targets(&path).unwrap();
                        let syntax = list.syntax.unwrap();
                        let style = syntax.format_style();
                        let text = format_with_style(SOURCE, style).unwrap();
                        assert_eq!(format_with_style(&text, style).unwrap(), text, "{rules}");
                        assert_eq!(
                            text.contains("=> a + b;"),
                            bodies == "expression",
                            "{rules}"
                        );
                        assert_eq!(text.contains("=> n;"), bodies != "block", "{rules}");
                        assert_eq!(text.contains("let a:"), prefix != "forbidden", "{rules}");
                        assert_eq!(text.contains("let b:"), prefix == "required", "{rules}");
                        assert_eq!(text.contains("a: infer"), infer == "required", "{rules}");
                        assert_eq!(text.contains("b: infer"), infer != "forbidden", "{rules}");
                        assert_eq!(text.contains("-> i64:"), blocks == "indent", "{rules}");
                        assert_eq!(text.contains("-> void:"), blocks != "braces", "{rules}");
                        assert_eq!(
                            text.contains("if (a < b"),
                            conditions == "parenthesized",
                            "{rules}"
                        );
                        assert_eq!(text.contains("if (b > a)"), conditions != "bare", "{rules}");
                        assert_eq!(
                            text.contains("let Check::Keep"),
                            prefix == "required",
                            "{rules}"
                        );
                        for (first, expected) in [
                            ("n: b } else:", blocks == "indent"),
                            ("Skip {} else:", blocks != "braces"),
                        ] {
                            assert_eq!(text.contains(first), expected, "{rules}\n{text}");
                        }

                        w.put("src/main.ceru", &text);
                        let app = list.load_application(&path, &w.0, "count").unwrap();
                        let output = ir_executor::run(&app.to_ir().unwrap()).unwrap();
                        assert_eq!(output, "1\n2\n1\n3\n4\n", "{rules}");
                        let repl = modules::from_repl_source(&text, syntax).unwrap();
                        let submitted = ir_executor::run(&repl.to_ir().unwrap()).unwrap();
                        assert_eq!(submitted, output, "{rules}");

                        // The standalone example has top-level statements. Check its spelling
                        // under each profile and execute each distinct source once.
                        let parcels = format_with_style(PARCELS, style).unwrap();
                        let app = modules::from_repl_source(&parcels, syntax).unwrap();
                        if parcel_sources.insert(parcels.clone()) {
                            assert_eq!(format_with_style(&parcels, style).unwrap(), parcels);
                            check_parcel_dispatch(&app);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn project_profiles_keep_borrowed_callback_types_and_ordinary_names() {
    let w = project();
    let file = w.put(
        "src/main.ceru",
        r#"type Record { id: i64 }
type First<T> = fn(borrow[T]) -> T;
fn first<T>(borrow xs: [T]) -> T { return xs[0]; }
fn read<T: Record>(borrow row: T) -> i64 { return row.id; }
fn main() -> void {
    borrow: = [5, 9];
    get: First<i64> = fn first::<i64>;
    row: = Record { id: borrow[0] };
    if row.id > 0 {
        print((invoke(fn read::<Record>, borrow row), invoke(get, borrow borrow[1 .. 2])));
    }
}"#,
    );
    let check_result = || {
        let out = w.cli(
            "project",
            Path::new("run"),
            &["count", "--manifest", "Cerune.toml", "--allow-read", "."],
        );
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"(5, 9)\n");
    };
    check_result();
    let base = include_str!("../../examples/project/Cerune.toml");
    for (words, blocks, conditions, bodies) in [
        ("required", "braces", "parenthesized", "block"),
        ("forbidden", "indent", "bare", "expression"),
    ] {
        let manifest = format!(
            "{base}\n[syntax]\nlet = '{words}'\ninfer = '{words}'\nblocks = '{blocks}'\nconditions = '{conditions}'\nfunction_bodies = '{bodies}'\n"
        );
        w.put("Cerune.toml", &manifest);
        let edited = run(&w, "src/main.ceru", ".", &["--write"]);
        assert!(edited.status.success(), "{edited:?}");
        let text = fs::read_to_string(&file).unwrap();
        for spelling in ["fn(borrow [T])", "borrow[0]", "fn read::<Record>"] {
            assert!(text.contains(spelling), "{spelling}\n{text}");
        }
        let checked = run(&w, "src/main.ceru", ".", &["--check"]);
        assert!(checked.status.success(), "{checked:?}");
        check_result();
    }
}

#[test]
fn inventory_function_bodies_keep_the_failing_addition_in_the_imported_module() {
    use cerune_lang::{
        format::{BlockStyle, ConditionStyle, FunctionBodyStyle, Style, format_with_style},
        modules,
    };
    let w = Workspace::new();
    let stock = include_str!("../../examples/inventory/stock.ceru").replace(
        "[4, 1, 2, -3, -2, 8]",
        "[4, 1, 9223372036854775807, -3, 1, 8]",
    );
    let expected = include_str!("../../examples/inventory/expected/inventory.stdout");
    let prior = expected.split_once("(12,").unwrap().0;
    for function_bodies in [FunctionBodyStyle::Expression, FunctionBodyStyle::Block] {
        let style = Style {
            function_bodies,
            blocks: BlockStyle::Indent,
            conditions: ConditionStyle::Parenthesized,
            ..Style::default()
        };
        let data = format_with_style(&stock, style).unwrap();
        assert_eq!(
            data.contains("=> Total"),
            function_bodies == FunctionBodyStyle::Expression
        );
        w.put("stock.ceru", &data);
        for source in [
            include_str!("../../examples/inventory/loop.ceru"),
            include_str!("../../examples/inventory/fold.ceru"),
        ] {
            let file = w.put("main.ceru", &format_with_style(source, style).unwrap());
            let module = modules::load(&file).unwrap();
            super::route_checks::check_stop(
                &module,
                &module.to_ir().unwrap(),
                "integer-overflow",
                "total.net + change",
                prior,
            );
        }
    }
}

#[test]
fn check_and_preview_match_explicit_edits_on_the_selected_source_only() {
    let w = project();
    let original = include_str!("../../examples/project/Cerune.toml");
    w.put(
        "Cerune.toml",
        &format!(
            "{original}\n[syntax]\nlet = \"forbidden\"\ninfer = \"required\"\nblocks = \"indent\"\n"
        ),
    );
    const BEFORE: &str = "let v:=[\n[1,2],[3,4]];\nprint(v);\n";
    const AFTER: &str = "v: infer = [\n    [1, 2],\n    [3, 4]\n];\nprint(v);\n";
    let file = w.put("src/extra.ceru", BEFORE);
    let other = w.put("src/other.ceru", BEFORE);
    let preview = run(&w, "src/extra.ceru", ".", &[]);
    assert!(preview.status.success(), "{preview:?}");
    assert_eq!(preview.stdout, AFTER.as_bytes());
    let check = run(&w, "src/extra.ceru", ".", &["--check"]);
    assert!(
        !check.status.success() && check.stdout.is_empty(),
        "{check:?}"
    );
    assert!(String::from_utf8_lossy(&check.stderr).contains("needs formatting"));
    assert_eq!(fs::read_to_string(&file).unwrap(), BEFORE);
    for flag in ["--write", "--check", "--write"] {
        let out = run(&w, "src/extra.ceru", ".", &[flag]);
        assert!(out.status.success() && out.stdout.is_empty(), "{out:?}");
        assert_eq!(fs::read_to_string(&file).unwrap(), AFTER);
        assert_eq!(fs::read_to_string(&other).unwrap(), BEFORE);
    }
    let registered = w.put("src/main.ceru", "fn main() -> void {let x: = 2;print(x);}");
    let edited = run(&w, "src/main.ceru", ".", &["--write"]);
    assert!(edited.status.success(), "{edited:?}");
    assert_eq!(
        fs::read_to_string(&registered).unwrap(),
        "fn main() -> void:\n    x: infer = 2;\n    print(x);\n"
    );
    let invalid = "fn main() -> void:\nprint(1);";
    fs::write(&registered, invalid).unwrap();
    let out = run(&w, "src/main.ceru", ".", &["--write"]);
    assert!(!out.status.success());
    assert_eq!(fs::read_to_string(registered).unwrap(), invalid);
}

#[test]
fn rejects_unscoped_sources_aliases_and_conflicting_options_before_saving() {
    let w = project();
    const BEFORE: &str = "let a:=1;\n";
    let original = w.put("outside.ceru", BEFORE);
    let path = w.put("src/invalid.ceru", "let a: = ;");
    let file = w.put("src/valid.ceru", BEFORE);
    for name in [
        "outside.ceru",
        "src/../outside.ceru",
        "src/invalid.ceru",
        "Cerune.toml",
        "src/not.txt",
        "src",
        "./src/valid.ceru",
    ] {
        let out = run(&w, name, ".", &["--write"]);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
    for (grant, options) in [
        ("src", &["--write"][..]),
        (".", &["--check", "--write"]),
        (".", &["--let", "show"]),
    ] {
        let out = run(&w, "src/valid.ceru", grant, options);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
    let alias = w.0.join("src/alias.ceru");
    fs::hard_link(&original, &alias).unwrap();
    assert!(
        !run(&w, "src/alias.ceru", ".", &["--write"])
            .status
            .success()
    );
    assert_eq!(fs::read_to_string(&alias).unwrap(), BEFORE);
    assert_eq!(fs::read_to_string(original).unwrap(), BEFORE);
    assert_eq!(fs::read_to_string(file).unwrap(), BEFORE);
    assert_eq!(fs::read_to_string(path).unwrap(), "let a: = ;");
}

#[cfg(unix)]
#[test]
fn directory_and_file_links_cannot_redirect_a_project_edit() {
    let w = project();
    let file = w.put("other/place.ceru", "x:=0;");
    std::os::unix::fs::symlink("../other", w.0.join("src/linked")).unwrap();
    std::os::unix::fs::symlink("../other/place.ceru", w.0.join("src/file.ceru")).unwrap();
    for name in ["src/linked/place.ceru", "src/file.ceru"] {
        let out = run(&w, name, ".", &["--write"]);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
    assert_eq!(fs::read_to_string(file).unwrap(), "x:=0;");
}
