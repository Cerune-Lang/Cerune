use cerune_lang::{
    bytecode, compile_to_ir, format, ir_executor, mir, mir_executor, run_bytecode, run_vm,
    runtime::trace::Event, ssa_executor,
};

#[test]
fn one_call_and_one_branch_per_row() {
    let src = include_str!("../../examples/modules/total.ceru");
    let indented = indent_blocks(src);
    assert!(indented.contains("num::parse_i64(text) else:"));
    for source in [src, &indented] {
        check_calls_and_branches(source);
    }
}

fn indent_blocks(src: &str) -> String {
    format::format_with_style(
        src,
        format::Style {
            blocks: format::BlockStyle::Indent,
            ..Default::default()
        },
    )
    .unwrap()
}

fn check_calls_and_branches(src: &str) {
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
        assert_eq!(
            formatted.contains("let num::ParseI64::Value"),
            style == format::LetStyle::Show
        );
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
        assert!(err.message().contains("binding-else fallback"), "{err:?}");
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
    let indented = indent_blocks(src);
    for source in [src, &indented] {
        check_evaluation_stop(source);
    }
}

fn check_evaluation_stop(src: &str) {
    let ir = compile_to_ir(src).unwrap();
    let err = ir_executor::run(&ir).unwrap_err();
    let reason = err.runtime_failure().unwrap();
    assert_eq!(reason.code.name(), "division-by-zero");
    let span = err.origin().unwrap().span;
    assert_eq!(src[span.start()..span.end()].replace(' ', ""), "1/i");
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
fn mixed_forms_share_names_and_only_binding_else_nests_the_tail() {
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
    let steps = |prefix: &str| {
        (0..8)
            .map(|k| format!("{prefix}{k}:i64=x?;"))
            .collect::<String>()
    };
    let chain = src
        .replace("i:i64=x?;", &steps("a"))
        .replace("j:i64=x?;", &steps("b"))
        .replace("i+n+j", "a0+a7+n+b0+b7");
    assert_eq!(run_vm(&chain).unwrap(), "Some{value: 10}\n");
    let bad = chain.replace(
        "a0+a7+n+b0+b7",
        &format!("{}n{}", "(".repeat(13), ")".repeat(13)),
    );
    let err = compile_to_ir(&bad).unwrap_err();
    assert!(err.message().contains("syntax nesting"));
}

#[test]
fn optional_prefix_keeps_the_same_pattern_and_source_origins() {
    use cerune_lang::{
        ast::{Item, StmtKind},
        lexer, parser,
    };
    for prefix in ["", "let "] {
        let source = format!(
            "enum E{{A{{x:i64}},B}} fn get(e:E)->i64{{{prefix}E::A{{x:n}}=e else{{return 0;}};return n;}} print(get(E::A{{x:7}}));"
        );
        let (module, syntax) =
            parser::parse_module_with_syntax(lexer::lex(&source).unwrap()).unwrap();
        let Item::FunctionDefinition(f) = &module.program.items[1] else {
            panic!("missing get")
        };
        let statement = &f.body[0];
        let StmtKind::BindingElse { arm, else_span, .. } = &statement.kind else {
            panic!("missing binding-else")
        };
        assert_eq!(syntax.bindings.len(), 1);
        let binding = syntax.bindings[0];
        assert_eq!(binding.let_span.is_some(), !prefix.is_empty());
        assert_eq!(binding.start.start(), statement.span.start());
        assert_eq!(
            &source[arm.variant_span.start()..arm.variant_span.end()],
            "E::A"
        );
        assert_eq!(&source[else_span.start()..else_span.end()], "else");
        let (out, trace) = ir_executor::run_with_trace(&compile_to_ir(&source).unwrap(), 32);
        assert_eq!(out.unwrap(), "7\n");
        assert!(trace.events().iter().any(|e| matches!(e,Event::Branch{site,taken:true} if site.node.is_some() && site.span==arm.variant_span)));
        let top = format!("{prefix}E::B{{}}=e else{{return;}};");
        let err = compile_to_ir(&top).unwrap_err();
        assert_eq!(err.message(), "binding-else requires an enclosing block");
        assert_eq!(err.primary_span().unwrap().start(), prefix.len());
    }
}

#[test]
fn contextual_let_and_nested_type_arguments_round_trip() {
    let local = "enum E{A{x:i64},B} fn f(e:E)->i64{E::A{x:n}=e else{return 0;};mut let:i64=1;let=n;return let;}print(f(E::A{x:5}));";
    let src = r#"
        import "std:option" as let;
        fn show<T>(x:T)->void { print(x); }
        fn read(v:let::Option<let::Option<i64>>)->void {
            let::Option::<let::Option<i64>>::Some{value:inner}=v else{return;};
            let let::Option::<i64>::Some{value:n}=inner else{return;};
            show::<let::Option<i64>>(inner);
            mut value:i64=0;
            value=n;
            print(value);
        }
        read(let::Option::<let::Option<i64>>::Some{value:let::Option::<i64>::Some{value:8}});
    "#;
    for style in [
        format::LetStyle::Show,
        format::LetStyle::Preserve,
        format::LetStyle::Hide,
    ] {
        let text = format::format(src, style).unwrap();
        assert_eq!(
            text.matches("let let::Option::").count(),
            match style {
                format::LetStyle::Show => 2,
                format::LetStyle::Preserve => 1,
                format::LetStyle::Hide => 0,
            },
            "{text}"
        );
        assert_eq!(format::format(&text, style).unwrap(), text);
        assert_eq!(run_vm(&text).unwrap(), "Some{value: 8}\n8\n");
        let names = format::format(local, style).unwrap();
        assert_eq!(run_vm(&names).unwrap(), "5\n");
    }
}

#[test]
fn the_equal_sign_charges_two_levels_regardless_of_prefix() {
    for prefix in ["", "let "] {
        let binding = format!("{prefix}E::A{{}}=e else{{return;}};");
        let make = |n| {
            format!(
                "enum E{{A,B}} fn f(e:E)->void{{{}print(1);}}f(E::A{{}});",
                binding.repeat(n)
            )
        };
        assert_eq!(run_vm(&make(7)).unwrap(), "1\n");
        let too_deep = make(8);
        let err = compile_to_ir(&too_deep).unwrap_err();
        assert!(
            err.message().contains("after expanding binding-else"),
            "{err:?}"
        );
        assert_eq!(
            err.primary_span().unwrap().start(),
            too_deep.rfind("=e").unwrap()
        );
    }
}

#[test]
fn only_a_variant_pattern_can_introduce_binding_else() {
    use cerune_lang::{
        ast::{Item, StmtKind},
        lexer, parser,
    };
    // Look at the syntax alone. Even a comparison on a type without equality
    // must reach type checking without introducing a new binding.
    let src = r#"fn read()->void{
        m::record(1);
        m::record::<o::Option<i64>>(x);
        current: = E::A{x:n};
        current = E::B{};
        items[0] = current;
        print(E::A{x:n} == current);
        match current { E::A{x:i}=>{print(i);}, E::B{}=>{} }
        E::A{x:k} = current else{return;};
        print(k);
    }"#;
    let (module, syntax) = parser::parse_module_with_syntax(lexer::lex(src).unwrap()).unwrap();
    let Item::FunctionDefinition(function) = &module.program.items[0] else {
        panic!("missing function")
    };
    let body = &function.body;
    assert_eq!(syntax.bindings.len(), 2);
    assert!(matches!(body[0].kind, StmtKind::Call { .. }));
    assert!(matches!(body[1].kind, StmtKind::Call { .. }));
    assert!(matches!(body[2].kind, StmtKind::Binding { .. }));
    assert!(matches!(body[3].kind, StmtKind::Assignment { .. }));
    assert!(matches!(body[4].kind, StmtKind::Assignment { .. }));
    assert!(matches!(body[5].kind, StmtKind::Print { .. }));
    assert!(matches!(body[6].kind, StmtKind::Match { .. }));
    let StmtKind::BindingElse { arm, .. } = &body[7].kind else {
        panic!("missing binding-else")
    };
    assert!(
        matches!(&arm.fields[0].binding, cerune_lang::ast::TuplePatternItem::Name(name, _) if name == "k")
    );
    assert_eq!(arm.body.len(), 1);
    assert!(matches!(arm.body[0].kind, StmtKind::Print { .. }));
    for bad in [
        src.replace("= current else", ": = current else"),
        src.replace("= current else", "== current else"),
        src.replace("= current else{return;}", "= current"),
    ] {
        assert!(
            parser::parse_module(lexer::lex(&bad).unwrap()).is_err(),
            "{bad}"
        );
    }
}
