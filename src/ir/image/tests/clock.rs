use super::*;
use serde_json::json;
use std::collections::BTreeSet;

#[test]
fn clock_inventory_includes_unused_imports_and_repeated_calls_once() {
    for source in [
        r#"import "std:time" as t; print(1);"#,
        r#"import "std:time" as t; print(t::monotonic_ns()); print(t::monotonic_ns());"#,
        r#"import "std:time" as t; print(concat("a","b")); print(t::monotonic_ns());"#,
    ] {
        let (ir, vm) = save(source);
        let ir = load_ir(&ir[..]).unwrap();
        let vm = load_vm(&vm[..]).unwrap();
        assert_eq!(ir.format_version(), IR_CLOCK);
        assert_eq!(vm.format_version(), VM_CLOCK);
        let expected = BTreeSet::from(["time.monotonic_ns", "stdout.print"]);
        assert_eq!(ir.operations(), expected);
        assert_eq!(vm.operations(), expected);
    }
}

#[test]
fn a_user_function_with_the_same_name_keeps_the_previous_format() {
    let (ir, vm) = save(
        "const FLAG:bool=true; fn monotonic_ns()->u64 { return 7u64; } print(monotonic_ns());",
    );
    let program = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(program.format_version(), IR_DATA_CONSTANTS);
    assert_eq!(machine.format_version(), VM_DATA_CONSTANTS);
    let expected = BTreeSet::from(["stdout.print"]);
    assert_eq!(program.operations(), expected);
    assert_eq!(machine.operations(), expected);
    let ir: Json = serde_json::from_slice(&ir).unwrap();
    let vm: Json = serde_json::from_slice(&vm).unwrap();
    reject_edits(&ir, &[("/format_version", json!(IR_CLOCK))]);
    reject_edits(&vm, &[("/vm_format_version", json!(VM_CLOCK))]);
}

#[test]
fn a_clock_read_requires_the_bundled_call_span_and_a_u64_result() {
    // Leave the function unused so a caller cannot catch a malformed return type.
    let (ir, vm) = save(r#"import "std:time" as t; print(1u64);"#);
    let ir: Json = serde_json::from_slice(&ir).unwrap();
    let vm: Json = serde_json::from_slice(&vm).unwrap();
    let node = "/functions/0/body/0/4/return";
    let step = "/functions/0/body/instructions/0";
    let read = ir.pointer(node).unwrap().as_array().unwrap();
    let instruction = vm.pointer(step).unwrap();
    assert_eq!(read[4], "monotonic_ns");
    assert_eq!(instruction[2], read[4]);
    assert_eq!(instruction[0].as_array().unwrap(), &read[..4]);
    let start = read[2].as_u64().unwrap() as usize;
    let end = read[3].as_u64().unwrap() as usize;
    for image in [&ir, &vm] {
        let module = &image["imports"][0];
        assert_eq!(module["name"], "std:time");
        assert_eq!(module["id"], read[1]);
        assert_eq!(
            &module["text"].as_str().unwrap()[start..end],
            "__cerune_monotonic_ns()"
        );

        // A user file with identical text and offsets cannot supply this operation.
        let mut user_file = module.clone();
        user_file["name"] = json!("clock.ceru");
        user_file
            .as_object_mut()
            .unwrap()
            .remove("standard_version");
        reject_edits(
            image,
            &[
                ("/imports/0", user_file),
                ("/imports/0/standard_version", json!(999)),
                ("/imports/0/text", json!("")),
            ],
        );
    }
    // A replacement at the print site also has type u64 but belongs to user code.
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(IR_DATA_CONSTANTS)),
            ("/functions/0/signature/result", json!("i64")),
            ("/functions/0/span/start", json!(start + 1)),
            (&format!("{node}/2"), json!(start + 1)),
            (&format!("{node}/3"), json!(end - 1)),
            ("/entry/top_level/0/4/print_number/value/4", read[4].clone()),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(VM_DATA_CONSTANTS)),
            ("/functions/0/result", json!("i64")),
            ("/functions/0/declaration/start", json!(start + 1)),
            (&format!("{step}/0"), Json::Null),
            (&format!("{step}/0/2"), json!(start + 1)),
            (&format!("{step}/0/3"), json!(end - 1)),
            ("/entry/instructions/0/2", instruction[2].clone()),
        ],
    );
}

#[test]
fn a_clock_read_cannot_hide_in_a_skipped_constant_operand() {
    // The answer stays true regardless of the right operand. Check it on load.
    let (ir, vm) =
        save(r#"import "std:time" as t; const SKIP:bool=true || 0u64==1u64; print(SKIP);"#);
    for bytes in [ir, vm] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        reject_edits(
            &image,
            &[(
                "/constants/0/expression/4/or_else/1/4/binary/operands/0/4",
                json!("monotonic_ns"),
            )],
        );
    }
}
