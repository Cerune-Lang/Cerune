use super::value_selection::compare;
use cerune_lang::{
    bytecode, compile_to_ir, format, ir_executor, mir, mir_executor, run_bytecode, run_vm,
    ssa_executor,
};

#[test]
fn decimal_digits_keep_the_quotient_and_the_byte_type() {
    let src = include_str!("../../examples/tuple_bindings.ceru");
    compare(src, "(12, 51)\n[49, 50, 51]\n");
    compare(
        &format!("{src}\nprint(split_digit(0)); print(split_digit(9223372036854775807));"),
        "(12, 51)\n[49, 50, 51]\n(0, 48)\n(922337203685477580, 55)\n",
    );
}

#[test]
fn one_element_needs_a_comma_and_a_pair_can_cross_named_types() {
    compare(
        r#"type Box<T> { value: T }
        enum Lookup { Found { item: (i64, bool) }, Missing }
        fn pair<T>(n: T) -> (T, bool) { return (n, true); }
        fn echo<T>(item: T) -> T { return item; }
        one: (i64,) = (7,);
        (n,): = one;
        print(one);
        print((n));
        b: Box<(i64, bool)> = Box::<(i64, bool)> { value: pair::<i64>(n) };
        hit: Lookup = Lookup::Found { item: echo::<(i64, bool)>(b.value) };
        match hit {
            Lookup::Found { item: p } => { print(p); print(p == (7, true)); },
            Lookup::Missing {} => { print(false); },
        }"#,
        "(7,)\n7\n(7, true)\ntrue\n",
    );
}

#[test]
fn destructuring_evaluates_the_source_once_and_keeps_discarded_effects() {
    let src = r#"fn mark(n: i64) -> i64 { print(n); return n; }
        fn row() -> (i64, (i64, i64)) {
            print(0);
            return (mark(1), (mark(2), mark(3)));
        }
        fn let(a: i64, b: i64) -> void { print(a + b); }
        let (a, (b, _)): = row();
        let(a, b);"#;
    let expected = "0\n1\n2\n3\n3\n";
    compare(src, expected);
    for style in [
        format::LetStyle::Preserve,
        format::LetStyle::Show,
        format::LetStyle::Hide,
    ] {
        let pretty = format::format(src, style).unwrap();
        assert_eq!(format::format(&pretty, style).unwrap(), pretty);
        assert_eq!(run_vm(&pretty).unwrap(), expected);
    }
}

#[test]
fn a_copied_slice_and_its_destructured_copy_have_independent_storage() {
    compare(
        r#"fn snapshot(borrow row: [i64]) -> ([i64], i64) {
            return (array_copy(row), array_len(row));
        }
        mut input: [i64] = array_copy([1, 2, 3]);
        saved: = snapshot(borrow input[1 .. 3]);
        mut (values, count): ([i64], i64) = saved;
        values[0] = 8;
        count = count - 1;
        input[1] = 9;
        (original, length): = saved;
        print(input[1]);
        print(values[0]);
        print(count);
        print(original[0]);
        print(length);"#,
        "9\n8\n1\n2\n2\n",
    );
    let src = "fn bad(borrow row: [i64]) -> ([i64], i64) { return (row, 2); }";
    let error = compile_to_ir(src).unwrap_err();
    let span = error.primary_span().unwrap();
    assert_eq!(&src[span.start()..span.end()], "row");
    assert!(error.message().contains("array_copy"), "{error:?}");
}

#[test]
fn a_stop_in_a_discarded_element_prevents_the_next_call() {
    let src = r#"fn mark(n:i64)->i64 {print(n);return n;}
        print("先");
        (first, _, last): = (mark(1), mark(2) / 0, mark(3));
        print(first + last);"#;
    let ir = compile_to_ir(src).unwrap();
    let err = ir_executor::run(&ir).unwrap_err();
    let stop = err.runtime_failure().unwrap();
    assert_eq!(stop.code.name(), "division-by-zero");
    assert_eq!(&src[stop.span.start()..stop.span.end()], "mark(2) / 0");
    assert_eq!(err.output(), "先\n1\n2\n");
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
fn reject_mismatched_shapes_types_names_and_parallel_assignment() {
    for src in [
        "(a, b): = (1,);",
        "(a, (b, c)): = (1, 2);",
        "(a, a): = (1, 2);",
        "a: (i64,) = (1);",
        "a: (bool, i64) = (7, true);",
        "fn id<T>(x:T)->T{return x;} print(id::<(i64,bool)>((1,2)));",
        "(a, b): = (1, 2); a = 3;",
        "mut a: = 1; mut b: = 2; (a, b) = (b, a);",
    ] {
        let error = compile_to_ir(src).unwrap_err();
        assert!(error.primary_span().is_some(), "{src}: {error:?}");
    }
}

#[test]
fn contextual_tuple_types_follow_assignments_patterns_and_array_elements() {
    compare(
        r#"enum Flag { Yes, No }
           const LEN: i64 = 2;
           fn pick<const N:i64>(pair: ([u8; N], bool)) -> void {
               (row, flag): = pair;
               print((row,flag));
           }
           mut p: (u8, bool) = (1,true);
           p = match (Flag::Yes {}) {
               Flag::Yes {} => (2,false),
               Flag::No {} => (3,true),
           };
           print(p == (2, false));
           print((2, false) == p);
           values: = array_repeat::<(u8, bool)>((3,true),2);
           for (pair: infer in values) {
               (a,b): = pair;
               pick::<LEN>(([a, 4], b));
           }"#,
        "true\ntrue\n([3, 4], true)\n([3, 4], true)\n",
    );
}

#[test]
fn literal_defaults_do_not_override_nested_integer_evidence_or_annotated_generic_arguments() {
    compare(
        r#"fn same<T>(a:T,b:T)->T{return a;}
           fn turn<T>(p:(T,bool))->(bool,T) { (n,b): = p; return (b,n); }
           type Box<T> { val:T }
           fn wrap<T>(value:T)->Box<T>{ return Box::<T>{val:value}; }
           x: = 1 + (2 + 3u8);
           print(same(x,4u8));
           y: = wrap(turn((x,true)));
           (a,b): = y.val;
           print((a,b));"#,
        "6\n(true, 6)\n",
    );
}

#[test]
fn tuple_type_references_resolve_to_the_same_types_as_their_bindings() {
    use cerune_lang::ast::{StmtKind, TypeSpec};
    let src = r#"type Box<T>{val:T}
        p: (i64,bool) = (1,true);
        t: Box<(i64,bool)> = Box::<(i64,bool)>{val:p};
        a: [(i64,bool);2] = [p,t.val];"#;
    let ast = cerune_lang::compile(src).unwrap();
    let model = cerune_lang::semantic::analyze(&ast).unwrap();
    for i in 0..3 {
        let StmtKind::Binding {
            name,
            type_spec: TypeSpec::Explicit(ty),
            ..
        } = &ast.statement(i).kind
        else {
            panic!()
        };
        assert_eq!(model.resolve_type_ref(ty).unwrap(), model.bindings[name].ty);
    }
    assert_eq!(
        model.type_name(model.bindings["p"].ty.clone()),
        "(i64, bool)"
    );
    let ir=compile_to_ir("type Box<T>{value:T} type Row{part:Box<i64>} row: = Row{part:Box::<i64>{value:1}}; x: = row.part; print(x.value);").unwrap();
    let origin = ir
        .type_definitions
        .iter()
        .find_map(|ty| ty.generic_origin.as_ref())
        .unwrap();
    assert_eq!(origin.calls.len(), 2);
}

#[test]
fn tuple_constants_are_visible_before_their_declaration() {
    compare(
        r#"fn pair()->void { (n,b):=P; print((n,b)); }
           print((N, true));
           const P:(i64,bool)=(1,true);
           const N:i64=8;
           pair();"#,
        "(8, true)\n(1, true)\n",
    );
}

#[test]
fn first_element_and_first_arm_set_tuple_literal_context() {
    compare(
        r#"enum Flag { Yes, No }
           p: (u8, bool) = (1, true);
           print(if false { p } else { (2, false) });
           row: = [p, (3, false)];
           print(row[1]);
           other: = match (Flag::No {}) {
               Flag::Yes {} => p,
               Flag::No {} => (4, true),
           };
           print(other);
           mut a: = array_append([p], (5, false));
           array_reserve(a, 3);
           print(array_try_push(a, (6, true)));
           print(a[1]);
           print(a[2]);"#,
        "(2, false)\n(3, false)\n(4, true)\ntrue\n(5, false)\n(6, true)\n",
    );
    // As for scalars, the second element or arm cannot change the type
    // that the first one has established.
    for src in [
        "p:(u8,bool)=(1,true); print([(2,false),p]);",
        "p:(u8,bool)=(1,true); print(if true {(2,false)} else {p});",
        "p:(u8,bool)=(1,true); print([p,(256,false)]);",
        "p:(u8,bool)=(1,true); print([p,(1i64,false)]);",
    ] {
        assert!(compile_to_ir(src).is_err(), "{src}");
    }
}

#[test]
fn match_results_retain_arm_bindings_and_push_reports_a_bool() {
    compare(
        r#"enum Flag { Yes { code:u8 }, No }
           flag: = Flag::Yes {code:2};
           n: = match flag { Flag::Yes {code:v} => v, Flag::No {} => 0, };
           mut a: = array_copy([1]);
           array_reserve(a, 2);
           row: = (n,array_try_push(a,4),array_len(a));
           print(row);"#,
        "(2, true, 2)\n",
    );
}

#[test]
fn array_results_keep_their_element_types_inside_tuples() {
    compare(
        r#"fn twice<T>(x:T)->[T;2] { return [x,x]; }
           print((row(), twice(3u8)));
           print((twice((2u8, true)), false));
           fn row()->[i64;2] { return [1,2]; }"#,
        "([1, 2], [3, 3])\n([(2, true), (2, true)], false)\n",
    );
}

#[test]
fn generic_parameters_use_typed_tuple_elements_before_literal_defaults() {
    compare(
        r#"fn eq<T>(p:(T,bool), q:(T,bool))->bool {return p==q;}
           fn second<T>(p:(u8,T))->T {(_,b):=p; return b;}
           print(eq((1u8,true),(1,true)));
           print(eq((1,true),(1u8,true)));
           print(second((1,false)));"#,
        "true\ntrue\nfalse\n",
    );
    assert!(
        compile_to_ir(
            "fn eq<T>(p:(T,bool),q:(T,bool))->bool{return p==q;} print(eq((1u8,true),(1i64,true)));"
        )
        .is_err()
    );
}

#[test]
fn same_type_parameters_share_evidence_across_tuple_columns() {
    compare(
        r#"fn pick<T>(a:T,b:T)->T{return b;}
        fn mark(n:u8)->u8{print(n);return n;}
        print(pick((1u8,true),(2,false)));
        print(pick((1,true),(2u8,false)));
        print(pick((1u8,(true,2)),(3,(false,4u16))));
        print(pick((mark(5),1),(mark(6),2u16)));
        print(pick((1,2),(3,4)));
        print(pick((1u8,100),(2,101)));
        print(pick((1u8,(2,3)),(2,(3,4))));
        print(pick((1,-2.25),(2u8,3.5)));"#,
        "(2, false)\n(2, false)\n(3, (false, 4))\n5\n6\n(6, 2)\n(3, 4)\n(2, 101)\n(2, (3, 4))\n(2, 3.5)\n",
    );
    for pair in [
        "(1u8,true),(256,false)",
        "(1u8,true),(2i64,false)",
        "(1u8,true),(2u8,3)",
        "(1u8,true),(2u8,)",
    ] {
        let src = format!("fn pick<T>(a:T,b:T)->T{{return b;}}print(pick({pair}));");
        assert!(compile_to_ir(&src).is_err(), "{src}");
    }
}

#[test]
fn forward_results_match_the_same_types_after_the_definition() {
    let declarations = r#"
        fn row()->[(u8,bool);2]{return [(1,true),(2,false)];}
        fn pair()->(u8,bool){return (3,true);}
        fn pick<T>(p:T,q:T)->T{return q;}
    "#;
    let calls = r#"print(pick(row(),row())); (n,_):=pick(pair(),pair()); print(n);"#;
    for source in [
        format!("{declarations}{calls}"),
        format!("{calls}{declarations}"),
    ] {
        compare(&source, "[(1, true), (2, false)]\n3\n");
    }
    let mismatch = r#"
        fn large(x:u8)->bool{return true;}
        fn check<T>(x:T,f:fn(T)->bool)->bool{return invoke(f,x);}
        print(check(row()[0],fn large));
    "#;
    let err = compile_to_ir(&format!("{mismatch}{declarations}")).unwrap_err();
    assert!(
        err.message().contains("conflicting arguments for T"),
        "{err:?}"
    );
}

#[test]
fn nested_payloads_bind_only_the_chosen_arm_and_keep_leaf_types() {
    let source = r#"enum Entry<T> { Hit { row: T }, Missing }
        fn load() -> Entry<(u8, (bool, i64))> {
            print("load");
            return Entry::<(u8, (bool, i64))>::Hit { row: (3u8, (true, 7)) };
        }
        fn choose(ok: bool) -> bool { print(ok); return !ok; }
        fn read(row: Entry<(u8, (bool, i64))>) -> i64 {
            Entry::<(u8, (bool, i64))>::Hit { row: (_, (_, n)) } = row else { return 0; };
            return n;
        }
        (byte, n): = match load() {
            Entry::<(u8, (bool, i64))>::Hit { row: (_, (ok, _)) } if choose(ok) => (0u8, 0),
            Entry::<(u8, (bool, i64))>::Hit { row: (x, (_, v)) } => (x, v),
            Entry::<(u8, (bool, i64))>::Missing {} => (1u8, 0),
        };
        print(byte + 1u8);
        print(n);
        print(read(load()));
        print(read(Entry::<(u8, (bool, i64))>::Missing {}));"#;
    let expected = "load\ntrue\n4\n7\nload\n7\n0\n";
    compare(source, expected);
    for style in [
        format::LetStyle::Preserve,
        format::LetStyle::Show,
        format::LetStyle::Hide,
    ] {
        let pretty = format::format(source, style).unwrap();
        assert_eq!(format::format(&pretty, style).unwrap(), pretty);
        assert_eq!(run_vm(&pretty).unwrap(), expected);
    }
}

#[test]
fn nested_payload_copies_survive_replacing_the_original() {
    compare(
        r#"enum E { A { pair: (([i64],), bool) }, B }
        mut input: E = E::A { pair: ((array_copy([8, 9]),), true) };
        match input {
            E::A { pair: ((xs,), _) } => {
                input = E::B {};
                print(xs);
            },
            E::B {} => { print(0); },
        }"#,
        "[8, 9]\n",
    );
}

#[test]
fn payloads_check_discarded_elements_and_repeated_names() {
    let source = "enum E { A { x: (i64, bool), y: i64 } }
        e: E = E::A { x: (1, true), y: 0 };
        match e { E::A { x: (a, _), y: b } => { print(a); } }";
    for (before, after, reason) in [
        ("(a, _)", "(_,)", "tuple has 2 elements, pattern has 1"),
        (
            "(a, _)",
            "(a, (_, _))",
            "tuple pattern requires a tuple value",
        ),
        ("y: b", "y: a", "duplicate pattern binding a"),
        ("(a, _)", "(a, a)", "duplicate pattern binding a"),
    ] {
        let bad = source.replace(before, after);
        let err = compile_to_ir(&bad).unwrap_err();
        assert!(err.message().contains(reason), "{bad}: {err:?}");
    }
    for bad in [
        source.replace("(a, _)", "(a)"),
        format!("{source} print(a);"),
        source.replace("print(a);", "a: = 2; print(a);"),
    ] {
        assert!(compile_to_ir(&bad).is_err(), "{bad}");
    }
}
