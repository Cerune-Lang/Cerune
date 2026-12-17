use super::*;
use serde_json::json;

fn replay(code: &str, expected: &str) -> (Json, Json) {
    let (ir, vm) = images(code);
    assert_eq!(ir["format_version"], 26);
    assert_eq!(vm["vm_format_version"], 21);
    assert_eq!(ir["constants"], vm["constants"]);
    let source = load_ir(serde_json::to_vec(&ir).unwrap().as_slice()).unwrap();
    let bytecode = load_vm(serde_json::to_vec(&vm).unwrap().as_slice()).unwrap();
    assert_eq!(source.program().constant_definitions, bytecode.constants());
    assert_eq!(ir_executor::run(source.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(bytecode.program()).unwrap(), expected);
    (ir, vm)
}

#[test]
fn full_generic_example_replays_without_source_compilation() {
    let (ir, vm) = replay(
        include_str!("../../../../examples/generic_functions.ceru"),
        "型と長さ\n6\n9223372036854775809\n4\n日本語\n変更\n\0\r\n\n保存\ntrue\n8\n選択\n",
    );
    assert_eq!(ir["constants"][0]["name"], "PAIR");
    assert_eq!(ir["generic_origins"], vm["generic_origins"]);
    for image in [&ir, &vm] {
        reject_edits(image, &[("/generic_origins", json!([]))]);
    }
    assert!(
        !ir["constants"][0]["array_length_uses"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    reject_edits(&ir, &[("/format_version", json!(25))]);
    reject_edits(&vm, &[("/vm_format_version", json!(20))]);
}

#[test]
fn literal_constants_keep_their_definitions_and_copy_sites() {
    let (ir, vm) = replay(
        "const N:u8=2; xs:[i64;N]=[7,8]; print(xs[1]); print(N);",
        "8\n2\n",
    );
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                ("/constants/0/name", json!("")),
                ("/constants/0/span/file", json!(100)),
                ("/constants/0/initializer/end", json!(999)),
                ("/constants/0/value/op/value", json!(3)),
                ("/constants/0/value/op/ty", json!("i8")),
                (
                    "/constants/0/value/id",
                    image["constants"][0]["initializer"]["id"].clone(),
                ),
                ("/constants/0/array_length_uses/0/file", json!(100)),
                ("/constants/0/array_length_uses/0/end", json!(999)),
            ],
        );
    }
    let copy = "/entry/top_level/2/op/print_number/value/op/constant";
    reject_edits(
        &ir,
        &[
            (&format!("{copy}/constant"), json!(1)),
            (
                &format!("{copy}/value_id"),
                ir["constants"][0]["value"]["id"].clone(),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[(
            "/constants/0/value/id",
            vm["entry"]["instructions"][0]["origin"][0].clone(),
        )],
    );
    replay(
        "const TOP:u64=18446744073709551615;print(TOP);",
        "18446744073709551615\n",
    );
}

#[test]
fn record_rows_copy_and_reject_invalid_layouts() {
    let (ir, vm) = replay(
        "type P { x:i64 } type Row { cells: [P;2] }
        mut points:[P;2]=[P{x:3},P{x:9}];
        saved: = Row{cells:points};
        points[0] = P{x:7};
        print(saved.cells[0].x); print(points[0].x);",
        "3\n7\n",
    );
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                ("/records/1/fields/0/ty/element/record", json!(999)),
                ("/records/1/fields/0/ty/element/record", json!(1)),
                ("/records/1/fields/0/ty", json!({"dynamic":{"record":0}})),
            ],
        );
    }
}

#[test]
fn record_fields_count_towards_the_array_limit_even_in_unused_functions() {
    // 32 rows of 64 points with two fields occupy the full 4,096 items.
    let (ir, vm) = replay(
        "type P{x:i64,y:i64} fn unused(rows:[[P;64];32])->i64{return 1;} print(1);",
        "1\n",
    );
    for (image, ty) in [
        (&ir, "/functions/0/signature/parameters/0/binding/ty"),
        (&vm, "/functions/0/body/slots/0/ty"),
    ] {
        reject_edits(
            image,
            &[
                (&format!("{ty}/length"), json!(33)),
                (&format!("{ty}/element/leaf/record"), json!(usize::MAX)),
                (&format!("{ty}/element/dimensions"), json!([null])),
            ],
        );
    }
    reject_edits(&ir, &[("/format_version", json!(24))]);
    reject_edits(&vm, &[("/vm_format_version", json!(19))]);

    let (ir, vm) = replay(
        "type P{x:[i64;64]} type Many{items:[P;63],more:i64} print(1);",
        "1\n",
    );
    for image in [&ir, &vm] {
        reject_edits(image, &[("/records/1/fields/0/ty/length", json!(64))]);
    }
}

#[test]
fn unused_default_needs_a_record_array_only_in_ir() {
    let (ir, vm) = images("type P{x:i64} type Q{a:P=[P{x:1}][0]} print(1);");
    assert_eq!(ir["format_version"], 26);
    assert_eq!(vm["vm_format_version"], 18);
    reject_edits(&ir, &[("/format_version", json!(23))]);
    reject_edits(&vm, &[("/vm_format_version", json!(21))]);
}

#[test]
fn allocation_requires_a_supported_element_width() {
    let (ir, vm) = images("type P{x:i64} a:[i64]=array_copy([1,2]);print(array_len(a));");
    reject_edits(
        &ir,
        &[(
            "/functions/0/body/5/op/bind/value/op/allocate/element",
            json!({"record":0}),
        )],
    );
    reject_edits(
        &vm,
        &[(
            "/functions/0/body/instructions/17/op/allocate",
            json!({"record":0}),
        )],
    );
}
