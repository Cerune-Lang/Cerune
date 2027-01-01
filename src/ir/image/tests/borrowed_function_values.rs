use super::*;
use serde_json::json;

const BORROWED: (u16, u16) = (IR_BORROWED_FUNCTION_VALUES, VM_BORROWED_FUNCTION_VALUES);
const DIRECT: (u16, u16) = (IR_DIRECT_DISPATCH, VM_DIRECT_DISPATCH);

fn replay(code: &str, expected: &str, versions: (u16, u16)) -> (Json, Json) {
    let (ir, vm) = save(code);
    let program = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(
        (program.format_version(), machine.format_version()),
        versions
    );
    assert_eq!(ir_executor::run(program.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), expected);
    for f in &program.program().function_definitions {
        assert_eq!(machine.generic_origin(&f.name), f.generic_origin.as_ref());
    }
    (
        serde_json::from_slice(&ir).unwrap(),
        serde_json::from_slice(&vm).unwrap(),
    )
}

#[test]
fn a_record_alias_and_a_specialization_share_the_borrowed_signature() {
    let code = r#"type Row { n:i64 }
        type Header = Row;
        fn add(borrow row:Header, extra:i64)->i64 { return row.n + extra; }
        fn keep<T: /* named */ Record>(borrow row:T, extra:i64)->i64 { return extra; }
        fn apply(f:fn(borrow Row,i64)->i64, borrow row:Row)->i64 {
            return invoke(f, borrow /* keep */ row, 2);
        }
        row: = Row{n:40};
        print(apply(fn add, borrow row));
        print(apply(fn keep::<Header>, borrow row));
        print(row.n);"#;
    let (ir, vm) = replay(code, "42\n2\n40\n", BORROWED);
    for image in [&ir, &vm] {
        assert_eq!(
            image["records"][1]["name"],
            "$fn_borrowed_b$3_Row_vi64_to_i64"
        );
        let parameter = &image["generic_origins"][0]["parameters"][0];
        assert_eq!(parameter["constraint"][0], "Record");
        assert_eq!(parameter["argument"], "Row");
        reject_edits(
            image,
            &[
                ("/records/1/name", json!("$fn_$3_Row_i64_to_i64")),
                ("/records/1/name", json!("$fn_borrowed_s$3_Row_vi64_to_i64")),
                ("/generic_origins/0/parameters/0/constraint", Json::Null),
                (
                    "/generic_origins/0/parameters/0/constraint/1/start",
                    json!(0),
                ),
                ("/source_text", json!(code.replace("Record>", "Number>"))),
                (
                    "/source_text",
                    json!(code.replace("borrow /* keep */", "       /* keep */")),
                ),
            ],
        );
    }
}

#[test]
fn two_slices_keep_independent_bounds_and_source_argument_numbers() {
    let code = r#"fn pair(borrow a:[i64], borrow b:[i64], n:i64)->i64 {
            return a[0] * 100 + b[0] * 10 + n;
        }
        xs: = [1,2,3,4];
        f:fn(borrow [i64],borrow [i64],i64)->i64 = fn pair;
        print(invoke(f, borrow xs[1..3], borrow xs[3..4], 5));"#;
    let (ir, vm) = replay(code, "245\n", DIRECT);
    let helper = &ir["functions"][1];
    assert_eq!(helper["signature"]["name"], "$invoke_0");
    let params = &helper["signature"]["parameters"];
    let slots = &vm["functions"][1]["body"]["slots"];
    assert_eq!(params.as_array().unwrap().len(), 6);
    assert_eq!(vm["functions"][1]["parameter_count"], 6);
    for (i, name) in [
        (0usize, "$arg_0"),
        (1, "$arg_1"),
        (3, "$arg_2"),
        (5, "$arg_3"),
    ] {
        assert_eq!(params[i]["binding"]["name"], name);
        assert_eq!(slots[i]["name"], name);
    }
    for i in [1usize, 3] {
        assert_eq!(params[i]["span"], params[i + 1]["span"]);
        assert!(params[i]["borrow"].is_object());
        assert_eq!(slots[i]["borrowed"], true);
        assert!(slots[i + 1].get("borrowed").is_none());
    }
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(IR_BORROWED_FUNCTION_VALUES)),
            ("/format_version", json!(IR_GENERIC_FUNCTION_VALUES)),
            ("/functions/1/signature/parameters/1/borrow", Json::Null),
            (
                "/functions/1/signature/parameters/2/binding/name",
                json!("$arg_4"),
            ),
            (
                "/functions/1/signature/parameters/3/borrow",
                params[1]["borrow"].clone(),
            ),
            (
                "/functions/1/signature/parameters/4/span",
                params[2]["span"].clone(),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(VM_BORROWED_FUNCTION_VALUES)),
            ("/vm_format_version", json!(VM_GENERIC_FUNCTION_VALUES)),
            ("/functions/1/body/slots/1/borrowed", json!(false)),
            ("/functions/1/body/slots/2/name", json!("$arg_4")),
            ("/functions/1/body/slots/3/name", json!("$arg_3")),
            ("/functions/1/body/slots/4/name", json!("$window_invalid")),
        ],
    );
    // Both windows have type [i64; 2]. Only the original slot order is valid.
    let steps = vm["functions"][1]["body"]["instructions"]
        .as_array()
        .unwrap();
    let window = steps.iter().position(|step| step[2]["load"] == 2).unwrap();
    reject_edits(
        &vm,
        &[
            (
                &format!("/functions/1/body/instructions/{window}/2/load"),
                json!(4),
            ),
            (
                &format!("/functions/1/body/instructions/{window}/0/2"),
                json!(0),
            ),
        ],
    );
}

#[test]
fn slice_callbacks_share_equal_fixed_lengths_and_distinguish_dynamic_rows() {
    let code = r#"const WIDTH:i64 = 1+1;
        fn total(borrow rows:[[i64;2]])->i64 { return rows[0][1]; }
        fn first(borrow rows:[[i64;WIDTH]])->i64 { return rows[0][0]; }
        fn last(borrow rows:[[i64]])->i64 { return rows[0][2]; }
        rows: = [[1,2],[3,4]];
        ragged: = array_copy([array_copy([5]),array_copy([6,7,8])]);
        read:fn(borrow [[i64;WIDTH]])->i64 = fn total;
        other:fn(borrow [[i64;2]])->i64 = fn first;
        tail:fn(borrow [[i64]])->i64 = fn last;
        print(invoke(read,borrow rows[1..2]));
        print(other.invoke(borrow rows[1..2]));
        print(invoke(tail,borrow ragged[1..2]));
        print(ragged[0][0]);"#;
    let (ir, vm) = replay(code, "4\n3\n8\n5\n", DIRECT);
    for (image, parameter) in [
        (&ir, "signature/parameters/0/binding/ty/dynamic"),
        (&vm, "body/slots/0/ty/dynamic"),
    ] {
        let tags = image["records"].as_array().unwrap();
        assert_eq!(tags.len(), 2);
        for variants in [json!(["first", "total"]), json!(["last"])] {
            assert!(tags.iter().any(|t| t["variants"] == variants));
        }
        for (i, expected, wrong) in [
            (0, json!([2]), json!([3])),
            (1, json!([2]), json!([null])),
            (2, json!([null]), json!([2])),
        ] {
            let path = format!("/functions/{i}/{parameter}/dimensions");
            assert_eq!(image.pointer(&path).unwrap(), &expected);
            reject_edits(image, &[(&path, wrong)]);
        }
    }
}

#[test]
fn unused_named_and_generic_values_still_require_their_borrow_modes() {
    let code = r#"type Row { n:i64 }
        fn first(borrow r:Row)->i64 { return r.n; }
        fn count<T>(borrow xs:[T])->i64 { return array_len(xs); }
        a: = fn first;
        b: = fn count::<Row>;
        print(0);"#;
    let (ir, vm) = replay(code, "0\n", BORROWED);
    for image in [&ir, &vm] {
        let tags = image["records"].as_array().unwrap();
        for (name, wrong) in [
            ("$fn_borrowed_b$3_Row_to_i64", "$fn_borrowed_s$3_Row_to_i64"),
            ("$fn_borrowed_s$3_Row_to_i64", "$fn_borrowed_si64_to_i64"),
        ] {
            let id = tags.iter().position(|tag| tag["name"] == name).unwrap();
            reject_edits(
                image,
                &[
                    (&format!("/records/{id}/name"), json!(wrong)),
                    (&format!("/records/{id}/name"), json!("$fn_$3_Row_to_i64")),
                    (&format!("/records/{id}/variants/0"), json!("missing")),
                ],
            );
        }
        reject_edits(
            image,
            &[(
                "/source_text",
                json!(code.replace("borrow xs", "       xs")),
            )],
        );
    }
}

#[test]
fn record_constraints_check_the_actual_type_even_on_a_direct_call() {
    let code = r#"type Row { n:i64 }
        type Other { n:i64 }
        enum Choice { A, B }
        fn constant<T:Record>(borrow item:T)->i64 { return 9; }
        row: = Row{n:42};
        print(constant::<Row>(borrow row));"#;
    let (ir, vm) = replay(code, "9\n", BORROWED);
    for image in [&ir, &vm] {
        for wrong in ["i64", "[Row]", "Choice", "Other"] {
            reject_edits(
                image,
                &[("/generic_origins/0/parameters/0/argument", json!(wrong))],
            );
        }
    }
    reject_edits(&ir, &[("/format_version", json!(73))]);
    reject_edits(&vm, &[("/vm_format_version", json!(66))]);
}

#[test]
fn every_written_record_constraint_requires_a_saved_marker() {
    // The second constraint keeps the new format selected if the first one
    // is removed. Neither parameter is borrowed.
    let code = r#"type Row { n:i64 }
        type Envelope<T:Record> { item:T }
        fn keep<T:Record>(item:T)->T { return item; }
        item: = Envelope::<Row>{item:keep::<Row>(Row{n:9})};
        print(item.item.n);"#;
    let (ir, vm) = replay(code, "9\n", BORROWED);
    for image in [&ir, &vm] {
        for i in [0usize, 1] {
            let path = format!("/generic_origins/{i}/parameters/0/constraint");
            assert_eq!(image.pointer(&path).unwrap()[0], "Record");
            reject_edits(image, &[(&path, Json::Null)]);
        }
    }
}

#[test]
fn module_local_records_and_aliases_keep_their_declarations() {
    let code = r#"import "std:math" as math;
        type Row { n:i64 }
        type Raw { n:i64 }
        type Header = Row;
        type Data = Header;
        fn read(borrow row:Data)->i64 { return row.n; }
        fn keep<T:Record>(borrow row:T)->i64 { return 8; }
        fn count<T>(borrow rows:[T])->i64 { return array_len(rows); }
        row: = Row{n:9};
        saved: = fn count::<Row>;
        print(invoke(fn read,borrow row));
        print(invoke(fn keep::<Header>,borrow row));"#;
    let (ir, vm) = replay(code, "9\n8\n", BORROWED);
    for image in [&ir, &vm] {
        for text in [
            code.replace("Header = Row;", "Header = Raw;"),
            code.replace("row:Data", "row:Raw "),
            code.replace("count::<Row>", "count::<Raw>"),
            code.replace("keep::<Header>", "keep::<Raw   >"),
        ] {
            assert_eq!(code.len(), text.len());
            reject_edits(image, &[("/source_text", json!(text))]);
        }
    }
}

#[test]
fn a_specialized_record_return_owns_its_copy_after_invocation() {
    replay(
        r#"type Bag<T> { xs:[T] }
        type Stock = Bag<i64>;
        fn copy<T:Record>(borrow item:T)->T { return item; }
        original: = Bag::<i64>{xs:array_copy([1,2])};
        f: = fn copy::<Stock>;
        mut copied: [i64] = f.invoke(borrow original).xs;
        copied[0] = 9;
        print(copied[0]);
        print(original.xs[0]);"#,
        "9\n1\n",
        DIRECT,
    );
}

#[test]
fn a_closure_keeps_its_capture_and_forwards_the_original_record_and_slice() {
    replay(
        r#"type Bag { xs:[i64] }
        fn visit(f:fn(borrow Bag,borrow [i64])->void, borrow bag:Bag)->void {
            invoke(f,borrow bag,borrow bag.xs[1..3]);
        }
        bag: = Bag{xs:array_copy([1,2,3])};
        prefix: = concat("a","b");
        f: = fn [prefix:string](borrow b:Bag, borrow tail:[i64])->void {
            print(prefix);
            print(b.xs[0]+tail[0]);
        };
        visit(f,borrow bag);
        visit(f,borrow bag);
        print(bag.xs[2]);"#,
        "ab\n3\nab\n3\n3\n",
        BORROWED,
    );
}

#[test]
fn direct_invokes_and_record_borrows_select_their_formats() {
    for (code, expected, other) in [
        (
            "fn f(x:i64)->i64{return x;} print(invoke(fn f,9));",
            DIRECT,
            (IR_FUNCTION_DISPATCH, VM_FUNCTION_DISPATCH),
        ),
        (
            "type R{n:i64} fn f(borrow x:R)->i64{return x.n;} x: = R{n:1}; print(f(borrow x));",
            (IR_BORROWED_RECORDS, VM_BORROWED_RECORDS),
            DIRECT,
        ),
        (
            "fn f<T>(x:T)->T{return x;} print(invoke(fn f::<i64>,1));",
            DIRECT,
            (IR_GENERIC_FUNCTION_VALUES, VM_GENERIC_FUNCTION_VALUES),
        ),
    ] {
        let (ir, vm) = images(code);
        assert_eq!(ir["format_version"], expected.0);
        assert_eq!(vm["vm_format_version"], expected.1);
        for (ir_version, vm_version) in [BORROWED, other] {
            reject_edits(&ir, &[("/format_version", json!(ir_version))]);
            reject_edits(&vm, &[("/vm_format_version", json!(vm_version))]);
        }
    }
}
