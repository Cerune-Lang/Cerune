use super::value_selection::compare;
use cerune_lang::{compile, compile_to_ir};

#[test]
fn comparison_errors_point_to_the_supplied_callback_even_without_another_target() {
    let declarations = r#"import "std:collections::ordered" as ordered;
        fn less(a:i64,b:i64)->bool { return a < b; }
        fn order(a:i64,b:i64)->i64 { if a < b { return -1; } return if a > b { 1 } else { 0 }; }
        items:[i64;3] = [1,2,3];
        saved: = fn less;"#;
    for other in ["", "unrelated: = fn order;"] {
        for types in ["", "::<i64,i64>"] {
            for callback in [
                "fn less",
                "saved",
                "fn [](a:i64,b:i64)->bool {return a < b;}",
            ] {
                let src = format!(
                    "{declarations}{other}\nprint(ordered::equal_range_by{types}(borrow items,1,{callback}));"
                );
                for err in [compile(&src).unwrap_err(), compile_to_ir(&src).unwrap_err()] {
                    let span = err.primary_span().unwrap();
                    assert_eq!(span.start(), src.rfind(callback).unwrap(), "{err:?}");
                    assert_eq!(&src[span.start()..span.end()], callback, "{err:?}");
                    assert_eq!(
                        err.message(),
                        "argument `compare` expects fn(i64, i64) -> i64, found fn(i64, i64) -> bool"
                    );
                }
            }
        }
    }
}

#[test]
fn callback_fields_report_the_supplied_expression_or_the_incomplete_record() {
    let declarations = r#"type KeyOps<K> { equal:fn(K,K)->bool, bucket:fn(K)->u64 }
        fn same(a:u64,b:u64)->bool { return a == b; }
        fn digit(x:u64)->u64 { return x % 10u64; }
        fn wrong(x:u64)->i64 { return 0; }
        saved: = fn wrong;"#;
    for other in ["", "unrelated: = fn digit;"] {
        for (value, actual) in [
            ("fn wrong", "fn(u64) -> i64"),
            ("saved", "fn(u64) -> i64"),
            ("fn [](x:u64)->bool {return true;}", "fn(u64) -> bool"),
            ("fn same", "fn(u64, u64) -> bool"),
            ("0u64", "u64"),
            ("", ""),
        ] {
            let (record, message) = if value.is_empty() {
                (
                    "KeyOps::<u64>{equal:fn same}".to_owned(),
                    "missing field `bucket` for type `KeyOps<u64>`".to_owned(),
                )
            } else {
                (
                    format!("KeyOps::<u64>{{equal:fn same, bucket:{value}}}"),
                    format!("field `bucket` expects fn(u64) -> u64, found {actual}"),
                )
            };
            let src = format!("{declarations}{other}\nops: = {record};");
            let site = if value.is_empty() { &record } else { value };
            for err in [compile(&src).unwrap_err(), compile_to_ir(&src).unwrap_err()] {
                let span = err.primary_span().unwrap();
                assert_eq!(span.start(), src.rfind(site).unwrap(), "{err:?}");
                assert_eq!(&src[span.start()..span.end()], site, "{err:?}");
                assert_eq!(err.message(), message, "{err:?}");
            }
        }
    }
}

#[test]
fn callback_fields_show_nested_key_types_and_the_selected_variant() {
    let declarations = r#"type Key<T> { id:T }
        type Line = Key<(u8, string)>;
        enum Policy<K> { By { n:i64, bucket:fn(K)->u64 }, Exact }
        fn wrong(x:Line)->bool { return true; }"#;
    for (record, site, message) in [
        (
            "Policy::<Line>::By{n:1, bucket:fn wrong}",
            "fn wrong",
            "field `bucket` expects fn(Key<(u8, string)>) -> u64, found fn(Key<(u8, string)>) -> bool",
        ),
        (
            "Policy::<Line>::By{n:1}",
            "Policy::<Line>::By{n:1}",
            "missing field `bucket` for type `Policy<Key<(u8, string)>>::By`",
        ),
    ] {
        let src = format!("{declarations}\np: = {record};");
        let err = compile_to_ir(&src).unwrap_err();
        let span = err.primary_span().unwrap();
        assert_eq!(&src[span.start()..span.end()], site, "{err:?}");
        assert_eq!(err.message(), message);
    }
}

#[test]
fn paired_callbacks_keep_forward_references_captures_defaults_and_updates() {
    compare(
        r#"type KeyOps<K> { equal:fn(K,K)->bool, bucket:fn(K)->u64 = fn digit }
        fn matches<K>(ops:KeyOps<K>,a:K,b:K)->bool {
            return invoke(ops.bucket,a) == invoke(ops.bucket,b) && invoke(ops.equal,a,b);
        }
        fn suffix(unit:u64)->KeyOps<u64> {
            return KeyOps::<u64>{
                equal:fn [unit:u64](a:u64,b:u64)->bool { return a % unit == b % unit; },
                bucket:fn [unit:u64](a:u64)->u64 { return a % unit; },
            };
        }
        ops: = KeyOps::<u64>{equal:fn same};
        copy: = KeyOps::<u64>{..ops};
        print(matches(copy,11u64,21u64));
        print(matches(suffix(10u64),11u64,21u64));
        print(matches(suffix(100u64),11u64,21u64));
        fn same(a:u64,b:u64)->bool { return a == b; }
        fn digit(a:u64)->u64 { return a % 10u64; }"#,
        "false\ntrue\nfalse\n",
    );
}

#[test]
fn callback_diagnostic_uses_the_local_record_and_nested_tuple_names() {
    let source = r#"import "std:collections::ordered" as ordered;
        type Hit<T> { key:T }
        type Line = Hit<(i64, string)>;
        fn less(a:Line, b:string)->bool { return a.key == (1, b); }
        rows: = [Hit::<(i64, string)>{key:(1, "x")}];
        print(ordered::equal_range_by(borrow rows, "x", fn less));"#;
    let err = compile_to_ir(source).unwrap_err();
    let span = err.primary_span().unwrap();
    assert_eq!(&source[span.start()..span.end()], "fn less", "{err:?}");
    assert_eq!(
        err.message(),
        "argument `compare` expects fn(Hit<(i64, string)>, string) -> i64, found fn(Hit<(i64, string)>, string) -> bool"
    );
}

#[test]
fn invalid_callback_shape_is_more_specific_than_missing_inference() {
    for (declaration, found) in [
        ("fn wrong(x:i64)->bool {return true;}", "fn(i64) -> bool"),
        (
            "fn wrong(x:i64,y:string)->void {}",
            "fn(i64, string) -> void",
        ),
    ] {
        let src = format!("{declaration} fn test<T,K>(f:fn(T,K)->bool)->void {{}} test(fn wrong);");
        let err = compile_to_ir(&src).unwrap_err();
        let span = err.primary_span().unwrap();
        assert_eq!(&src[span.start()..span.end()], "fn wrong");
        assert_eq!(
            err.message(),
            format!("expected fn(T, K) -> bool, found {found}")
        );
    }
}

#[test]
fn concrete_and_reused_generic_calls_report_the_actual_callback_type() {
    for (setup, call, expected, actual) in [
        (
            "fn accept(f:fn(i64)->void)->void { invoke(f,1); }",
            "accept(fn wrong);",
            "fn(i64) -> void",
            "fn(i64) -> bool",
        ),
        (
            "fn accept<T>(x:T, f:fn(T)->i64)->void { print(invoke(f,x)); }
             fn right(x:i64)->i64 { return x; } accept(1i64,fn right);",
            "accept(2i64,fn wrong);",
            "fn(i64) -> i64",
            "fn(i64) -> bool",
        ),
        (
            "fn accept<T>(f:fn(T,T)->bool)->void {}",
            "accept::<i64>(fn wrong);",
            "fn(i64, i64) -> bool",
            "fn(i64) -> bool",
        ),
    ] {
        let src = format!("fn wrong(x:i64)->bool {{return true;}}{setup}{call}");
        let err = compile_to_ir(&src).unwrap_err();
        let span = err.primary_span().unwrap();
        assert_eq!(&src[span.start()..span.end()], "fn wrong", "{err:?}");
        assert_eq!(
            err.message(),
            format!("argument `f` expects {expected}, found {actual}")
        );
    }
    let err = compile_to_ir("fn unused(f:fn(i64)->bool)->void {}").unwrap_err();
    assert!(
        err.message()
            .contains("no function value matches fn(i64) -> bool")
    );
}

#[test]
fn deferred_invocation_keeps_a_signature_from_an_indexed_record_field() {
    compare(
        r#"type Event { id:u64 }
        type Hooks<T> { close:[fn(T)->void;1] }
        fn finish(x:Event)->void { print(x.id); }
        fn index()->i64 { print(2); return 0; }
        hooks: = Hooks::<Event>{close:[fn finish]};
        print(1);
        defer invoke(hooks.close[index()], Event{id:7});
        print(3);"#,
        "1\n2\n3\n7\n",
    );
}

#[test]
fn pending_tuple_names_and_repeated_field_lookups_preserve_concrete_types() {
    compare(
        r#"fn id<V>(x:V)->V{return x;}
        fn keep<T,U>(x:T,other:U)->T{return x;}
        print(keep(([(1u8,true)][0],false),(id(1u8),false)));"#,
        "((1, true), false)\n",
    );
    let ir = compile_to_ir(
        r#"type Row<T>{n:T}
        type Hooks<T>{handlers:[fn(Row<T>)->void;1]}
        fn read(r:Row<u8>)->void{print(r.n);}
        h: = Hooks::<u8>{handlers:[fn read]};
        a: = h.handlers;
        print(array_len(a));"#,
    )
    .unwrap();
    let row = ir
        .type_definitions
        .iter()
        .filter_map(|ty| ty.generic_origin.as_ref())
        .find(|origin| origin.template == "Row")
        .unwrap();
    assert_eq!(row.calls.len(), 2);
}

#[test]
fn known_tuple_columns_survive_pending_types_and_lengths() {
    compare(
        r#"fn id<V>(x:V)->V { return x; }
        fn read(x:u8)->u8 { return x; }
        fn get<T,U>(p:(T,U),f:fn(T)->u8)->u8 { (a,_):=p; return invoke(f,a); }
        fn nested<T,const N:i64>(p:((T,bool),[bool;N]),f:fn(T)->u8)->u8 {
            ((a,_),_):=p;
            return invoke(f,a);
        }
        print(get((10,id(true)),fn read));
        print(nested(((20,false),id([true])),fn read));"#,
        "10\n20\n",
    );
}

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
        print(search(borrow readings,26));
        print(search(borrow readings[2..2],0));"#;
    // Each visited item prints once, including when tracing is disabled or truncated.
    let expected = concat!(
        "17\n19\nSome{value: 1}\n",
        "19\n23\nSome{value: 1}\n",
        "17\n19\n23\n20\n26\nNone{}\n",
        "None{}\n",
    );
    for (implementation, condition) in [
        (explicit, "value > limit"),
        (callback, "invoke(matches, items[index])"),
    ] {
        let src = format!("{implementation}{calls}");
        compare(&src, expected);
        let module = cerune_lang::modules::from_source(&src).unwrap();
        let ir = module.to_ir().unwrap();
        let (result, trace) = ir_executor::run_with_trace(&ir, 256);
        assert_eq!(result.unwrap(), expected);
        assert_eq!(trace.incomplete(), None);
        let decisions: Vec<_> = trace
            .events()
            .iter()
            .filter_map(|event| match event {
                Event::Branch { site, taken }
                    if module.sources.slice(site.span) == Some(condition) =>
                {
                    Some(*taken)
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            decisions,
            [false, true, false, true, false, false, false, false, false]
        );
        if implementation == callback {
            let site = src.find("fn [limit").unwrap();
            let closure = ir
                .function_definitions
                .iter()
                .find(|f| f.span.start() == site && f.lowering.is_none())
                .expect("the callback keeps its source position after module resolution");
            let count = trace
                .events()
                .iter()
                .filter(|event| matches!(event, Event::Call { function, .. } if *function == closure.id))
                .count();
            assert_eq!(count, 2 + 2 + 5);
        }
        assert_eq!(ir_executor::run_with_trace(&ir, 1).0.unwrap(), expected);
        check_search_replay(&ir, &module.sources, expected, trace.events());
    }
}

fn check_search_replay(
    program: &cerune_lang::ir::Program,
    sources: &cerune_lang::source::SourceMap,
    expected: &str,
    reference: &[cerune_lang::runtime::trace::Event],
) {
    use cerune_lang::{ir::image, ir_executor, runtime, vm};
    #[cfg(not(any(windows, target_os = "linux")))]
    use runtime::process::configuration::OsBackend as Backend;
    #[cfg(target_os = "linux")]
    use runtime::process::linux::Linux as Backend;
    #[cfg(windows)]
    use runtime::process::windows::Windows as Backend;

    // search calls position_if, which calls the predicate.
    let depth = std::num::NonZeroU32::new(3).unwrap();
    let saved = image::save_ir_with_sources(program, sources, depth).unwrap();
    let ir = image::load_ir(saved.as_slice()).unwrap();
    assert_eq!(ir.call_depth_limit(), depth);
    assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
    let (output, trace) = ir_executor::run_with_trace(ir.program(), 256);
    assert_eq!(output.unwrap(), expected);
    assert_eq!(trace.incomplete(), None);
    assert_eq!(trace.events(), reference);

    let saved = image::save_vm_with_sources(program, sources, depth).unwrap();
    let loaded = image::load_vm(saved.as_slice()).unwrap();
    assert_eq!(loaded.call_depth_limit(), depth);
    assert_eq!(
        vm::run_with_call_limit(loaded.program(), depth).unwrap(),
        expected
    );
    let mut stdout = runtime::output::Output::new(Vec::new());
    let (result, trace) = cerune_lang::run_bytecode_connected::<_, _, _, Backend>(
        loaded.program(),
        &mut runtime::input::Input::<std::io::Empty>::unconfigured(),
        &mut stdout,
        &mut runtime::files::Files::<runtime::files::Directory>::unconfigured(),
        &runtime::arguments::Arguments::unconfigured(),
        None,
        runtime::RunOptions {
            call_depth_limit: depth,
            trace_event_limit: Some(256),
        },
    );
    result.unwrap();
    assert_eq!(stdout.into_inner(), expected.as_bytes());
    let trace = trace.unwrap();
    assert_eq!(trace.incomplete(), None);
    assert_eq!(trace.events(), reference);
}

#[test]
fn forward_tuple_callbacks_supply_the_element_types_to_invoke_and_generic_calls() {
    compare(
        r#"fn apply<T,U>(f:fn(T)->U, x:T)->U { return invoke(f,x); }
        print(invoke(fn flip,(255,true)));
        print(apply(fn flip,(7,false)));
        saved: = fn flip;
        print(invoke(saved,(8,false)));
        print(apply(saved,(9,true)));
        fn flip(pair:(u8,bool))->(bool,u8) {
            (n,ok): = pair;
            return (ok,n);
        }"#,
        "(true, 255)\n(false, 7)\n(false, 8)\n(true, 9)\n",
    );
}

#[test]
fn nested_calls_and_match_supply_tuple_types_without_reordering_the_calls() {
    compare(
        r#"enum Flag { On, Off }
        fn apply<T,U>(x:T,f:fn(T)->U)->U { return invoke(f,x); }
        fn keep<T>(v:T)->T { print(2); return v; }
        fn first()->bool { print(1); return true; }
        fn read(p:(bool,u8))->u8 { (_,n): = p; return n; }
        fn zero(p:(bool,u8))->u8 { return 0; }
        print(apply((first(),255),keep(fn read)));
        f: = match (Flag::On{}) { Flag::On{} => fn read, Flag::Off{} => fn zero, };
        print(invoke(f,(false,9)));
        print(apply((false,10),f));
        print(apply((true,11),match (Flag::Off{}) {
            Flag::On{} => fn zero, Flag::Off{} => fn read,
        }));
        fn first_map<T,U,const N:i64>(a:[T;N],f:fn(T)->U)->U { return invoke(f,a[0]); }
        print(first_map([(false,7)],fn read));
        type Ops { read:fn((bool,u8))->u8 }
        ops: = Ops{read:f};
        print(invoke(ops.read,(true,8)));
        print(apply((true,12),ops.read));"#,
        "1\n2\n255\n9\n10\n11\n7\n8\n12\n",
    );
}

#[test]
fn tuple_hints_keep_array_element_types_and_other_tuple_parameters() {
    compare(
        r#"fn take<T,const N:i64>(x:([T;N],T))->T { (_,n): = x; return n; }
        print(take(([7u8],8)));
        fn read(p:(u8,bool))->u8 { (n,_): = p; return n; }
        fn mix<T,U,V>(x:T,f:fn(T)->U,other:V)->U { return invoke(f,x); }
        print(mix((9,true),fn read,(1u8,false)));
        print(mix((10,true),fn read,(id(1u8),false)));
        type Row<T> { value:T }
        fn id<T>(x:T)->T { return x; }
        (rows,_): = id(([Row::<u8>{value:1}],true));
        print(rows[0].value);"#,
        "8\n9\n10\n1\n",
    );
}

#[test]
fn a_callback_alone_can_determine_a_record_and_enum_specialization() {
    compare(
        r#"type Row<T> { value:T }
        enum Reply<T> { Seen { value:T }, Empty }
        fn keep<T>(f:fn(Row<T>)->Reply<T>)->fn(Row<T>)->Reply<T> { return f; }
        saved: = keep(fn read);
        reply: = invoke(saved,Row::<u8>{value:7});
        print(reply);
        row: = invoke(fn unwrap,reply);
        print(row.value);
        fn read(row:Row<u8>)->Reply<u8> {
            return Reply::<u8>::Seen{value:row.value};
        }
        fn unwrap(reply:Reply<u8>)->Row<u8> {
            Reply::<u8>::Seen{value:n} = reply else { return Row::<u8>{value:0}; };
            return Row::<u8>{value:n};
        }"#,
        "Seen{value: 7}\n7\n",
    );
}

#[test]
fn a_record_name_with_an_underscore_cannot_alias_two_callback_parameters() {
    compare(
        r#"type A_B { n:i64 }
        type A { n:i64 }
        type B { n:i64 }
        fn one(x:A_B)->i64 { return x.n; }
        fn two(x:A,y:B)->i64 { return x.n+y.n; }
        f:fn(A_B)->i64 = fn one;
        g:fn(A,B)->i64 = fn two;
        print(invoke(f,A_B{n:1}));
        print(invoke(g,A{n:2},B{n:3}));"#,
        "1\n5\n",
    );
}

#[test]
fn a_closure_receives_evaluated_products_once_and_returns_an_owned_record() {
    let src = r#"type Label { text:string }
        fn choose(prefix:string)->fn((i64,bool),Label)->Label {
            print("choose");
            return fn [prefix:string](pair:(i64,bool),label:Label)->Label {
                (n,ok): = pair;
                print(n);
                if ok { return Label{text:concat(prefix,label.text)}; }
                return label;
            };
        }
        fn point()->(i64,bool) { print("point"); return (3,true); }
        fn label()->Label { print("label"); return Label{text:concat("青","\0")}; }
        result: = invoke(choose("色"),point(),label());
        print(result.text);"#;
    let expected = "choose\npoint\nlabel\n3\n色青\0\n";
    compare(src, expected);
    let ir = compile_to_ir(src).unwrap();
    for limit in [1, 256] {
        let (output, _) = cerune_lang::ir_executor::run_with_trace(&ir, limit);
        assert_eq!(output.unwrap(), expected);
    }
}

#[test]
fn matching_fields_do_not_make_distinct_records_interchangeable_at_invoke() {
    let src = "type Left { n:i64 } type Right { n:i64 }
        fn read(x:Left)->i64 { return x.n; }
        print(invoke(fn read,Right{n:3}));";
    for error in [compile(src).unwrap_err(), compile_to_ir(src).unwrap_err()] {
        assert!(
            error
                .message()
                .contains("invoke argument 1 expects Left, found Right"),
            "{error:?}"
        );
        let span = error.primary_span().unwrap();
        assert_eq!(&src[span.start()..span.end()], "Right{n:3}");
    }
}

#[test]
fn product_captures_are_rejected_at_the_declared_capture_type() {
    for (src, ty) in [
        (
            "type Row { n:i64 } row: = Row{n:1}; f: = fn [row:Row]()->i64{return row.n;};",
            "Row",
        ),
        (
            "pair: = (1,true); f: = fn [pair:(i64,bool)]()->bool { (_,ok): = pair; return ok; };",
            "(i64,bool)",
        ),
    ] {
        for error in [compile(src).unwrap_err(), compile_to_ir(src).unwrap_err()] {
            let span = error.primary_span().unwrap();
            assert_eq!(span.start(), src.rfind(ty).unwrap(), "{error:?}");
            assert_eq!(&src[span.start()..span.end()], ty);
        }
    }
}
