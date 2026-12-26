use super::*;
use serde_json::json;

fn replay(code: &str, expected: &str) -> (Json, Json) {
    replay_versions(code, expected, 26, 21)
}

fn replay_versions(code: &str, expected: &str, ir_version: u16, vm_version: u16) -> (Json, Json) {
    let (ir, vm) = images(code);
    assert_eq!(ir["format_version"], ir_version);
    assert_eq!(vm["vm_format_version"], vm_version);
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
fn computed_integers_keep_forward_references_and_array_length_sites() {
    let (ir, vm) = replay_versions(
        "const N:u64=BASE+1u64; const BASE:u64=1; xs:[i64;N]=[7,8]; print(xs[1]); print(N);",
        "8\n2\n",
        27,
        22,
    );
    assert_eq!(
        ir["constants"][0]["array_length_uses"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    reject_edits(&ir, &[("/format_version", json!(26))]);
    reject_edits(&vm, &[("/vm_format_version", json!(21))]);
    for image in [&ir, &vm] {
        let pair = "/constants/0/expression/op/add/operands";
        reject_edits(
            image,
            &[
                ("/constants/0/value/op/value", json!(1)),
                ("/constants/1/value/op/value", json!(2)),
                (&format!("{pair}/0/op/constant/constant"), json!(99)),
                (
                    &format!("{pair}/0/op/constant/value_id"),
                    image["constants"][0]["value"]["id"].clone(),
                ),
                (&format!("{pair}/0/file"), json!(100)),
                (&format!("{pair}/0/start"), json!(0)),
                (
                    &format!("{pair}/1/start"),
                    image.pointer(&format!("{pair}/0/start")).unwrap().clone(),
                ),
                (&format!("{pair}/1/op/integer/ty"), json!("i64")),
                (&format!("{pair}/1/op/integer/value"), json!(u64::MAX)),
                (&format!("{pair}/1/op/integer/value"), json!(3)),
            ],
        );
    }
    let (ir, vm) = images("const N:u8=1;print(N);");
    reject_edits(&ir, &[("/format_version", json!(27))]);
    reject_edits(&vm, &[("/vm_format_version", json!(22))]);
}

#[test]
fn matching_frozen_values_cannot_hide_a_cycle_or_invalid_arithmetic() {
    let (ir, vm) = replay_versions(
        "const A:i64=B; const B:i64=C; const C:i64=5; const D:i64=A/1; print(D);",
        "5\n",
        27,
        22,
    );
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                ("/constants/1/expression/op/constant/constant", json!(0)),
                ("/constants/0/expression/op/constant/constant", json!(0)),
                (
                    "/constants/3/expression/op/binary/operands/1/op/i64",
                    json!(0),
                ),
            ],
        );
    }
}

#[test]
fn each_initializer_has_one_encoding_and_only_integer_operations() {
    let (ir, vm) = images("const N:i64=1+1;print(N);");
    for image in [&ir, &vm] {
        let mut missing = image["constants"][0].clone();
        missing.as_object_mut().unwrap().remove("expression");
        let mut both = image["constants"][0].clone();
        both["initializer"] = both["value"].clone();
        let mut null = image["constants"][0].clone();
        null["initializer"] = Json::Null;
        let mut length = image["constants"][0]["expression"]["op"]["add_i64"][0].clone();
        length["op"] = json!({"string":"ab"});
        reject_edits(
            image,
            &[
                ("/constants/0", missing),
                ("/constants/0", both),
                ("/constants/0", null),
                ("/constants/0/expression/op", json!({"byte_length": length})),
                ("/constants/0/expression/op", json!({"i64": 2})),
            ],
        );
    }
}

#[test]
fn integer_constant_conversions_recheck_operands_range_and_frozen_value() {
    let (ir, vm) = replay_versions(
        "const B:u8=u8(255i64); const C:u64=convert<u64>(B); print(C);",
        "255\n",
        31,
        26,
    );
    reject_edits(&ir, &[("/format_version", json!(27))]);
    reject_edits(&vm, &[("/vm_format_version", json!(22))]);
    replay_versions("const N:i64=1+i64(2u8); print(N);", "3\n", 31, 26);
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                (
                    "/constants/0/expression/op/convert_integer/value/op/i64",
                    json!(511),
                ),
                (
                    "/constants/0/expression/op/convert_integer/value/op/i64",
                    json!(254),
                ),
                (
                    "/constants/0/expression/op/convert_integer/value/start",
                    json!(0),
                ),
                (
                    "/constants/0/expression/op/convert_integer/from",
                    json!("u8"),
                ),
                ("/constants/1/expression/op/convert_integer/to", json!("i8")),
            ],
        );
    }
}

#[test]
fn integer_initializers_share_checked_bitwise_and_wrapping_arithmetic() {
    replay_versions("const N:i64=-1; print(N);", "-1\n", 27, 22);
    replay_versions(
        "const MIN:i8=-127i8-1i8; const LAST:u8=wrapping_sub(0u8,1u8);
         const TOP:u64=18446744073709551615u64-1u64;
         const MASK:u8=(~1u8 & LAST) >> 1u8;
         print(MIN); print(LAST); print(TOP); print(MASK);",
        "-128\n255\n18446744073709551614\n127\n",
        27,
        22,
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
fn dynamic_rows_replay_with_copy_update_display_and_inference() {
    for (code, expected) in [
        (
            include_str!("../../../../experiments/images/readings.ceru"),
            "14\ntrue\n[{hour: 8, degrees: 15}, {hour: 12, degrees: 19}]\n[{hour: 8, degrees: 14}]\n",
        ),
        (
            "type P{x:i64,y:i64}
          mut rows:[[P]]=array_copy([array_copy([P{x:3,y:4}])]);
          saved:=rows; rows[0][0]=P{x:5,y:6};
          print(saved[0][0].x); print(rows[0][0].x);",
            "3\n5\n",
        ),
        (
            "type P{x:i64,y:i64} const N:i64=1+2;
          fn first<T>(a:[T])->T{return a[0];}
          rows:[P]=array_copy([P{x:N,y:4}]); print(first(rows).x);",
            "3\n",
        ),
        (
            "enum E{A{x:i64},B} rows:[E]=array_copy([E::A{x:5}]);
          print(rows);print(match rows[0]{E::A{x:n}=>n,E::B{}=>0});",
            "[A{x: 5}]\n5\n",
        ),
    ] {
        let (ir, vm) = replay_versions(code, expected, 28, 23);
        reject_edits(&ir, &[("/format_version", json!(27))]);
        reject_edits(&vm, &[("/vm_format_version", json!(22))]);
    }
}

#[test]
fn fixed_record_rows_only_upgrade_when_printed_as_a_whole() {
    let prefix = "type P{x:i64,y:i64} a:[P;1]=[P{x:3,y:4}];";
    let (ir, vm) = replay(&format!("{prefix}print(a[0]);"), "{x: 3, y: 4}\n");
    reject_edits(&ir, &[("/format_version", json!(28))]);
    reject_edits(&vm, &[("/vm_format_version", json!(23))]);
    let (ir, vm) = replay_versions(&format!("{prefix}print(a);"), "[{x: 3, y: 4}]\n", 28, 23);
    reject_edits(&ir, &[("/format_version", json!(26))]);
    reject_edits(&vm, &[("/vm_format_version", json!(21))]);
}

#[test]
fn reserve_uses_the_declared_record_and_its_full_width() {
    let (ir, vm) = replay_versions(
        "type P{x:i64,y:i64} type Q{x:i64,y:i64}
         mut rows:[P]=array_copy([P{x:3,y:4}]);
         print(rows[0].x);array_reserve(rows,2);
         print(array_try_push(rows,P{x:6,y:7}));print(rows[1].y);",
        "3\ntrue\n7\n",
        28,
        23,
    );
    let reserve = "/entry/instructions/17/op/reserve";
    assert_eq!(vm.pointer(reserve), Some(&json!(16)));
    reject_edits(
        &vm,
        &[
            (reserve, json!(8)),
            (reserve, json!(0)),
            (reserve, json!(u64::MAX)),
        ],
    );
    for (image, allocation) in [
        (
            &ir,
            "/functions/0/body/6/op/bind/value/op/allocate/element/record",
        ),
        (&vm, "/functions/0/body/instructions/20/op/allocate/record"),
    ] {
        reject_edits(
            image,
            &[(allocation, json!(1)), (allocation, json!(usize::MAX))],
        );
        reject_edits(image, &[("/records/0/fields/0/ty", json!("string"))]);
    }
}

#[test]
fn fixed_fields_count_again_after_each_dynamic_dimension() {
    // The 64 outer references do not multiply the size of each allocated row.
    replay_versions(
        "type P{x:i64,y:i64} fn unused(rows:[[[P;64]];64])->i64{return 1;} print(1);",
        "1\n",
        28,
        23,
    );
    let (ir, vm) = replay_versions(
        "type P{x:i64,y:i64} fn unused(rows:[[[P;64];32]])->i64{return 1;} print(1);",
        "1\n",
        28,
        23,
    );
    for (image, ty) in [
        (
            &ir,
            "/functions/0/signature/parameters/0/binding/ty/dynamic",
        ),
        (&vm, "/functions/0/body/slots/0/ty/dynamic"),
    ] {
        reject_edits(
            image,
            &[
                // Keep all uses of P consistent. Only the expanded count
                // changes, from 32 * 64 * 2 fields to 32 * 64 * 3.
                (
                    "/records/0/fields/0/ty",
                    json!({"element": "i64", "length": 2}),
                ),
                (&format!("{ty}/dimensions/0"), json!(33)),
                (&format!("{ty}/leaf/record"), json!(usize::MAX)),
            ],
        );
    }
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
