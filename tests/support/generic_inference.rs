use cerune_lang::{compile, compile_to_ir, run_vm};

#[test]
fn explicit_and_inferred_calls_share_one_body_and_keep_value_spans() {
    let src = include_str!("../../examples/generic_inference.ceru");
    let ir = compile_to_ir(src).unwrap();
    let count = ir
        .function_definitions
        .iter()
        .filter_map(|f| f.generic_origin.as_ref())
        .find(|o| o.calls.len() == 2)
        .unwrap();
    assert_eq!(count.arguments, ["u8", "3"]);
    let [first, second] = count.calls.as_slice() else {
        unreachable!()
    };
    assert!(first.inferred && !second.inferred);
    let s = src.find("count(packet)").unwrap() + "count(".len();
    let e = s + "packet".len();
    for span in &first.argument_spans {
        assert_eq!((span.start(), span.end()), (s, e));
    }
    let text = cerune_lang::ir::text::emit(&ir);
    assert_eq!(text.matches("instantiate count::<u8, 3>").count(), 1);
    for arg in &count.arguments {
        assert!(text.contains(&format!(
            "inferred {arg} from [source={} bytes={s}..{e}]",
            first.span.source_id().index()
        )));
    }
}

#[test]
fn declared_fields_supply_evidence_without_evaluating_the_index() {
    let src = r#"
        fn first<T>(borrow a:[T])->T { return a[0]; }
        fn mark()->i64 { print(7); return 0; }
        fn keep<T>(a:T)->T { return a; }
        fn end<T,const N:i64>(a:[T;N])->T { return a[N-1]; }
        fn read(r:Row)->i64 { return first(borrow r.values); }
        fn element<T>(r:Cell<u8>, other:T)->u8 { return first(borrow r.values); }
        type Row { values:[i64] }
        const SIZE:i64 = 2;
        type Cell<T> { item:T, numbers:[T;SIZE], values:[T] }
        rows: = [Row { values:array_copy([12]) }];
        cell: = Cell::<i64> { item:5, numbers:[6,7], values:array_copy([9]) };
        print(first(borrow rows[mark()].values));
        print(first::<i64>(borrow rows[0].values));
        print(read(rows[0]));
        print(first(borrow cell.values));
        print(keep(cell.item));
        print(end(cell.numbers));
        bytes: = Cell::<u8> { item:1, numbers:[2,3], values:array_copy([8u8]) };
        print(element(bytes, 1i64));
    "#;
    let ir = compile_to_ir(src).unwrap();
    assert_eq!(run_vm(src).unwrap(), "7\n12\n12\n12\n9\n5\n7\n8\n");
    let mut first = ir
        .function_definitions
        .iter()
        .filter_map(|f| f.generic_origin.as_ref())
        .filter(|o| o.template == "first" && o.arguments == ["i64"]);
    let uses = &first.next().unwrap().calls;
    assert!(first.next().is_none());
    assert_eq!(uses.len(), 4);
    assert_eq!(uses.iter().filter(|u| u.inferred).count(), 3);
    assert!(uses.iter().any(|u| {
        let s = u.argument_spans[0];
        u.inferred && &src[s.start()..s.end()] == "borrow rows[mark()].values"
    }));
}

#[test]
fn copied_arrays_keep_the_declared_type_of_a_borrowed_element() {
    let src = r#"
        type Row<T> { value: T }
        fn read<T>(borrow row: Row<T>) -> T { return row.value; }
        fn key<T: Record>(borrow row: T) -> u8 { return row.value; }
        fn mark() -> i64 { print(5); return 0; }
        rows: = array_copy([Row::<u8> { value: 7 }]);
        tail: = array_copy_range(rows, 0, 1);
        both: = array_append(tail, Row::<u8> { value: 8 });
        print(read(borrow rows[mark()]));
        print(read(borrow tail[0]));
        print(key(borrow both[1]));
    "#;
    let ir = compile_to_ir(src).unwrap();
    assert_eq!(run_vm(src).unwrap(), "5\n7\n7\n8\n");
    let read = ir
        .function_definitions
        .iter()
        .filter_map(|f| f.generic_origin.as_ref())
        .find(|o| o.template == "read")
        .unwrap();
    assert_eq!(read.arguments, ["u8"]);
    let sites: Vec<_> = read
        .calls
        .iter()
        .map(|c| {
            let span = c.argument_spans[0];
            &src[span.start()..span.end()]
        })
        .collect();
    assert_eq!(sites, ["borrow rows[mark()]", "borrow tail[0]"]);

    let untyped = "fn first<T>(borrow xs: [T]) -> T { return xs[0]; }
        xs: = array_copy([1, 2]); print(first(borrow xs));";
    let error = compile_to_ir(untyped).unwrap_err();
    assert!(error.message().contains("cannot infer T"), "{error:?}");
}

#[test]
fn shared_argument_and_fixed_length_are_checked_at_the_conflicting_value() {
    for (expr, culprit, expected) in [
        (
            "same(1u8, 2i64)",
            "2i64",
            "conflicting arguments for T: u8 and i64",
        ),
        (
            "size([1u8, 2], [3u8])",
            "[3u8]",
            "conflicting arguments for N: 2 and 1",
        ),
        ("same(1, 2)", "same", "cannot infer T"),
        (
            "same(row.left, row.right)",
            "row.right",
            "conflicting arguments for T: u8 and i64",
        ),
        ("same(1.0, 2.0)", "same", "cannot infer T"),
        ("make()", "make", "cannot infer T"),
        ("size([1u8])", "size", "requires 2 arguments"),
    ] {
        let src = format!(
            "fn same<T>(a:T,b:T)->T{{return a;}}
        fn make<T>()->T{{return 1;}}
        fn size<T,const N:i64>(a:[T;N],b:[T;N])->i64{{return N;}}
        type Row {{ left:u8, right:i64 }}
        row: = Row {{ left:1, right:2 }};
        print({expr});"
        );
        for error in [compile(&src).unwrap_err(), compile_to_ir(&src).unwrap_err()] {
            assert!(error.message().contains(expected), "{expr}: {error:?}");
            let span = error.primary_span().unwrap();
            assert_eq!(&src[span.start()..span.end()], culprit);
        }
    }
}

#[test]
fn length_constants_nested_arrays_and_dynamic_elements_supply_evidence() {
    let src = r#"
    const LEN: i64 = 2;
    const START: u8 = 7;
    fn keep<T>(v:T)->T{return v;}
    fn last<T,const N:i64>(v:[T;N])->T{return v[N - 1];}
    fn head<T>(v:[T])->T{return v[0];}
    fn call<T,const N:i64>(v:[T;N])->T{return last(v);}
    samples: [u8; LEN] = [4,5];
    d: [u8] = array_copy(samples);
    fn bytes<const N:i64>(v:[u8;N])->i64{return N;}
    print(bytes([7, 8]));
    print(keep(START));
    print(keep(head(d)));
    print(call(samples));
    print(last([[1u8, 2], [3u8, 4]]));
    print(keep(-2i16));
    print(keep(1.5f32));
    "#;
    assert_eq!(run_vm(src).unwrap(), "2\n7\n4\n5\n[3, 4]\n-2\n1.5\n");
}

#[test]
fn inference_does_not_evaluate_arguments_or_change_short_circuiting() {
    let src = r#"
    fn select<T>(left:T,right:T)->T{return left;}
    fn mark(a:u8)->u8 { print(a); return a; }
    print(select(mark(2), mark(3)));
    print(select(1, 4u8));
    print(false && select(mark(6), mark(7)) == 6u8);
    "#;
    assert_eq!(run_vm(src).unwrap(), "2\n3\n2\n1\nfalse\n");
}

#[test]
fn infer_from_a_concrete_enum_and_reuse_its_type_argument() {
    let src = r#"
    import "std:option" as opt;
    fn read<T>(x:opt::Option<T>,fallback:T)->T{
        match x {
            opt::Option::<T>::Some { value:v } => { return v; },
            opt::Option::<T>::None {} => { return fallback; },
        }
    }
    print(read(opt::Option::<u8>::Some {value:8}, 0));
    "#;
    assert_eq!(run_vm(src).unwrap(), "8\n");
}
