use super::*;
use serde_json::json;

#[test]
fn protected_fixed_index_checks_the_operand_bounds_and_stop_in_both_formats() {
    let source = r#"import "std:runtime" as rt;
        a: [i64; 2] = [10, 20];
        i: i64 = 2;
        print(rt::attempt::<i64>(a[i]));"#;
    let (ir_bytes, vm_bytes) = save(source);
    let ir: Json = serde_json::from_slice(&ir_bytes).unwrap();
    let vm: Json = serde_json::from_slice(&vm_bytes).unwrap();
    let check = "/functions/1/body/2/4/if";
    let bounds = format!("{check}/condition/4/or_else");
    let failure =
        format!("{check}/then_body/0/4/return/4/construct/fields/2/value/4/construct/fields");
    let read = "/functions/1/body/3/4/return/4/construct/fields/1/value";
    let access = ir.pointer(read).unwrap();
    let steps = "/functions/1/body/instructions";
    let instructions = vm.pointer(steps).unwrap();
    let node = &access[0];
    assert_eq!(instructions[27][0][0], *node);
    let start = source.find("a[i]").unwrap();
    let end = start + "a[i]".len();
    let expected = format!(
        "Err{{error: {{code: \"array-index-out-of-bounds\", node_id: {node}, source_id: 1, byte_start: {start}, byte_end: {end}}}}}\n"
    );
    assert_eq!(
        ir_executor::run(load_ir(&ir_bytes[..]).unwrap().program()).unwrap(),
        expected
    );
    assert_eq!(
        crate::run_bytecode(load_vm(&vm_bytes[..]).unwrap().program()).unwrap(),
        expected
    );

    // The capture and the checked temporary have the same type. Only the
    // temporary must supply both comparisons and the actual subscript.
    let captured = &ir["functions"][1]["signature"]["parameters"][1]["binding"]["id"];
    reject_edits(
        &ir,
        &[
            (&format!("{bounds}/0/4/less_i64/1/4/i64"), json!(1)),
            (&format!("{bounds}/1/4/binary/operands/1/4/i64"), json!(3)),
            (&format!("{bounds}/1/4/binary/operator"), json!("greater")),
            (&format!("{bounds}/0/4/less_i64/0/4/read"), captured.clone()),
            (&format!("{read}/4/index/1/4/read"), captured.clone()),
            (
                &format!("{failure}/0/value/4/string"),
                json!("array-range-out-of-bounds"),
            ),
            (
                &format!("{failure}/1/value/4/integer/value"),
                access[4]["index"][0][0].clone(),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/5/2/i64"), json!(1)),
            (&format!("{steps}/8/2/bool"), json!(false)),
            (&format!("{steps}/11/2/i64"), json!(3)),
            (&format!("{steps}/12/2/binary/operator"), json!("greater")),
            (&format!("{steps}/10/2/load"), json!(1)),
            (&format!("{steps}/26/2/load"), json!(1)),
            (
                &format!("{steps}/16/2/string"),
                json!("array-range-out-of-bounds"),
            ),
            (
                &format!("{steps}/17/2/integer/value"),
                instructions[25][0][0].clone(),
            ),
        ],
    );
}

#[test]
fn protected_index_uses_the_borrowed_length_and_only_generated_stops_own_literal_codes() {
    let source = r#"import "std:runtime" as rt;
        a: [i64] = array_copy([10, 20]);
        i: i64 = 2;
        print(rt::attempt::<i64>(a[i]));
        manual: rt::Stop = rt::Stop {
            code: "manual", node_id: 3u64, source_id: 1u64, byte_start: 0u64, byte_end: 1u64
        };
        print(manual.code);"#;
    let (ir, vm) = save(source);
    let ir: Json = serde_json::from_slice(&ir).unwrap();
    let vm: Json = serde_json::from_slice(&vm).unwrap();
    let body = "/functions/1/body";
    let upper = format!("{body}/2/4/if/condition/4/or_else/1/4/binary/operands/1/4");
    let array = &ir.pointer(&upper).unwrap()["length"];
    let captured = &ir["functions"][1]["signature"]["parameters"][0]["binding"]["id"];
    let steps = format!("{body}/instructions");
    assert_eq!(
        vm.pointer(&steps).unwrap()[12][2],
        json!({"dynamic_length":"i64"})
    );

    // The user-created Stop has the same type as the captured failure. Its
    // explicit code field still needs its own retain before the transfer.
    let manual = ir["entry"]["top_level"][5][4]["bind"][5][4]["call"]["id"]
        .as_u64()
        .unwrap();
    let constructor = format!("/functions/{manual}/body");
    let mut unretained = ir.pointer(&constructor).unwrap().clone();
    assert!(
        unretained.as_array_mut().unwrap().remove(1)[4]
            .get("retain")
            .is_some()
    );
    let mut unretained_vm = vm.pointer(&constructor).unwrap()["instructions"].clone();
    assert_eq!(unretained_vm[3][2], "retain");
    unretained_vm.as_array_mut().unwrap().drain(2..4);
    reject_edits(
        &ir,
        &[
            (&format!("{body}/0/4/bind/3"), json!(false)),
            (&format!("{upper}/length/4/read"), captured.clone()),
            (&upper, json!({"capacity":array})),
            (
                &format!("{body}/3/4/return/4/construct/fields/1/value/4/index/0/4/read"),
                captured.clone(),
            ),
            (&constructor, unretained),
        ],
    );
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/1/2"), json!({"store":2})),
            (&format!("{steps}/11/2/load"), json!(0)),
            (&format!("{steps}/12/2"), json!({"capacity":"i64"})),
            (&format!("{steps}/26/2/load"), json!(0)),
            (&format!("{constructor}/instructions"), unretained_vm),
        ],
    );
}

#[test]
fn changing_conversion_bounds_changes_which_values_are_accepted() {
    let (ir, vm) = save(include_str!("../../../../examples/runtime_conversion.ceru"));
    let ir: Json = serde_json::from_slice(&ir).unwrap();
    let vm: Json = serde_json::from_slice(&vm).unwrap();
    let lower = "/functions/2/body/1/4/if/condition/4/less_i64/1/4/i64";
    let upper = "/functions/2/body/2/4/if/condition/4/binary/operands/1/4/i64";
    assert_eq!(ir.pointer(lower).unwrap(), 0);
    assert_eq!(ir.pointer(upper).unwrap(), 255);
    reject_edits(&ir, &[(lower, json!(1)), (upper, json!(254))]);
    reject_edits(
        &vm,
        &[
            ("/functions/2/body/instructions/3/2/i64", json!(1)),
            ("/functions/2/body/instructions/17/2/i64", json!(254)),
        ],
    );
}

fn ir(source: &str) -> Json {
    let (bytes, _) = save(source);
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn division_checks_guard_the_same_operands_at_the_same_site() {
    let data = ir(include_str!("../../../../examples/runtime_capture.ceru"));
    let body = &data["functions"][0]["body"];
    let check = "/functions/0/body/2/4/if";
    let pred = format!("{check}/condition/4/and_then/1/4/binary");
    let fields =
        format!("{check}/then_body/0/4/return/4/construct/fields/2/value/4/construct/fields");
    let division = &body[4][4]["bind"][5];
    assert_eq!(division[4]["binary"]["operator"], "divide");
    let stop = data.pointer(&fields).unwrap();
    assert_eq!(stop[0]["value"][4]["string"], "division-by-zero");
    assert_eq!(stop[1]["value"][4]["integer"]["value"], division[0]);

    let mut reordered = body.clone();
    reordered.as_array_mut().unwrap().swap(2, 3);
    let mut missing = body.clone();
    missing.as_array_mut().unwrap().remove(2);
    reject_edits(
        &data,
        &[
            ("/format_version", json!(70)),
            ("/functions/0/body", reordered),
            ("/functions/0/body", missing),
            (
                &format!("{check}/origin"),
                json!({"protected":body[2][4]["if"]["condition"][0]}),
            ),
            (&format!("{pred}/operator"), json!("not_equal")),
            (&format!("{pred}/operands/1/4/i64"), json!(1)),
            (
                &format!("{fields}/0/value/4/string"),
                json!("division-overflow"),
            ),
            (
                &format!("{fields}/1/value/4/integer/value"),
                body[4][0].clone(),
            ),
            (&format!("{fields}/2/value/4/integer/value"), json!(2)),
            (&format!("{fields}/3/value/4/integer/value"), json!(0)),
            (&format!("{fields}/4/value/4/integer/value"), json!(0)),
            (
                "/functions/0/body/4/4/bind/5/4/binary/operands/1/4/read",
                division[4]["binary"]["operands"][0][4]["read"].clone(),
            ),
        ],
    );
}

#[test]
fn an_attempt_cannot_change_the_call_mode_or_capture_order() {
    let data = ir(include_str!("../../../../examples/runtime_conditions.ceru"));
    let captures = "/functions/2/body/0/4/bind/5/4/call/arguments";
    let arguments = "/functions/4/body/2/4/bind/5/4/call/arguments";
    let mut swapped = data.pointer(captures).unwrap().clone();
    swapped.as_array_mut().unwrap().swap(0, 1);
    let mut operands = data.pointer(arguments).unwrap().clone();
    operands.as_array_mut().unwrap().swap(0, 1);
    assert_eq!(operands[2][4]["bool"], true);
    let condition = &data["functions"][1]["body"][2][4]["if"];
    assert_eq!(condition["origin"]["protected"], condition["condition"][0]);
    reject_edits(
        &data,
        &[
            (captures, swapped),
            (arguments, operands),
            (&format!("{arguments}/2/4/bool"), json!(false)),
            ("/functions/1/body/2/4/if/origin/protected", json!(0)),
            ("/functions/1/body/2/4/if/origin", json!("check")),
            ("/functions/4/signature/helper", json!("expression")),
            ("/functions/4/signature/name", json!("$attempt5")),
            (
                "/functions/4/signature/parameters/0/binding/name",
                json!("$capture6"),
            ),
            (
                "/functions/0/signature/parameters/2/binding/name",
                json!("ordinary"),
            ),
            (
                "/functions/4/body/4/4/return/4/construct/fields/1/generated",
                json!(false),
            ),
        ],
    );
}
