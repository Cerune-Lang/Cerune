use cerune_lang::{
    bytecode, compile_to_ir, format, ir_executor, mir, mir_executor, run_bytecode, run_vm,
    ssa_executor,
};

#[test]
fn short_and_explicit_forms_follow_the_same_branches() {
    let source = include_str!("../../examples/modules/port.ceru");
    let explicit = source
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
        .replace("value: u16(n) };", "value: u16(n) }; }, }");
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
    let ir = compile_to_ir(src).unwrap();
    let before = ir_executor::run(&ir).unwrap_err();
    let failure = before.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "division-by-zero");
    assert_eq!(
        before.origin().unwrap().span.start(),
        src.find("5/n").unwrap()
    );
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
fn questions_count_their_success_blocks_only_until_the_enclosing_brace() {
    let make = |count: usize| {
        let steps = (0..count)
            .map(|i| format!("x{i}:i64=a?;"))
            .collect::<String>();
        format!(
            r#"import "std:option" as o;
            fn f(a:o::Option<i64>)->o::Option<i64>{{
                if true {{{steps}}}
                if true {{{steps}}}
                return a;
            }}
            print(f(o::Option::<i64>::None{{}}));"#
        )
    };
    assert_eq!(run_vm(&make(7)).unwrap(), "None{}\n");
    let src = make(8);
    let err = compile_to_ir(&src).unwrap_err();
    assert!(err.message().contains("syntax nesting"));
    assert_eq!(
        err.primary_span().unwrap().start(),
        src.match_indices('?').nth(7).unwrap().0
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
