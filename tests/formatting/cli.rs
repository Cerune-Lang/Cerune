use super::*;
use cerune_lang::format::{LetStyle, format};

#[test]
fn formatter_cli_defaults_to_stdout_and_requires_explicit_file_writes() {
    let w = Workspace::new();
    let source = "// keep\r\nmut x:i64=1;print(x);\r\n";
    let input = w.put("format.ceru", source);
    let text = format(source, LetStyle::Show).unwrap();
    let out = w.cli("fmt", &input, &["--let", "show"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, text.as_bytes());
    assert_eq!(fs::read_to_string(&input).unwrap(), source);
    let check = w.cli("fmt", &input, &["--check", "--let", "show"]);
    assert_eq!(check.status.code(), Some(1));
    assert!(check.stdout.is_empty());
    assert_eq!(fs::read_to_string(&input).unwrap(), source);
    let output = w.put("other.ceru", "previous");
    assert!(
        w.cli(
            "fmt",
            &input,
            &["--let", "show", "-o", output.to_str().unwrap()]
        )
        .status
        .success()
    );
    assert_eq!(fs::read_to_string(output).unwrap(), text);
    assert!(
        w.cli("fmt", &input, &["--let", "show", "--write"])
            .status
            .success()
    );
    assert_eq!(fs::read_to_string(&input).unwrap(), text);
    assert!(
        w.cli("fmt", &input, &["--let", "show", "--check"])
            .status
            .success()
    );
    assert!(w.cli("run", &input, &[]).status.success());
    assert!(
        !fs::read_dir(&w.0).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains(".tmp"))
    );
}

#[test]
fn formatter_errors_preserve_input_and_output_and_do_not_load_imports() {
    let w = Workspace::new();
    let output = w.put("saved.ceru", "keep");
    let input = w.put("source.ceru", "let missing=1;");
    for args in [
        vec!["--write"],
        vec!["-o", output.to_str().unwrap()],
        vec!["--let", "bad"],
        vec!["--blocks", "bad"],
        vec!["--blocks", "indent", "--blocks", "braces"],
        vec!["--write", "--check"],
        vec!["--let", "show", "--let", "hide"],
    ] {
        let out = w.cli("fmt", &input, &args);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert_eq!(fs::read_to_string(&input).unwrap(), "let missing=1;");
        assert_eq!(fs::read_to_string(&output).unwrap(), "keep");
    }
    let unterminated = "print(1);\r\n/* outer /* 港 */";
    fs::write(&input, unterminated).unwrap();
    for args in [vec!["--write"], vec!["-o", output.to_str().unwrap()]] {
        let out = w.cli("fmt", &input, &args);
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("unterminated block comment"));
        assert_eq!(fs::read_to_string(&input).unwrap(), unterminated);
        assert_eq!(fs::read_to_string(&output).unwrap(), "keep");
    }
    fs::write(&input, [255, 0]).unwrap();
    assert!(
        !w.cli("fmt", &input, &["-o", output.to_str().unwrap()])
            .status
            .success()
    );
    assert_eq!(fs::read(&input).unwrap(), [255, 0]);
    assert_eq!(fs::read_to_string(&output).unwrap(), "keep");
    fs::write(
        &input,
        " ".repeat(cerune_lang::modules::LoadLimits::default().max_file_bytes + 1),
    )
    .unwrap();
    assert!(!w.cli("fmt", &input, &["--write"]).status.success());
    let source = "import \"not-downloaded.ceru\" as other; pub fn f()->i64{return other::value();}";
    fs::write(&input, source).unwrap();
    let out = w.cli("fmt", &input, &[]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(fs::read_to_string(&input).unwrap(), source);
}

#[test]
fn condition_style_preview_check_write_and_nesting_failure() {
    let w = Workspace::new();
    let original = "if a && (b || c) {\n    print(1);\n}\n";
    let wrapped = "if (a && (b || c)) {\n    print(1);\n}\n";
    let input = w.put("conditions.ceru", original);
    let run = |options: &[&str]| w.cli("fmt", &input, options);
    for args in [
        &["--conditions"][..],
        &["--conditions", "either"],
        &["--conditions", "bare", "--conditions", "parenthesized"],
    ] {
        let error = run(args);
        assert!(
            !error.status.success() && error.stdout.is_empty(),
            "{error:?}"
        );
        assert!(String::from_utf8_lossy(&error.stderr).contains("--conditions"));
    }
    assert_eq!(run(&[]).stdout, original.as_bytes());
    assert_eq!(
        run(&["--conditions", "preserve"]).stdout,
        original.as_bytes()
    );
    assert_eq!(
        run(&["--conditions", "parenthesized"]).stdout,
        wrapped.as_bytes()
    );
    assert!(
        !run(&["--conditions", "parenthesized", "--check"])
            .status
            .success()
    );
    assert_eq!(fs::read_to_string(&input).unwrap(), original);
    assert!(
        run(&["--conditions", "parenthesized", "--write"])
            .status
            .success()
    );
    assert!(
        run(&["--conditions", "parenthesized", "--check"])
            .status
            .success()
    );
    assert_eq!(run(&["--conditions", "bare"]).stdout, original.as_bytes());
    assert_eq!(fs::read_to_string(&input).unwrap(), wrapped);

    let depth = cerune_lang::parser::MAX_SYNTAX_NESTING - 1;
    let deep = format!(
        "if !{}false{} {{ print(7); }}",
        "(".repeat(depth),
        ")".repeat(depth)
    );
    fs::write(&input, &deep).unwrap();
    assert!(run(&[]).status.success());
    let out = run(&["--conditions", "parenthesized", "--write"]);
    assert!(!out.status.success());
    let diagnostic = String::from_utf8_lossy(&out.stderr);
    assert!(
        diagnostic.contains("cannot add condition parentheses"),
        "{diagnostic}"
    );
    assert!(diagnostic.contains("nesting"), "{diagnostic}");
    assert_eq!(fs::read_to_string(&input).unwrap(), deep);
}

#[test]
fn function_body_style_respects_explicit_writes_and_original_error_positions() {
    let w = Workspace::new();
    let block =
        "fn quotient(n: i64) -> i64 {\n    return 9 / n;\n}\nprint(7);\nprint(quotient(0));\n";
    let short = "fn quotient(n: i64) -> i64 => 9 / n;\nprint(7);\nprint(quotient(0));\n";
    let indent = "fn quotient(n: i64) -> i64:\n    return 9 / n;\nprint(7);\nprint(quotient(0));\n";
    let path = w.put("quotient.ceru", block);
    let fmt = |args: &[&str]| w.cli("fmt", &path, args);
    for args in [
        &["--function-bodies"][..],
        &["--function-bodies", "either"],
        &[
            "--function-bodies",
            "expression",
            "--function-bodies",
            "block",
        ],
    ] {
        let out = fmt(args);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("--function-bodies"));
    }
    assert_eq!(
        fmt(&["--function-bodies", "preserve"]).stdout,
        block.as_bytes()
    );
    assert_eq!(
        fmt(&["--function-bodies", "expression"]).stdout,
        short.as_bytes()
    );
    assert!(
        !fmt(&["--function-bodies", "expression", "--check"])
            .status
            .success()
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), block);
    assert!(
        fmt(&["--function-bodies", "expression", "--write"])
            .status
            .success()
    );
    assert!(
        fmt(&["--function-bodies", "expression", "--check"])
            .status
            .success()
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), short);
    assert_eq!(
        fmt(&["--function-bodies", "block"]).stdout,
        block.as_bytes()
    );
    assert_eq!(
        fmt(&["--function-bodies", "block", "--blocks", "indent"]).stdout,
        indent.as_bytes()
    );
    for text in [short, block, indent] {
        let file = w.put("saved.ceru", text);
        let module = modules::load(&file).unwrap();
        super::route_checks::check_stop(
            &module,
            &module.to_ir().unwrap(),
            "division-by-zero",
            "9 / n",
            "7\n",
        );
    }
}

#[test]
fn formatted_failures_refer_to_their_own_source_positions() {
    let w = Workspace::new();
    let before = "// original\nif true { let x: =0; /* 港\r\n/* nested */ */ print(7);print(1/x);print(99); }";
    let after = format(before, LetStyle::Hide).unwrap();
    let explicit = before.replace(": =", ": infer =");
    let mut spans = vec![];
    let hidden_explicit = format(&explicit, LetStyle::Hide).unwrap();
    let input = w.put("input.ceru", before);
    let indented = w.cli(
        "fmt",
        &input,
        &[
            "--blocks",
            "indent",
            "--let",
            "hide",
            "--conditions",
            "parenthesized",
        ],
    );
    assert!(indented.status.success(), "{indented:?}");
    let indented = String::from_utf8(indented.stdout).unwrap();
    assert!(indented.contains("if (true):\n    x: = 0;"), "{indented}");
    assert_eq!(fs::read_to_string(&input).unwrap(), before);
    for source in [before, &explicit, &after, &hidden_explicit, &indented] {
        let file = w.put("origin.ceru", source);
        let c = modules::load(&file).unwrap();
        let p = c.to_ir().unwrap();
        let error = cerune_lang::ir_executor::run(&p).unwrap_err();
        assert_eq!(error.output(), "7\n");
        let failure = error.runtime_failure().unwrap();
        assert_eq!(
            failure.code,
            cerune_lang::runtime::FailureCode::DivisionByZero
        );
        assert_eq!(
            source[failure.span.start()..failure.span.end()].replace(' ', ""),
            "1/x"
        );
        let m = cerune_lang::mir::lower(&p).unwrap();
        let mir_error = cerune_lang::mir_executor::run(&m).unwrap_err();
        let ssa_error =
            cerune_lang::ssa_executor::run(&cerune_lang::mir::ssa::construct(&m).unwrap())
                .unwrap_err();
        let vm_error = cerune_lang::run_bytecode(&bytecode::lower(&p).unwrap()).unwrap_err();
        assert_eq!(mir_error.runtime_failure(), Some(failure));
        assert_eq!(ssa_error.runtime_failure(), Some(failure));
        assert_eq!(vm_error.runtime_failure(), Some(failure));
        assert_eq!(mir_error.output(), "7\n");
        assert_eq!(ssa_error.output(), "7\n");
        assert_eq!(vm_error.vm_error().output(), "7\n");
        spans.push(failure.span);
        let out = w.cli("run", &file, &[]);
        assert!(!out.status.success());
        assert_eq!(out.stdout, b"7\n");
    }
    assert_ne!(spans[0].start(), spans[1].start());
}

#[test]
fn formatter_refuses_read_only_files_and_directories_without_leaving_temps() {
    let w = Workspace::new();
    let input = w.put("input.ceru", "print(1);");
    let output = w.put("output.ceru", "keep");
    let original_permissions = fs::metadata(&output).unwrap().permissions();
    let mut readonly = original_permissions.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&output, readonly).unwrap();
    let result = w.cli("fmt", &input, &["-o", output.to_str().unwrap()]);
    fs::set_permissions(&output, original_permissions).unwrap();
    assert!(!result.status.success());
    assert_eq!(fs::read_to_string(&output).unwrap(), "keep");
    assert!(
        !w.cli("fmt", &input, &["-o", w.0.to_str().unwrap()])
            .status
            .success()
    );
    assert!(!fs::read_dir(&w.0).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".cerune-fmt-")
    }));
}

#[cfg(unix)]
#[test]
fn formatter_refuses_replacing_symlinks_and_retains_file_permissions() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let w = Workspace::new();
    let input = w.put("input.ceru", "print(1);");
    let link = w.0.join("link.ceru");
    symlink(&input, &link).unwrap();
    assert!(!w.cli("fmt", &link, &["--write"]).status.success());
    assert!(
        !w.cli("fmt", &input, &["-o", link.to_str().unwrap()])
            .status
            .success()
    );
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&input).unwrap(), "print(1);");
    fs::set_permissions(&input, fs::Permissions::from_mode(0o640)).unwrap();
    let mode = fs::metadata(&input).unwrap().permissions().mode() & 0o777;
    assert!(w.cli("fmt", &input, &["--write"]).status.success());
    assert_eq!(
        fs::metadata(&input).unwrap().permissions().mode() & 0o777,
        mode
    );
}

#[test]
fn formatter_cli_combines_infer_and_let_and_validates_before_saving() {
    let w = Workspace::new();
    let source = "let infer: = 2;\ny: infer = infer;\nprint(y);\n";
    let input = w.put("infer.ceru", source);
    let saved = w.put("other.ceru", "keep");
    for args in [
        &["--write", "--infer"][..],
        &["--write", "--infer", "bad"],
        &[
            "-o",
            saved.to_str().unwrap(),
            "--infer",
            "show",
            "--infer",
            "hide",
        ],
    ] {
        let result = w.cli("fmt", &input, args);
        assert!(!result.status.success(), "{args:?}");
        assert!(result.stdout.is_empty());
        assert!(String::from_utf8_lossy(&result.stderr).contains("--infer"));
        assert_eq!(fs::read_to_string(&input).unwrap(), source);
        assert_eq!(fs::read_to_string(&saved).unwrap(), "keep");
    }

    for (args, expected) in [
        (&["--infer", "preserve"][..], source),
        (
            &["--infer", "show"],
            "let infer: infer = 2;\ny: infer = infer;\nprint(y);\n",
        ),
        (
            &["--infer", "show", "--let", "hide"],
            "infer: infer = 2;\ny: infer = infer;\nprint(y);\n",
        ),
    ] {
        let result = w.cli("fmt", &input, args);
        assert!(result.status.success(), "{result:?}");
        assert_eq!(result.stdout, expected.as_bytes());
        assert_eq!(fs::read_to_string(&input).unwrap(), source);
    }

    let check = ["--infer", "hide", "--check", "--let", "show"];
    assert_eq!(w.cli("fmt", &input, &check).status.code(), Some(1));
    assert_eq!(fs::read_to_string(&input).unwrap(), source);
    let write = w.cli(
        "fmt",
        &input,
        &["--let", "show", "--infer", "hide", "--write"],
    );
    assert!(write.status.success(), "{write:?}");
    assert_eq!(
        fs::read_to_string(&input).unwrap(),
        "let infer: = 2;\nlet y: = infer;\nprint(y);\n"
    );
    assert!(w.cli("fmt", &input, &check).status.success());
    assert_eq!(w.cli("run", &input, &[]).stdout, b"2\n");
}
