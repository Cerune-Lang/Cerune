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
