use super::value_selection::compare;
use cerune_lang::{compile, compile_to_ir, run_vm};

#[test]
fn references_survive_arrays_generics_void_calls_and_short_circuiting() {
    let src = r#"
fn id<T>(x:T)->T{return x;}
fn a()->i64{return 3;}
fn b()->i64{return 6;}
fn show(x:i64)->void{print(x);}
fn side()->bool{print(99);return true;}
callbacks:[fn()->i64;2]=[fn a,fn b];
f: = id(callbacks[1]);
invoke(fn show, id(invoke(f)));
print(invoke(callbacks[0]));
print(true || invoke(fn side));
"#;
    assert_eq!(run_vm(src).unwrap(), "6\n3\ntrue\n");
    let text = cerune_lang::ir::text::emit(&compile_to_ir(src).unwrap());
    assert_eq!(text.matches("; lower function-dispatch ").count(), 4);
    let start = src.find("invoke(f)").unwrap();
    assert!(text.contains(&format!("bytes={start}..{}]", start + "invoke(f)".len())));
    let formatted = cerune_lang::format::format(src, Default::default()).unwrap();
    assert!(formatted.contains("fn() -> i64"));
    assert_eq!(run_vm(&formatted).unwrap(), "6\n3\ntrue\n");
}

#[test]
fn a_local_function_named_invoke_keeps_its_meaning() {
    assert_eq!(
        run_vm("fn invoke(x:i64)->i64{return x+1;}print(invoke(6));").unwrap(),
        "7\n"
    );
}

#[test]
fn a_borrowing_callback_determines_the_record_type_and_can_return_a_snapshot() {
    let source = r#"
        type Header { id: i64, data: [i64] }
        type Ops<T: Record> { read: fn(borrow T) -> i64 }
        fn register<T: Record>(read: fn(borrow T) -> i64) -> Ops<T> {
            return Ops::<T> { read: read };
        }
        fn inspect<T: Record>(ops: Ops<T>, borrow row: T) -> i64 {
            return invoke(ops.read, borrow row);
        }
        fn read(borrow row: Header) -> i64 { return row.id; }
        fn own(row: Header) -> i64 { return row.id + 1; }
        fn snapshot(borrow row: Header) -> Header { return row; }
        ops: = register(fn read);
        mut row: = Header { id: 7, data: array_copy([10, 20]) };
        saved: = invoke(fn snapshot, borrow row);
        row = Header { id: 9, data: array_copy([30]) };
        print(inspect(ops, borrow row));
        print(invoke(fn own, row));
        print(inspect(ops, borrow saved));
        print(saved.data);
    "#;
    compare(source, "9\n10\n7\n[10, 20]\n");
}

#[test]
fn captured_values_and_borrowed_parameters_reach_the_selected_target() {
    let source = r#"
        type Header { id: i64 }
        fn add(borrow row: Header, n: i64) -> i64 { return row.id + n; }
        mut bias: i64 = 5;
        choices: [fn(borrow Header, i64) -> i64; 2] = [
            fn add,
            fn [bias: i64](borrow row: Header, n: i64) -> i64 { return row.id + n + bias; }
        ];
        bias = 99;
        row: = Header { id: 10 };
        for (f: infer in choices) { print(invoke(f, borrow row, 2)); }
    "#;
    compare(source, "12\n17\n");
    let formatted = cerune_lang::format::format(source, Default::default()).unwrap();
    assert!(
        formatted.contains("fn(borrow Header, i64) -> i64"),
        "{formatted}"
    );
    assert_eq!(run_vm(&formatted).unwrap(), "12\n17\n");
}

#[test]
fn forwarding_a_subslice_keeps_relative_offsets_and_the_next_argument_type() {
    let source = r#"
        fn head<T>(borrow xs: [T]) -> T { return xs[0]; }
        fn keep<T>(f: fn(borrow [T]) -> T) -> fn(borrow [T]) -> T { return f; }
        fn next(borrow xs: [i64], f: fn(borrow [i64]) -> i64) -> i64 {
            return invoke(f, borrow xs[1 .. 3]);
        }
        fn show(borrow left: [i64], n: u8, borrow right: [i64]) -> void {
            print((left[0], n, array_len(right)));
        }
        first: = keep(fn head::<i64>);
        fixed: = [10, 20, 30, 40];
        mut data: = array_copy(fixed);
        print(next(borrow fixed[1 .. 4], first));
        print(invoke(first, borrow data[1 .. 3]));
        invoke(fn show, borrow data[2 .. 4], 255, borrow data[4 .. 4]);
        data[1] = 99;
        print(invoke(first, borrow data[1 .. 3]));
    "#;
    let expected = "30\n20\n(30, 255, 0)\n99\n";
    compare(source, expected);
    let formatted = cerune_lang::format::format(source, Default::default()).unwrap();
    assert!(formatted.contains("fn(borrow [i64]) -> i64"), "{formatted}");
    assert_eq!(run_vm(&formatted).unwrap(), expected);
}

#[test]
fn borrowed_slices_preserve_fixed_and_dynamic_rows_through_generic_callbacks() {
    let source = r#"
        const WIDTH: u8 = 2;
        fn fixed(borrow rows: [[i64; WIDTH]]) -> i64 { return rows[0][1]; }
        fn dynamic(borrow rows: [[i64]]) -> i64 { return rows[0][1]; }
        fn keep<T>(f: fn(borrow [T]) -> i64) -> fn(borrow [T]) -> i64 { return f; }
        rows: = [[1, 2], [3, 4]];
        ragged: = array_copy([array_copy([5]), array_copy([6, 7, 8])]);
        read: fn(borrow [[i64; 2]]) -> i64 = keep(fn fixed);
        other: = keep(fn dynamic);
        print(fixed(borrow rows[1 .. 2]));
        print(invoke(read, borrow rows[1 .. 2]));
        print(dynamic(borrow ragged[1 .. 2]));
        print(invoke(other, borrow ragged[1 .. 2]));
    "#;
    compare(source, "4\n4\n7\n7\n");
    for row in ["[i64; 3]", "[i64]"] {
        let bad = format!(
            "{source} fn accept(f: fn(borrow [{row}]) -> i64) -> void {{}} accept(fn fixed);"
        );
        let err = compile_to_ir(&bad).unwrap_err();
        let at = err.primary_span().unwrap();
        assert_eq!(at.start(), bad.rfind("fn fixed").unwrap(), "{err:?}");
        assert_eq!(&bad[at.start()..at.end()], "fn fixed", "{err:?}");
    }
}

#[test]
fn formatting_distinguishes_a_borrowed_slice_from_indexing_a_variable_named_borrow() {
    let src = "fn read(borrow xs:[i64])->i64{return xs[0];}
        get:fn(borrow[i64])->i64=fn read;
        borrow:=[9];print(invoke(get,borrow borrow));print(borrow[0]);";
    let formatted = cerune_lang::format::format(src, cerune_lang::format::LetStyle::Hide).unwrap();
    assert!(formatted.contains("fn(borrow [i64])"), "{formatted}");
    assert!(formatted.contains("print(borrow[0])"), "{formatted}");
    assert_eq!(run_vm(&formatted).unwrap(), "9\n9\n");
}

#[test]
fn direct_calls_and_invoke_reject_the_same_borrow_at_the_same_argument() {
    let declarations = r#"
        type Header { id: i64 }
        type Other { id: i64 }
        fn check(borrow record: Header, borrow xs: [i64], ok: bool) -> void {}
        fn own(record: Header) -> void {}
        record: = Header { id: 1 };
        other: = Other { id: 1 };
        mut data: = array_copy([2, 3]);
        flags: = [true];
    "#;
    for (call, site) in [
        ("check(record, borrow data, true);", "record"),
        ("check(borrow other, borrow data, true);", "other"),
        ("check(borrow record, data, true);", "data"),
        ("check(borrow record, borrow flags, true);", "flags"),
        (
            "check(borrow record, borrow data[0 .. false], true);",
            "false",
        ),
        (
            "check(borrow record, borrow data, array_try_push(data, 4));",
            "data",
        ),
        ("check(borrow record, borrow data, 4);", "4"),
        (
            "defer check(borrow record, borrow data, true);",
            "borrow record",
        ),
        ("own(borrow record);", "borrow record"),
    ] {
        let indirect = call
            .replace("check(", "invoke(fn check, ")
            .replace("own(", "invoke(fn own, ");
        for statement in [call, &indirect] {
            let src = format!("{declarations}{statement}");
            for err in [compile(&src).unwrap_err(), compile_to_ir(&src).unwrap_err()] {
                let at = err.primary_span().unwrap();
                assert_eq!(at.start(), src.rfind(site).unwrap(), "{statement}: {err:?}");
                assert_eq!(&src[at.start()..at.end()], site, "{statement}: {err:?}");
                if statement == indirect && site == "4" {
                    assert!(err.message().contains("invoke argument 3"), "{err:?}");
                }
            }
        }
    }
}

#[test]
fn a_callback_field_and_a_parameter_check_the_borrow_marker() {
    let declarations = r#"
        type Header { id: i64 }
        type Ops<T: Record> { read: fn(borrow T) -> i64 }
        fn read(borrow row: Header) -> i64 { return row.id; }
        fn own(row: Header) -> i64 { return row.id; }
        fn accept(f: fn(Header) -> i64) -> void {}
    "#;
    for (statement, site) in [
        ("ops: = Ops::<Header> { read: fn own };", "fn own"),
        ("accept(fn read);", "fn read"),
    ] {
        let src = format!("{declarations}{statement}");
        let err = compile_to_ir(&src).unwrap_err();
        let at = err.primary_span().unwrap();
        assert_eq!(&src[at.start()..at.end()], site, "{err:?}");
        for signature in ["fn(Header) -> i64", "fn(borrow Header) -> i64"] {
            assert!(err.message().contains(signature), "{err:?}");
        }
    }
}

#[test]
fn a_closure_cannot_keep_a_borrowed_record_after_return() {
    let source = r#"
        type Header { id: i64 }
        fn later(borrow row: Header) -> fn() -> i64 {
            return fn [borrow row: Header]() -> i64 { return row.id; };
        }
    "#;
    let err = compile_to_ir(source).unwrap_err();
    let at = err.primary_span().unwrap();
    let capture = source.rfind("borrow row: Header").unwrap();
    assert!(
        (capture..capture + "borrow row: Header".len()).contains(&at.start()),
        "{err:?}"
    );
}

#[test]
fn malformed_references_fail_before_execution() {
    for (src, reason) in [
        ("f: = fn missing;", "unknown function"),
        ("fn main()->void {f: = fn main;}", "other than main"),
        (
            "fn echo<T>(x:T)->T{return x;} f: = fn echo;",
            "concrete Cerune function",
        ),
        (
            "fn size(x:[i64])->i64{return array_len(x);} f: = fn size;",
            "borrow [T]",
        ),
        (
            "fn size(borrow x:[fn(i64)->i64])->i64{return array_len(x);} f: = fn size;",
            "nested function types",
        ),
        (
            r#"extern "C" fn effect()->void; f: = fn effect;"#,
            "concrete Cerune function",
        ),
        (
            "fn first(x:[i64;2])->i64{return x[0];}f: = fn first;",
            "numeric, bool or string",
        ),
        ("invoke();", "known signature"),
        ("invoke(true);", "function value"),
        (
            "fn f(x:bool)->bool{return x;} print(invoke(fn f));",
            "requires 1",
        ),
        (
            "fn f(x:bool)->bool{return x;} print(invoke(fn f,1));",
            "invoke argument 1 expects bool",
        ),
        (
            "fn f(x:bool)->bool{return x;} v:fn(i64)->bool=fn f;",
            "fn(i64) -> bool",
        ),
    ] {
        for e in [compile(src).unwrap_err(), compile_to_ir(src).unwrap_err()] {
            assert!(e.message().contains(reason), "{src} {e:?}");
            assert!(e.primary_span().is_some());
        }
    }
}

#[test]
fn bound_nested_match_expansion_and_count_distinct_targets_only() {
    let mut src = String::new();
    for i in 0..cerune_lang::parser::MAX_SYNTAX_NESTING {
        src.push_str(&format!(
            "fn a{i}()->i64{{return {i};}} f{i}:fn()->i64=fn a{i};\n"
        ));
    }
    src.push_str("print(invoke(fn a0));print(invoke(f1));");
    assert_eq!(run_vm(&src).unwrap(), "0\n1\n");
    src.push_str("fn more()->i64{return 0;} other: = fn more;");
    let error = compile_to_ir(&src).unwrap_err();
    assert!(error.message().contains("function targets per signature"));
    let span = error.primary_span().unwrap();
    assert_eq!(&src[span.start()..span.end()], "more");
}

#[test]
fn named_calls_and_function_values_prefer_the_same_local_definition() {
    for import in ["", r#"import "std:math" as m;"#] {
        let src = format!(
            r#"{import}
            fn wrapping_add(a:i64,b:i64)->i64{{return a-b;}}
            print(wrapping_add(7,2));
            print(invoke(fn wrapping_add,7,2));
            print(wrapping_mul(7,2));
        "#
        );
        assert_eq!(run_vm(&src).unwrap(), "5\n5\n14\n");
    }
}

#[test]
fn direct_calls_and_function_values_share_one_instance_per_key_type() {
    let src = r#"type Keys<K> { equal: fn(K, K) -> bool }
        fn compare<T>(a: T, b: T) -> bool {
            ops: = Keys::<T> { equal: fn same::<T> };
            return invoke(ops.equal, a, b);
        }
        print(same(1u64, 2u64));
        print(compare(2u64, 2u64));
        print(compare("a", "b"));
        print(invoke(fn same::<u64>, 2, 1));
        fn same<K>(a: K, b: K) -> bool { return a == b; }"#;
    assert_eq!(run_vm(src).unwrap(), "false\ntrue\nfalse\nfalse\n");
    let ir = compile_to_ir(src).unwrap();
    let mut origins = ir
        .function_definitions
        .iter()
        .filter_map(|f| f.generic_origin.as_ref())
        .filter(|o| o.template == "same" && o.arguments == ["u64"]);
    let origin = origins.next().unwrap();
    assert!(origins.next().is_none());
    let mut sites = origin
        .calls
        .iter()
        .map(|usage| {
            let at = usage.span;
            let [arg] = usage.argument_spans.as_slice() else {
                panic!("expected one argument at {at:?}");
            };
            (
                &src[at.start()..at.end()],
                &src[arg.start()..arg.end()],
                usage.function_value,
                usage.inferred,
            )
        })
        .collect::<Vec<_>>();
    sites.sort_unstable();
    assert_eq!(
        sites,
        [
            ("fn same::<T>", "T", true, false),
            ("fn same::<u64>", "u64", true, false),
            ("same(1u64, 2u64)", "1u64", false, true),
        ]
    );
}

#[test]
fn two_lengths_and_a_capture_select_distinct_targets_at_one_invocation() {
    let src = r#"fn add<const N: i64>(x: i64) -> i64 { return x + N; }
        fn step<const M: i64>() -> fn(i64) -> i64 { return fn add::<M>; }
        scale: i64 = 7;
        steps: [fn(i64) -> i64; 3] = [
            fn add::<2>, step::<3>(), fn [scale: i64](x: i64) -> i64 { return x * scale; }
        ];
        for (f: fn(i64) -> i64 in steps) { print(invoke(f, 2)); }"#;
    let formatted = cerune_lang::format::format(src, Default::default()).unwrap();
    assert!(formatted.contains("fn add::<M>"), "{formatted}");
    for source in [src, &formatted] {
        assert_eq!(run_vm(source).unwrap(), "4\n5\n14\n");
    }
}

#[test]
fn function_signatures_type_bare_tuple_elements_before_numeric_defaults() {
    let source = r#"
        fn apply<T>(pair: (T, fn(T) -> T)) -> T {
            (v, f): = pair;
            return invoke(f, v);
        }
        fn id<T>(v: T) -> T { return v; }
        fn take(v: u8) -> u8 { return v; }
        print(apply((200, fn id::<u8>)));
        print(apply((100, fn take)));
        delta: u8 = 1;
        print(apply((50, fn [delta: u8](v: u8) -> u8 { return v + delta; })));
    "#;
    assert_eq!(run_vm(source).unwrap(), "200\n100\n51\n");
    let ir = compile_to_ir(source).unwrap();
    let origins = ir
        .function_definitions
        .iter()
        .filter_map(|f| f.generic_origin.as_ref())
        .map(|o| (o.template.as_str(), o.arguments.as_slice(), o.calls.len()))
        .collect::<Vec<_>>();
    assert_eq!(origins.len(), 2);
    assert!(origins.contains(&("id", &["u8".to_owned()][..], 1)));
    assert!(origins.contains(&("apply", &["u8".to_owned()][..], 3)));
    let err = compile_to_ir(&source.replace("200,", "200i64,")).unwrap_err();
    assert!(
        err.message().contains("conflicting arguments for T"),
        "{err:?}"
    );
}

#[test]
fn taking_a_function_value_checks_the_body_without_running_it() {
    let source = "fn log<T>(x: T) -> void { print(x + x); } f: = fn log::<u8>;";
    assert_eq!(run_vm(source).unwrap(), "");
    let invalid = format!("{source} log(3i64); bad: = fn log::<bool>;");
    for err in [
        compile(&invalid).unwrap_err(),
        compile_to_ir(&invalid).unwrap_err(),
    ] {
        let at = err.primary_span().unwrap();
        assert_eq!(&invalid[at.start()..at.end()], "x + x");
        let reference = invalid.find("fn log::<bool>").unwrap();
        let detail =
            format!("log::<bool> taken as a function value at source=0 bytes={reference}..");
        assert!(err.message().contains(&detail), "{err:?}");
        assert!(!err.message().contains("log::<u8>"), "{err:?}");
        assert!(!err.message().contains("log::<i64>"), "{err:?}");
    }
}

#[test]
fn invalid_specializations_point_to_the_argument_reference_or_function_body() {
    for (src, site, reason) in [
        (
            "fn id<T>(x:T)->T { return x; } f: fn(u8)->u8 = fn id;",
            "id",
            "specify all generic arguments",
        ),
        (
            "fn keep<T: Integer>(x:T)->T { return x; } f: = fn keep::<bool>;",
            "bool",
            "T requires Integer, found bool",
        ),
        (
            "fn pick<T, const N:i64>(x:T)->T { return x; } f: = fn pick::<u8>;",
            "fn pick::<u8>",
            "requires 2 generic arguments",
        ),
        (
            r#"import "std:runtime" as rt; f: = fn rt::attempt::<i64>;"#,
            "rt::attempt",
            "attempt requires a direct call",
        ),
        (
            "fn count<const N:i64>()->i64 { return N; } f: = fn count::<0>;",
            "0",
            "greater than zero",
        ),
        (
            "fn plain(x:i64)->i64 { return x; } f: = fn plain::<i64>;",
            "plain",
            "not a generic function",
        ),
        (
            "fn size<T>(borrow x:[T])->i64 { return array_len(x); } f: = fn size;",
            "size",
            "specify all generic arguments",
        ),
        (
            "fn id<T>(x:T)->T { return x; } fn check(f:fn(u64)->u64)->void {} check(fn id::<u8>);",
            "fn id::<u8>",
            "argument `f` expects fn(u64) -> u64, found fn(u8) -> u8",
        ),
        (
            "fn twice<T>(x:T)->T { return x + x; } print(true || invoke(fn twice::<bool>, false));",
            "x + x",
            "cannot apply `+` to bool",
        ),
    ] {
        for err in [compile(src).unwrap_err(), compile_to_ir(src).unwrap_err()] {
            let at = err.primary_span().unwrap();
            assert_eq!(at.start(), src.rfind(site).unwrap(), "{err:?}");
            assert_eq!(&src[at.start()..at.end()], site, "{err:?}");
            assert!(err.message().contains(reason), "{src} {err:?}");
        }
    }
}
