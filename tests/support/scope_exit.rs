use super::value_selection::compare;
use cerune_lang::{
    bytecode, compile_to_ir, ir_executor, mir, mir_executor, run_bytecode, runtime::trace::Event,
    ssa_executor,
};

#[test]
fn top_level_saves_arguments_once_and_delays_only_the_call() {
    let src = r#"fn mark(n:i64)->i64 { print(n); return n; }
        fn show(a:i64,b:i64)->void { print(a); print(b); }
        mut n:i64 = 10;
        defer show(mark(1),mark(2));
        defer show(n,mark(3));
        n = 20;
        if false { defer show(mark(4),mark(5)); }
        print(n);"#;
    let expected = "1\n2\n3\n20\n10\n3\n1\n2\n";
    compare(src, expected);
    let ir = compile_to_ir(src).unwrap();
    let (out, trace) = ir_executor::run_with_trace(&ir, 128);
    assert_eq!(out.unwrap(), expected);
    assert_eq!(trace.incomplete(), None);
    let calls: Vec<_> = trace
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::Call { site, .. } => {
                assert!(site.node.is_some());
                Some(&src[site.span.start()..site.span.end()])
            }
            _ => None,
        })
        .collect();
    assert_eq!(calls.len(), 5, "{calls:?}");
    assert_eq!(&calls[..3], &["mark(1)", "mark(2)", "mark(3)"]);
    assert!(calls[3].contains("show(n,mark(3))"), "{calls:?}");
    assert!(calls[4].contains("show(mark(1),mark(2))"), "{calls:?}");
}

#[test]
fn return_computes_the_value_before_leaving_each_active_block() {
    compare(
        r#"fn emit(n:i64)->void { print(n); }
        fn mark(n:i64)->i64 { print(n); return n; }
        fn pick(early:bool)->i64 {
            defer emit(1);
            if early {
                defer emit(2);
                defer emit(3);
                return mark(4);
            }
            defer emit(5);
            return mark(6);
        }
        print(pick(true));
        print(pick(false));"#,
        "4\n3\n2\n1\n4\n6\n5\n1\n6\n",
    );
}

#[test]
fn a_completed_inner_block_is_not_replayed_on_a_later_void_return() {
    compare(
        r#"fn emit(n:i64)->void { print(n); }
        fn work()->void {
            defer emit(1);
            if true { defer emit(2); defer emit(3); }
            print(4);
            return;
        }
        work();
        print(5);"#,
        "3\n2\n4\n1\n5\n",
    );
}

#[test]
fn continue_runs_before_the_update_and_break_keeps_the_outer_scope() {
    compare(
        r#"fn emit(n:i64)->void { print(n); }
        fn next(i:i64)->i64 { print(100+i); return i+1; }
        fn visit()->void {
            defer emit(90);
            for (mut i:i64=0; i<4; i=next(i)) {
                defer emit(10+i);
                if i==1 { defer emit(21); continue; }
                if i==2 { defer emit(22); break; }
                defer emit(30);
                print(i);
            }
            print(40);
        }
        visit();"#,
        "0\n30\n10\n100\n21\n11\n101\n22\n12\n40\n90\n",
    );
}

#[test]
fn each_deferred_generic_call_owns_its_array_snapshot() {
    compare(
        r#"fn show<T>(v:T)->void { print(v); }
        mut row:[i64] = array_copy([1,2]);
        defer show::<[i64]>(row);
        row[0]=9;
        defer show::<[i64]>(row);
        row[1]=8;
        print(row);"#,
        "[9, 8]\n[9, 2]\n[1, 2]\n",
    );
}

#[test]
fn propagation_runs_only_calls_reached_before_the_return() {
    compare(
        r#"import "std:result" as r;
        fn emit(n:i64)->void { print(n); }
        fn read(v:r::Result<i64,i64>)->r::Result<i64,i64> {
            defer emit(10);
            n:i64 = v?;
            defer emit(n);
            print(20);
            return r::Result::<i64,i64>::Ok{value:n+1};
        }
        print(read(r::Result::<i64,i64>::Err{error:5}));
        print(read(r::Result::<i64,i64>::Ok{value:7}));"#,
        "10\nErr{error: 5}\n20\n7\n10\nOk{value: 8}\n",
    );
}

#[test]
fn a_recovered_stop_is_a_value_and_does_not_exit_the_callers_block() {
    let src = r#"import "std:runtime" as rt;
        fn mark(n:i64)->i64 { print(n); return n; }
        fn report(result:rt::result::Result<i64,rt::Stop>)->void {
            match result {
                rt::result::Result::<i64,rt::Stop>::Ok{value:n}=>{print(n);},
                rt::result::Result::<i64,rt::Stop>::Err{error:e}=>{print(e.byte_start);},
            }
        }
        defer report(rt::attempt::<i64>(mark(8)/0));
        defer report(rt::attempt::<i64>(mark(6)/2));
        print(9);"#;
    compare(
        src,
        &format!("8\n6\n9\n3\n{}\n", src.find("mark(8)/0").unwrap()),
    );

    // The protected callee still has the same restrictions on void calls.
    let error = compile_to_ir(
        r#"import "std:runtime" as rt;
        fn finish()->void { print(1); }
        fn work()->i64 { defer finish(); return 8; }
        print(rt::attempt::<i64>(work()));"#,
    )
    .unwrap_err();
    assert!(error.message().contains("attempt"), "{error:?}");
    assert!(error.primary_span().is_some());
}

#[test]
fn a_stop_during_capture_return_or_cleanup_prevents_all_remaining_calls() {
    for (body, site, expected) in [
        ("defer emit(mark(2)/0); return 1;", "mark(2)/0", "2\n"),
        ("return mark(3)/0;", "mark(3)/0", "3\n"),
        ("defer fail(0); return mark(4);", "5/d", "4\n5\n"),
    ] {
        let src = format!(
            "fn emit(n:i64)->void {{ print(n); }}
             fn mark(n:i64)->i64 {{ print(n); return n; }}
             fn fail(d:i64)->void {{ print(5); print(5/d); }}
             fn run()->i64 {{ defer emit(6); {body} }}
             defer emit(7);
             print(run());"
        );
        let ir = compile_to_ir(&src).unwrap();
        let err = ir_executor::run(&ir).unwrap_err();
        let stop = err.runtime_failure().unwrap();
        assert_eq!(stop.code.name(), "division-by-zero");
        assert_eq!(&src[stop.span.start()..stop.span.end()], site);
        assert_eq!(err.output(), expected);
        let m = mir::lower(&ir).unwrap();
        let e = mir_executor::run(&m).unwrap_err();
        assert_eq!(e.runtime_failure(), Some(stop));
        assert_eq!(e.output(), expected);
        let s = mir::ssa::construct(&m).unwrap();
        let e = ssa_executor::run(&s).unwrap_err();
        assert_eq!(e.runtime_failure(), Some(stop));
        assert_eq!(e.output(), expected);
        for pass in mir::ssa::Pass::ALL {
            let e = ssa_executor::run(pass.apply(&s).unwrap().program()).unwrap_err();
            assert_eq!(e.runtime_failure(), Some(stop));
            assert_eq!(e.output(), expected);
        }
        let e = run_bytecode(&bytecode::lower(&ir).unwrap()).unwrap_err();
        assert_eq!(e.runtime_failure(), Some(stop));
        assert_eq!(e.vm_error().output(), expected);
    }
}
