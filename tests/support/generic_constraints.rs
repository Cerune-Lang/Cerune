use cerune_lang::{compile, compile_to_ir, run_vm};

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
