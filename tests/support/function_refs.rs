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
fn malformed_references_fail_before_execution() {
    for (src, reason) in [
        ("f: = fn missing;", "unknown function"),
        ("fn main()->void {f: = fn main;}", "other than main"),
        (
            "fn echo<T>(x:T)->T{return x;} f: = fn echo;",
            "concrete Cerune function",
        ),
        (
            "fn size(borrow x:[i64])->i64{return array_len(x);} f: = fn size;",
            "concrete Cerune function",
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
            "fn size<T>(borrow x:[T])->i64 { return array_len(x); } f: = fn size::<u8>;",
            "size",
            "concrete Cerune function",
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
