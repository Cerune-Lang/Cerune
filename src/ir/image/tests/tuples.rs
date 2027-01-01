use super::*;
use serde_json::json;

#[test]
fn tuple_images_preserve_destructuring_order_and_display() {
    let (ir, vm) = save(
        "type Named { _0:i64, _1:i64 }
         fn pair(n:i64)->(i64,i64) { print(n); return (n,n+1); }
         (a,b): = pair(3);
         print(if a < b { (a,b) } else { (b,a) });
         print((true,(b,)));
         print(Named{_1:b,_0:a});",
    );
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    assert_eq!(ir.format_version(), IR_TUPLES);
    assert_eq!(vm.format_version(), VM_TUPLES);
    let expected = "3\n(3, 4)\n(true, (4,))\n{_0: 3, _1: 4}\n";
    assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
}

#[test]
fn generic_arguments_reuse_one_tuple_type_and_keep_element_origins() {
    let code = "fn echo<T>(v:T)->T { return v; }
                print(echo::<(i64,bool)>((3,true))); print((4,false));";
    let (ir, vm) = images(code);
    assert_eq!(ir["records"], vm["records"]);
    for image in [&ir, &vm] {
        let records = image["records"].as_array().unwrap();
        assert_eq!(records.len(), 1);
        for (field, expected) in records[0]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .zip(["i64", "bool"])
        {
            let span = &field["span"];
            let start = span["start"].as_u64().unwrap() as usize;
            let end = span["end"].as_u64().unwrap() as usize;
            assert_eq!(&code[start..end], expected);
        }
        let arg = "/generic_origins/0/parameters/0/argument";
        assert_eq!(image.pointer(arg).unwrap(), "$tuple_0");
        let mut extra = records[0].clone();
        extra["name"] = json!("$tuple_1");
        reject_edits(
            image,
            &[
                (arg, json!("$tuple_1")),
                ("/records", json!([records[0], extra])),
            ],
        );
    }
}

#[test]
fn tuple_aliases_keep_element_spans_next_to_a_record_borrow() {
    let code = "type Row { n:i64 }
        type Flag = (bool, i64);
        type Pair<T> = (T, T);
        type Marker = (Flag, Pair<i64>);
        fn show(borrow row:Row, marker:Marker)->void {
            print(row.n);
            print(marker);
        }
        row: = Row{n:42};
        show(borrow row, ((true, 3), (4, 5)));";
    let (ir, vm) = save(code);
    let ir_json: Json = serde_json::from_slice(&ir).unwrap();
    let vm_json: Json = serde_json::from_slice(&vm).unwrap();
    assert_eq!(ir_json["records"], vm_json["records"]);

    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let text = |span| ir.sources().slice(span).unwrap();
    for (declaration, elements) in [
        ("(bool, i64)", ["bool", "i64"]),
        ("(T, T)", ["T", "T"]),
        ("(Flag, Pair<i64>)", ["Flag", "Pair<i64>"]),
    ] {
        let tuple = ir
            .program()
            .type_definitions
            .iter()
            .find(|d| text(d.span) == declaration)
            .unwrap();
        let fields: Vec<_> = tuple.fields.iter().map(|f| text(f.span)).collect();
        assert_eq!(fields, elements);
        assert!(tuple.fields[0].span.end() < tuple.fields[1].span.start());
    }
    let expected = "42\n((true, 3), (4, 5))\n";
    assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
}

#[test]
fn tuple_element_failure_preserves_origin_and_prior_output() {
    let (ir, vm) = save(
        "fn mark(n:i64)->i64 { print(n); return n; }
         print((mark(1), 2 / 0, mark(3)));",
    );
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let error = ir_executor::run(ir.program()).unwrap_err();
    let other = crate::run_bytecode(vm.program()).unwrap_err();
    let failure = error.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "division-by-zero");
    assert_eq!(ir.sources().slice(failure.span), Some("2 / 0"));
    assert_eq!(other.runtime_failure(), Some(failure));
    assert_eq!(error.output(), "1\n");
    assert_eq!(other.vm_error().output(), error.output());
}

#[test]
fn tuple_readers_check_declarations_order_and_unpack_bindings() {
    let (ir, vm) = images("(x,y): = (1,2); print(x);");
    for image in [&ir, &vm] {
        assert_eq!(image["records"][0]["name"], "$tuple_0");
        reject_edits(
            image,
            &[
                ("/records/0/name", json!("$tuple_1")),
                ("/records/0/fields", json!([])),
                ("/records/0/span/start", json!(1)),
                ("/records/0/fields/0/name", json!("_2")),
                ("/records/0/fields/0/span/start", json!(0)),
            ],
        );
    }
    let bind = "/entry/top_level/0/4/bind";
    assert_eq!(ir.pointer(bind).unwrap()[1], "$unpack_0");
    let fields = format!("{bind}/5/4/construct/fields");
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(IR_VALUE_SELECTION)),
            (&format!("{bind}/4"), json!(true)),
            (&format!("{bind}/1"), json!("$unpack_bad")),
            (&format!("{fields}/0/field"), json!(1)),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(VM_VALUE_SELECTION)),
            ("/entry/slots/0/mutable", json!(true)),
            ("/entry/slots/0/name", json!("$unpack_bad")),
            ("/entry/instructions/2/2/construct/fields", json!([1, 0])),
        ],
    );
}
