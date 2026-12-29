use cerune_lang::{
    bytecode, compile_to_ir, format, ir_executor, mir, mir_executor, run_bytecode, run_vm,
    ssa_executor,
};

#[test]
fn a_result_requires_a_use_but_a_binding_can_keep_the_failure() {
    let load = r#"import "std:result" as r;
        fn load()->r::Result<i64,bool> {
            print(1);
            return r::Result::<i64,bool>::Err{error:true};
        }"#;
    let source = format!("{load} load();");
    let error = compile_to_ir(&source).unwrap_err();
    assert!(error.message().contains("must be used"), "{error:?}");
    let span = error.primary_span().unwrap();
    assert_eq!(span.start(), source.rfind("load()").unwrap());
    let saved = format!("{load} saved: = load(); print(2);");
    assert_eq!(run_vm(&saved).unwrap(), "1\n2\n");
    let matched = format!("{saved} print(saved);");
    assert_eq!(run_vm(&matched).unwrap(), "1\n2\nErr{error: true}\n");
}

fn explicit_port(source: &str) -> String {
    assert!(source.contains("n: i64 = decimal(text)?;"));
    source
        .replace(
            "n: i64 = decimal(text)?;",
            r#"
        match decimal(text){
            result::Result::<i64,PortError>::Err{error:reason}=>{
                return result::Result::<u16,PortError>::Err{error:reason};
            },
            result::Result::<i64,PortError>::Ok{value:found}=>{
                n:i64=found;
    "#,
        )
        .replace("value: u16(n) };", "value: u16(n) }; }, }")
}

#[test]
fn port_error_propagation_keeps_the_stop_inside_decimal() {
    let source = include_str!("../../examples/modules/port.ceru").replace(
        "return match num::parse_i64(text)",
        r#"print("before");
        zero: i64 = 0;
        print(5/zero);
        return match num::parse_i64(text)"#,
    );
    let explicit = explicit_port(&source);
    check_division_stop(&source, "5/zero");
    check_division_stop(&explicit, "5/zero");
}

#[test]
fn short_and_explicit_forms_follow_the_same_branches() {
    let source = include_str!("../../examples/modules/port.ceru");
    let explicit = explicit_port(source);
    let expected = "8080\ninvalid decimal\noutside 1..65535\noutside 1..65535\n443\n";
    assert_eq!(run_vm(&explicit).unwrap(), expected);
    for style in [
        format::LetStyle::Preserve,
        format::LetStyle::Show,
        format::LetStyle::Hide,
    ] {
        let printed = format::format(source, style).unwrap();
        assert!(printed.contains("decimal(text)?;"));
        assert_eq!(format::format(&printed, style).unwrap(), printed);
        assert_eq!(run_vm(&printed).unwrap(), expected);
    }
    let ir = compile_to_ir(source).unwrap();
    let (result, _) = ir_executor::run_with_trace(&ir, 4096);
    assert_eq!(result.unwrap(), expected);
    let m = mir::lower(&ir).unwrap();
    assert_eq!(mir_executor::run(&m).unwrap(), expected);
    let s = mir::ssa::construct(&m).unwrap();
    assert_eq!(ssa_executor::run(&s).unwrap(), expected);
    for pass in mir::ssa::Pass::ALL {
        let optimized = pass.apply(&s).unwrap();
        assert_eq!(ssa_executor::run(optimized.program()).unwrap(), expected);
    }
    let q = source.find('?').unwrap();
    let code = bytecode::lower(&ir).unwrap();
    let mut instructions = code.functions.iter().flat_map(|f| &f.instructions);
    assert!(instructions.any(|i| {
        matches!(i.origin, bytecode::InstructionOrigin::Source { span, .. }
            if (span.start(), span.end()) == (q, q + 1))
    }));
}

#[test]
fn a_language_stop_keeps_the_arithmetic_site_and_prior_output() {
    let src = r#"import "std:option" as o;
        fn read(n:i64)->o::Option<i64>{
            print("before");
            return o::Option::<i64>::Some{value:5/n};
        }
        fn show(n:i64)->o::Option<i64>{
            v:i64=read(n)?;
            print("after");
            return o::Option::<i64>::Some{value:v};
        }
        print(show(0));"#;
    check_division_stop(src, "5/n");
}

fn check_division_stop(src: &str, expr: &str) {
    let ir = compile_to_ir(src).unwrap();
    let before = ir_executor::run(&ir).unwrap_err();
    let failure = before.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "division-by-zero");
    let span = before.origin().unwrap().span;
    let start = src.find(expr).unwrap();
    assert_eq!((span.start(), span.end()), (start, start + expr.len()));
    assert_eq!(before.output(), "before\n");
    for max in [0, 1, 1000] {
        let err = ir_executor::run_with_trace(&ir, max).0.unwrap_err();
        assert_eq!(err.runtime_failure(), Some(failure));
        assert_eq!(err.output(), before.output());
    }
    let m = mir::lower(&ir).unwrap();
    let s = mir::ssa::construct(&m).unwrap();
    let e = mir_executor::run(&m).unwrap_err();
    assert_eq!(e.runtime_failure(), Some(failure));
    assert_eq!(e.output(), before.output());
    let e = ssa_executor::run(&s).unwrap_err();
    assert_eq!(e.runtime_failure(), Some(failure));
    assert_eq!(e.output(), before.output());
    for pass in mir::ssa::Pass::ALL {
        let optimized = pass.apply(&s).unwrap();
        let e = ssa_executor::run(optimized.program()).unwrap_err();
        assert_eq!(e.runtime_failure(), Some(failure));
        assert_eq!(e.output(), before.output());
    }
    let e = run_bytecode(&bytecode::lower(&ir).unwrap()).unwrap_err();
    assert_eq!(e.runtime_failure(), Some(failure));
    assert_eq!(e.vm_error().output(), before.output());
}

#[test]
fn generic_payloads_keep_their_type_and_are_copied() {
    let source = r#"
        import "std:result" as r;
        fn id<T>(v:r::Result<T,string>)->r::Result<T,string>{
            x:T=v?;
            return r::Result::<T,string>::Ok{value:x};
        }
        mut bytes:[u8]=array_copy([10u8,20u8]);
        copy:r::Result<[u8],string> = id::<[u8]>(r::Result::<[u8],string>::Ok{value:bytes});
        bytes[0]=30;
        match copy{
            r::Result::<[u8],string>::Ok{value:data}=>{print(data[0]);},
            r::Result::<[u8],string>::Err{error:message}=>{print(message);},
        }
        print(bytes[0]);"#;
    assert_eq!(run_vm(source).unwrap(), "10\n30\n");
}

#[test]
fn checks_the_actual_standard_type_caller_and_explicit_success_type() {
    for source in [
        "x:i64=4?;",
        "import \"std:result\" as r; x:i64=4?;",
        "import \"std:option\" as o; fn f()->i64{x:i64=3?;return x;}",
        "import \"std:option\" as o; enum Option<T>{None,Some{value:T}} fn f(a:Option<i64>)->Option<i64>{x:i64=a?;return a;}",
        "import \"std:option\" as o; fn f(a:o::Option<i64>)->o::Option<i64>{x: =a?;return a;}",
        "import \"std:option\" as o; fn f(a:o::Option<i64>)->o::Option<i64>{x:u32=a?;return a;}",
        "import \"std:option\" as o; fn f(a:o::Option<i64>)->o::Option<i64>{a:i64=a?;return a;}",
        "import \"std:option\" as o; fn f(a:o::Option<i64>)->o::Option<i64>{x:i64=2;n:i64=a?;x:i64=3;return a;}",
        "import \"std:result\" as r; fn f(a:r::Result<i64,u8>)->r::Result<i64,i64>{x:i64=a?;return r::Result::<i64,i64>::Ok{value:x};}",
    ] {
        assert!(compile_to_ir(source).is_err(), "{source}");
    }
}

#[test]
fn question_bindings_keep_array_copies_until_return_and_release_them_between_calls() {
    let src = r#"import "std:result" as r;
fn fetch(i:i64) -> r::Result<[u8],i64> {
    print(i);
    return r::Result::<[u8],i64>::Ok{value:array_copy([u8(i),9u8])};
}
fn sum() -> r::Result<i64,i64> {
    mut a:[u8]=fetch(1)?;
    b:[u8]=fetch(2)?;
    a[1]=55;
    return r::Result::<i64,i64>::Ok{value:i64(a[1])+i64(b[1])};
}
print(sum());
print(sum());"#;
    let mut ir = compile_to_ir(src).unwrap();
    // Two reads × (subject + pattern + variable) × two eight-byte slots.
    ir.array_heap_limit = 96;
    let expected = "1\n2\nOk{value: 64}\n1\n2\nOk{value: 64}\n";
    assert_eq!(ir_executor::run(&ir).unwrap(), expected);
    assert_eq!(
        run_bytecode(&bytecode::lower(&ir).unwrap()).unwrap(),
        expected
    );
    ir.array_heap_limit = 95;
    let err = ir_executor::run(&ir).unwrap_err();
    let reason = err.runtime_failure().unwrap();
    assert_eq!(reason.code.name(), "allocation-limit-exceeded");
    assert_eq!(err.origin().unwrap().span.start(), src.rfind('?').unwrap());
    assert_eq!(err.output(), "1\n2\n");
    let m = mir::lower(&ir).unwrap();
    let s = mir::ssa::construct(&m).unwrap();
    let me = mir_executor::run(&m).unwrap_err();
    assert_eq!(me.runtime_failure(), Some(reason));
    assert_eq!(me.output(), err.output());
    let se = ssa_executor::run(&s).unwrap_err();
    assert_eq!(se.runtime_failure(), Some(reason));
    assert_eq!(se.output(), err.output());
    let vm = run_bytecode(&bytecode::lower(&ir).unwrap()).unwrap_err();
    assert_eq!(vm.runtime_failure(), Some(reason));
    assert_eq!(vm.vm_error().output(), err.output());
}

#[test]
fn sequential_questions_keep_their_own_branch_and_stop_at_the_first_error() {
    use cerune_lang::runtime::trace::Event;
    let steps = (0..32)
        .map(|i| format!("v{i}:i64=get({i},stop)?;\n"))
        .collect::<String>();
    let src = format!(
        r#"import "std:result" as r;
        fn get(n:i64,stop:i64)->r::Result<i64,i64>{{
            if n==stop {{return r::Result::<i64,i64>::Err{{error:n}};}}
            return r::Result::<i64,i64>::Ok{{value:n}};
        }}
        fn all(stop:i64)->r::Result<i64,i64>{{
            {steps}
            return r::Result::<i64,i64>::Ok{{value:v0+v31}};
        }}
        print(all(8));
        print(all(32));"#
    );
    let expected = "Err{error: 8}\nOk{value: 31}\n";
    let ir = compile_to_ir(&src).unwrap();
    let offsets = src.match_indices('?').map(|(i, _)| i).collect::<Vec<_>>();
    let (result, trace) = ir_executor::run_with_trace(&ir, 4096);
    assert_eq!(result.unwrap(), expected);
    let branches = trace
        .events()
        .iter()
        .filter_map(|event| {
            if let Event::Branch { site, taken } = event
                && offsets.contains(&site.span.start())
            {
                assert!(site.node.is_some());
                assert_eq!(site.span.end(), site.span.start() + 1);
                Some((site.span.start(), *taken))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let expected_branches = offsets[..=8]
        .iter()
        .map(|&i| (i, i == offsets[8]))
        .chain(offsets.iter().map(|&i| (i, false)))
        .collect::<Vec<_>>();
    assert_eq!(branches, expected_branches);
    assert_eq!(ir_executor::run(&ir).unwrap(), expected);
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
    assert_eq!(
        run_bytecode(&bytecode::lower(&ir).unwrap()).unwrap(),
        expected
    );
}

#[test]
fn explicit_delimiters_after_a_question_still_obey_the_nesting_limit() {
    let src = r#"import "std:option" as o;
        fn f(a:o::Option<i64>)->o::Option<i64>{
            n:i64=a?;
            print(n);
            return a;
        }
        print(f(o::Option::<i64>::Some{value:3}));"#;
    let depth = cerune_lang::parser::MAX_SYNTAX_NESTING;
    let nested = |n| {
        src.replace(
            "print(n)",
            &format!("print{}n{}", "(".repeat(n), ")".repeat(n)),
        )
    };
    assert_eq!(run_vm(&nested(depth - 1)).unwrap(), "3\nSome{value: 3}\n");
    let too_deep = nested(depth);
    let err = compile_to_ir(&too_deep).unwrap_err();
    assert!(err.message().contains("syntax nesting"));
    assert_eq!(
        err.primary_span().unwrap().start(),
        too_deep.find("print(").unwrap() + 5 + depth - 1
    );
}

#[test]
fn early_return_inside_a_loop_skips_the_remaining_iterations() {
    let src = r#"import "std:option" as opt;
        fn read(i:i64)->opt::Option<i64>{
            print(i);
            if i==2{return opt::Option::<i64>::None{};}
            return opt::Option::<i64>::Some{value:i};
        }
        fn work()->opt::Option<bool>{
            for(mut i:i64=0;i<5;i=i+1){
                n:i64=read(i)?;
                if n==0 {continue;}
                print("ready");
            }
            return opt::Option::<bool>::Some{value:true};
        }
        print(work());
        print("caller");"#;
    let expected = "0\n1\nready\n2\nNone{}\ncaller\n";
    assert_eq!(run_vm(src).unwrap(), expected);
    let ir = compile_to_ir(src).unwrap();
    assert_eq!(ir_executor::run(&ir).unwrap(), expected);
    let m = mir::lower(&ir).unwrap();
    assert_eq!(mir_executor::run(&m).unwrap(), expected);
    assert_eq!(
        ssa_executor::run(&mir::ssa::construct(&m).unwrap()).unwrap(),
        expected
    );
}

#[test]
fn success_arms_preserve_the_iteration_scope() {
    let src = r#"import "std:option" as opt;
        fn handle(a:opt::Option<i64>)->opt::Option<i64>{
            for (i:i64, item:i64 in [3,4]){
                n:i64=a?;
                value:i64=n+item;
                print(value);
            }
            return a;
        }
        answer:opt::Option<i64> =handle(opt::Option::<i64>::Some{value:2});"#;
    assert_eq!(run_vm(src).unwrap(), "5\n6\n");
    for name in ["i", "item"] {
        let invalid = src
            .replace("value:i64", &format!("{name}:i64"))
            .replace("print(value)", &format!("print({name})"));
        let err = compile_to_ir(&invalid).unwrap_err();
        assert_eq!(err.message(), format!("duplicate binding `{name}`"));
    }
}

#[test]
fn tuple_propagation_evaluates_once_and_cleans_up_on_both_branches() {
    let src = r#"import "std:result" as r;
fn done()->void {print("cleanup");}
fn read(ok:bool)->r::Result<(i64,(u8,bool)),i64>{
    print("read");
    if !ok {return r::Result::<(i64,(u8,bool)),i64>::Err{error:9};}
    return r::Result::<(i64,(u8,bool)),i64>::Ok{value:(2,(7u8,true))};
}
fn handle(ok:bool)->r::Result<i64,i64>{
    defer done();
    mut (a,(_,b)):(i64,(u8,bool))=read(ok)?;
    if b {a=a+1;}
    print(a);
    return r::Result::<i64,i64>::Ok{value:a};
}
print(handle(true));
print(handle(false));"#;
    let expected = "read\n3\ncleanup\nOk{value: 3}\nread\ncleanup\nErr{error: 9}\n";
    super::value_selection::compare(src, expected);
    for style in [
        format::LetStyle::Preserve,
        format::LetStyle::Show,
        format::LetStyle::Hide,
    ] {
        let printed = format::format(src, style).unwrap();
        assert!(printed.contains("read(ok)?;"));
        assert_eq!(format::format(&printed, style).unwrap(), printed);
        assert_eq!(run_vm(&printed).unwrap(), expected);
    }
    let ir = compile_to_ir(src).unwrap();
    let q = src.find('?').unwrap();
    let code = bytecode::lower(&ir).unwrap();
    assert!(
        code.functions
            .iter()
            .flat_map(|f| &f.instructions)
            .any(|i| {
                matches!(i.origin, bytecode::InstructionOrigin::Source { span, .. }
            if (span.start(), span.end()) == (q, q+1))
            })
    );
}

#[test]
fn tuple_propagation_requires_an_explicit_matching_payload_and_fresh_names() {
    for binding in [
        "(a,b): =v?;",
        "(a,a):(i64,bool)=v?;",
        "a:i64=0; (a,b):(i64,bool)=v?;",
        "(a,b,c):(i64,bool)=v?;",
        "(a,b):(bool,i64)=v?;",
        "(a,b):(i64,bool)=(1,true)?;",
    ] {
        let src = format!(
            r#"import "std:option" as o;
            fn test(v:o::Option<(i64,bool)>)->o::Option<(i64,bool)>{{ {binding} return v; }}"#
        );
        assert!(compile_to_ir(&src).is_err(), "{binding}");
    }
    for src in [
        r#"import "std:option" as o; (a,b):(i64,bool)=o::Option::<(i64,bool)>::None{}?;"#,
        r#"import "std:result" as r; fn test(v:r::Result<(i64,bool),u8>)->r::Result<i64,i64>{
            (a,b):(i64,bool)=v?;return r::Result::<i64,i64>::Ok{value:a};}"#,
    ] {
        assert!(compile_to_ir(src).is_err(), "{src}");
    }
}
