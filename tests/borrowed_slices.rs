use cerune_lang::{
    ast::{ExprKind, Item, StmtKind},
    compile, compile_to_ir,
    format::{LetStyle, format},
};

const READINGS: &str = r#"
const END: i64 = 3;
fn sum(borrow values: [i64]) -> i64 {
    mut total: i64 = 0;
    for (value: infer in borrow values) { total = total + value; }
    return total;
}
fn keep<T>(borrow values: [T]) -> [T] { return array_copy(values); }
fn tail_sum(borrow values: [i64]) -> i64 {
    return sum(borrow values[1 .. array_len(values)]);
}
mut readings: [i64] = array_copy([10,20,30]);
print(sum(borrow readings[1 .. END]));
fixed: [i64;3] = [10,20,30];
print(tail_sum(borrow fixed));
saved: [i64] = keep::<i64>(borrow readings[1 .. END]);
readings[1] = 90;
print(saved);
"#;

#[test]
fn parse_format_and_check_borrowed_parameters_and_ranges() {
    let ast = compile(READINGS).unwrap();
    let Item::FunctionDefinition(sum) = &ast.items[1] else {
        panic!()
    };
    let marker = sum.parameters[0].borrow.unwrap();
    assert_eq!(&READINGS[marker.start()..marker.end()], "borrow");
    let StmtKind::Print { value } = &ast.statement(1).kind else {
        panic!()
    };
    let ExprKind::Call { arguments, .. } = &value.kind else {
        panic!()
    };
    let ExprKind::BorrowSlice(slice) = &arguments[0].kind else {
        panic!()
    };
    let [start, end] = slice.bounds.as_deref().unwrap();
    assert_eq!(&READINGS[start.span.start()..end.span.end()], "1 .. END");
    for style in [LetStyle::Preserve, LetStyle::Show, LetStyle::Hide] {
        let formatted = format(READINGS, style).unwrap();
        compile(&formatted).unwrap();
        assert_eq!(format(&formatted, style).unwrap(), formatted);
    }
}

fn rejects(src: &str, message: &str, excerpt: &str) {
    let error = compile(src).unwrap_err();
    let span = error.primary_span().unwrap();
    assert!(error.message().contains(message), "{src}: {error:?}");
    assert_eq!(&src[span.start()..span.end()], excerpt, "{src}: {error:?}");
}

#[test]
fn record_borrows_use_one_parameter_and_copy_stored_results() {
    use cerune_lang::ir::ArgumentOwnership;
    let src = include_str!("../examples/borrowed_record.ceru");
    let ir = compile_to_ir(src).unwrap();
    let mut borrowed = 0;
    for function in &ir.function_definitions {
        if let Some(origin) = &function.generic_origin {
            if !matches!(origin.template.as_str(), "first" | "snapshot" | "count") {
                continue;
            }
            assert_eq!(function.parameters.len(), 1);
            assert_eq!(function.argument_ownership(), ArgumentOwnership::Borrowed);
            assert!(origin.calls.iter().all(|call| call.inferred));
            borrowed += 1;
        }
    }
    assert_eq!(borrowed, 3);
    for style in [LetStyle::Preserve, LetStyle::Show, LetStyle::Hide] {
        let formatted = format(src, style).unwrap();
        assert_eq!(format(&formatted, style).unwrap(), formatted);
        assert_eq!(
            cerune_lang::run_vm(&formatted).unwrap(),
            "2\n12\n9\n{name: \"morning\", readings: [12, 17]}\n"
        );
    }
}

#[test]
fn projected_records_infer_the_declaring_types_arguments() {
    let src = r#"
        fn first<T>(borrow b:Bag<T>)->T { return b.items[0]; }
        fn keep<T>(borrow b:Bag<T>)->Bag<T> { return b; }
        fn id<T>(n:T)->T { return n; }
        type Bag<T> { items:[T] }
        type Page<T> { bag:Bag<T> }
        type Words = Bag<string>;
        fn read<T>(borrow p:Page<string>, other:T)->string {
            return first(borrow p.bag);
        }
        fn check(borrow b:Words, borrow values:[string])->void {
            print((first(borrow b),values[1]));
        }
        p: = Page::<string>{bag:Bag::<string>{items:array_copy(["a","b"])}};
        saved: = keep(borrow p.bag);
        print((id(p.bag.items[0]),p.bag.items[1]));
        print(first(borrow saved));
        print(read(borrow p,3u8));
        check(borrow p.bag,borrow p.bag.items);
    "#;
    assert_eq!(
        cerune_lang::run_vm(src).unwrap(),
        "(\"a\", \"b\")\na\na\n(\"a\", \"b\")\n"
    );
}

#[test]
fn indexed_record_borrows_check_the_inner_index_before_later_arguments() {
    use cerune_lang::{bytecode, ir_executor, run_bytecode};
    let prefix = r#"
        type Row<T> { value: T }
        type Block { rows: [Row<i64>; 2] }
        fn mark(n: i64) -> i64 { print(n); return n; }
        fn read<T>(borrow row: Row<T>, n: i64) -> T { return row.value; }
        fn pick(borrow blocks: [Block], i: i64) -> i64 {
            return read(borrow blocks[mark(0)].rows[mark(i)], mark(9));
        }
        a: = Row::<i64> { value: 10 };
        b: = Row::<i64> { value: 20 };
        blocks: = [Block { rows: [a, a] }, Block { rows: [a, b] }];
    "#;
    let src = format!("{prefix}print(pick(borrow blocks[1 .. 2], 1));");
    let expected = "0\n1\n9\n20\n";
    assert_eq!(cerune_lang::run_ir(&src).unwrap(), expected);
    assert_eq!(cerune_lang::run_vm(&src).unwrap(), expected);

    let src = format!("{prefix}print(pick(borrow blocks[1 .. 2], 2));");
    let ir = compile_to_ir(&src).unwrap();
    let direct = ir_executor::run(&ir).unwrap_err();
    let vm = run_bytecode(&bytecode::lower(&ir).unwrap()).unwrap_err();
    let stop = direct.runtime_failure().unwrap();
    assert_eq!(stop.code.name(), "array-index-out-of-bounds");
    assert_eq!(
        &src[stop.span.start()..stop.span.end()],
        "blocks[mark(0)].rows[mark(i)]"
    );
    assert_eq!(direct.output(), "0\n2\n");
    assert_eq!(vm.runtime_failure(), Some(stop));
    assert_eq!(vm.vm_error().output(), direct.output());
}

#[test]
fn a_callback_can_borrow_a_record_and_its_field_and_return_a_snapshot() {
    let src = r#"
        type Row { values: [i64] }
        fn snapshot(borrow row: Row, borrow tail: [i64]) -> Row {
            print(tail[0]);
            return row;
        }
        get: fn(borrow Row, borrow [i64]) -> Row = fn snapshot;
        mut rows: = array_copy([Row { values: array_copy([1, 2]) }]);
        saved: = invoke(get, borrow rows[0], borrow rows[0].values[1 .. 2]);
        rows[0] = Row { values: array_copy([3]) };
        print(saved.values);
        print(rows[0].values);
    "#;
    let expected = "2\n[1, 2]\n[3]\n";
    assert_eq!(cerune_lang::run_ir(src).unwrap(), expected);
    assert_eq!(cerune_lang::run_vm(src).unwrap(), expected);
}

#[test]
fn borrow_checks_record_types_mutation_and_call_lifetime_at_the_source() {
    let prefix = r#"type Box<T>{ value:T }
        fn show(borrow b:Box<i64>)->void {print(b.value);}
        data: = Box::<i64>{value:7};
        other: = Box::<bool>{value:true};
        rows: = [data];"#;
    let src = format!("{prefix}show(borrow rows[0]);");
    assert_eq!(cerune_lang::run_vm(&src).unwrap(), "7\n");
    for (call, message, at) in [
        ("show(data);", "requires an explicit borrow", "data"),
        (
            "show(borrow other);",
            "expects Box<i64>, found Box<bool>",
            "other",
        ),
        (
            "show(borrow data[0..1]);",
            "takes the whole record",
            "borrow data[0..1]",
        ),
        (
            "show(borrow rows[0].value);",
            "expects Box<i64>, found i64",
            "rows[0].value",
        ),
        ("show(borrow rows[true]);", "index must be i64", "true"),
        (
            "defer show(borrow data);",
            "lasts only for the call",
            "borrow data",
        ),
    ] {
        rejects(&format!("{prefix}{call}"), message, at);
    }
    rejects(
        "type Cell {n:i64} fn edit(borrow x:Cell)->void{x=Cell{n:3};}",
        "cannot assign to borrowed record",
        "x",
    );
    for (src, at) in [
        ("enum State { Empty } fn f(borrow x:State)->void{}", "State"),
        ("fn f<T>(borrow x:T)->void{}", "T"),
        ("fn f(borrow x:(i64,bool))->void{}", "(i64,bool)"),
        ("fn f(borrow x:i64)->void{}", "i64"),
        ("fn f(borrow x:fn(i64)->bool)->void{}", "fn(i64)->bool"),
    ] {
        rejects(src, "borrow a named record", at);
    }
}

#[test]
fn a_borrowed_slice_can_be_read_and_explicitly_copied_but_cannot_escape() {
    for body in [
        "saved:infer=x;",
        "return x;",
        "print(x);",
        "print([x]);",
        "owned(x);",
        "print(array_capacity(x));",
    ] {
        rejects(
            &format!(
                "fn owned(a:[i64])->void{{}} fn f(borrow x:[i64])->[i64]{{{body}return array_copy(x);}}"
            ),
            "use array_copy",
            "x",
        );
    }
    for write in [
        "x[0]=1;",
        "array_reserve(x,4);",
        "print(array_try_push(x,4));",
    ] {
        rejects(
            &format!("fn f(borrow x:[i64])->void{{{write}}}"),
            "borrowed array",
            "x",
        );
    }
    compile("fn f(borrow x:[[i64]])->[i64]{return x[0];}").unwrap();
    compile("fn f(borrow x:[i64])->[i64]{return array_copy_range(x,0,array_len(x));}").unwrap();
}

#[test]
fn append_copies_only_the_borrowed_items_and_owns_nested_arrays() {
    let source = r#"
        type Batch<T> = [T];
        fn with_last<T>(borrow items: Batch<T>, last: T) -> Batch<T> {
            return array_append(items, last);
        }
        fn pair(borrow rows: [[i64]]) -> [[i64]] {
            return with_last(borrow rows[1 .. 2], rows[0]);
        }
        mut rows: [[i64]] = array_copy([array_copy([7]), array_copy([8]), array_copy([9])]);
        mut saved: = pair(borrow rows[1 .. 3]);
        rows[2][0] = 0;
        saved[1][0] = 1;
        print(saved);
        print(rows);
        print(with_last(borrow rows[3 .. 3], array_copy([4, 5])));
    "#;
    let expected = "[[9], [1]]\n[[7], [8], [0]]\n[[4, 5]]\n";
    assert_eq!(cerune_lang::run_ir(source).unwrap(), expected);
    assert_eq!(cerune_lang::run_vm(source).unwrap(), expected);
    rejects(
        "fn f(borrow x:[i64])->[i64]{return array_append(x,true);}",
        "array_append expected i64",
        "true",
    );
}

#[test]
fn function_calls_check_markers_element_types_and_argument_order() {
    let prefix =
        "fn view(borrow x:[i64],flag:bool)->i64{return array_len(x);} mut a:[i64]=array_copy([1]);";
    for (arg, message, span) in [
        ("a,true", "explicit borrow", "a"),
        ("borrow a[true .. 1],true", "bounds must be i64", "true"),
        ("borrow a[0 .. false],true", "bounds must be i64", "false"),
        ("borrow a,array_try_push(a,1)", "borrowed array", "a"),
        (
            "borrow a[view(borrow a,array_try_push(a,1)) .. 1],true",
            "borrowed array",
            "a",
        ),
    ] {
        rejects(&format!("{prefix}print(view({arg}));"), message, span);
    }
    rejects(
        &format!("{prefix}b:[u8;1]=[1u8]; print(view(borrow b,true));"),
        "elements of type i64",
        "b",
    );
    rejects(
        &format!("{prefix}n:i64=1; print(view(borrow n,true));"),
        "requires an array",
        "n",
    );
    rejects(
        "fn f(x:[i64])->void{} a:[i64;1]=[1]; f(borrow a);",
        "requires a borrowed slice parameter",
        "borrow a",
    );
    compile("fn f(flag:bool,borrow x:[i64],borrow y:[i64])->void{} mut a:[i64]=array_copy([1]);f(array_try_push(a,2),borrow a,borrow a);array_reserve(a,3);").unwrap();
}

#[test]
fn borrow_remains_an_ordinary_name_outside_the_marker_position() {
    let src = "type borrow {n:i64} fn read(borrow:borrow)->i64{return borrow.n;} print(read(borrow{n:3}));";
    assert_eq!(cerune_lang::run_ir(src).unwrap(), "3\n");
    let src = "fn borrow(n:i64)->i64{return n;} print(borrow(4));";
    assert_eq!(cerune_lang::run_vm(src).unwrap(), "4\n");
}

#[test]
fn whole_dynamic_borrow_records_per_parameter_ownership() {
    let src = "fn read(borrow a:[i64],n:i64)->i64{return a[n];} a:[i64]=array_copy([10,20]);print(read(borrow a,1));";
    let program = compile_to_ir(src).unwrap();
    let f = &program.function_definitions[0];
    assert!(f.argument_ownership().borrows(0));
    assert_eq!(f.parameters.len(), 3);
    assert!(!f.argument_ownership().borrows(1)); // Two offsets describing the borrowed range.
    assert!(!f.argument_ownership().borrows(2)); // The source parameter n.
    let span = f.parameters[0].borrow.unwrap();
    assert_eq!(&src[span.start()..span.end()], "borrow");
    assert_eq!(cerune_lang::run_ir(src).unwrap(), "20\n");
    assert_eq!(cerune_lang::run_vm(src).unwrap(), "20\n");
}

#[test]
fn fixed_array_borrow_keeps_its_source_binding_and_range_in_hir() {
    let src =
        "fn read(borrow a:[i64])->i64{return array_len(a);} a:[i64;1]=[1]; print(read(borrow a));";
    let ir = compile_to_ir(src).unwrap();
    let text = cerune_lang::ir::text::emit(&ir);
    assert!(text.contains("array.borrow-fixed(%a@"), "{text}");
    assert_eq!(cerune_lang::run_ir(src).unwrap(), "1\n");
    assert_eq!(cerune_lang::run_vm(src).unwrap(), "1\n");
}

#[test]
fn imported_generic_slice_and_bound_diagnostics_keep_source_files() {
    use cerune_lang::{modules, semantic};
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("main.ceru");
    std::fs::write(
        dir.path().join("part.ceru"),
        "pub fn head<T>(borrow data:[T])->T{return data[0];} pub const END:i64=2;",
    )
    .unwrap();
    let valid = r#"import "part.ceru" as p; a:[i64;3]=[10,20,30]; print(p::head::<i64>(borrow a[1 .. p::END]));"#;
    std::fs::write(&entry, valid).unwrap();
    let compiled = modules::load(&entry).unwrap();
    semantic::check(&compiled.program).unwrap();
    let invalid = valid.replace("p::END]", "false]");
    std::fs::write(&entry, invalid).unwrap();
    let compiled = modules::load(&entry).unwrap();
    let error = semantic::check(&compiled.program).unwrap_err();
    let span = error.primary_span().unwrap();
    let (file, _) = compiled.source_position(span).unwrap();
    assert!(file.name().ends_with("main.ceru"));
    assert_eq!(&file.text()[span.start()..span.end()], "false");
}

#[test]
fn field_borrow_validates_the_field_and_keeps_the_owner_live() {
    let prefix = "type P { data:[i64], n:i64, fixed:[i64;1] }
        fn head(borrow v:[i64])->i64 { return v[0]; }
        mut p:P=P{data:array_copy([3]),n:1,fixed:[4]};";
    for (arg, message, excerpt) in [
        ("p.n", "requires an array", "p.n"),
        ("p.missing", "has no field", "missing"),
        ("p.data[0 .. true]", "bounds must be i64", "true"),
        ("p.fixed[false .. 1]", "bounds must be i64", "false"),
    ] {
        rejects(
            &format!("{prefix}print(head(borrow {arg}));"),
            message,
            excerpt,
        );
    }
    for field in ["data", "fixed"] {
        rejects(
            &format!("{prefix}for (v:infer in borrow p.{field}){{p=p;}}"),
            "cannot assign to `p` while it contains a borrowed array",
            "p",
        );
    }
    rejects(
        "type P { data:[i64] } fn f(borrow p:P)->void {for (n:i64 in borrow p.data){p=p;}}",
        "cannot assign to `p` while it contains a borrowed array",
        "p",
    );
    let source =
        format!("{prefix}print(head(borrow p.data[0 .. 1]));print(head(borrow p.fixed));p=p;");
    let formatted = format(&source, LetStyle::Preserve).unwrap();
    assert!(formatted.contains("borrow p.data[0 .. 1]"));
    assert!(formatted.contains("borrow p.fixed"));
    compile(&formatted).unwrap();
}

#[test]
fn indexed_borrow_keeps_the_owner_live_and_checks_the_selected_type() {
    let prefix = "type Row { values: [i64], fixed: [i64;1] }
        fn count(borrow values: [i64], b:bool) -> i64 { return array_len(values); }
        fn inspect(borrow row: Row, b:bool) -> void {}
        fn choose(b:bool) -> i64 { return 0; }
        row: = Row { values: array_copy([2, 3]), fixed: [4] };
        mut rows: = array_copy([row]);";
    for expr in [
        "inspect(borrow rows[choose(array_try_push(rows, row))], true);",
        "invoke(fn inspect, borrow rows[0], array_try_push(rows, row));",
        "print(count(borrow rows[0].values, array_try_push(rows, row)));",
        "print(count(borrow rows[0].values[0 .. choose(array_try_push(rows, row))], true));",
        "print(count(borrow rows[choose(array_try_push(rows, row))].values, true));",
        "for (v: infer in borrow rows[0].values) { rows[0] = row; }",
        "for (v: infer in borrow rows[choose(array_try_push(rows, row))].values) { print(v); }",
    ] {
        rejects(&format!("{prefix}{expr}"), "borrowed array", "rows");
    }
    for (source, message, at) in [
        ("rows[true].values", "index must be i64", "true"),
        ("rows[0].missing", "has no field", "missing"),
        ("rows[0].fixed", "fixed array field", "rows[0].fixed"),
        ("rows[0]", "borrow expects a range", "[0]"),
    ] {
        rejects(
            &format!("{prefix}print(count(borrow {source}, true));"),
            message,
            at,
        );
    }

    let src = format!("{prefix}print(count(borrow rows[0].values[1 .. 2], true));rows[0] = row;");
    let formatted = format(&src, LetStyle::Preserve).unwrap();
    assert!(formatted.contains("borrow rows[0].values[1 .. 2]"));
    assert_eq!(cerune_lang::run_vm(&formatted).unwrap(), "1\n");
}

#[test]
fn shadowed_borrow_and_match_bindings_end_at_their_innermost_scope() {
    let src = r#"
        enum Count { Found { n: i64 }, Missing }
        fn use_both(borrow a: [i64], borrow b: [i64], n: i64) -> i64 {
            return a[0] + b[0] + n;
        }
        mut values: [i64] = array_copy([2, 4]);
        n: bool = true;
        if n {
            values: [i64; 2] = [values[1], values[0]];
            item: Count = Count::Found { n: 5 };
            print(use_both(borrow values, borrow values[1..2], match item {
                Count::Found { n: n } => n,
                Count::Missing {} => 0
            }));
            print(n);
        }
        array_reserve(values, 3);
        print(array_try_push(values, 9));
        print(values[2]);
    "#;
    compile(src).unwrap();
    let expected = "11\ntrue\ntrue\n9\n";
    assert_eq!(cerune_lang::run_ir(src).unwrap(), expected);
    assert_eq!(cerune_lang::run_vm(src).unwrap(), expected);
}

#[test]
fn multiple_borrows_protect_earlier_arguments_even_inside_a_nested_call() {
    let src = "fn guard(borrow a:[i64], borrow b:[i64], ok:bool)->void{}
               fn nested(ok:bool)->bool{return ok;}
               mut a:[i64]=array_copy([1]);
               mut b:[i64]=array_copy([2]);
               guard(borrow a,borrow b,nested(array_try_push(a,3)));";
    rejects(src, "borrowed array", "a");
    let error = compile_to_ir(src).unwrap_err();
    let span = error.primary_span().unwrap();
    assert_eq!(span.start(), src.rfind("a,3").unwrap());
}
