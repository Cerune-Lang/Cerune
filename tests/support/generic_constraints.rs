use cerune_lang::{compile, compile_to_ir, run_vm};

#[test]
fn record_constraints_follow_the_named_declaration_across_aliases_and_applications() {
    let src = r#"
        type Record { id: i64 }
        type Row<T> { id: i64, payload: T }
        type Entry<T> = Row<T>;
        type Index<T: Record> { item: T }
        enum Lookup<T: Record> { Found { item: T }, Missing }
        fn key<T: Record>(borrow row: T) -> i64 { return row.id; }
        one: = Record { id: 5 };
        pair: = Index::<Entry<string>> { item: Row::<string> { id: 8, payload: "abc" } };
        absent: = Lookup::<Record>::Missing {};
        print(key(borrow one));
        print(key::<Entry<string>>(borrow pair.item));
        print(invoke(fn key::<Record>, borrow one));
    "#;
    assert_eq!(run_vm(src).unwrap(), "5\n8\n5\n");
    let text = cerune_lang::ir::text::emit(&compile_to_ir(src).unwrap());
    assert_eq!(text.matches("instantiate key::<").count(), 2, "{text}");
    assert!(
        text.contains("constraint T: Record = Record [source="),
        "{text}"
    );
}

#[test]
fn record_constraints_reject_non_records_at_the_argument() {
    for (usage, at) in [
        ("print(id(1u8));", "1u8"),
        ("print(id::<bool>(false));", "bool"),
        ("print(id::<(i64, i64)>((1, 2)));", "(i64, i64)"),
        ("print(id::<Tag>(Tag::Red {}));", "Tag"),
        ("print(id::<[u8; 1]>([1]));", "[u8; 1]"),
        ("print(id::<[u8]>(array_copy([1u8])));", "[u8]"),
        ("print(id::<fn(i64) -> i64>(fn read));", "fn(i64) -> i64"),
        ("type Invalid = Index<Tag>;", "Tag"),
        ("v: = Lookup::<string>::Missing {};", "string"),
    ] {
        let src = format!(
            r#"
            type Index<T: Record> {{ item: T }}
            enum Lookup<T: Record> {{ Found {{ item: T }}, Missing }}
            enum Tag {{ Red }}
            fn read(x: i64) -> i64 {{ return x; }}
            fn id<T: Record>(x: T) -> i64 {{ return 0; }}
            {usage}"#
        );
        for err in [compile(&src).unwrap_err(), compile_to_ir(&src).unwrap_err()] {
            let span = err.primary_span().unwrap();
            assert_eq!(&src[span.start()..span.end()], at, "{usage}: {err:?}");
            assert!(
                err.message().contains("T requires Record"),
                "{usage}: {err:?}"
            );
        }
    }
}

#[test]
fn type_errors_show_the_callers_function_type_including_any_loans() {
    let source = r#"
        type Record { id: i64 }
        type Box<T> { value: T }
        enum Tag<T> { Present { value: T } }
        fn own(row: Record) -> i64 { return row.id; }
        fn read(borrow row: Record) -> i64 { return row.id; }
        fn id<T: Record>(x: T) -> i64 { return 0; }
    "#;
    for (use_site, expected) in [
        (
            "mut f: = fn own; f = fn read;",
            "expected fn(Record) -> i64, found fn(borrow Record) -> i64",
        ),
        (
            "x: = fn own; y: fn(Record) -> i64 = fn read;",
            "found fn(borrow Record) -> i64",
        ),
        (
            "x: = Box::<fn(Record)->i64>{value:fn own}; y: Box<fn(Record)->i64> = Box::<fn(borrow Record)->i64>{value:fn read};",
            "found Box<fn(borrow Record) -> i64>",
        ),
        (
            "print(id(fn read));",
            "T requires Record, found fn(borrow Record) -> i64",
        ),
        (
            "print(id::<Tag<i64>>(Tag::<i64>::Present {value: 1}));",
            "T requires Record, found Tag<i64>",
        ),
        (
            "print(id((1, true)));",
            "T requires Record, found (i64, bool)",
        ),
    ] {
        let err = compile_to_ir(&format!("{source}{use_site}")).unwrap_err();
        assert!(err.message().contains(expected), "{use_site}: {err:?}");
    }
}

#[test]
fn record_allows_a_loan_and_checks_each_field_read_for_the_selected_type() {
    let src = "type Flag { set: bool } fn key<T: Record>(borrow x: T) -> i64 { return x.id; }
        flag: = Flag { set: true }; print(key(borrow flag));";
    let err = compile_to_ir(src).unwrap_err();
    let at = err.primary_span().unwrap();
    assert_eq!(&src[at.start()..at.end()], "id", "{err:?}");
}

#[test]
fn numeric_constraints_reject_wrong_types_at_the_use() {
    for (source, needle, reason) in [
        (
            "fn f<T: Integer>(x:T)->T{return x;} print(f(1.0f32));",
            "1.0f32",
            "T requires Integer, found f32",
        ),
        (
            "fn f<T: Float>(x:T)->T{return x;} print(f::<u16>(1));",
            "u16",
            "T requires Float, found u16",
        ),
        (
            "fn f<T: Number>(x:T)->T{return x;} print(f(true));",
            "true",
            "T requires Number, found bool",
        ),
        (
            "fn f<T: Number>(x:T)->T{return x;} print(f([1u8, 2]));",
            "[1u8, 2]",
            "T requires Number, found [u8; 2]",
        ),
        (
            "type Sample<T: Float> { x:T } v:Sample<i32> = Sample::<i32>{x:1};",
            "i32",
            "T requires Float, found i32",
        ),
        (
            "enum Sample<T: Integer>{ Miss, Hit{x:T} } v:=Sample::<string>::Miss{};",
            "string",
            "T requires Integer, found string",
        ),
        (
            "fn ok<T: Integer>(x:T)->bool{return true;} print(false && ok(1.25f64));",
            "1.25f64",
            "T requires Integer, found f64",
        ),
    ] {
        for err in [
            compile(source).unwrap_err(),
            compile_to_ir(source).unwrap_err(),
        ] {
            let span = err.primary_span().unwrap();
            assert_eq!(&source[span.start()..span.end()], needle, "{err:?}");
            assert!(err.message().contains(reason), "{err:?}");
            let start = source.find(": ").unwrap() + 2;
            let end = source.find('>').unwrap();
            assert!(
                err.message().contains(&format!("bytes={start}..{end}")),
                "{err:?}"
            );
        }
    }
}

#[test]
fn the_parser_checks_constraints_on_unused_declarations_and_preserves_other_names() {
    for kind in [
        "type Data<T: Integerish> { x: T }",
        "fn f<T: Integerish>()->i64{return 0;}",
        "enum Data<T: Integerish> { A, B }",
    ] {
        let err = compile_to_ir(kind).unwrap_err();
        assert!(err.message().contains("unknown type constraint"), "{err:?}");
        let at = err.primary_span().unwrap();
        assert_eq!(&kind[at.start()..at.end()], "Integerish");
    }
    assert_eq!(
        run_vm("type Float { x:u8 } a:Float=Float{x:1}; print(a.x);").unwrap(),
        "1\n"
    );
}

#[test]
fn every_integer_and_float_accepts_its_family_and_number() {
    for (family, types) in [
        (
            "Integer",
            &["i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64"][..],
        ),
        ("Float", &["f32", "f64"][..]),
    ] {
        for ty in types {
            let value = if family == "Float" { "1.25" } else { "1" };
            let src = format!(
                "fn num<U:Number>(v:U)->U{{return v;}}
                fn show<T:{family},const N:i64>(x:[T;N])->T{{return num(x[0]);}}
                print(show([{value}{ty}]));
                print(show::<{ty},1>([{value}]));"
            );
            assert_eq!(run_vm(&src).unwrap(), format!("{value}\n{value}\n"));
            let text = cerune_lang::ir::text::emit(&compile_to_ir(&src).unwrap());
            assert_eq!(text.matches("instantiate show::<").count(), 1);
            assert!(text.contains(&format!("constraint T: {family} = {ty} [source=")));
            assert!(text.contains(&format!("constraint U: Number = {ty} [source=")));
        }
    }
}

#[test]
fn constrained_products_and_enums_keep_the_declaration_through_formatting() {
    let src = r#"
    type Sample<T:Float>{x:T}
    enum Reading<T:Number>{Missing,Value{x:T}}
    a:=Sample::<f64>{x:1.25};
    r:=Reading::<f64>::Value{x:a.x};
    match r{
      Reading::<f64>::Value{x:v}=>{print(v);},
      Reading::<f64>::Missing{}=>{print("missing");},
    }
    "#;
    let fmt = |s| cerune_lang::format::format(s, cerune_lang::format::LetStyle::Preserve).unwrap();
    let formatted = fmt(src);
    assert!(formatted.contains("Sample<T: Float>"), "{formatted}");
    assert_eq!(fmt(&formatted), formatted);
    assert_eq!(run_vm(&formatted).unwrap(), "1.25\n");
    let text = cerune_lang::ir::text::emit(&compile_to_ir(&formatted).unwrap());
    assert!(text.contains("constraint T: Float = f64"));
    assert!(text.contains("constraint T: Number = f64"));
}
