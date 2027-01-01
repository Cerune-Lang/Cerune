use super::*;

fn session(w: &Workspace, input: &str) -> Output {
    let file = w.put("session.txt", input);
    process::bounded_output_with_stdin(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .arg("repl")
            .current_dir(&w.0),
        &w.0,
        "repl",
        Duration::from_secs(30),
        fs::File::open(file).unwrap().into(),
    )
    .unwrap()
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
            let saved = w.cli("run", &w.put("program.ceru", &program), &[]);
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
    let file = w.cli("run", &w.put("division.ceru", source), &[]);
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
    let lib = w.put("lib.ceru", "pub fn answer() -> i64 { return 42; }");
    let out = session(&w, "import \"lib.ceru\" as lib;\nprint(lib::answer());");
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let out = session(&w, &" ".repeat(1024 * 1024 + 1));
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let out = w.cli("repl", &lib, &[]);
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
}
