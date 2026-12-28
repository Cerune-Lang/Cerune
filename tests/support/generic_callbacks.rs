use super::value_selection::compare;
use cerune_lang::{compile, compile_to_ir};

#[test]
fn callback_evidence_keeps_the_call_site_and_reuses_explicit_instances() {
    let src = r#"fn positive(x:u8)->bool { return x>0u8; }
        fn keep<T,U>(f:fn(T)->U)->fn(T)->U { return f; }
        pred: = keep(fn positive);
        print(invoke(pred,1));
        print(invoke(keep::<u8,bool>(fn positive),0));"#;
    compare(src, "true\nfalse\n");
    let ir = compile_to_ir(src).unwrap();
    let mut origins = ir
        .function_definitions
        .iter()
        .filter_map(|f| f.generic_origin.as_ref())
        .filter(|o| o.template == "keep");
    let origin = origins.next().unwrap();
    assert!(origins.next().is_none());
    assert_eq!(origin.arguments, ["u8", "bool"]);
    assert_eq!(origin.calls.len(), 2);
    let call = &origin.calls[0];
    assert!(call.inferred && !origin.calls[1].inferred);
    assert_eq!(call.argument_spans.len(), 2);
    for span in &call.argument_spans {
        assert_eq!(&src[span.start()..span.end()], "fn positive");
    }
}

#[test]
fn closure_inputs_exclude_captures_and_a_callback_can_supply_the_only_type() {
    compare(
        r#"fn apply<T,U>(f:fn(T)->U,v:T)->U { return invoke(f,v); }
        limit:i64=3;
        larger: = fn [limit:i64](x:u8)->bool { return i64(x)>limit; };
        print(apply(larger,4));
        fn seed()->string { return "ok"; }
        fn load<T>(f:fn()->T)->T { return invoke(f); }
        print(load(fn seed));
        fn show(x:u8)->void { print(x); }
        fn forward<T>(f:fn(T)->void, x:T)->void { invoke(f,x); }
        forward(fn show,7);"#,
        "true\nok\n7\n",
    );
}

#[test]
fn inferred_callback_results_and_borrowed_search_keep_the_slice_index() {
    compare(
        r#"import "std:option" as opt;
        fn find<T>(borrow data:[T],keep:fn(T)->bool)->opt::Option<(i64,T)> {
            for (index:i64,item:T in borrow data) {
                if invoke(keep,item) {
                    return opt::Option::<(i64,T)>::Some{value:(index,item)};
                }
            }
            return opt::Option::<(i64,T)>::None{};
        }
        fn large(x:u8)->bool { print(x); return x>3u8; }
        values:[u8;4]=[8,2,5,7];
        print(find(borrow values[1..4], fn large));
        print(find::<u8>(borrow values[2..2], fn large));"#,
        "2\n5\nSome{value: (1, 5)}\nNone{}\n",
    );
}

#[test]
fn inconsistent_or_unsupported_signatures_fail_only_when_instantiated() {
    let unused = "fn unused<T>(f:fn([T;2])->T)->void {} print(1);";
    compare(unused, "1\n");
    for (src, reason) in [
        (
            "fn pred(x:u8)->bool{return true;} fn f<T>(x:T,p:fn(T)->bool)->bool{return invoke(p,x);} print(f(1i64,fn pred));",
            "conflicting arguments for T",
        ),
        (
            "fn pred(x:u8)->bool{return true;} fn f<T>(p:fn(T)->T)->void{} f(fn pred);",
            "conflicting arguments for T",
        ),
        (
            "fn pred(x:u8)->bool{return true;} fn f<T>(p:fn(T)->bool)->void{} f::<[u8;2]>(fn pred);",
            "numeric, bool or string",
        ),
    ] {
        for error in [compile(src).unwrap_err(), compile_to_ir(src).unwrap_err()] {
            assert!(error.message().contains(reason), "{src}: {error:?}");
            assert!(error.primary_span().is_some());
        }
    }
}

#[test]
fn a_direct_reference_and_a_bound_callback_give_the_same_tuple_context() {
    compare(
        r#"fn large(x:u8)->bool { return x>3u8; }
        fn check<T>(pair:(T,bool), p:fn(T)->bool)->bool {
            (x,want): = pair;
            return invoke(p,x)==want;
        }
        print(check((5,true),fn large));
        saved: = fn large;
        print(check((0,false),saved));
        limit:i64=6;
        print(check((3,false),fn [limit:i64](x:u8)->bool {return i64(x)>limit;}));"#,
        "true\ntrue\ntrue\n",
    );
}

#[test]
fn a_loop_and_a_predicate_find_the_same_readings_and_stop_at_the_same_item() {
    use cerune_lang::{ir_executor, runtime::trace::Event};

    let explicit = r#"import "std:option" as opt;
        fn search(borrow values:[i64], limit:i64)->opt::Option<i64> {
            for (index:i64, value:i64 in borrow values) {
                print(value);
                if value > limit { return opt::Option::<i64>::Some{value:index}; }
            }
            return opt::Option::<i64>::None{};
        }"#;
    let callback = r#"import "std:collections::search" as items;
        import "std:option" as opt;
        fn search(borrow values:[i64], limit:i64)->opt::Option<i64> {
            return items::position_if(borrow values,fn [limit:i64](n:i64)->bool {
                print(n);
                return n > limit;
            });
        }"#;
    let calls = r#"
        readings:[i64;5]=[17,19,23,20,26];
        print(search(borrow readings,18));
        print(search(borrow readings[1..5],22));
        print(search(borrow readings,26));"#;
    let expected = "17\n19\nSome{value: 1}\n19\n23\nSome{value: 1}\n17\n19\n23\n20\n26\nNone{}\n";
    compare(&format!("{explicit}{calls}"), expected);
    let src = format!("{callback}{calls}");
    compare(&src, expected);

    let ir = compile_to_ir(&src).unwrap();
    let site = src.find("fn [limit").unwrap();
    let closure = ir
        .function_definitions
        .iter()
        .find(|f| f.span.start() == site && f.lowering.is_none())
        .expect("the callback keeps its source position after module resolution");
    let (result, trace) = ir_executor::run_with_trace(&ir, 4096);
    assert_eq!(result.unwrap(), expected);
    let count = trace
        .events()
        .iter()
        .filter(|event| matches!(event, Event::Call { function, .. } if *function == closure.id))
        .count();
    assert_eq!(count, 2 + 2 + 5);
    assert_eq!(ir_executor::run_with_trace(&ir, 1).0.unwrap(), expected);
}
