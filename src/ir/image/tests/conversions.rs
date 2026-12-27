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
fn numeric_images_keep_the_spelling_and_reject_invalid_type_and_mode_pairs() {
    let (ir, vm) = images("print(i32(2.0));print(convert<i32>(3.0));print(convert<f64>(4));");
    assert_eq!(ir["format_version"], IR_NUMERIC_CONVERSIONS);
    assert_eq!(vm["vm_format_version"], VM_NUMERIC_CONVERSIONS);
    let compact = "/entry/top_level/0/4/print_number/value/4/convert_numeric";
    let explicit = "/entry/top_level/1/4/print_number/value/4/convert_numeric";
    let step = "/entry/instructions/1/2/convert_numeric";
    assert!(ir.pointer(compact).unwrap().get("explicit").is_none());
    assert_eq!(ir.pointer(explicit).unwrap()["explicit"], true);
    assert_eq!(ir.pointer(compact).unwrap()["mode"], "exact");
    assert_eq!(
        vm.pointer(step).unwrap(),
        &json!({"from":"f64","to":"i32","mode":"exact"})
    );
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(IR_WIDE_ARRAYS)),
            (&format!("{compact}/mode"), json!("trunc")),
            (&format!("{explicit}/explicit"), json!("true")),
        ],
    );
    reject_edits(&vm, &[("/vm_format_version", json!(VM_WIDE_ARRAYS))]);
    for (image, path, to_float) in [
        (
            &ir,
            compact,
            "/entry/top_level/2/4/print_f64/4/convert_numeric",
        ),
        (&vm, step, "/entry/instructions/7/2/convert_numeric"),
    ] {
        reject_edits(
            image,
            &[
                (&format!("{path}/from"), json!("f32")),
                (&format!("{path}/to"), json!("i8")),
                (&format!("{path}/mode"), json!("unknown")),
                (&format!("{path}/mode"), json!("convert")),
                (&format!("{to_float}/mode"), json!("round")),
            ],
        );
    }

    // Matching stack types alone cannot justify an integer-only conversion here.
    let mut fake = vm.clone();
    fake["entry"]["instructions"][0][2] = json!({"i64":2});
    reject_edits(&fake, &[(&format!("{step}/from"), json!("i64"))]);
}

#[test]
fn numeric_failure_requires_a_nonempty_source_range() {
    let (ir, vm) = images("print(i32(1.5));");
    for (image, path) in [
        (&ir, "/entry/top_level/0/4/print_number/value"),
        (&vm, "/entry/instructions/1/0"),
    ] {
        let range = image.pointer(path).unwrap();
        assert!(range[2].as_u64().unwrap() < range[3].as_u64().unwrap());
        reject_edits(image, &[(&format!("{path}/3"), range[2].clone())]);
    }
}

#[test]
fn saved_numeric_conversions_replay_ties_overflow_and_exact_width_changes() {
    let mut code = String::from("print(i64(f64(convert<f32>(16777216))));");
    let mut expected = String::from("16777216\n");
    for (name, positive, negative) in [
        ("trunc", 2, -2),
        ("floor", 2, -3),
        ("ceil", 3, -2),
        ("round", 3, -3),
        ("round_ties_even", 2, -2),
    ] {
        for prefix in ["", "saturating_"] {
            code.push_str(&format!(
                "print({prefix}{name}<i32>(2.5f32));print({prefix}{name}<i32>(-2.5));"
            ));
            expected.push_str(&format!("{positive}\n{negative}\n"));
        }
        code.push_str(&format!("print(saturating_{name}<u8>(256.5));"));
        expected.push_str("255\n");
    }
    let (ir, vm) = save(&code);
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
}

#[test]
fn bundled_float_parser_replays_from_the_same_sources_and_conversion_modes() {
    let (ir, vm) = save(include_str!(
        "../../../../examples/float_parsing/values.ceru"
    ));
    let hir = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(hir.format_version(), IR_NUMERIC_CONVERSIONS);
    assert_eq!(machine.format_version(), VM_NUMERIC_CONVERSIONS);
    let expected = "Value{value: -125}\nValue{value: 16777216}\nValue{value: 16777220}\nValue{value: -0}\nOutOfRange{}\nInvalidFormat{}\n";
    assert_eq!(ir_executor::run(hir.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), expected);
    for bytes in [ir, vm] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        let text = image["imports"][0]["text"].as_str().unwrap();
        reject_edits(
            &image,
            &[("/imports/0/text", json!(text.replacen(' ', "\t", 1)))],
        );
    }
}

#[test]
fn saved_numeric_failures_preserve_the_conversion_origin_and_prior_output() {
    for (expression, reason) in [
        ("f32(16777217)", "conversion-inexact"),
        ("convert<i32>(1.5)", "conversion-inexact"),
        ("i64(-0.0)", "conversion-negative-zero"),
        ("ceil<u8>(255.5)", "conversion-out-of-range"),
        ("trunc<i32>(1.0 / 0.0)", "conversion-not-finite"),
        ("f32(0.0 / 0.0)", "conversion-nan"),
    ] {
        let code = format!("print(7); print({expression}); print(9);");
        let (ir, vm) = save(&code);
        let ir = load_ir(&ir[..]).unwrap();
        let vm = load_vm(&vm[..]).unwrap();
        let error = ir_executor::run(ir.program()).unwrap_err();
        let other = crate::run_bytecode(vm.program()).unwrap_err();
        let failure = error.runtime_failure().unwrap();
        assert_eq!(failure.code.name(), reason, "{expression}");
        assert_eq!(ir.sources().slice(failure.span), Some(expression));
        assert_eq!(other.runtime_failure(), Some(failure));
        assert_eq!(error.output(), "7\n");
        assert_eq!(other.vm_error().output(), error.output());
    }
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
