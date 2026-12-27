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
fn fixed_integer_constants_keep_each_element_and_its_use_sites() {
    let (ir, vm) = replay_versions(
        "const N:i64=array_len(B); const B:[i64;3]=[X,3+1,-2]; const X:i64=2;
         mut a:[i64;3]=B; a[0]=7; print(N); print(B); print(a);",
        "3\n[2, 4, -2]\n[7, 4, -2]\n",
        IR_WIDE_ARRAYS,
        VM_WIDE_ARRAYS,
    );
    for image in [&ir, &vm] {
        let row = "/constants/1/array_value";
        let item = format!("{row}/4/0");
        let src = "/constants/1/expression/4/array/values";
        let copy = "/constants/0/expression/4/length/4/array_constant";
        let mut both = image["constants"][1].clone();
        both["value"] = image["constants"][2]["value"].clone();
        let mut short = image.pointer(&format!("{row}/4")).unwrap().clone();
        short.as_array_mut().unwrap().pop();
        reject_edits(
            image,
            &[
                ("/constants/1", both),
                (row, Json::Null),
                (&format!("{row}/4"), short),
                (&format!("{item}/4/value"), json!(8)),
                (&format!("{item}/4/ty"), json!("i32")),
                (
                    &format!("{item}/0"),
                    image.pointer(&format!("{row}/0")).unwrap().clone(),
                ),
                (
                    &format!("{item}/2"),
                    image.pointer(&format!("{src}/0/2")).unwrap().clone(),
                ),
                (
                    &format!("{src}/2/2"),
                    image.pointer(&format!("{src}/0/2")).unwrap().clone(),
                ),
                (&format!("{copy}/element_ids"), json!([])),
                (
                    &format!("{copy}/element_ids/0"),
                    image
                        .pointer(&format!("{copy}/element_ids/1"))
                        .unwrap()
                        .clone(),
                ),
                (&format!("{copy}/element_ids/0"), json!(131072)),
                (&format!("{copy}/constant"), json!(2)),
                (
                    "/constants/0/expression/4/length/4",
                    json!({"constant":{"constant":1,"value_id":99}}),
                ),
            ],
        );
    }
    reject_edits(&ir, &[("/format_version", json!(IR_WIDE_BUNDLE))]);
    reject_edits(&vm, &[("/vm_format_version", json!(VM_WIDE_BUNDLE))]);
}

#[test]
fn equal_integers_cannot_hide_a_cycle_through_array_length() {
    let (ir, vm) = replay_versions(
        "const N:i64=array_len(A); const A:[i64;1]=[X]; const X:i64=1; print(N);",
        "1\n",
        IR_WIDE_ARRAYS,
        VM_WIDE_ARRAYS,
    );
    // Replace X with N. Both are 1, so recomputation alone would accept the cycle.
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[(
                "/constants/1/expression/4/array/values/0/4/constant/constant",
                json!(0),
            )],
        );
    }
    let instruction_id = vm["entry"]["instructions"][0][0][0].as_u64().unwrap();
    reject_edits(
        &vm,
        &[("/constants/1/array_value/4/0/0", json!(instruction_id))],
    );
}

#[test]
fn copied_elements_need_a_nonempty_use_site() {
    let (ir, _) = images("const A:[i64;1]=[3];print(A[0]);");
    let copy = "/entry/top_level/0/4/print_i64/4/index/0";
    reject_edits(
        &ir,
        &[(
            &format!("{copy}/3"),
            ir.pointer(&format!("{copy}/2")).unwrap().clone(),
        )],
    );
}

#[test]
fn a_copy_of_a_full_width_constant_can_change_without_mutating_the_original() {
    let code = format!(
        "const ZERO:[i64;128]=[{}0];mut a:[i64;128]=ZERO;a[127]=9;print(a[127]);print(ZERO[127]);",
        "0,".repeat(127)
    );
    replay_versions(&code, "9\n0\n", IR_WIDE_ARRAYS, VM_WIDE_ARRAYS);
}

#[test]
fn unused_array_constants_still_select_a_compatible_reader() {
    let (ir, vm) =
        save(r#"import "std:option" as opt; const A:[u64;1]=[18446744073709551615u64]; print(1);"#);
    let ir: Json = serde_json::from_slice(&ir).unwrap();
    let vm: Json = serde_json::from_slice(&vm).unwrap();
    assert_eq!(ir["format_version"], IR_WIDE_ARRAYS);
    assert_eq!(vm["vm_format_version"], VM_WIDE_ARRAYS);
    assert_eq!(ir["constants"], vm["constants"]);
    reject_edits(&ir, &[("/format_version", json!(IR_STANDARD_SOURCES))]);
    reject_edits(&vm, &[("/vm_format_version", json!(VM_STANDARD_SOURCES))]);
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

#[test]
fn enum_matches_keep_the_constructor_guard_and_length_origin() {
    let (ir, vm) = replay_versions(
        include_str!("../../../../examples/match_values.ceru"),
        "空\n空欄\n未登録\n[3, 4]\n[0, 18446744073709551615]\n",
        IR_CONSTANT_MATCHES,
        VM_CONSTANT_MATCHES,
    );
    for image in [&ir, &vm] {
        let constant = &image["constants"][0];
        assert_eq!(constant["name"], "COUNT");
        assert_eq!(constant["array_length_uses"].as_array().unwrap().len(), 1);
        let call = &constant["expression"][4]["call"];
        let helper = &image["functions"][call["id"].as_u64().unwrap() as usize];
        let span = helper.get("span").unwrap_or(&helper["declaration"]);
        assert_eq!(span["start"], constant["expression"][2]);
        assert_eq!(span["end"], constant["expression"][3]);
    }
    replay_versions(
        "enum T{A{x:i64},B} const X:i64=match(T::A{x:7}){T::B{}=>1,T::A{x:n}=>n,};
        const Y:i64=X+1; print(Y);",
        "8\n",
        IR_CONSTANT_MATCHES,
        VM_CONSTANT_MATCHES,
    );
    replay_versions(
        "enum N{A,B} const X:i64=match(N::B{}){N::A{}=>1,N::B{}=>2,}; print(X);",
        "2\n",
        IR_CONSTANT_MATCHES,
        VM_CONSTANT_MATCHES,
    );
}

#[test]
fn constant_match_checks_even_skipped_arms_without_running_helpers() {
    let code = "enum T{A{x:i64},B} const X:i64=match(T::A{x:2}){
        T::A{x:n} if n>0=>n,T::A{x:_}=>1,T::B{}=>0,}; print(X);";
    for (input, expected) in [("T::A{x:0}", "1\n"), ("T::B{}", "0\n")] {
        replay_versions(
            &code.replace("T::A{x:2}", input),
            expected,
            IR_CONSTANT_MATCHES,
            VM_CONSTANT_MATCHES,
        );
    }
    // A field read in a skipped guard cannot bind the tag itself, even
    // when the variant is named "tag" and the frozen result is unchanged.
    let skipped = code.replace("T::A{x:2}", "T::B{}").replace('A', "tag");
    let (ir, vm) = replay_versions(&skipped, "0\n", IR_CONSTANT_MATCHES, VM_CONSTANT_MATCHES);
    reject_edits(
        &ir,
        &[("/functions/0/body/0/4/bind/5/4/field/field", json!(0))],
    );
    reject_edits(
        &vm,
        &[("/functions/0/body/instructions/1/2/field/field", json!(0))],
    );

    let two_fields = "enum T{A{x:i64,y:i64},B} const X:i64=match(T::A{x:2,y:3}){
        T::A{x:n,y:_} if n>0=>n,T::A{x:_,y:_}=>1,T::B{}=>0,}; print(X);";
    let (ir, vm) = replay_versions(two_fields, "2\n", IR_CONSTANT_MATCHES, VM_CONSTANT_MATCHES);
    // Comparing y and returning x would preserve the output but change
    // which field the same name denotes inside a single arm.
    reject_edits(
        &ir,
        &[("/functions/0/body/0/4/bind/5/4/field/field", json!(2))],
    );
    reject_edits(
        &vm,
        &[("/functions/0/body/instructions/1/2/field/field", json!(2))],
    );
    replay_versions(
        &two_fields.replace("=>n,", "=>9,"),
        "9\n",
        IR_CONSTANT_MATCHES,
        VM_CONSTANT_MATCHES,
    );

    let (ir, vm) = replay_versions(code, "2\n", IR_CONSTANT_MATCHES, VM_CONSTANT_MATCHES);
    let call = "/constants/0/expression/4/call";
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                ("/constants/0/value/4/value", json!(1)),
                (&format!("{call}/name"), json!("main")),
                (&format!("{call}/id"), json!(200)),
                (&format!("{call}/result"), json!("u64")),
                (
                    &format!("{call}/arguments"),
                    json!([image["constants"][0]["expression"]]),
                ),
            ],
        );
        // Both the ID and name can refer to a different, real binding.
        let mut redirected = image.clone();
        redirected.pointer_mut(call).unwrap()["name"] = json!("$match_bind1");
        reject_edits(&redirected, &[(&format!("{call}/id"), json!(1))]);
    }
    let ctor = "/functions/4/body/0/4/bind/5/4/construct/fields";
    let guard = "/functions/0/body/1/4/return/4/binary";
    let fallback = "/functions/2/body/0/4/if/condition/4/binary";
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(IR_NUMERIC_CONVERSIONS)),
            (&format!("{ctor}/1/value/4/i64"), json!(9)),
            (&format!("{guard}/operands/1/4/i64"), json!(2)),
            (&format!("{fallback}/operands/1/4/i64"), json!(9)),
            ("/functions/0/span/start", json!(0)),
            // The input lies inside the initializer but outside its guard.
            (&format!("{guard}/operands/1/2"), json!(42)),
            ("/functions/0/body/0/2", json!(42)),
            ("/functions/0/body/1/2", json!(42)),
            ("/functions/3/body/0/2", json!(42)),
            ("/functions/0/body/0/4/bind/5/4/field/field", json!(0)),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(VM_NUMERIC_CONVERSIONS)),
            ("/functions/4/body/instructions/1/2/i64", json!(9)),
            ("/functions/0/body/instructions/4/2/i64", json!(2)),
            ("/functions/2/body/instructions/2/2/i64", json!(9)),
            ("/functions/0/declaration/start", json!(0)),
            ("/functions/0/body/instructions/4/0/2", json!(42)),
            ("/functions/0/body/instructions/2/0/2", json!(42)),
            ("/functions/0/body/instructions/6/0/2", json!(42)),
            ("/functions/3/body/instructions/9/0/2", json!(42)),
            ("/functions/0/body/instructions/1/2/field/field", json!(0)),
        ],
    );
}
