use super::*;

#[test]
fn float_integer_guards_keep_rounding_negative_zero_inexact_and_ordinary_calls() {
    let (prefix, _) = include_str!("../../../../../examples/runtime_float.ceru")
        .split_once("show::<f32>")
        .unwrap();
    let source = format!("{prefix}print(byte(7.0));print(\"continued\");");
    replay_example(
        &source,
        4,
        "42\nconversion-inexact\nconversion-negative-zero\nconversion-not-finite\nconversion-out-of-range\n255\n7\ncontinued\n",
    );
}

#[test]
fn f32_and_f64_use_their_own_lower_and_upper_bounds() {
    let source = r#"import "std:runtime" as rt;
        fn show<T>(r: rt::result::Result<T, rt::Stop>) -> void {
            match r {
                rt::result::Result::<T, rt::Stop>::Ok { value: n } => { print(n); },
                rt::result::Result::<T, rt::Stop>::Err { error: e } => { print(e.code); },
            }
        }
        show::<i8>(rt::attempt::<i8>(round_ties_even<i8>(-128.5f32)));
        show::<i8>(rt::attempt::<i8>(round<i8>(-128.5f32)));
        show::<u8>(rt::attempt::<u8>(ceil<u8>(-0.5)));
        show::<i8>(rt::attempt::<i8>(floor<i8>(-128.125)));
        show::<u8>(rt::attempt::<u8>(trunc<u8>(255.99)));
        show::<i64>(rt::attempt::<i64>(convert<i64>(9007199254740992.0)));
        show::<u64>(rt::attempt::<u64>(convert<u64>(42.0f32)));"#;
    replay_example(
        source,
        4,
        "-128\nconversion-out-of-range\n0\nconversion-out-of-range\n255\n9007199254740992\n42\n",
    );
}

#[test]
fn matching_types_do_not_justify_a_different_guard_or_conversion() {
    use serde_json::json;
    let (ir, vm) = save(
        r#"import "std:runtime" as rt; fn byte(value: f64) -> u8 { return convert<u8>(value); } print(rt::attempt::<u8>(byte(1.5)));"#,
    );
    let ir: Json = serde_json::from_slice(&ir).unwrap();
    let vm: Json = serde_json::from_slice(&vm).unwrap();
    let group = "/functions/3/body/1/4/if";
    let range = format!("{group}/then_body/2/4/if/condition/4/or_else/1/4/binary");
    let exact = format!("{group}/then_body/3/4/if/condition/4/binary/operands/0/4/convert_numeric");
    let limit = format!("{range}/operands/1/4/f64");
    assert_eq!(ir.pointer(&limit).unwrap(), "256.0");
    reject_edits(
        &ir,
        &[
            (&limit, json!("255.0")),
            (&format!("{range}/operator"), json!("greater")),
            (
                &format!("{exact}/value/4/convert_numeric/mode"),
                json!("saturating_round"),
            ),
            (&format!("{group}/condition/4"), json!({"bool": true})),
        ],
    );
    let steps = "/functions/3/body/instructions";
    assert_eq!(
        vm.pointer(&format!("{steps}/3/2/capture_check")).unwrap(),
        78
    );
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/3/2/capture_check"), json!(62)),
            (&format!("{steps}/49/2/f64_bits"), json!(255.0f64.to_bits())),
            (&format!("{steps}/50/2/binary/operator"), json!("greater")),
            (
                &format!("{steps}/63/2/convert_numeric/mode"),
                json!("saturating_round"),
            ),
            (
                &format!("{steps}/80/2/convert_numeric/mode"),
                json!("round"),
            ),
        ],
    );
}
