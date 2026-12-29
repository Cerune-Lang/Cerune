use super::*;
use serde_json::json;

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
