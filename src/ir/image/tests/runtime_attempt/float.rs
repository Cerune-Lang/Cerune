use super::*;
use serde_json::json;

const FLOAT: &str = include_str!("../../../../../examples/runtime_float.ceru");

#[test]
fn runtime_float_replays_every_conversion_and_continues() {
    replay_example(
        FLOAT,
        4,
        concat!(
            "42\nconversion-inexact\nconversion-negative-zero\nconversion-not-finite\n",
            "conversion-out-of-range\n255\n0.5\nconversion-nan\nconversion-inexact\ncontinued\n",
        ),
    );
}

// Use the example's reporter so the output shows the converted value or the Stop code.
fn replay_conversions(cases: &str, expected: &str) {
    let (reporter, _) = FLOAT.split_once("show::<u8>").unwrap();
    replay_example(&format!("{reporter}{cases}"), 4, expected);
}

#[test]
fn conversion_in_a_condition_checks_only_the_selected_arm() {
    replay_conversions(
        r#"show::<f32>(rt::attempt::<f32>(if f32(0.5) == 0.5f32 { f32(42) } else { f32(0.1) }));
show::<f32>(rt::attempt::<f32>(if f32(0.5) == 0.0f32 { f32(0.1) } else { f32(7) }));
show::<f32>(rt::attempt::<f32>(if f32(0.1) == 0.1f32 { f32(42) } else { f32(7) }));"#,
        "42\n7\nconversion-inexact\n",
    );
}

#[test]
fn width_changes_keep_infinities_and_check_finite_and_subnormal_values() {
    // Each out-of-range input is one f64 step beyond the corresponding f32 limit.
    // The last two inputs are the smallest negative subnormal by magnitude and half a step.
    replay_conversions(
        r#"fn narrow(x: f64) -> f32 { return f32(x); }
fn widen(x: f32) -> f64 { return f64(x); }
print(byte(7.0));
print(narrow(-0.0));
print(widen(0.5f32));
show::<f64>(rt::attempt::<f64>(widen(0.0f32 / 0.0f32)));
show::<f64>(rt::attempt::<f64>(f64(-1.0f32 / 0.0f32)));
show::<f32>(rt::attempt::<f32>(narrow(1.0 / 0.0)));
show::<f32>(rt::attempt::<f32>(narrow(-3.4028234663852886e38)));
show::<f32>(rt::attempt::<f32>(narrow(3.4028234663852886e38)));
show::<f32>(rt::attempt::<f32>(narrow(-3.402823466385289e38)));
show::<f32>(rt::attempt::<f32>(narrow(3.402823466385289e38)));
show::<f32>(rt::attempt::<f32>(narrow(0.1)));
show::<f32>(rt::attempt::<f32>(narrow(-1.401298464324817e-45)));
show::<f32>(rt::attempt::<f32>(narrow(7.006492321624085e-46)));"#,
        concat!(
            "7\n-0\n0.5\nconversion-nan\n-inf\ninf\n",
            "-3.40282347e+38\n3.40282347e+38\nconversion-out-of-range\nconversion-out-of-range\n",
            "conversion-inexact\n-1.40129846e-45\nconversion-inexact\n",
        ),
    );
}

#[test]
fn signed_and_unsigned_values_use_the_precision_of_the_destination() {
    // An even integer just above the precision limit can still be exact.
    replay_conversions(
        r#"fn single(n: i32) -> f32 { return f32(n); }
fn double(n: u64) -> f64 { return f64(n); }
print(single(7i32));
print(double(8u64));
show::<f32>(rt::attempt::<f32>(single(-16777218i32)));
show::<f32>(rt::attempt::<f32>(single(-16777217i32)));
show::<f32>(rt::attempt::<f32>(f32(16777216u32)));
show::<f32>(rt::attempt::<f32>(f32(16777217u32)));
show::<f64>(rt::attempt::<f64>(f64(-9007199254740994)));
show::<f64>(rt::attempt::<f64>(f64(-9007199254740993)));
show::<f64>(rt::attempt::<f64>(double(9007199254740992u64)));
show::<f64>(rt::attempt::<f64>(double(9007199254740993u64)));"#,
        concat!(
            "7\n8\n-16777218\nconversion-inexact\n16777216\nconversion-inexact\n",
            "-9007199254740994\nconversion-inexact\n9007199254740992\nconversion-inexact\n",
        ),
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

// Locate a complete operation, including its type, without fixing a helper ID or PC.
fn operation_path(node: &Json, wanted: &Json) -> Option<String> {
    if node == wanted {
        return Some(String::new());
    }
    match node {
        Json::Array(items) => items
            .iter()
            .enumerate()
            .find_map(|(i, value)| operation_path(value, wanted).map(|tail| format!("/{i}{tail}"))),
        Json::Object(fields) => fields.iter().find_map(|(key, value)| {
            operation_path(value, wanted).map(|tail| format!("/{key}{tail}"))
        }),
        _ => None,
    }
}

fn reject_operation(image: &Json, before: Json, after: Json) {
    assert_ne!(before, after);
    let path = operation_path(&image["functions"], &before)
        .unwrap_or_else(|| panic!("missing operation {before}"));
    reject_edits(image, &[(&format!("/functions{path}"), after)]);
}

#[test]
fn a_choice_starts_at_zero_even_when_the_condition_is_a_literal() {
    let (ir, vm) = conversion_images(
        r#"import "std:runtime" as rt; print(rt::attempt::<i64>(if true { 42 } else { 7 }));"#,
    );
    for image in [&ir, &vm] {
        reject_operation(image, json!({"i64": 0}), json!({"i64": 1}));
    }
}

fn conversion_images(source: &str) -> (Json, Json) {
    let (ir, vm) = save(source);
    load_vm(vm.as_slice()).unwrap();
    (
        serde_json::from_slice(&ir).unwrap(),
        serde_json::from_slice(&vm).unwrap(),
    )
}

#[test]
fn narrowing_checks_the_bias_for_normals_and_subnormals_and_the_failure_site() {
    let source = r#"import "std:runtime" as rt;
        x: f64 = 0.1;
        print(rt::attempt::<f32>(f32(x)));"#;
    let (ir, vm) = conversion_images(source);
    for n in [
        2f64.powi(29),
        f64::from(f32::MIN_POSITIVE),
        1.5 * 2f64.powi(-97),
    ] {
        let wrong = n * 2.0;
        reject_operation(
            &ir,
            json!({"f64": format!("{n:?}")}),
            json!({"f64": format!("{wrong:?}")}),
        );
        reject_operation(
            &vm,
            json!({"f64_bits": n.to_bits()}),
            json!({"f64_bits": wrong.to_bits()}),
        );
    }
    let start = source.find("f32(x)").unwrap();
    let location = |n| json!({"integer": {"ty":"u64", "value": n}});
    for image in [&ir, &vm] {
        reject_operation(
            image,
            json!({"string":"conversion-inexact"}),
            json!({"string":"conversion-nan"}),
        );
        reject_operation(image, location(start), location(start + 1));
    }

    // Redirect the first successful NaN check to the path for infinities,
    // skipping both the range and precision checks for every finite input.
    let f = vm["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["helper"] == "stop_capture")
        .unwrap();
    let steps = f["body"]["instructions"].as_array().unwrap();
    let first_check = steps
        .iter()
        .find(|s| s[2].get("capture_check").is_some())
        .unwrap();
    let skip = steps.iter().find_map(|s| s[2].get("jump")).unwrap();
    reject_operation(&vm, first_check[2].clone(), json!({"capture_check": skip}));
}

#[test]
fn integer_guards_check_the_significand_but_convert_the_original_operand() {
    let (ir, vm) = conversion_images(
        r#"import "std:runtime" as rt;
        n: i64 = 16777218;
        print(rt::attempt::<f32>(f32(n)));"#,
    );
    let limit = 1i64 << f32::MANTISSA_DIGITS;
    for image in [&ir, &vm] {
        for n in [-limit, limit, 2] {
            reject_operation(image, json!({"i64": n}), json!({"i64": n + 1}));
        }
    }
    // Both slots are i64. Using the repeatedly halved value changes the result.
    let (i, helper) = ir["functions"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .find(|(_, f)| f["signature"]["helper"] == "stop_capture")
        .unwrap();
    let body = helper["body"].as_array().unwrap();
    let slot =
        |name: &str| body.iter().find(|s| s[4]["bind"][1] == name).unwrap()[4]["bind"][0].clone();
    let read = format!(
        "/functions/{i}/body/{}/4/return/4/construct/fields/1/value/4/convert_numeric/value/4/read",
        body.len() - 1
    );
    assert_eq!(ir.pointer(&read).unwrap(), &slot("$operand"));
    reject_edits(&ir, &[(&read, slot("$significand"))]);

    let body = &vm["functions"][i]["body"];
    let slot = |name: &str| {
        body["slots"]
            .as_array()
            .unwrap()
            .iter()
            .position(|s| s["name"] == name)
            .unwrap()
    };
    let steps = body["instructions"].as_array().unwrap();
    let convert = steps
        .iter()
        .position(|s| s[2].get("convert_numeric").is_some())
        .unwrap();
    let load = format!("/functions/{i}/body/instructions/{}/2/load", convert - 1);
    assert_eq!(vm.pointer(&load).unwrap(), &json!(slot("$operand")));
    reject_edits(&vm, &[(&load, json!(slot("$significand")))]);

    let (ir, vm) = conversion_images(
        r#"import "std:runtime" as rt;
        n: u64 = 9007199254740993u64;
        print(rt::attempt::<f64>(f64(n)));"#,
    );
    let limit = 1u64 << f64::MANTISSA_DIGITS;
    let number = |n| json!({"integer":{"ty":"u64","value":n}});
    for image in [&ir, &vm] {
        reject_operation(image, number(limit), number(limit + 1));
    }
}
