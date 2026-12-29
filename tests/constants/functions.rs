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
fn string_copies_and_loop_snapshots_match_runtime_calls() {
    let source = r#"
        const LABEL: string = join(PARTS);
        const PARTS: [string; 2] = mark(ORIGINAL, "!");
        const ORIGINAL: [string; 2] = ["桜", "x\0"];
        const CHECKED: bool = check(LABEL);
        const fn mark(input: [string; 2], suffix: string) -> [string; 2] {
            mut output: [string; 2] = input;
            for (i: i64, mut word: string in output) {
                if i == 0 { output[1] = concat(word, "?"); }
                word = if word == "" { suffix } else { concat(word, suffix) };
                output[i] = word;
            }
            return output;
        }
        const fn join(words: [string; 2]) -> string {
            mut text: string = "";
            mut i: i64 = 0;
            while i < array_len(words) {
                prefix: string = text;
                text = concat(prefix, words[i]);
                i = i + 1;
            }
            return text;
        }
        const fn check(text: string) -> bool {
            return text == "桜!x\0!" && text != "桜!x\0?" && byte_len(text) == 7
                && text[2] == 156u8 && text[5] == 0u8
                && ORIGINAL == ["桜", "x\0"] && ORIGINAL != PARTS;
        }
        print(LABEL);
        print(CHECKED);
        print(PARTS == mark(ORIGINAL, "!"));
        print(LABEL == join(PARTS) && check(LABEL));
        print(join(mark(["", "b"], "*")));
    "#;
    compile(source).unwrap();
    assert_eq!(run_vm(source).unwrap(), "桜!x\0!\ntrue\ntrue\ntrue\n*b*\n");
    let program = compile_to_ir(source).unwrap();
    let label = &program.constant_definitions[0];
    assert_eq!(label.value.kind, ir::ExprKind::String("桜!x\0!".into()));
    assert!(label.evaluation_steps.is_some());
}

#[test]
fn record_defaults_updates_and_array_copies_match_runtime_calls() {
    let source = r#"
        type Reading {
            name: string, samples: [i64; 2] = seed(BASE), scale: f32 = 1.5f32,
            valid: bool = true, marker: i64 = runtime()
        }
        type Packet { reading: Reading, ratio: f64 }
        const ROWS: [Packet; 2] = change([ORIGINAL, ORIGINAL]);
        const ORIGINAL: Packet = make("海");
        const CHECKED: bool = check(ROWS);
        const fn make(name: string) -> Packet {
            return Packet { ratio: 0.5, reading: Reading { marker: 7, name: name } };
        }
        const fn change(input: [Packet; 2]) -> [Packet; 2] {
            mut rows: infer = input;
            for (i: i64, row: Packet in input) {
                if i == 0 { continue; }
                old: Reading = row.reading;
                mut samples: [i64; 2] = old.samples;
                samples[1] = samples[0] + samples[1];
                next: Reading = Reading { ..old, samples: samples, name: concat(old.name, "!") };
                rows[i] = Packet { ..row, reading: next };
            }
            return rows;
        }
        const fn check(rows: [Packet; 2]) -> bool {
            return rows[0] == ORIGINAL && rows[1] != ORIGINAL
                && rows[1].reading.valid && rows[1].reading.scale == 1.5f32
                && rows[1].ratio == 0.5 && rows[1].reading.marker == 7;
        }
        const fn seed(n: i64) -> [i64; 2] { return [n, n + 1]; }
        const BASE: i64 = 3;
        fn runtime() -> i64 { print("runtime"); return 0; }
        print(ROWS[1].reading.name);
        print(ROWS[1].reading.samples);
        print(ORIGINAL.reading.name);
        print(ORIGINAL.reading.samples);
        print(CHECKED);
        print(ROWS == change([make("海"), ORIGINAL]));
    "#;
    compile(source).unwrap();
    assert_eq!(
        run_vm(source).unwrap(),
        "海!\n[3, 7]\n海\n[3, 4]\ntrue\ntrue\n",
    );
}

#[test]
fn record_default_failure_points_to_the_field_expression_only_when_selected() {
    let declarations = r#"
        type Cell { active: bool, n: i64 = 1 / 0 }
        const fn cell(ok: bool) -> Cell {
            if ok { return Cell { active: true, n: 7 }; }
            return Cell { active: false };
        }
    "#;
    let safe = format!("{declarations} const OK:Cell=cell(true); print(OK.n);");
    assert_eq!(run_vm(&safe).unwrap(), "7\n");
    let bad = format!("{declarations} const BAD:Cell=cell(false);");
    let error = compile_to_ir(&bad).unwrap_err();
    assert!(error.message().contains("division-by-zero"), "{error:?}");
    let span = error.primary_span().unwrap();
    assert_eq!(&bad[span.start()..span.end()], "1 / 0");
    let Err(RunError::Execution(runtime)) =
        run_vm(&format!("{declarations} print(cell(false).n);"))
    else {
        panic!("expected the same failure at runtime")
    };
    let fault = runtime.runtime_failure().unwrap();
    assert_eq!(fault.code.name(), "division-by-zero");
    assert_eq!(fault.span, span);
}

#[test]
fn enum_payloads_in_record_arrays_match_runtime_calls() {
    let source = r#"
        enum Kind { Word { text: string, widths: [i64; 2] }, Empty }
        type Token { kind: Kind }
        const fn word(label: string) -> Kind {
            if label == "" { return Kind::Empty {}; }
            return Kind::Word { text: concat(label, "!"), widths: [byte_len(label), 1] };
        }
        const fn caption(kind: Kind) -> string {
            return match kind {
                Kind::Word { text: result, widths: sizes } if sizes[0] > sizes[1] => result,
                Kind::Word { text: _, widths: _ } => "short",
                Kind::Empty {} => "empty",
            };
        }
        const TOKENS: [Token; 2] = [Token { kind: word("桜") }, Token { kind: word("") }];
        const fn count() -> i64 { return array_len(TOKENS); }
        const COUNT: i64 = count();
        const LABELS: [string; 3] = [
            caption(TOKENS[0].kind), caption(TOKENS[1].kind), caption(word("a"))
        ];
        print(COUNT);
        print(LABELS);
        print(LABELS == [caption(word("桜")), caption(word("")), caption(word("a"))]);
    "#;
    compile(source).unwrap();
    assert_eq!(
        run_vm(source).unwrap(),
        "2\n[\"桜!\", \"empty\", \"short\"]\ntrue\n"
    );
}

#[test]
fn match_guard_runs_only_for_the_selected_variant_and_preserves_the_fault_span() {
    let declarations = r#"
        enum Rate { Sample { divisor: i64 }, Missing }
        const fn ratio(value: Rate) -> i64 {
            return match value {
                Rate::Sample { divisor: d } if 12 / d >= 3 => 1,
                Rate::Sample { divisor: _ } => 2,
                Rate::Missing {} => 0,
            };
        }
    "#;
    let safe = format!(
        "{declarations} const OK:i64=ratio(Rate::Missing {{}}); print(OK); print(ratio(Rate::Missing {{}}));"
    );
    assert_eq!(run_vm(&safe).unwrap(), "0\n0\n");
    let bad = format!("{declarations} const BAD:i64=ratio(Rate::Sample {{divisor:0}});");
    let error = compile_to_ir(&bad).unwrap_err();
    assert!(error.message().contains("division-by-zero"), "{error:?}");
    let span = error.primary_span().unwrap();
    assert_eq!(&bad[span.start()..span.end()], "12 / d");
    let Err(RunError::Execution(runtime)) = run_vm(&format!(
        "{declarations} print(ratio(Rate::Sample {{divisor:0}}));"
    )) else {
        panic!("expected the same failure at runtime")
    };
    let fault = runtime.runtime_failure().unwrap();
    assert_eq!(fault.code.name(), "division-by-zero");
    assert_eq!(fault.span, span);
}

#[test]
fn fixed_arrays_keep_independent_values_across_calls_and_element_writes() {
    let source = r#"
        const UPDATED: [[u8; 2]; 2] = edit(ORIGINAL, mask(true));
        const ORIGINAL: [[u8; 2]; 2] = [[1, 2], [3, 4]];
        const SAME: bool = unchanged(ORIGINAL) && !unchanged(UPDATED);
        const fn mask(first: bool) -> [bool; 2] {
            return if first { [true, false] } else { [false, true] };
        }
        const fn edit(input: [[u8; 2]; 2], selected: [bool; 2]) -> [[u8; 2]; 2] {
            mut rows: infer = input;
            mut row: [u8; 2] = [0, 0];
            row = rows[1];
            for (mut i: i64 = 0; i < array_len(row); i = i + 1) {
                if selected[i] { row[i] = row[i] + 5; }
            }
            rows[0] = row;
            rows[1][1] = input[0][0];
            return rows;
        }
        const fn unchanged(data: [[u8; 2]; 2]) -> bool {
            return data == ORIGINAL && data != [[0, 0], [0, 0]];
        }
        print(ORIGINAL);
        print(UPDATED);
        print(SAME);
        print(UPDATED == edit(ORIGINAL, mask(true)));
        print(edit(ORIGINAL, mask(false)));
        print(ORIGINAL);
    "#;
    compile(source).unwrap();
    assert_eq!(
        run_vm(source).unwrap(),
        "[[1, 2], [3, 4]]\n[[8, 4], [3, 1]]\ntrue\ntrue\n[[3, 9], [3, 1]]\n[[1, 2], [3, 4]]\n"
    );
}

#[test]
fn const_fn_for_in_reads_the_initial_values_and_keeps_loop_control() {
    let source = r#"
        const ADJUSTED: [i64; 3] = adjust([1, 2, 3]);
        const SUM: i64 = sum([[1, 2, 3], [4, 5, 6]]);
        const fn adjust(input: [i64; 3]) -> [i64; 3] {
            mut values: infer = input;
            for (i: i64, mut n: infer in values) {
                if i == 0 { values[1] = 99; }
                n = n + 10;
                values[i] = n;
            }
            return values;
        }
        const fn sum(rows: [[i64; 3]; 2]) -> i64 {
            mut total: i64 = 0;
            for (row: [i64; 3] in rows) {
                for (n: infer in adjust(row)) {
                    if n == 12 { continue; }
                    if n == 15 { break; }
                    total = total + n;
                }
            }
            return total;
        }
        print(ADJUSTED);
        print(SUM);
        print(ADJUSTED == adjust([1, 2, 3]));
        print(SUM == sum([[1, 2, 3], [4, 5, 6]]));
    "#;
    compile(source).unwrap();
    assert_eq!(run_vm(source).unwrap(), "[11, 12, 13]\n38\ntrue\ntrue\n");
}

#[test]
fn const_fn_array_limit_counts_rows_and_scalars_in_each_value() {
    let exact = "const fn f(x:[[i64;1];50000])->[[i64;1];50000]{return x;}";
    compile(exact).unwrap();
    compile_to_ir(exact).unwrap();
    let ordinary = "fn f(x:[[i64;1];50001])->[[i64;1];50001]{return x;}";
    compile(ordinary).unwrap();
    compile_to_ir(ordinary).unwrap();

    for (source, site) in [
        (
            "const fn f(x:[[i64;1];50001])->i64{return 1;}",
            "[[i64;1];50001]",
        ),
        (
            "const fn f(x:[bool;50000])->[[bool;50000];2]{return [x,x];}",
            "[[bool;50000];2]",
        ),
        (
            "const fn f(x:[u8;50000])->i64{if false {a:infer=[x,x];} return 0;}",
            "[x,x]",
        ),
        (
            "const fn f(x:[f32;25000])->i64{a:infer=[x,x]; return array_len([a,a]);}",
            "[a,a]",
        ),
    ] {
        for error in [
            compile(source).unwrap_err(),
            compile_to_ir(source).unwrap_err(),
        ] {
            assert!(
                error.message().contains("100000 elements"),
                "{source}: {error:?}"
            );
            let span = error.primary_span().unwrap();
            assert_eq!(&source[span.start()..span.end()], site, "{source}");
        }
    }
}

#[test]
fn fixed_array_reads_and_writes_check_only_the_selected_path_at_evaluation() {
    for (operation, reason, site) in [
        ("return a[i];", "array-index-out-of-bounds", "a[i]"),
        (
            "a[i] = 1 / 0; return 0;",
            "array-index-out-of-bounds",
            "[i]",
        ),
        ("return array_len([1 / 0]);", "division-by-zero", "1 / 0"),
        (
            "for (n: infer in [1, 1 / 0]) { break; } return 1;",
            "division-by-zero",
            "1 / 0",
        ),
    ] {
        let function = format!(
            "const fn access(i:i64)->i64 {{ mut a:infer=[7]; if i == 0 {{ return a[0]; }} {operation} }}"
        );
        let safe = format!("{function} const OK:i64=access(0); print(OK);");
        assert_eq!(run_vm(&safe).unwrap(), "7\n");
        let source = format!("{function} const BAD:i64=access(1);");
        let error = compile_to_ir(&source).unwrap_err();
        let span = error.primary_span().unwrap();
        assert_eq!(&source[span.start()..span.end()], site, "{source}");
        assert!(error.message().contains(reason), "{error:?}");
        assert!(error.message().contains("access"), "{error:?}");
        let runtime = format!("{function} print(access(1));");
        let Err(RunError::Execution(error)) = run_vm(&runtime) else {
            panic!("expected a runtime failure in {site}");
        };
        let failure = error.runtime_failure().unwrap();
        assert_eq!(failure.span, span);
        assert_eq!(failure.code.name(), reason);
    }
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
            "fn index()->i64{return 0;} const fn f()->i64{mut a:infer=[[1]]; if false {a[0][index()]=2;} return 0;}",
            "only call another const fn",
            "index()",
        ),
        (
            "const N:i64=f(); const fn f()->i64{mut a:infer=[1]; if false {a[N]=2;} return 0;}",
            "cyclic constant",
            "N",
        ),
        (
            "const fn f()->bool{return true || array_len([f()]) == 1;}",
            "cyclic constant",
            "f()",
        ),
        (
            "const fn f(x:[i64;1])->i64{x[0]=2; return x[0];}",
            "immutable binding",
            "x",
        ),
        (
            "const fn f(x:[string])->i64{return array_len(x);}",
            "const fn requires fixed arrays",
            "[string]",
        ),
        (
            "const fn f(x:[i64])->i64{return array_len(x);}",
            "const fn requires fixed arrays",
            "[i64]",
        ),
        (
            "enum Packet { Data { bytes:[u8] }, Empty } const fn f(x:Packet)->i64{return 1;}",
            "const fn requires fixed arrays",
            "Packet",
        ),
        (
            "enum E{On,Off} fn effect()->i64{print(1);return 2;} const fn f()->i64{return match (E::On {}) {E::On{}=>1,E::Off{}=>effect(),};}",
            "only call another const fn",
            "effect()",
        ),
        (
            "enum E{On,Off} fn effect()->bool{print(1);return true;} const fn f()->i64{return match (E::Off {}) {E::On{} if effect()=>1,E::On{}=>2,E::Off{}=>0,};}",
            "only call another const fn",
            "effect()",
        ),
        (
            "enum E{On,Off} const N:i64=f(); const fn f()->i64{return match (E::On {}) {E::On{}=>1,E::Off{}=>N,};}",
            "cyclic constant",
            "N",
        ),
        (
            "type Row { data:[i64] } type Table { rows:[Row;2] } const fn f(x:Table)->i64{return 1;}",
            "const fn requires fixed arrays",
            "Table",
        ),
        (
            "type Row { n:i64 } const fn f(borrow rows:[Row])->i64{return array_len(rows);}",
            "const fn requires parameters passed by value",
            "borrow",
        ),
        (
            "const fn f(pair:(i64,bool))->i64{return 1;}",
            "const fn does not support tuples",
            "(i64,bool)",
        ),
        (
            "type Cell { n:i64 } const fn f(x:[Cell;50001])->i64{return 0;}",
            "const fn value exceeds 100000 fields and array elements",
            "[Cell;50001]",
        ),
        (
            "fn effect()->i64{print(1); return 2;} type R { n:i64=effect(), x:i64 } const fn f()->i64{if false {return (R {x:1}).n;} return 0;}",
            "only call another const fn",
            "effect()",
        ),
        (
            "type R { n:i64=f(), x:i64 } const fn f()->i64{if false {return (R {x:1}).n;} return 0;}",
            "cyclic constant",
            "f()",
        ),
        (
            "type R { n:i64 } fn ordinary()->R{return R {n:1};} const fn f()->i64{return if true {0} else {(R {..ordinary(), n:2}).n};}",
            "only call another const fn",
            "ordinary()",
        ),
        (
            "const fn f()->i64{return array_len(array_copy([1]));}",
            "only call another const fn",
            "array_copy([1])",
        ),
        (
            "const fn f(x:[i64;2])->i64{return x[0];} const BAD:i64=f([1]);",
            "array length mismatch",
            "[1]",
        ),
        (
            "fn plain()->[i64;1]{return [1];} const fn f()->i64{if false {for (n:infer in plain()) {}} return 0;}",
            "only call another const fn",
            "plain()",
        ),
        (
            "const fn f()->i64{if false {for (n:infer in [1]) {return f();}} return 0;}",
            "cyclic constant",
            "f()",
        ),
        (
            r#"fn effect()->string{print(0);return "x";} const fn f()->i64{if false {for (s:string in ["x"]) {return byte_len(concat(s,effect()));}} return 0;}"#,
            "only call another const fn",
            "effect()",
        ),
        (
            "const fn f(a:[i64;1])->i64{for (n:infer in borrow a) {} return 0;}",
            "fixed array passed by value",
            "for (n:infer in borrow a)",
        ),
        (
            "const fn f()->i64{for (n:infer in array_copy([1])) {} return 0;}",
            "only call another const fn",
            "array_copy([1])",
        ),
        (
            r#"const fn f(s:string)->string{return if true {s} else {concat(s,42)};}"#,
            "concat expects string, found i64",
            "42",
        ),
        (
            r#"const WORD:string=f(); const fn f()->string{return if true {"ok"} else {concat(WORD,"!")};}"#,
            "cyclic constant",
            "WORD",
        ),
        (
            r#"const fn f()->string{mut s:string="x"; if false {s[0]=65u8;} return s;}"#,
            "cannot index assignment target of type string",
            "[0]",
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
fn constant_string_limits_count_released_concatenations_and_repeated_result_elements() {
    let block = r#"
        const fn block() -> string {
            mut text: string = "x";
            for (mut i: i64 = 0; i < 17; i = i + 1) { text = concat(text, text); }
            return text;
        }
    "#;
    // block で 256 KiB − 2 バイト、measure で 256 KiB を 255 回連結します。
    // 残り 2 バイトのところで 3 バイトを連結すると、最後の式を指して停止します。
    let measure = r#"
        const fn measure(text: string) -> i64 {
            mut bytes: i64 = 0;
            for (mut i: i64 = 0; i < 255; i = i + 1) {
                bytes = bytes + byte_len(concat(text, text));
            }
            return bytes + byte_len(concat("a", "bb"));
        }
        const SIZE: i64 = measure(block());
    "#;
    let source = format!("{block}{measure}");
    let error = compile_to_ir(&source).unwrap_err();
    assert!(
        error
            .message()
            .contains("constant string concatenations exceed 67108864 bytes"),
        "{error:?}"
    );
    let span = error.primary_span().unwrap();
    assert_eq!(&source[span.start()..span.end()], r#"concat("a", "bb")"#);

    // 同じ 128 KiB の文字列を 513 か所へ保存すると、結果が 64 MiB を超えます。
    let values = vec!["text"; 513].join(",");
    let source = format!(
        "{block} const fn fill(text:string)->[string;513]{{return [{values}];}}
         const WORDS:[string;513]=fill(block());"
    );
    let error = compile_to_ir(&source).unwrap_err();
    assert!(
        error
            .message()
            .contains("strings in the constant result exceed 67108864 bytes in total"),
        "{error:?}"
    );
    let span = error.primary_span().unwrap();
    assert_eq!(&source[span.start()..span.end()], "fill(block())");
}

#[test]
fn repeated_record_loads_count_nested_fields_during_constant_evaluation() {
    // Row は 6 × (1 + 3) = 24 フィールド、Table は 10 × (1 + 24) = 250 フィールド。
    // 1 周で本体と補助関数が計 4 回読み、100 周で上限の 100,000 個になります。
    let body = r#"
        type Cell { x: i64, y: i64, z: i64 }
        type Row { a: Cell, b: Cell, c: Cell, d: Cell, e: Cell, f: Cell }
        type Table {
            a: Row, b: Row, c: Row, d: Row, e: Row,
            f: Row, g: Row, h: Row, i: Row, j: Row
        }
        const CELL: Cell = Cell { x: 1, y: 2, z: 3 };
        const ROW: Row = Row { a: CELL, b: CELL, c: CELL, d: CELL, e: CELL, f: CELL };
        const TABLE: Table = Table {
            a: ROW, b: ROW, c: ROW, d: ROW, e: ROW,
            f: ROW, g: ROW, h: ROW, i: ROW, j: ROW
        };
        const fn copies(data: Table, n: i64) -> i64 {
            mut i: i64 = 0;
            while i < n {
                snapshot: Table = data;
                i = i + 1;
            }
            return i;
        }
    "#;
    let source =
        format!("{body} const N: i64 = copies(TABLE, 100); print(N); print(copies(TABLE, 101));");
    assert_eq!(run_vm(&source).unwrap(), "100\n101\n");

    let failing = format!("{body} const N: i64 = copies(TABLE, 101);");
    let error = compile_to_ir(&failing).unwrap_err();
    assert!(
        error
            .message()
            .contains("constant evaluation exceeds 100000 record fields in copies"),
        "{error:?}"
    );
    let span = error.primary_span().unwrap();
    let start = failing.find("data;").unwrap();
    assert_eq!((span.start(), span.end()), (start, start + "data".len()));
}

#[test]
fn nested_row_writes_count_the_path_even_after_a_copy_becomes_unique() {
    let row = vec!["0"; 98].join(",");
    // Each assignment can copy 2 rows and 98 scalar slots. Only the first
    // one actually has to unshare the inner row in the current VM.
    let body = format!(
        "const fn fill(n:i64)->i64 {{
            row:[i64;98]=[{row}];
            mut a:infer=[row,row];
            for (mut i:i64=0; i<n; i=i+1) {{ a[0][0] = i; }}
            return a[0][0] + a[1][0];
        }}"
    );
    let source = format!("{body} const N:i64=fill(1000); print(N); print(fill(1001));");
    assert_eq!(run_vm(&source).unwrap(), "999\n1000\n");
    let failing = source.replace("N:i64=fill(1000)", "N:i64=fill(1001)");
    let error = compile_to_ir(&failing).unwrap_err();
    assert!(
        error
            .message()
            .contains("constant array updates exceed 100000 element slots"),
        "{error:?}"
    );
    assert!(error.message().contains("in fill"), "{error:?}");
    let span = error.primary_span().unwrap();
    assert_eq!(
        failing[span.start()..span.end()].trim_end_matches(';'),
        "a[0][0] = i"
    );
}

#[test]
fn nested_calls_report_the_same_failing_operation_as_the_vm() {
    for (ty, operation, arg, reason) in [
        ("i64", "10 / x", "0", "division-by-zero"),
        ("u8", "x + 1", "255", "integer-overflow"),
        (
            "u8",
            r#""桜"[i64(x)]"#,
            "3",
            "integer-conversion-out-of-range",
        ),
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
