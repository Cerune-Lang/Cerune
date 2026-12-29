use cerune_lang::{compile, compile_to_ir, run_vm};

#[test]
fn lengths_share_existing_constant_semantics_and_array_identity() {
    let source = r#"
        const COUNT: i64 = BASE + 1;
        const BASE: i64 = 2;
        const SIZES: [i64; 2] = [2, 3];
        const ROWS: u8 = u8(SIZES[0]);
        const COLUMNS: i64 = array_len([4, 5, 6]);
        type Grid { data: [[i64; COLUMNS]; ROWS] }
        const GRID: Grid = Grid { data: [[1, 2, 3], [4, 5, 6]] };
        fn sum(values: [i64; COUNT]) -> i64 {
            mut result: i64 = 0;
            for (v: infer in values) { result = result + v; }
            return result;
        }
        values: [i64; COUNT] = [7, 8, 9];
        literal: [i64; 3] = values;
        print(sum(literal));
        for (row: [i64; COUNT] in GRID.data) { print(sum(row)); }
    "#;
    assert_eq!(run_vm(source).unwrap(), "24\n6\n15\n");
}

#[test]
fn const_fn_lengths_resolve_helpers_and_constants_before_generic_instantiation() {
    let source = r#"
        const N: i64 = size(2);
        const fn size(count: i64) -> i64 {
            mut n: i64 = BASE;
            for (mut i: i64 = 0; i < count; i = i + 1) { n = next(n); }
            return if ENABLED && n > 0 { n } else { 1 };
        }
        const fn next(x: i64) -> i64 { return wrapping_add(x, i64(STEP)); }
        const ENABLED: bool = true;
        const STEP: u8 = 1;
        const BASE: i64 = 1;
        fn last<const M: i64>(v: [i64; M]) -> i64 { return v[M - 1]; }
        fn echo<T>(x: T) -> T { return x; }
        data: [i64; N] = [4, 5, 6];
        print(last::<N>(data));
        print(array_len(echo::<[i64; N]>(data)));
        print(size(2));
    "#;
    compile(source).unwrap();
    assert_eq!(run_vm(source).unwrap(), "6\n3\n3\n");
    let ir = compile_to_ir(source).unwrap();
    let n = ir
        .constant_definitions
        .iter()
        .find(|d| d.name == "N")
        .unwrap();
    assert_eq!(
        &source[n.initializer.span.start()..n.initializer.span.end()],
        "size(2)"
    );
    assert!(
        n.array_length_uses
            .iter()
            .any(|s| &source[s.start()..s.end()] == "N")
    );
}

#[test]
fn const_fn_length_counts_utf8_bytes_across_string_helpers_and_named_arrays() {
    let source = r#"
        type Packet { bytes: [u8; SIZE] }
        const SIZE: i64 = size(labels("桜"));
        const fn size(words: [string; COUNT]) -> i64 {
            mut text: string = "";
            for (word: string in words) { text = concat(text, word); }
            return if text == "桜\0" { byte_len(text) } else { 1 };
        }
        const fn labels(first: string) -> [string; COUNT] {
            return [first, END];
        }
        const END: string = "\0";
        const COUNT: i64 = 2;
        fn last<const N: i64>(bytes: [u8; N]) -> u8 { return bytes[N - 1]; }
        packet: Packet = Packet { bytes: [230, 161, 156, 0] };
        print(array_len(packet.bytes));
        print(last::<SIZE>(packet.bytes));
        print(size(labels("桜")));
    "#;
    compile(source).unwrap();
    assert_eq!(run_vm(source).unwrap(), "4\n0\n4\n");
}

#[test]
fn const_fn_length_follows_record_defaults_and_updates_before_generic_instantiation() {
    let source = r#"
        type Buffer { bytes: [u8; SIZE] }
        const SIZE: i64 = length(options());
        type Options { table: Table = Table { cells: seed(BASE), ignored: 0 }, prefix: i64 }
        type Table { cells: [i64; WIDTH], ignored: i64 = runtime() }
        const fn length(input: Options) -> i64 {
            updated: Options = Options { ..input, prefix: input.prefix + 1 };
            return updated.table.cells[1] + updated.prefix;
        }
        const fn options() -> Options { return Options { prefix: 1 }; }
        const fn seed(start: i64) -> [i64; WIDTH] { return [start, start + 1]; }
        const BASE: i64 = 1;
        const WIDTH: i64 = 2;
        fn runtime() -> i64 { print("unused"); return 0; }
        fn last<const N: i64>(data: [u8; N]) -> u8 { return data[N - 1]; }
        buffer: Buffer = Buffer { bytes: [3, 4, 5, 6] };
        print(array_len(buffer.bytes));
        print(last::<SIZE>(buffer.bytes));
        print(length(options()));
    "#;
    compile(source).unwrap();
    assert_eq!(run_vm(source).unwrap(), "4\n6\n4\n");
    let ir = compile_to_ir(source).unwrap();
    let width = ir
        .constant_definitions
        .iter()
        .find(|c| c.name == "WIDTH")
        .unwrap();
    assert_eq!(width.array_length_uses.len(), 2);
}

#[test]
fn const_fn_length_reads_enum_payloads_before_generic_instantiation() {
    let source = r#"
        type Buffer { bytes: [u8; SIZE] }
        const SIZE: i64 = width(describe(true));
        enum Layout { Data { widths: [i64; COUNT] }, Empty }
        const fn describe(on: bool) -> Layout {
            if on { return Layout::Data { widths: [1, 3] }; }
            return Layout::Empty {};
        }
        const fn width(layout: Layout) -> i64 {
            return match layout {
                Layout::Data { widths: values } if values[0] > 0 => values[0] + values[1],
                Layout::Data { widths: _ } => 1,
                Layout::Empty {} => 1,
            };
        }
        const COUNT: i64 = 2;
        fn last<const N: i64>(data: [u8; N]) -> u8 { return data[N - 1]; }
        buffer: Buffer = Buffer { bytes: [1, 2, 3, 9] };
        print(array_len(buffer.bytes));
        print(last::<SIZE>(buffer.bytes));
        print(width(describe(true)));
        print(width(describe(false)));
    "#;
    compile(source).unwrap();
    assert_eq!(run_vm(source).unwrap(), "4\n9\n4\n1\n");
    let ir = compile_to_ir(source).unwrap();
    let count = ir
        .constant_definitions
        .iter()
        .find(|c| c.name == "COUNT")
        .unwrap();
    assert_eq!(count.array_length_uses.len(), 1);
}

#[test]
fn const_fn_length_resolves_array_types_and_calls_in_assignment_indices() {
    let source = r#"
        type Output { data: [bool; N] }
        const N: i64 = sizes([0, 1])[1];
        const fn sizes(input: [i64; WIDTH]) -> [i64; WIDTH] {
            mut result: [i64; WIDTH] = input;
            result[pick([INDEX, 0])] = array_len(result) + EXTRA[0];
            return result;
        }
        const fn pick(indices: [i64; 2]) -> i64 { return indices[0]; }
        const INDEX: i64 = 1;
        const EXTRA: [i64; 1] = [1];
        const WIDTH: i64 = 2;
        fn last<const M: i64>(v: [bool; M]) -> bool { return v[M - 1]; }
        out: Output = Output { data: [false, false, true] };
        print(N);
        print(last::<N>(out.data));
    "#;
    compile(source).unwrap();
    assert_eq!(run_vm(source).unwrap(), "3\ntrue\n");
    let ir = compile_to_ir(source).unwrap();
    let width = ir
        .constant_definitions
        .iter()
        .find(|c| c.name == "WIDTH")
        .unwrap();
    let uses: Vec<_> = width.array_length_uses.iter().map(|s| s.start()).collect();
    let expected: Vec<_> = source
        .match_indices("WIDTH")
        .take(3)
        .map(|(start, _)| start)
        .collect();
    assert_eq!(uses, expected);
}

#[test]
fn const_fn_length_follows_for_in_source_element_type_and_body() {
    let source = r#"
        type Output { data: [bool; N] }
        const N: i64 = count();
        const fn count() -> i64 {
            mut total: i64 = 0;
            for (row: [bool; WIDTH] in flags()) {
                for (flag: infer in row) {
                    if flag { total = total + STEP; }
                }
            }
            return total;
        }
        const fn flags() -> [[bool; 2]; 2] { return [[true, false], [true, true]]; }
        const WIDTH: i64 = 2;
        const STEP: i64 = 1;
        out: Output = Output { data: [false, false, true] };
        print(array_len(out.data));
    "#;
    assert_eq!(run_vm(source).unwrap(), "3\n");
}

#[test]
fn const_fn_packs_two_label_tables_with_the_same_precomputed_bit_width() {
    use cerune_lang::{ir::ExprKind, ir_executor, runtime::trace::Event};

    let source = include_str!("constants/origin_counts.ceru");
    let ir = compile_to_ir(source).unwrap();
    for (name, value) in [("BITS", 3), ("WORDS", 2)] {
        let c = ir
            .constant_definitions
            .iter()
            .find(|c| c.name == name)
            .unwrap();
        assert_eq!(c.value.kind, ExprKind::Integer(value));
        assert!(c.evaluation_steps.is_some());
    }
    let (result, trace) = ir_executor::run_with_trace(&ir, 128);
    assert_eq!(result.unwrap(), "[3, 21, 2]\n[2, 3, 2]\n[0, 7, 0]\n");
    assert_eq!(trace.incomplete(), None);
    let calls = |name: &str| {
        trace.events().iter().filter(|event| {
            matches!(event, Event::Call { function, .. } if ir.function_definitions[function.0].name == name)
        }).count()
    };
    assert_eq!(calls("bit_width"), 0);
    // 2 組のラベルを各 7 件書き込み、各 3 か所を読み出します。
    assert_eq!(calls("word_index"), 2 * (7 + 3));
}

#[test]
fn const_fn_length_dependencies_include_unselected_branches_and_limit_depth() {
    for (functions, reason, site) in [
        (
            "const fn size()->i64{return if true {2} else {size()};}",
            "cyclic",
            "size()",
        ),
        (
            "const fn size()->i64{return helper();} const fn helper()->i64{return size();}",
            "cyclic",
            "size()",
        ),
        (
            "const fn size()->i64{if false {return N;} return 2;}",
            "cyclic",
            "N",
        ),
        (
            "const fn size()->i64{return ordinary();} fn ordinary()->i64{return 2;}",
            "const fn",
            "ordinary()",
        ),
        (
            "const fn size()->i64{if false {values:[i64;N]=[1];} return 2;}",
            "cyclic",
            "N",
        ),
        (
            "const fn size()->i64{return array_len(make());} const fn make()->[i64;N]{return [1];}",
            "cyclic",
            "N",
        ),
        (
            "const fn size()->i64{return read([1]);} const fn read(v:[i64;N])->i64{return v[0];}",
            "cyclic",
            "N",
        ),
        (
            "const fn size()->i64{mut a:infer=[[1]]; if false {a[0][N]=1;} return 2;}",
            "cyclic",
            "N",
        ),
        (
            "const fn size()->i64{mut a:infer=[1]; if false {a[ordinary()]=1;} return 2;} fn ordinary()->i64{return 0;}",
            "const fn",
            "ordinary()",
        ),
        (
            "const fn size()->i64{if false {for (row:[i64;N] in [[1]]) {}} return 1;}",
            "cyclic",
            "N",
        ),
        (
            "const fn size()->i64{if false {for (n:infer in [N]) {}} return 1;}",
            "cyclic",
            "N",
        ),
        (
            r#"const fn size()->i64{return byte_len(if true {"ok"} else {concat("!",text())});} const fn text()->string{return if N==2 {"x"} else {""};}"#,
            "cyclic",
            "N",
        ),
        (
            r#"const fn size()->i64{if false {return byte_len(concat("x",ordinary()));} return 2;} fn ordinary()->string{return "y";}"#,
            "only call another const fn",
            "ordinary()",
        ),
        (
            "type R { n:i64=N, x:i64 } const fn size()->i64{if false {return (R {x:1}).n;} return 2;}",
            "cyclic",
            "N",
        ),
        (
            "type R { n:i64=ordinary(), x:i64 } const fn size()->i64{if false {return (R {x:1}).n;} return 2;} fn ordinary()->i64{return 1;}",
            "only call another const fn",
            "ordinary()",
        ),
        (
            "type R { data:[i64;N] } const fn size()->i64{if false {return array_len((R {data:[1]}).data);} return 1;}",
            "cyclic",
            "N",
        ),
        (
            "type R { n:i64 } fn ordinary()->R{return R {n:1};} const fn size()->i64{return if true {2} else {(R {..ordinary(), n:3}).n};}",
            "only call another const fn",
            "ordinary()",
        ),
        (
            "type string { n:i64=2, x:i64 } const fn size()->i64{return (string {x:1}).n;}",
            "reserved for a built-in type",
            "string",
        ),
        (
            "enum E{Data{a:[i64;N]},Empty} const fn size()->i64{v:E=E::Empty{};return 2;}",
            "cyclic",
            "N",
        ),
        (
            "enum E{Ready,Empty} const fn size()->i64{return match (E::Ready {}) {E::Ready{}=>2,E::Empty{}=>N,};}",
            "cyclic",
            "N",
        ),
        (
            "enum E{Ready,Empty} const fn size()->i64{return match (E::Ready {}) {E::Ready{}=>2,E::Empty{} if ordinary()=>1,E::Empty{}=>3,};} fn ordinary()->bool{print(1);return true;}",
            "only call another const fn",
            "ordinary()",
        ),
        (
            "enum E{Data{n:i64},Empty} const fn size()->i64{return match (E::Data{n:0}) {E::Data{n:d}=>4/d,E::Empty{}=>1,};}",
            "division-by-zero",
            "4/d",
        ),
        ("const fn size()->i64{return 0;}", "greater than zero", "N"),
        (
            "const fn size()->i64{return 1 / 0;}",
            "division-by-zero",
            "1 / 0",
        ),
    ] {
        let source = format!("const N:i64=size(); {functions} type T {{ a:[i64; N] }}");
        let error = compile_to_ir(&source).unwrap_err();
        assert!(error.message().contains(reason), "{source}: {error:?}");
        let span = error.primary_span().unwrap();
        assert_eq!(&source[span.start()..span.end()], site);
    }
    let mut source = String::from("const N:i64=level_0(); type T { a:[i64; N] }\n");
    for i in 0..130 {
        source.push_str(&format!(
            "const fn level_{i}()->i64{{return level_{}();}}\n",
            i + 1
        ));
    }
    source.push_str("const fn level_130()->i64{return 1;}");
    let error = compile(&source).unwrap_err();
    assert_eq!(error.message(), "array length dependency depth exceeds 128");
    let span = error.primary_span().unwrap();
    assert_eq!(&source[span.start()..span.end()], "level_127()");
}

#[test]
fn used_defaults_and_aggregate_constants_can_supply_lengths() {
    let source = r#"
        fn runtime() -> i64 { print("runtime"); return 99; }
        type Size { n: i64 = 2, ignored: i64 = runtime() }
        const SETTINGS: Size = Size { ignored: 0 };
        const UPDATED: Size = Size { ..SETTINGS, n: 3 };
        const COUNT: i64 = UPDATED.n;
        enum Choice { Data { values: [i64; COUNT] }, Empty }
        const EMPTY: Choice = Choice::Empty {};
        a: [string; COUNT] = ["a", "b", "c"];
        print(array_len(a));
        match EMPTY { Choice::Empty {} => { print("empty"); }, Choice::Data { values: x } => { print(array_len(x)); } }
    "#;
    assert_eq!(run_vm(source).unwrap(), "3\nempty\n");
    assert_eq!(run_vm("type Size { n: i64 = 2, marker: bool } const N: i64 = (Size { marker: true }).n; a: [i64; N] = [1, 2]; print(array_len(a));").unwrap(), "2\n");
}

#[test]
fn all_integer_constant_types_are_lengths_without_numeric_coercion() {
    for ty in ["i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64"] {
        assert_eq!(
            run_vm(&format!(
                "const N: {ty} = 2; a: [bool; N] = [true, false]; print(array_len(a));"
            ))
            .unwrap(),
            "2\n"
        );
    }
}

#[test]
fn invalid_lengths_and_cycles_fail_before_execution() {
    for (source, reason) in [
        ("const N: i64 = 0; a: [i64; N] = [1];", "greater than zero"),
        ("const N: i64 = -1; a: [i64; N] = [1];", "greater than zero"),
        (
            "const N: u64 = 18446744073709551615; type T { a: [i64; N] }",
            "too large",
        ),
        (
            "const N: bool = true; type T { a: [i64; N] }",
            "integer type",
        ),
        ("const N: f64 = 2.0; type T { a: [i64; N] }", "integer type"),
        (
            "const N: string = \"2\"; type T { a: [i64; N] }",
            "integer type",
        ),
        ("N: i64 = 2; a: [i64; N] = [1, 2];", "constant"),
        (
            "fn size() -> i64 { return 2; } const N: i64 = size(); type T { a: [i64; N] }",
            "function calls",
        ),
        (
            "const N: i64 = 1 / 0; type T { a: [i64; N] }",
            "division-by-zero",
        ),
        (
            "const A: i64 = B; const B: i64 = A; type T { a: [i64; A] }",
            "cyclic",
        ),
        (
            "const N: i64 = array_len(DATA); const DATA: [i64; N] = [1];",
            "cyclic",
        ),
        (
            "type T { a: [i64; N] } const N: i64 = array_len((T { a: [1] }).a);",
            "cyclic",
        ),
        ("const N: i64 = 2; a: [i64; N] = [1];", "length mismatch"),
        ("const N: i64 = 100001; type T { a: [i64; N] }", "storage"),
        ("type T { a: [[i64; 1000]; 1000] }", "storage"),
    ] {
        for error in [
            compile(source).unwrap_err(),
            compile_to_ir(source).unwrap_err(),
        ] {
            assert!(error.message().contains(reason), "{source}: {error:?}");
            assert!(error.primary_span().is_some());
        }
    }
    for source in [
        "const N: i64 = 2; a: [i64; N + 1] = [1, 2, 3];",
        "a: [i64; array_len([1])] = [1];",
    ] {
        assert!(compile(source).is_err());
    }
}

#[test]
fn ir_preserves_length_references_and_defining_expression_origins() {
    let source = "// 日本語\r\nconst N: i64 = 1 + 1;\r\na: [i64; N] = [1, 2];";
    let mut sources = cerune_lang::source::SourceMap::new();
    let file = sources.add("lengths.ceru", source);
    let program = cerune_lang::compile_source_to_ir(sources.get(file).unwrap()).unwrap();
    let definition = &program.constant_definitions[0];
    assert_eq!(sources.slice(definition.initializer.span), Some("1 + 1"));
    assert_eq!(definition.array_length_uses.len(), 1);
    assert_eq!(sources.slice(definition.array_length_uses[0]), Some("N"));
    assert!(cerune_lang::ir::text::emit(&program).contains("array-length %N@0 => 2"));
    for (text, slice) in [
        ("const N: i64 = 1 / 0; type T { x: [i64; N] }", "1 / 0"),
        ("const N: i64 = 0; type T { x: [i64; N] }", "N"),
    ] {
        let error = compile_to_ir(text).unwrap_err();
        let span = error.primary_span().unwrap();
        assert_eq!(&text[span.start()..span.end()], slice);
    }
}

#[test]
fn length_dependency_depth_is_bounded() {
    let mut source = String::from("type T { values: [i64; N0] }\n");
    for i in 0..130 {
        source.push_str(&format!("const N{i}: i64 = N{};\n", i + 1));
    }
    source.push_str("const N130: i64 = 1;");
    assert!(compile(&source).unwrap_err().message().contains("depth"));
}

#[path = "support/length_constant_cases.rs"]
mod length_constant_cases;
#[test]
fn examples_match_known_outputs() {
    for &(source, expected) in length_constant_cases::CASES {
        assert_eq!(run_vm(source).unwrap(), expected);
    }
}

#[test]
fn storage_limits_apply_equally_to_literal_constant_and_inferred_types() {
    for source in [
        "fn f(values: [i64; 100001]) -> void {}",
        "const N: i64 = 100001; fn f(values: [i64; N]) -> void {}",
        "fn f(values: [i64; 100000]) -> void { copy: infer = [values, values]; }",
        "type Row { a: [i64; 60000] } type Pair { first: Row, second: Row }",
    ] {
        assert!(
            compile(source).unwrap_err().message().contains("storage"),
            "{source}"
        );
    }
    compile("const N: i64 = 100000; fn f(values: [i64; N]) -> void {}").unwrap();
}

#[test]
fn unused_defaults_and_short_circuit_do_not_change_length_values() {
    assert_eq!(
        run_vm(
            r#"
        type Config { value: i64 = 1 / 0, size: i64 }
        const CONFIG: Config = Config { value: 0, size: 2 };
        const LENGTH: i64 = CONFIG.size;
        const SKIPPED: bool = true || 1 / 0 == 0;
        type Pair { a: [i64; LENGTH] }
        print(SKIPPED);
        print(array_len((Pair { a: [1, 2] }).a));
    "#
        )
        .unwrap(),
        "true\n2\n"
    );
    let error = compile("fn f() -> bool { return true; } const FLAG: bool = true || f(); type P { flag: bool, n: i64 } const N: i64 = (P { flag: FLAG, n: 2 }).n; type A { data: [i64; N] }").unwrap_err();
    assert!(error.message().contains("function calls"));
}

#[allow(dead_code)]
#[path = "support/runtime_cases.rs"]
mod runtime_cases;
#[test]
fn runtime_failures_keep_the_use_site_instead_of_the_length_definition() {
    for &(source, code, output, expression) in runtime_cases::CONSTANT_LENGTH_FAILURES {
        let ir = compile_to_ir(source).unwrap();
        let error =
            cerune_lang::run_bytecode(&cerune_lang::bytecode::lower(&ir).unwrap()).unwrap_err();
        let failure = error.runtime_failure().unwrap();
        assert_eq!(failure.code.name(), code);
        assert_eq!(error.vm_error().output(), output);
        assert_eq!(
            &source[failure.span.start()..failure.span.end()],
            expression
        );
    }
}

#[test]
fn semantic_model_resolves_original_ast_annotations_without_losing_names() {
    let ast = compile("const N: i64 = 2; values: [[i64; N]; N] = [[1, 2], [3, 4]];").unwrap();
    let cerune_lang::ast::StmtKind::Binding {
        type_spec: cerune_lang::ast::TypeSpec::Explicit(ty),
        ..
    } = &ast.statement(0).kind
    else {
        panic!()
    };
    assert!(matches!(
        ty.kind,
        cerune_lang::ast::TypeRefKind::ArrayConstant { .. }
    ));
    let model = cerune_lang::semantic::analyze(&ast).unwrap();
    assert_eq!(
        model.type_name(model.resolve_type_ref(ty).unwrap()),
        "[[i64; 2]; 2]"
    );
}
