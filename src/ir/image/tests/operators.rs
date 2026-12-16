use super::*;
use serde_json::json;

#[test]
fn new_operators_round_trip_even_in_skipped_expressions() {
    for src in [
        "print(8 - 2 * 3);print(7 % 3);print(0.75 / 0.25);",
        "print(false && (1 / 0 == 0));print(true || (1u8 << 8u8 > 0u8));",
        "print(!true);print(~0u64);print(true != false);",
        "print(1 <= 2);print(3 >= 1);print(1.0 != 2.0);",
        "print(5u8 & 3u8);print(9 | 2);print(3 ^ 1);print(-2 >> 1);",
        "print(wrapping_add(255u8,1u8));print(wrapping_sub(0,1));print(wrapping_mul(128u8,2u8));",
        "for(mut i:i64=3;i>0;i=i-1){if i==2 {continue;} print(i);}",
    ] {
        let (ir, vm) = images(src);
        assert_eq!(ir["format_version"], 11, "{src}");
        assert_eq!(vm["vm_format_version"], 6, "{src}");
        reject_edits(&ir, &[("/format_version", json!(10))]);
        reject_edits(&vm, &[("/vm_format_version", json!(5))]);
    }
}

#[test]
fn both_loaders_check_the_operator_and_both_operand_types() {
    let (ir, vm) = images("print(9 / 3);");
    reject_edits(
        &ir,
        &[
            (
                "/entry/top_level/0/op/print_i64/op/binary/ty",
                json!("bool"),
            ),
            (
                "/entry/top_level/0/op/print_i64/op/binary/operator",
                json!("equal"),
            ),
            (
                "/entry/top_level/0/op/print_i64/op/binary/operator",
                json!("add"),
            ),
            (
                "/entry/top_level/0/op/print_i64/op/binary/operands/1/op",
                json!({"bool":true}),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/2/op/binary/ty", json!("string")),
            ("/entry/instructions/2/op/binary/operator", json!("equal")),
            ("/entry/instructions/2/op/binary/operator", json!("add")),
            ("/entry/instructions/0/op", json!({"bool":true})),
        ],
    );
    for (src, path, invalid) in [
        ("print(true == false);", "print_bool", json!("greater")),
        ("print(1.5 * 2.0);", "print_f64", json!("bit_and")),
        (
            "print(1.5 * 2.0);",
            "print_f64",
            json!({"wrapping":"multiply"}),
        ),
    ] {
        let (ir, vm) = images(src);
        let path = format!("/entry/top_level/0/op/{path}/op/binary/operator");
        reject_edits(&ir, &[(&path, invalid.clone())]);
        reject_edits(
            &vm,
            &[("/entry/instructions/2/op/binary/operator", invalid)],
        );
    }
}
