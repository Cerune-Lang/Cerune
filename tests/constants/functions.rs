use cerune_lang::{RunError, compile, compile_to_ir, ir, run_vm};

#[test]
fn selected_paths_and_numeric_precision_match_runtime_calls() {
    let source = r#"
        const TOTAL: i64 = sum_odds(5);
        // 2 の 24 乗に 1 を足すと、f32 では元の値に丸まり、f64 では 1 増えます。
        const SUM32: f32 = add_one_f32(16777216.0);
        const SUM64: f64 = add_one_f64(16777216.0);
        const SAFE: bool = !divides(0) && divides(3);
        const fn sum_odds(limit: i64) -> i64 {
            mut sum: i64 = 0;
            for (mut i: i64 = 0; i < 10; i = i + 1) {
                if i > limit { break; }
                if i % 2 == 0 { continue; }
                sum = sum + i;
            }
            return sum;
        }
        const fn add_one_f32(n: f32) -> f32 { return n + 1.0; }
        const fn add_one_f64(n: f64) -> f64 { return n + 1.0; }
        const fn divides(d: i64) -> bool { return d != 0 && TOTAL % d == 0; }
        print(TOTAL);
        print(SUM32 == 16777216.0f32);
        print(SUM64 == 16777217.0);
        print(SAFE);
        print(TOTAL == sum_odds(5) && SUM32 == add_one_f32(16777216.0)
            && SUM64 == add_one_f64(16777216.0) && !divides(0) && divides(3));
    "#;
    assert_eq!(run_vm(source).unwrap(), "9\ntrue\ntrue\ntrue\ntrue\n");
}

#[test]
fn skipped_branches_and_unused_functions_are_still_checked() {
    for (source, reason, expression) in [
        (
            "const fn f() -> i64 { if false { print(7); } return 1; }",
            "const fn allows",
            "print(7);",
        ),
        (
            "fn plain() -> bool { return true; } const fn f() -> bool { return true || plain(); }",
            "only call another const fn",
            "plain()",
        ),
        (
            "const fn f() -> bool { return true || g(); } const fn g() -> bool { return f(); }",
            "cyclic constant",
            "f()",
        ),
        (
            "const FLAG: bool = f(); const fn f() -> bool { return if true { false } else { FLAG }; }",
            "cyclic constant",
            "FLAG",
        ),
        (
            "const fn size(x: i64) -> i64 { return x; } const N: i64 = if true { 0 } else { size(false) };",
            "expects i64, found bool",
            "false",
        ),
        (
            "const fn f(s: string) -> i64 { return 1; }",
            "numeric or bool",
            "string",
        ),
        (
            r#"const fn f() -> string { return "text"; }"#,
            "numeric or bool",
            "string",
        ),
    ] {
        for error in [
            compile(source).unwrap_err(),
            compile_to_ir(source).unwrap_err(),
        ] {
            assert!(error.message().contains(reason), "{source}: {error:?}");
            let span = error.primary_span().unwrap();
            assert_eq!(&source[span.start()..span.end()], expression, "{source}");
        }
    }
}

#[test]
fn nested_calls_report_the_same_failing_operation_as_the_vm() {
    for (ty, operation, arg, reason) in [
        ("i64", "10 / x", "0", "division-by-zero"),
        ("u8", "x + 1", "255", "integer-overflow"),
    ] {
        let functions = format!(
            "// 計算\r\nconst fn inner(x: {ty}) -> {ty} {{ return {operation}; }}
             const fn outer(n: {ty}) -> {ty} {{ return inner(n); }}"
        );
        let source = format!("{functions} const BAD: {ty} = outer({arg});");
        let error = compile_to_ir(&source).unwrap_err();
        let span = error.primary_span().unwrap();
        assert_eq!(&source[span.start()..span.end()], operation);
        let message = error.message();
        assert!(
            message.contains(reason) && message.contains("inner"),
            "{message}"
        );
        for call in [format!("outer({arg})"), "inner(n)".into()] {
            let start = source.find(&call).unwrap();
            assert!(
                message.contains(&format!("bytes={start}..{}]", start + call.len())),
                "{message}"
            );
        }

        let runtime = format!("{functions} print(7); print(outer({arg}));");
        let Err(RunError::Execution(error)) = run_vm(&runtime) else {
            panic!("expected a runtime error in {operation}")
        };
        let failure = error.runtime_failure().unwrap();
        assert_eq!(failure.code.name(), reason);
        assert_eq!(failure.span, span);
        assert_eq!(error.vm_error().output(), "7\n");
    }
}

#[test]
fn each_initializer_shares_its_instruction_limit_across_calls() {
    let count = r#"
        const fn count(n: i64) -> i64 {
            mut i: i64 = 0;
            while i < n { i = i + 1; }
            return i;
        }
    "#;
    // 6,000 回の繰り返しで上限の半分を超えます。2 回分を一つの式にまとめると上限に達します。
    let source = format!("{count} const A: i64 = count(6000); const B: i64 = count(6000);");
    let program = compile_to_ir(&source).unwrap();
    let steps = program.constant_definitions[0].evaluation_steps.unwrap();
    assert!((50_000..100_000).contains(&steps));
    assert_eq!(
        program.constant_definitions[1].evaluation_steps,
        Some(steps)
    );
    assert!(ir::text::emit(&program).contains(&format!("evaluation steps={steps}")));

    let source = format!("{count} const BOTH: i64 = count(6000) + count(6000);");
    let error = compile_to_ir(&source).unwrap_err();
    assert!(
        error.message().contains("exceeds 100000 instructions"),
        "{error:?}"
    );
    assert!(error.message().contains("after 100000 steps"), "{error:?}");
    let start = source.rfind("count(6000)").unwrap();
    assert!(
        error
            .message()
            .contains(&format!("bytes={start}..{}]", start + "count(6000)".len()))
    );
    assert_eq!(
        run_vm(&format!("{count} print(count(12000));")).unwrap(),
        "12000\n"
    );
}

#[test]
fn dependency_depth_includes_already_evaluated_constants_and_functions() {
    let mut text = String::from("const C0:i64=1;\n");
    for i in 1..126 {
        text.push_str(&format!("const C{i}:i64=C{};\n", i - 1));
    }
    text.push_str(
        "const fn read()->i64 { return if true { C125 } else { 2 }; }\nconst SIZE:i64=read();",
    );
    assert_eq!(run_vm(&format!("{text}print(SIZE);")).unwrap(), "1\n");
    let error = compile(&format!("{text}const EXTRA:i64=SIZE;")).unwrap_err();
    assert!(error.message().contains("depth exceeds 128"), "{error:?}");
}
