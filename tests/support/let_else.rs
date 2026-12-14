use cerune_lang::{
    bytecode, compile_to_ir, format, ir_executor, mir, mir_executor, run_bytecode, run_vm,
    runtime::trace::Event, ssa_executor,
};

#[test]
fn one_call_and_one_branch_per_row() {
    let src = include_str!("../../examples/modules/total.ceru");
    let expected = "skipped\nskipped\n7\n";
    let ir = compile_to_ir(src).unwrap();
    for limit in [0, 2, 4096] {
        let (result, trace) = ir_executor::run_with_trace(&ir, limit);
        assert_eq!(result.unwrap(), expected);
        if limit == 4096 {
            let mut decisions = Vec::new();
            let mut calls = 0;
            let mut branch_id = None;
            for event in trace.events() {
                match event {
                    Event::Call { site, .. }
                        if site.span.start() == src.find("num::parse_i64(text)").unwrap() =>
                    {
                        calls += 1
                    }
                    Event::Branch { site, taken }
                        if site.span.start() == src.find("num::ParseI64::Value").unwrap() =>
                    {
                        assert_eq!(
                            site.span.end(),
                            site.span.start() + "num::ParseI64::Value".len()
                        );
                        assert_eq!(
                            branch_id.get_or_insert(site.node.unwrap()),
                            &site.node.unwrap()
                        );
                        decisions.push(*taken);
                    }
                    _ => {}
                }
            }
            assert_eq!(calls, 4);
            assert_eq!(decisions, [true, false, false, true]);
        }
    }
    let m = mir::lower(&ir).unwrap();
    assert_eq!(mir_executor::run(&m).unwrap(), expected);
    let s = mir::ssa::construct(&m).unwrap();
    assert_eq!(ssa_executor::run(&s).unwrap(), expected);
    for pass in mir::ssa::Pass::ALL {
        assert_eq!(
            ssa_executor::run(pass.apply(&s).unwrap().program()).unwrap(),
            expected
        );
    }
    for style in [
        format::LetStyle::Preserve,
        format::LetStyle::Show,
        format::LetStyle::Hide,
    ] {
        let formatted = format::format(src, style).unwrap();
        assert!(formatted.contains("let num::ParseI64::Value"));
        assert_eq!(format::format(&formatted, style).unwrap(), formatted);
        assert_eq!(run_vm(&formatted).unwrap(), expected);
    }
}

#[test]
fn a_fallback_can_return_a_different_type_or_leave_a_loop() {
    let src = r#"
        import "std:option" as o;
        import "std:result" as r;
        fn label(x:r::Result<o::Option<string>,i64>)->string{
            let r::Result::<o::Option<string>,i64>::Ok{value:maybe}=x else {return "err";};
            let o::Option::<string>::Some{value:name}=maybe else {return "missing";};
            return name;
        }
        print(label(r::Result::<o::Option<string>,i64>::Err{error:2}));
        print(label(r::Result::<o::Option<string>,i64>::Ok{value:o::Option::<string>::None{}}));
        print(label(r::Result::<o::Option<string>,i64>::Ok{value:o::Option::<string>::Some{value:"青"}}));
        for (v:i64 in [0,1,2]){
            let o::Option::<i64>::None{}=o::Option::<i64>::Some{value:v} else {
                if v==0 {continue;} else {print(v);break;}
            };
            print("unexpected");
        }
    "#;
    assert_eq!(run_vm(src).unwrap(), "err\nmissing\n青\n1\n");
}

#[test]
fn local_enums_use_the_same_pattern_rules_in_a_single_source() {
    let src = r#"enum Point{Pair{x:i64,y:i64},End}
        fn first(p:Point)->i64{
            let Point::Pair{x:n,y:_}=p else{return -1;};
            return n;
        }
        print(first(Point::End{}));
        print(first(Point::Pair{x:10,y:11}));"#;
    assert_eq!(run_vm(src).unwrap(), "-1\n10\n");
    for bad in [
        src.replace("y:_", "y:n"),
        src.replace(",y:_", ""),
        src.replace("x:n", "x:p"),
        src.replace("let Point", "n:i64=2;let Point"),
        src.replace("return n;", "n:i64=3;return n;"),
        src.replace("return -1;", "return n;"),
        src.replace("return -1;", "break;"),
        src.replace("=p else", "=7 else"),
    ] {
        assert!(compile_to_ir(&bad).is_err(), "{bad}");
    }
    for bad in ["", "print(3);", "if true{return 0;}", "while true{break;}"] {
        let source = src.replace("return -1;", bad);
        let err = compile_to_ir(&source).unwrap_err();
        assert!(err.message().contains("let-else fallback"), "{err:?}");
        assert_eq!(
            err.primary_span().unwrap().start(),
            source.find("else").unwrap()
        );
    }
}

#[test]
fn an_evaluation_stop_does_not_enter_the_fallback() {
    let src = r#"enum Value {Number{n:i64},Missing}
        fn f(i:i64)->i64{
            print("before");
            let Value::Number{n:n}=Value::Number{n:1/i} else {print("fallback"); return 0;};
            return n;
        }
        print(f(0));"#;
    let ir = compile_to_ir(src).unwrap();
    let err = ir_executor::run(&ir).unwrap_err();
    let reason = err.runtime_failure().unwrap();
    assert_eq!(reason.code.name(), "division-by-zero");
    assert_eq!(err.origin().unwrap().span.start(), src.find("1/i").unwrap());
    assert_eq!(err.output(), "before\n");
    let code = bytecode::lower(&ir).unwrap();
    let vm = run_bytecode(&code).unwrap_err();
    assert_eq!(vm.runtime_failure(), Some(reason));
    assert_eq!(vm.vm_error().output(), err.output());
    let m = mir::lower(&ir).unwrap();
    let s = mir::ssa::construct(&m).unwrap();
    let e = mir_executor::run(&m).unwrap_err();
    assert_eq!(e.runtime_failure(), Some(reason));
    assert_eq!(e.output(), err.output());
    let e = ssa_executor::run(&s).unwrap_err();
    assert_eq!(e.runtime_failure(), Some(reason));
    assert_eq!(e.output(), err.output());
}

#[test]
fn mixed_forms_share_the_same_scope_and_nesting_limit() {
    let src = r#"import "std:option" as o;
        fn f(x:o::Option<i64>)->o::Option<i64>{
            i:i64=x?;
            let o::Option::<i64>::Some {value:n}=x else {return x;};
            j:i64=x?;
            return o::Option::<i64>::Some {value:i+n+j};
        }
        print(f(o::Option::<i64>::Some{value:2}));"#;
    assert_eq!(run_vm(src).unwrap(), "Some{value: 6}\n");
    for name in ["i", "j", "x"] {
        let bad = src.replace("value:n", &format!("value:{name}"));
        let err = compile_to_ir(&bad).unwrap_err();
        assert_eq!(err.message(), format!("duplicate binding `{name}`"));
    }
    let bad = src.replace(
        "i:i64=x?;",
        &(0..6).map(|k| format!("v{k}:i64=x?;")).collect::<String>(),
    );
    let err = compile_to_ir(&bad).unwrap_err();
    assert!(err.message().contains("syntax nesting"));
}
