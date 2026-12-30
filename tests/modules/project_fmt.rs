use super::{Output, Path, Workspace, fs, project_check::project};

fn run(w: &Workspace, path: &str, grant: &str, options: &[&str]) -> Output {
    let mut args = vec![path, "--manifest", "Cerune.toml", "--allow-read", grant];
    args.extend(options);
    w.cli("project", Path::new("fmt"), &args)
}

#[test]
fn all_project_syntax_profiles_preserve_call_order() {
    use cerune_lang::{format::format_with_style, ir_executor, project::read_targets};

    const SOURCE: &str = r#"enum Check { Keep { n: i64 }, Skip }
fn record(n: i64) -> i64 { print(n); return n; }
fn main() -> void:
    let a: = record(1);
    b: infer = (a + 1).record();
    if a < b && (a.record() == 1):
        Check::Keep { n: amount } = Check::Keep { n: b } else { return; };
        print(if (b > a) { a + amount } else { 0 });
    Check::Keep { n: other } = Check::Skip {} else:
        print(4);
        return;
    print(other);"#;
    let w = project();
    let base = include_str!("../../examples/project/Cerune.toml");
    let words = ["optional", "required", "forbidden"];
    for prefix in words {
        for infer in words {
            for blocks in ["either", "braces", "indent"] {
                for conditions in ["either", "parenthesized", "bare"] {
                    let rules = format!(
                        "[syntax]\nlet = '{prefix}'\ninfer = '{infer}'\nblocks = '{blocks}'\nconditions = '{conditions}'\n"
                    );
                    let path = w.put("Cerune.toml", &format!("{base}\n{rules}"));
                    let list = read_targets(&path).unwrap();
                    let style = list.syntax.unwrap().format_style();
                    let text = format_with_style(SOURCE, style).unwrap();
                    assert_eq!(format_with_style(&text, style).unwrap(), text, "{rules}");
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
                }
            }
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
    const BEFORE: &str = "let v:=2;\nprint(v);\n";
    const AFTER: &str = "v: infer = 2;\nprint(v);\n";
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
