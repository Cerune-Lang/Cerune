use super::*;

fn cli(w: &Workspace, args: &[&str], input: &str) -> Output {
    let stdin = if input.is_empty() {
        std::process::Stdio::null()
    } else {
        fs::File::open(w.put("session.txt", input)).unwrap().into()
    };
    let config = w.0.join("config");
    process::bounded_output_with_stdin(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .args(args)
            .env("LOCALAPPDATA", &config)
            .env("XDG_CONFIG_HOME", &config)
            .current_dir(&w.0),
        &w.0,
        args[0],
        Duration::from_secs(30),
        stdin,
    )
    .unwrap()
}

fn session(w: &Workspace, input: &str) -> Output {
    cli(w, &["repl"], input)
}

fn syntax(w: &Workspace, args: &[&str]) -> Output {
    cli(w, &[&["repl", "syntax"][..], args].concat(), "")
}

fn success(out: Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

const FREEFORM: [&str; 5] = ["optional", "optional", "either", "either", "either"];
const INDENTED: [&str; 5] = ["required", "forbidden", "indent", "bare", "expression"];

fn show(w: &Workspace) -> [String; 5] {
    let text = success(syntax(w, &["show"]));
    let settings: toml::Table = toml::from_str(&text).unwrap();
    let fields = settings["syntax"].as_table().unwrap();
    let keys = ["let", "infer", "blocks", "conditions", "function_bodies"];
    assert_eq!(fields.len(), keys.len());
    keys.map(|key| fields[key].as_str().unwrap().to_owned())
}

fn set(w: &Workspace, [prefix, infer, blocks, conditions, bodies]: [&str; 5]) {
    success(syntax(
        w,
        &[
            "set",
            "--let",
            prefix,
            "--infer",
            infer,
            "--blocks",
            blocks,
            "--conditions",
            conditions,
            "--function-bodies",
            bodies,
        ],
    ));
}

#[test]
fn syntax_settings_persist_across_commands_and_reset_to_freeform() {
    let w = Workspace::new();
    assert_eq!(show(&w), FREEFORM);
    set(&w, INDENTED);
    assert_eq!(show(&w), INDENTED);
    success(syntax(&w, &["set", "--blocks", "braces"]));
    assert_eq!(
        show(&w),
        ["required", "forbidden", "braces", "bare", "expression"]
    );

    let path = w.0.join("config/cerune/repl-syntax.toml");
    let saved = fs::read(&path).unwrap();
    for args in [
        &["set"][..],
        &["set", "--infer"],
        &["set", "--unknown", "required"],
        &["set", "--let", "optional", "--blocks", "preserve"],
        &["set", "--blocks", "indent", "--blocks", "either"],
        &["reset", "--let"],
    ] {
        let out = syntax(&w, args);
        assert!(!out.status.success(), "{args:?} {out:?}");
        assert_eq!(fs::read(&path).unwrap(), saved, "{args:?}");
    }
    success(syntax(&w, &["reset"]));
    assert_eq!(show(&w), FREEFORM);
    let mixed = "let x: infer = 1; y: = 2; print(x + y);";
    assert_eq!(success(session(&w, mixed)), "3\n");
}

#[test]
fn simultaneous_updates_preserve_every_unspecified_setting() {
    let w = Workspace::new();
    let options = [
        "--let",
        "--infer",
        "--blocks",
        "--conditions",
        "--function-bodies",
    ];
    let start = std::sync::Barrier::new(options.len());
    std::thread::scope(|scope| {
        for (key, value) in options.into_iter().zip(INDENTED) {
            let (w, start) = (&w, &start);
            scope.spawn(move || {
                start.wait();
                success(syntax(w, &["set", key, value]));
            });
        }
    });
    assert_eq!(show(&w), INDENTED);
}

#[test]
fn unreadable_profiles_stop_before_execution_and_reset_recovers_the_session() {
    let w = Workspace::new();
    let path = "config/cerune/repl-syntax.toml";
    assert_eq!(show(&w), FREEFORM);
    assert!(
        !syntax(&w, &["set", "--blocks", "preserve"])
            .status
            .success()
    );
    assert!(!w.0.join("config").exists());
    let neighbor = w.put("config/cerune/other.toml", "saved");
    let mut padded = b"[syntax]\n#".to_vec();
    padded.resize(4096, b' ');
    fs::write(w.0.join(path), &padded).unwrap();
    assert_eq!(show(&w), FREEFORM);
    padded.push(b' ');
    for contents in [
        b"[syntax]\nlet = 'invalid'\n".as_slice(),
        b"[syntax]\nunknown = 'unused'\n",
        b"[syntax]\n#\xff",
        &padded,
    ] {
        let file = w.0.join(path);
        fs::write(&file, contents).unwrap();
        let out = session(&w, "print(99);");
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("cerune repl syntax reset"));
        assert!(!syntax(&w, &["set", "--blocks", "braces"]).status.success());
        assert_eq!(fs::read(&file).unwrap(), contents);
        success(syntax(&w, &["reset"]));
        assert_eq!(show(&w), FREEFORM);
        assert_eq!(fs::read(&neighbor).unwrap(), b"saved");
    }
}

#[cfg(unix)]
#[test]
fn relative_xdg_path_uses_home_instead_of_the_current_project() {
    let w = Workspace::new();
    let home = w.0.join("home");
    let output = process::bounded_output(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .args(["repl", "syntax", "set", "--blocks", "indent"])
            .env("XDG_CONFIG_HOME", "project-config")
            .env("HOME", &home)
            .current_dir(&w.0),
        &w.0,
        "set",
        Duration::from_secs(30),
    )
    .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(home.join(".config/cerune/repl-syntax.toml").is_file());
    assert!(!w.0.join("project-config").exists());
}

#[cfg(unix)]
#[test]
fn repl_settings_preserve_linked_files_and_directories() {
    use std::os::unix::fs::symlink;

    for directory_link in [false, true] {
        let w = Workspace::new();
        let original = w.put("local/repl-syntax.toml", "[syntax]\nlet = 'required'\n");
        let dir = w.0.join("config/cerune");
        if directory_link {
            fs::create_dir(w.0.join("config")).unwrap();
            symlink(original.parent().unwrap(), &dir).unwrap();
        } else {
            fs::create_dir_all(&dir).unwrap();
            symlink(&original, dir.join("repl-syntax.toml")).unwrap();
        }
        for args in [&["show"][..], &["reset"], &["set", "--blocks", "braces"]] {
            assert!(!syntax(&w, args).status.success());
        }
        assert_eq!(
            fs::read_to_string(&original).unwrap(),
            "[syntax]\nlet = 'required'\n"
        );
    }
}

#[test]
fn repl_syntax_checks_only_submissions_and_preserves_results() {
    let w = project_check::project();
    let manifest = concat!(
        include_str!("../../examples/project/Cerune.toml"),
        "\n[syntax]\nblocks = \"braces\"\n"
    );
    let path = w.put("Cerune.toml", manifest);
    let indented = r#"import "std:math" as math;
fn next(n: i64) -> i64 => n + 1;
let value: = next(6);
if value > 0:
    print(math::max(value, 0i64));"#;
    let braced = r#"import "std:math" as math;
fn next(n: i64) -> i64 { return n + 1; }
value: infer = next(6);
if (value > 0) { print(math::max(value, 0i64)); }"#;

    set(&w, INDENTED);
    assert_eq!(success(session(&w, indented)), "7\n");
    w.put("program.ceru", braced);
    assert_eq!(success(cli(&w, &["run", "program.ceru"], "")), "7\n");
    let args = [
        "project",
        "run",
        "count",
        "--manifest",
        "Cerune.toml",
        "--allow-read",
        ".",
    ];
    assert_eq!(success(cli(&w, &args, "")), "5\n");
    set(
        &w,
        ["forbidden", "required", "braces", "parenthesized", "block"],
    );
    assert_eq!(success(session(&w, braced)), "7\n");
    assert_eq!(fs::read_to_string(path).unwrap(), manifest);
}

#[test]
fn run_and_eof_report_repl_syntax_at_the_submitted_line_and_column() {
    let w = Workspace::new();
    set(&w, INDENTED);
    let out = session(
        &w,
        r#"n: = 0;
:reset
print(99);
n: = 1;
:run
let n: infer = 1;
:run
if true { print(99); }
:run
import "std:math" as math;
if (true):
    print(math::max(99i64, 0i64));
:run
let n: = 42;
print(n);
:run
fn answer() -> i64:
    return 99;
print(answer());"#,
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, b"42\n");
    let err = String::from_utf8(out.stderr).unwrap();
    let mut lines = err.lines();
    for (reason, at) in [
        ("REPL requires 'let'", "2:1"),
        ("REPL forbids 'infer'", "1:8"),
        ("REPL requires indentation", "1:9"),
        ("REPL requires a bare condition", "2:4"),
        ("REPL requires an expression body", "1:19"),
    ] {
        let line = lines.next().unwrap_or_default();
        assert!(
            line.contains(reason) && line.contains(at),
            "expected {reason} at {at} in {err}"
        );
    }
    assert_eq!(show(&w), INDENTED);
}

#[test]
fn nested_else_matches_saved_files_after_comments_and_blank_lines() {
    let w = Workspace::new();
    w.put("Cerune.toml", "[syntax]\nblocks = \"braces\"\n");
    for prefix in ["let ", ""] {
        for blocks in [
            "if x == 0:\n    if false:\n        x = 42;\n\n    // inner\n    else:\n        x = 7;",
            "if x == 0 {\n    if false {\n        x = 42;\n    }\n\n    else { x = 7; }\n}",
            "if x == 0 {\n    if false:\n        x = 42;\n    else:\n        x = 7;\n}",
            "if x == 0:\n    if false { x = 42; }\n    else { x = 7; }",
        ] {
            let program = format!(
                "{prefix}mut x: = 0;\n{blocks}\n\nelse if x == 1 {{ x = 2; }}\nelse {{ x = 3; }}\nprint(x);\n"
            );
            w.put("program.ceru", &program);
            let saved = cli(&w, &["run", "program.ceru"], "");
            assert!(saved.status.success(), "{program}\n{saved:?}");
            assert_eq!(saved.stdout, b"7\n");
            let out = session(&w, &format!("{program}:run\n").replace('\n', "\r\n"));
            assert!(out.status.success(), "{program}\n{out:?}");
            assert_eq!(out.stdout, saved.stdout);
            assert!(out.stderr.is_empty());
        }
    }
    let outer = "if true:\n    if false:\n        print(42);\n\nelse:\n    print(7);\nprint(0);";
    let out = session(&w, outer);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"0\n");
}

#[test]
fn commands_leave_each_program_its_own_input_and_state() {
    let w = Workspace::new();
    let out = session(
        &w,
        r#"print(99);
:reset
/* outer /* inner */
:run
:quit
:reset
*/
print(":run");
:run
import "std:io" as io;
print(io::read_line(32));
:run
print(11);
:run
print(99);
:quit
print(98);
"#,
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b":run\nEnd{}\n11\n");
    assert!(out.stderr.is_empty());

    let out = session(&w, "n: = 5; print(n);\n:run\nprint(n);\n:run\nprint(8);");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, b"5\n8\n");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("1:7"),
        "{out:?}"
    );
}

#[test]
fn diagnostics_use_submitted_line_numbers_and_recover_at_the_next_program() {
    let w = Workspace::new();
    let source = "print(7);\n\nif true:\n    // keep the line\n    print(1 / 0);\n";
    w.put("division.ceru", source);
    let file = cli(&w, &["run", "division.ceru"], "");
    let out = session(&w, &format!("{source}:run\nprint(9);\n:run\nif true:"));
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, b"7\n9\n");
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.contains(String::from_utf8_lossy(&file.stderr).trim()),
        "{err}"
    );
    assert!(err.contains("5:11"), "{err}");
    assert!(err.contains("expected an indented statement"), "{err}");
}

#[test]
fn repl_bounds_input_and_rejects_file_imports_and_cli_options() {
    let w = Workspace::new();
    w.put("lib.ceru", "pub fn answer() -> i64 { return 42; }");
    let out = session(&w, "import \"lib.ceru\" as lib;\nprint(lib::answer());");
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let out = session(&w, &" ".repeat(1024 * 1024 + 1));
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let out = cli(&w, &["repl", "lib.ceru"], "");
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
}
