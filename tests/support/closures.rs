use cerune_lang::{
    compile_to_ir, format, ir_executor, mir, mir_executor, run_vm, runtime::trace::Event,
    ssa_executor,
};
use std::num::NonZeroU32;

#[test]
fn two_environments_use_one_source_body_and_keep_the_call_site() {
    let src = include_str!("../../examples/thresholds.ceru");
    let program = compile_to_ir(src).unwrap();
    let functions = program
        .function_definitions
        .iter()
        .filter(|f| f.name.starts_with("$closure_"))
        .collect::<Vec<_>>();
    assert_eq!(functions.len(), 1);
    let closure = functions[0];
    assert_eq!(closure.span.start(), src.find("fn [limit").unwrap());
    assert!(closure.lowering.is_none());
    let site = src.find("invoke(keep, value)").unwrap();
    let (output, trace) = ir_executor::run_with_trace(&program, 4096);
    assert_eq!(output.unwrap(), "4\n2\n");
    let calls = trace
        .events()
        .iter()
        .filter_map(|e| match e {
            Event::Call { function, site } if *function == closure.id => Some(site),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(calls.len(), 10);
    assert!(
        calls
            .iter()
            .all(|c| c.node.is_some() && c.span.start() == site)
    );
    for limit in [0, 1] {
        assert_eq!(
            ir_executor::run_with_trace(&program, limit).0.unwrap(),
            "4\n2\n"
        );
    }
    let run = |n| ir_executor::run_with_call_limit(&program, NonZeroU32::new(n).unwrap());
    let error = run(1).unwrap_err();
    assert_eq!(error.origin().unwrap().span.start(), site);
    assert_eq!(run(2).unwrap(), "4\n2\n");
}

#[test]
fn copy_dynamic_text_before_reassigning_the_original_and_the_callback() {
    let src = r#"
        fn label(prefix:string)->fn(string)->string{
            text:string=concat(prefix,"\0");
            return fn [text:string](s:string)->string{return concat(text,s);};
        }
        fn unchanged(s:string)->string{return s;}
        mut name:string=concat("東","京");
        mut f:fn(string)->string=fn [name:string](s:string)->string{return concat(name,s);};
        old: = f;
        name="大阪";
        f=label(name);
        arr:[fn(string)->string;3]=[f,old,fn unchanged];
        f=label("京都");
        for(callback:fn(string)->string in arr){print(invoke(callback,"駅"));}
        print(invoke(f,"駅"));
    "#;
    let expected = "大阪\0駅\n東京駅\n駅\n京都\0駅\n";
    let ir = compile_to_ir(src).unwrap();
    assert_eq!(run_vm(src).unwrap(), expected);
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
    for style in [
        format::LetStyle::Preserve,
        format::LetStyle::Hide,
        format::LetStyle::Show,
    ] {
        let formatted = format::format(src, style).unwrap();
        assert!(
            formatted.contains("fn [text: string](s: string)"),
            "{formatted}"
        );
        assert_eq!(format::format(&formatted, style).unwrap(), formatted);
        assert_eq!(run_vm(&formatted).unwrap(), expected);
    }
}

#[test]
fn multiple_captures_hide_from_the_callers_parameter_list() {
    let src = r#"import "std:math" as math;
        delta:i64=3;
        enabled:bool=true;
        callback: = fn [delta:i64,enabled:bool](v:i64)->void{
            if enabled {print(v+delta);}
        };
        invoke(callback,4);
        print(invoke(fn []()->bool{return true;}));"#;
    assert_eq!(run_vm(src).unwrap(), "7\ntrue\n");
}

#[test]
fn capture_list_checks_names_types_and_ownership() {
    for src in [
        "f: = fn [x:i64]()->i64{return x;};",
        "x:i64=4; f: = fn []()->i64{return x;};",
        "x:i64=4; f: = fn [x:bool]()->bool{return x;};",
        "x:i64=4; f: = fn [x:i64](x:i64)->i64{return x;};",
        "x:i64=4; f: = fn [x:i64,x:i64]()->i64{return x;};",
        "mut x:i64=4; f: = fn [x:i64]()->void{x=5;};",
        "x:[i64;1]=[4]; f: = fn [x:[i64;1]]()->i64{return x[0];};",
        "fn choose(borrow a:[i64])->fn()->i64{return fn [borrow a:[i64]]()->i64{return a[0];};}",
        "x:i64=4;f: = fn [x:i64]()->i64{return x;};print(invoke(f,8));",
    ] {
        assert!(compile_to_ir(src).is_err(), "{src}");
    }
}

#[test]
fn the_stop_points_to_the_operation_in_the_body() {
    let src = r#"n:i64=0;
        f: = fn [n:i64](v:i64)->i64{print("inside");return v/n;};
        print(true||invoke(f,3)==1);
        print(invoke(f,1));"#;
    let ir = compile_to_ir(src).unwrap();
    let err = ir_executor::run(&ir).unwrap_err();
    let reason = err.runtime_failure().unwrap();
    assert_eq!(reason.code.name(), "division-by-zero");
    assert_eq!(err.origin().unwrap().span.start(), src.find("v/n").unwrap());
    assert_eq!(err.output(), "true\ninside\n");
    let vm = cerune_lang::run_bytecode(&cerune_lang::bytecode::lower(&ir).unwrap()).unwrap_err();
    assert_eq!(vm.runtime_failure(), Some(reason));
    let m = mir::lower(&ir).unwrap();
    assert_eq!(
        mir_executor::run(&m).unwrap_err().runtime_failure(),
        Some(reason)
    );
    let s = mir::ssa::construct(&m).unwrap();
    assert_eq!(
        ssa_executor::run(&s).unwrap_err().runtime_failure(),
        Some(reason)
    );
}

#[test]
fn captures_and_parameters_stay_in_scope_after_binding_else() {
    let src = r#"
        enum E { V{x:i64}, End }
        limit:i64=4;
        f: = fn [limit:i64](n:i64)->i64{
            E::V{x:k}=E::V{x:n} else{return 0;};
            delta:i64=1;
            return k+limit;
        };
        print(invoke(f, 5));
    "#;
    assert_eq!(run_vm(src).unwrap(), "9\n");
    for name in ["limit", "n"] {
        let bad = src.replace("delta", name);
        let err = compile_to_ir(&bad).unwrap_err();
        assert_eq!(err.message(), format!("duplicate binding `{name}`"));
        assert_eq!(
            err.primary_span().unwrap().start(),
            bad.rfind(&format!("{name}:i64=1")).unwrap()
        );
    }
}
