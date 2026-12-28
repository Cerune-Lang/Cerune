use super::*;
use serde_json::json;

fn replay(code: &str, expected: &str) -> (Json, Json) {
    let (ir, vm) = save(code);
    let source = load_ir(ir.as_slice()).unwrap();
    let bytecode = load_vm(vm.as_slice()).unwrap();
    assert_eq!(source.format_version(), IR_DATA_CONSTANTS);
    assert_eq!(bytecode.format_version(), VM_DATA_CONSTANTS);
    assert_eq!(source.program().constant_definitions, bytecode.constants());
    assert_eq!(ir_executor::run(source.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(bytecode.program()).unwrap(), expected);
    let ir: Json = serde_json::from_slice(&ir).unwrap();
    let vm: Json = serde_json::from_slice(&vm).unwrap();
    assert_eq!(ir["constants"], vm["constants"]);
    (ir, vm)
}

#[test]
fn imported_float_constants_replay_with_the_existing_format() {
    replay(
        include_str!("../../../../examples/standard_constants.ceru"),
        "30\nhalf turn\n480\n",
    );
}

#[test]
fn calibration_records_retain_defaults_updates_and_independent_copies() {
    replay(
        include_str!("../../../../examples/constants.ceru"),
        "128\n18446744073709551615\n9\nfalse\n15\n1.5\n2\n10\n10\n99\n定数\0\r\n\n",
    );
}

#[test]
fn unused_frozen_values_determine_the_format_even_with_bundled_imports() {
    let (ir, vm) = replay(
        r#"import "std:option" as opt; const UNUSED:bool=true; print(1);"#,
        "1\n",
    );
    assert_eq!(ir["constants"][0]["frozen"][4], json!({"bool":true}));
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                ("/constants/0/expression/4/bool", json!(false)),
                ("/constants/0/frozen/4/bool", json!(false)),
                ("/constants/0/frozen/4", json!({"string":"true"})),
                ("/constants/0/frozen", Json::Null),
                (
                    "/constants/0/frozen/0",
                    image["constants"][0]["expression"][0].clone(),
                ),
            ],
        );
    }
    reject_edits(&ir, &[("/format_version", json!(IR_CONSTANT_MATCHES))]);
    reject_edits(&vm, &[("/vm_format_version", json!(VM_CONSTANT_MATCHES))]);
    let instruction_id = vm["entry"]["instructions"][0][0][0].as_u64().unwrap();
    reject_edits(&vm, &[("/constants/0/frozen/0", json!(instruction_id))]);
}

#[test]
fn computed_booleans_and_integer_rows_keep_their_own_encodings() {
    let (ir, vm) = replay(
        "const SAME:bool=N==7; const N:i64=7; const ROW:[i64;2]=[N,8]; print(SAME);print(ROW);",
        "true\n[7, 8]\n",
    );
    let items = &ir["constants"];
    assert_eq!(items[0]["frozen"][4], json!({"bool":true}));
    assert!(items[1].get("value").is_some());
    assert!(items[2].get("array_value").is_some());
    let mut both = items[0].clone();
    both["value"] = items[1]["value"].clone();
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                ("/constants/0", both.clone()),
                (
                    "/constants/0/expression/4/binary/operands/1/4/i64",
                    json!(8),
                ),
                ("/constants/0/frozen/4/bool", json!(false)),
                ("/constants/0/array_length_uses", json!([items[0]["span"]])),
            ],
        );
    }
}

#[test]
fn skipped_operands_keep_dependencies_and_types_without_running_division() {
    let (ir, vm) = replay(
        "const A:bool=false && B; const B:bool=false;
         const C:bool=true || (1/0==0); print(A); print(C);",
        "false\ntrue\n",
    );
    // A and B are both false. Redirecting the unused read to A would hide a cycle.
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                (
                    "/constants/0/expression/4/and_then/1/4/data_constant/constant",
                    json!(0),
                ),
                ("/constants/0/expression/4/and_then/1/4", json!({"i64":0})),
                ("/constants/2/expression/4/or_else/0/4/bool", json!(false)),
            ],
        );
    }
}

#[test]
fn string_rows_keep_bytes_and_copies_after_assignment() {
    let (ir, vm) = replay(
        r#"const NAMES:[string;2]=["星\0\r\n","é"];
           const SAME:bool="é"=="é";
           mut copy:[string;2]=NAMES; copy[0]="sun";
           print(copy[0]); print(NAMES[0]); print(NAMES[1]); print(SAME);"#,
        "sun\n星\0\r\n\né\nfalse\n",
    );
    let row = "/constants/0/frozen/4/array/values";
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                (&format!("{row}/0/4/string"), json!("星\n")),
                (&format!("{row}/1/4/string"), json!("é")),
                (
                    &format!("{row}/0/0"),
                    image.pointer(&format!("{row}/1/0")).unwrap().clone(),
                ),
                (row, json!([])),
            ],
        );
    }
}

#[test]
fn enum_copies_preserve_the_tag_and_inactive_payload() {
    let (ir, vm) = replay(
        "enum Choice { Item { n:i64 }, Empty }
         const NONE:Choice=Choice::Empty {}; copy:Choice=NONE; print(copy);",
        "Empty{}\n",
    );
    let fields = "/constants/0/frozen/4/construct/fields";
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                (&format!("{fields}/0/value/4/i64"), json!(0)),
                (&format!("{fields}/1/value/4/i64"), json!(3)),
                (&format!("{fields}/1/field"), json!(0)),
                (&format!("{fields}/1/generated"), json!(false)),
            ],
        );
    }
}

#[test]
fn integer_result_keeps_its_encoding_when_the_expression_reads_text() {
    // Neither the final value nor the VM instructions contain the string operand.
    let (ir, vm) = replay(r#"const N:i64=1+byte_len("星\0"); print(N);"#, "5\n");
    assert_eq!(ir["constants"][0]["value"][4]["value"], 5);
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[(
                "/constants/0/expression/4/add_i64/1/4/byte_length/4/string",
                json!("星"),
            )],
        );
    }
    reject_edits(&ir, &[("/format_version", json!(IR_CONSTANT_MATCHES))]);
    reject_edits(&vm, &[("/vm_format_version", json!(VM_CONSTANT_MATCHES))]);
}

#[test]
fn record_fields_keep_declaration_order_when_written_in_reverse() {
    let (ir, vm) = replay(
        r#"type Label { visible:bool, text:string }
           const TITLE:string="夕空";
           const CAPTION:Label=Label { text:TITLE, visible:true };
           copy:Label=CAPTION; print(copy.visible); print(copy.text);"#,
        "true\n夕空\n",
    );
    let fields = "/constants/1/frozen/4/construct/fields";
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                (&format!("{fields}/0/value/4/bool"), json!(false)),
                (&format!("{fields}/1/value/4/string"), json!("朝空")),
                (&format!("{fields}/0/field"), json!(1)),
            ],
        );
    }
}

#[test]
fn constant_condition_retains_the_reference_node_instead_of_its_payload() {
    let (_, vm) = replay(
        "const B:bool=true; fn check() -> void { if B { print(B); } } check(); if B { print(!B); }",
        "true\nfalse\n",
    );
    let body = &vm["entry"];
    let pc = body["constant_uses"][0][0].as_u64().unwrap() as usize;
    let reference = &body["constant_uses"][0][2];
    let payload = &body["instructions"][pc][0][0];
    assert_ne!(reference, payload);
    assert_eq!(*reference, body["instructions"][pc + 1][1]);
    reject_edits(
        &vm,
        &[
            ("/entry/constant_uses/0/2", payload.clone()),
            (
                &format!("/entry/instructions/{}/1", pc + 1),
                payload.clone(),
            ),
        ],
    );
}

#[test]
fn checked_computed_floats_preserve_sign_and_nonfinite_results() {
    let (ir, vm) = replay(
        "const Z:f64=-0.0; const N:f64=0.0/0.0; const NEG:[f32;2]=[-2.0,1.0/0.0];
         print(1.0/Z < 0.0); print(N!=N); print(NEG[0]<0.0); print(NEG[1]>1.0);",
        "true\ntrue\ntrue\ntrue\n",
    );
    for image in [&ir, &vm] {
        reject_edits(image, &[("/constants/0/frozen/4/f64", json!("0.0"))]);
    }
    let path = "/entry/instructions/1/2/f64_bits";
    assert_eq!(vm.pointer(path), Some(&json!((-0.0f64).to_bits())));
    reject_edits(
        &vm,
        &[(path, json!(0)), ("/entry/constant_uses", json!([]))],
    );
}

#[test]
fn every_field_in_a_record_use_must_come_from_the_same_constant() {
    let (ir, vm) = replay(
        r#"type Pair { ok:bool, value:string }
           const CARD:Pair=Pair {ok:true,value:"label"}; if true { print(CARD.value); }"#,
        "label\n",
    );
    let base = "/entry/top_level/0/4/if/then_body/0/4/print_string/4/field/base/4/data_constant";
    let ids = format!("{base}/node_ids");
    reject_edits(
        &ir,
        &[
            (&ids, json!([1])),
            (&ids, json!([1, 1, 2])),
            (&format!("{base}/constant"), json!(999)),
            (&format!("{ids}/2"), json!(usize::MAX)),
        ],
    );
    let site = &vm["entry"]["constant_uses"][0];
    assert_eq!(site[0], 4);
    reject_edits(
        &vm,
        &[
            ("/entry/constant_uses", json!([site, site])),
            ("/entry/constant_uses/0/0", json!(3)),
            ("/entry/constant_uses/0/1", json!(100)),
            (
                "/entry/constant_uses/0/2",
                vm["constants"][0]["frozen"][0].clone(),
            ),
            ("/entry/instructions/1/2/jump_if_false", json!(3)),
            ("/entry/instructions/2/2/bool", json!(false)),
            ("/entry/instructions/3/2/string", json!("noise")),
            ("/entry/instructions/3/0/2", json!(1)),
            (
                "/entry/instructions/4/2/construct/fields/1/generated",
                json!(0),
            ),
        ],
    );
}

#[test]
fn copies_charge_expanded_utf8_before_cloning() {
    let map = SourceMap::with_anonymous("sample.ceru", "const S:string=\"星\"; print(S);");
    let source = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
    let program = crate::compile_source_to_ir(source).unwrap();
    let constants = &program.constant_definitions;
    let mut decoder = Decoder::new(IR_DATA_CONSTANTS, &map, source, constants, HashSet::new());
    decoder.remaining_constant_bytes = 6;
    for id in [1, 2] {
        decoder
            .data_constant(0, vec![id], constants[0].span)
            .unwrap();
    }
    assert_eq!(decoder.remaining_constant_bytes, 0);
    assert_eq!(
        decoder
            .data_constant(0, vec![3], constants[0].span)
            .unwrap_err(),
        "too much expanded constant data"
    );
}

#[test]
fn permission_flags_and_short_circuiting_share_the_evaluator() {
    replay(
        "const VIEW:u64=1024; const SEND:u64=2048; const REQUIRED:u64=VIEW | SEND;
         const DISTINCT:bool=(VIEW & SEND)==0u64;
         const COMPLETE:bool=(3072u64 & REQUIRED)==REQUIRED;
         const READER:bool=(VIEW & REQUIRED)==REQUIRED;
         const SKIP:bool=READER && array_len([1/0])==1;
         print([DISTINCT,COMPLETE,READER,SKIP]);",
        "[true, true, false, false]\n",
    );
}
