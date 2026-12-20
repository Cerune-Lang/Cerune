use super::*;
use serde_json::json;

#[test]
fn conversions_keep_both_spellings_and_check_operand_and_result_types() {
    let (ir, vm) = images("print(u8(65));print(convert<u8>(66));");
    assert_eq!(ir["format_version"], 31);
    assert_eq!(vm["vm_format_version"], 26);
    let first = "/entry/top_level/0/op/print_number/value/op/convert_integer";
    let second = "/entry/top_level/1/op/print_number/value/op/convert_integer";
    assert!(ir.pointer(first).unwrap().get("explicit").is_none());
    assert_eq!(ir.pointer(second).unwrap()["explicit"], true);
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(IR_WIDE)),
            (&format!("{first}/from"), json!("u32")),
            (&format!("{first}/to"), json!("i8")),
            (&format!("{second}/explicit"), json!("true")),
            (&format!("{second}/value/op"), json!({"bool":true})),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(VM_WIDE)),
            (
                "/entry/instructions/1/op/convert_integer/from",
                json!("u32"),
            ),
            ("/entry/instructions/1/op/convert_integer/to", json!("i8")),
            ("/entry/instructions/4/op", json!("string_index")),
        ],
    );
    // Even matching stack types cannot turn a numeric conversion into a boolean one.
    let mut fake = vm.clone();
    fake["entry"]["instructions"][0]["op"] = json!({"bool":true});
    reject_edits(
        &fake,
        &[(
            "/entry/instructions/1/op/convert_integer/from",
            json!("bool"),
        )],
    );
    let (ir, vm) = images("type P{v:u32=u32(7)} print(1);");
    assert_eq!(ir["format_version"], IR_CONVERSIONS);
    assert_eq!(vm["vm_format_version"], VM_DEFAULTS);
}

#[test]
fn conversion_cannot_replace_the_byte_check_after_a_release() {
    let (ir, vm) = images(r#"print(concat("a","b")[0]); print(u8(65));"#);
    let path = "/entry/top_level/6/op/bind/value/op";
    let byte = &ir.pointer(path).unwrap()["checked_byte"];
    assert!(byte.get("op").is_some());
    reject_edits(
        &ir,
        &[(
            path,
            json!({"convert_integer":{"from":"i64","to":"u8","value":byte}}),
        )],
    );
    reject_edits(
        &vm,
        &[(
            "/entry/instructions/17/op",
            json!({"convert_integer":{"from":"i64","to":"u8"}}),
        )],
    );
}

#[test]
fn compact_instructions_keep_the_condition_origin_and_legacy_nulls() {
    let (ir, vm) = images("if true { print(1); }");
    let steps = vm["entry"]["instructions"].as_array().unwrap();
    assert!(steps.iter().all(|s| s.get("if_condition").is_some()));
    reject_edits(&ir, &[("/format_version", json!(IR_CONVERSIONS))]);
    reject_edits(&vm, &[("/vm_format_version", json!(VM_CONVERSIONS))]);
    let (_, vm) = images("if true { print(u8(1)); }");
    let steps = vm["entry"]["instructions"].as_array().unwrap();
    assert_eq!(
        steps
            .iter()
            .filter(|s| s.get("if_condition").is_some())
            .count(),
        1
    );
    assert_eq!(steps[1]["if_condition"], steps[0]["origin"][0]);
    reject_edits(&vm, &[("/entry/instructions/1/if_condition", json!(999))]);
}

#[test]
fn a_missing_if_origin_must_not_turn_a_print_into_a_loop() {
    for code in ["if true { print(1); }", "if true { print(u8(1)); }"] {
        let (_, mut vm) = images(code);
        vm["entry"]["instructions"][1]
            .as_object_mut()
            .unwrap()
            .remove("if_condition")
            .unwrap();
        let bytes = serde_json::to_vec(&vm).unwrap();
        assert_eq!(
            load_vm(bytes.as_slice()).err(),
            Some("missing while back edge")
        );
    }
    images("mut i:=0; while u32(i)<3u32 { i=i+1; }");
    images("fn f(b:bool)->u8{while b{return u8(1);}return 0u8;}print(f(false));");
}

#[test]
fn source_growth_requires_a_new_format() {
    let sample = |n| {
        let code = "print(1);";
        format!("{code}//{}", "x".repeat(n - code.len() - 2))
    };
    for size in [LEGACY_BYTES, LEGACY_BYTES + 1, MAX_SOURCE_BYTES] {
        let (ir, vm) = images(&sample(size));
        let (a, b) = if size == LEGACY_BYTES {
            (IR_WIDE, VM_WIDE)
        } else {
            (IR_CONVERSIONS, VM_CONVERSIONS)
        };
        assert_eq!(ir["format_version"], a);
        assert_eq!(vm["vm_format_version"], b);
        if size > LEGACY_BYTES {
            reject_edits(&ir, &[("/format_version", json!(IR_WIDE))]);
            reject_edits(&vm, &[("/vm_format_version", json!(VM_WIDE))]);
        }
        let too_long = json!(sample(MAX_SOURCE_BYTES + 1));
        reject_edits(&ir, &[("/source_text", too_long.clone())]);
        reject_edits(&vm, &[("/source_text", too_long)]);
    }
}
