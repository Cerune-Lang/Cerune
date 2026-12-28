use cerune_lang::{
    bytecode, compile_to_ir, format, ir_executor, mir, mir_executor, parser, run_bytecode, run_vm,
    runtime::trace::Event, ssa_executor,
};

pub(super) fn compare(source: &str, expected: &str) {
    let hir = compile_to_ir(source).unwrap();
    assert_eq!(ir_executor::run(&hir).unwrap(), expected);
    let m = mir::lower(&hir).unwrap();
    assert_eq!(mir_executor::run(&m).unwrap(), expected);
    let s = mir::ssa::construct(&m).unwrap();
    assert_eq!(ssa_executor::run(&s).unwrap(), expected);
    for pass in mir::ssa::Pass::ALL {
        assert_eq!(
            ssa_executor::run(pass.apply(&s).unwrap().program()).unwrap(),
            expected
        );
    }
    assert_eq!(
        run_bytecode(&bytecode::lower(&hir).unwrap()).unwrap(),
        expected
    );
}

#[test]
fn statement_and_expression_choose_the_same_single_call() {
    let source = include_str!("../../examples/value_selection.ceru");
    let statement = source.replace(
        "result: = if capacity > 0 { divide(amount, capacity) } else { Division { quotient: 0, remainder: amount } };",
        "mut result: = Division { quotient: 0, remainder: amount };
         if capacity > 0 { result = divide(amount, capacity); }",
    );
    assert_ne!(source, statement);
    for program in [source, &statement] {
        compare(program, "divide\n3\n2\n0\n17\n");
    }
}

#[test]
fn source_order_and_branch_sites_survive_tracing_and_formatting() {
    let src = r#"fn mark(n:i64)->i64{print(n);return n;}
        print("朝");
        value:=if mark(1)==0{mark(2)}else if mark(3)==3{mark(4)}else{mark(5)}+10;
        print(value);"#;
    let expected = "朝\n1\n3\n4\n14\n";
    compare(src, expected);
    let ir = compile_to_ir(src).unwrap();
    for limit in [0, 1, 4096] {
        let (out, trace) = ir_executor::run_with_trace(&ir, limit);
        assert_eq!(out.unwrap(), expected);
        if limit == 4096 {
            let branches: Vec<_> = trace
                .events()
                .iter()
                .filter_map(|event| {
                    if let Event::Branch { site, taken } = event {
                        Some((site.span.start(), *taken))
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(
                branches,
                [
                    (src.find("mark(1)").unwrap(), false),
                    (src.find("mark(3)").unwrap(), true)
                ]
            );
        }
    }
    for style in [
        format::LetStyle::Preserve,
        format::LetStyle::Show,
        format::LetStyle::Hide,
    ] {
        let pretty = format::format(src, style).unwrap();
        assert!(
            pretty.contains("if mark(1) == 0 { mark(2) } else if"),
            "{pretty}"
        );
        assert_eq!(format::format(&pretty, style).unwrap(), pretty);
        assert_eq!(run_vm(&pretty).unwrap(), expected);
    }
}

#[test]
fn both_arms_are_checked_including_unreachable_code() {
    for (source, site) in [
        ("print(if 3 {2} else {3});", "3 {"),
        ("print(if true {1} else {false});", "false"),
        ("print(if false {missing} else {0});", "missing"),
        ("print(if true {3});", ")"),
        ("print(if true {3;} else {0});", ";"),
        ("print(if true {3u8} else {9i64});", "9i64"),
    ] {
        let err = compile_to_ir(source).unwrap_err();
        assert_eq!(
            err.primary_span().unwrap().start(),
            source.find(site).unwrap(),
            "{source} {err:?}"
        );
    }
    let chain = "if false {1} else ".repeat(parser::MAX_SYNTAX_NESTING + 100);
    let error = compile_to_ir(&format!("print({chain}{{2}});")).unwrap_err();
    assert!(error.message().contains("nesting"), "{error:?}");
}

#[test]
fn a_later_arm_cannot_choose_the_type_of_an_unconstrained_first_arm() {
    for expr in ["if true {1} else {2u8}", "if false {1.0} else {2.0f32}"] {
        for value in [
            expr.to_owned(),
            format!("({expr},true)._0"),
            format!("id({expr})"),
        ] {
            let src = format!("fn id<T>(x:T)->T{{return x;}} print({value});");
            let err = compile_to_ir(&src).unwrap_err();
            let (site, message) = if value.starts_with("id(") {
                ("id(", "cannot infer T")
            } else {
                (
                    expr.split_once("else {").unwrap().1.trim_end_matches('}'),
                    "both branches must have the same type",
                )
            };
            assert_eq!(
                err.primary_span().unwrap().start(),
                src.find(site).unwrap(),
                "{src} {err:?}"
            );
            assert!(err.message().contains(message), "{src} {err:?}");
        }
    }
    compare(
        "fn id<T>(x:T)->T{return x;}
         fn first<T>(x:T,y:T)->T{return x;}
         pair:(u8,bool)=(if true {1} else {2u8},true);
         print(pair._0);print(id::<u8>(if false {1} else {2u8}));
         print(first(if true {3} else {4u8},5u8));
         print((if true {1} else {2},true)._0+255);",
        "1\n2\n3\n256\n",
    );
}

#[test]
fn value_context_reaches_constructors_indices_matches_and_generics() {
    compare(
        r#"enum Pick{A,B}
       fn id<T>(item:T)->T{return item;}
       fn select<T>(flag:bool,a:T,b:T)->T{return if flag {a} else {b};}
       const N:i64=if false {1/0} else {2};
       a:[u8;N]=[3,4];
       print(id(if true {a[0]} else {5u8}));
       print(select(false,6u8,7u8));
       print(if false {[3,4]} else {[7,9]}[1]);
       print(if true {match (Pick::A{}) {Pick::A{}=>8,Pick::B{}=>0,}} else {0});
       fn expect(v:bool)->i64{Pick::A{}=if v {Pick::B{}} else {Pick::A{}} else {return 0;};return 1;}
       print(expect(false));
       print(N);"#,
        "3\n7\n9\n8\n1\n2\n",
    );
}

#[test]
fn a_failure_in_the_chosen_arm_keeps_the_exact_site_and_prior_output() {
    let src = r#"fn check()->bool{print("続");return false;}
                 print(if check() {7/0} else {8/0});print(9);"#;
    let ir = compile_to_ir(src).unwrap();
    let err = ir_executor::run(&ir).unwrap_err();
    let stop = err.runtime_failure().unwrap();
    assert_eq!(stop.code.name(), "division-by-zero");
    let span = err.origin().unwrap().span;
    assert_eq!(&src[span.start()..span.end()], "8/0");
    assert_eq!(err.output(), "続\n");
    let m = mir::lower(&ir).unwrap();
    let s = mir::ssa::construct(&m).unwrap();
    let e = mir_executor::run(&m).unwrap_err();
    assert_eq!(e.runtime_failure(), Some(stop));
    assert_eq!(e.output(), err.output());
    let e = ssa_executor::run(&s).unwrap_err();
    assert_eq!(e.runtime_failure(), Some(stop));
    assert_eq!(e.output(), err.output());
    let e = run_bytecode(&bytecode::lower(&ir).unwrap()).unwrap_err();
    assert_eq!(e.runtime_failure(), Some(stop));
    assert_eq!(e.vm_error().output(), err.output());
}

#[test]
fn attempt_checks_only_the_selected_operations_in_order() {
    let src = r#"import "std:runtime" as rt;
       fn mark(n:i64)->i64{print(n);return n;}
       fn pick(n:i64)->i64{return if n==0 {mark(10)/n} else {mark(20)/n};}
       print(rt::attempt::<i64>(1+if true {mark(6)} else {mark(4)/0}));
       print(rt::attempt::<bool>(if false {mark(9)/0==1} else {true}));
       match rt::attempt::<i64>(pick(0)) {
           rt::result::Result::<i64,rt::Stop>::Ok{value:v}=>{print(v);},
           rt::result::Result::<i64,rt::Stop>::Err{error:e}=>{print(e.byte_start);},
       }
       print(pick(2));"#;
    compare(
        src,
        &format!(
            "6\nOk{{value: 7}}\nOk{{value: true}}\n10\n{}\n20\n10\n",
            src.find("mark(10)/n").unwrap()
        ),
    );
}

#[test]
fn attempt_traces_only_the_source_conditions_even_when_an_arm_fails() {
    let src = r#"import "std:runtime" as rt;
        fn mark(n:i64)->i64{print(n);return n;}
        fn pick(d:i64)->i64{return if d==0 {mark(7)/d} else {mark(8)/d};}
        print(rt::attempt::<i64>(if mark(1)>0 {pick(2)} else {mark(99)}));
        print(rt::attempt::<i64>(pick(0)));
        print(pick(4));"#;
    let ir = compile_to_ir(src).unwrap();
    let (out, trace) = ir_executor::run_with_trace(&ir, 256);
    let out = out.unwrap();
    let error = out
        .strip_prefix("1\n8\nOk{value: 4}\n7\n")
        .and_then(|tail| tail.strip_suffix("\n8\n2\n"))
        .unwrap();
    assert!(error.starts_with("Err{error: ") && error.contains("division-by-zero"));
    assert!(!error.contains('\n'));
    compare(src, &out);
    assert_eq!(trace.incomplete(), None);
    let mut branches = Vec::new();
    for event in trace.events() {
        if let Event::Branch { site, taken } = event {
            assert!(site.node.is_some());
            branches.push((&src[site.span.start()..site.span.end()], *taken));
        }
    }
    assert_eq!(
        branches,
        [
            ("mark(1)>0", true),
            ("d==0", false),
            ("d==0", true),
            ("d==0", false)
        ]
    );
}

#[test]
fn protected_boolean_calls_keep_the_call_site_and_skip_incomplete_conditions() {
    let src = r#"import "std:runtime" as rt;
        fn ready(d:i64)->bool{return 12/d>1;}
        fn check(n:i64)->i64{
            if ready(n){return 5;}
            return 8;
        }
        print(rt::attempt::<i64>(if ready(4){6}else{7}));
        print(rt::attempt::<i64>(check(12)));
        print(rt::attempt::<i64>(check(0)));
        print(check(3));"#;
    let ir = compile_to_ir(src).unwrap();
    let (out, trace) = ir_executor::run_with_trace(&ir, 256);
    let out = out.unwrap();
    assert!(out.starts_with("Ok{value: 6}\nOk{value: 8}\nErr{error: "));
    assert!(out.contains("division-by-zero") && out.ends_with("\n5\n"));
    compare(src, &out);
    let mut calls = Vec::new();
    let mut branches = Vec::new();
    for event in trace.events() {
        match event {
            Event::Call { site, .. }
                if src[site.span.start()..site.span.end()].starts_with("ready(") =>
            {
                calls.push(*site);
            }
            Event::Branch { site, taken } => branches.push((*site, *taken)),
            _ => {}
        }
    }
    assert_eq!(calls.len(), 4);
    assert_eq!(calls[0].span.start(), src.find("ready(4)").unwrap());
    assert_eq!(calls[1].span.start(), src.find("ready(n)").unwrap());
    assert_eq!(
        branches,
        [(calls[0], true), (calls[1], false), (calls[3], true)]
    );
    let text = cerune_lang::compile_to_ir_text(src).unwrap();
    for (site, _) in branches {
        assert!(text.contains(&format!("[source-condition={}]", site.node.unwrap().0)));
    }
    assert!(text.contains("[attempt-check]"));
}
