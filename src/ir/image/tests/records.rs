use super::*;
use serde_json::json;

const PAIR: &str = "type Pair { x:i64, y:bool } p:=Pair{y:true,x:7}; print(p.x);";

#[test]
fn the_table_uses_declaration_order_and_construction_uses_source_order() {
    let (ir, vm) = images(PAIR);
    assert_eq!(ir["format_version"], 21);
    assert_eq!(vm["vm_format_version"], 16);
    assert_eq!(ir["records"], vm["records"]);
    let construct = "/entry/top_level/0/op/bind/value/op/construct";
    let fields = ir.pointer(construct).unwrap()["fields"].as_array().unwrap();
    assert_eq!(fields[0]["field"], 1);
    assert_eq!(
        vm["entry"]["instructions"][2]["op"]["construct"]["fields"],
        json!([1, 0])
    );
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                ("/records", json!([])),
                ("/records/0/name", json!("")),
                ("/records/0/span/file", json!(1)),
                ("/records/0/span/end", json!(64)),
                ("/records/0/fields/0/name", json!("y")),
                ("/records/0/fields/0/span/file", json!(1)),
                ("/records/0/fields/0/span/end", json!(20)),
                ("/records/0/fields/0/ty", json!("bool")),
                ("/records/0/fields/0/ty", json!({"record": 0})),
                ("/records/0/fields/0/ty", json!({"record": usize::MAX})),
            ],
        );
    }
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(20)),
            ("/entry/top_level/0/op/bind/declaration/ty/record", json!(1)),
            (&format!("{construct}/record"), json!(1)),
            (&format!("{construct}/fields"), json!([fields[1]])),
            (
                &format!("{construct}/fields"),
                json!([fields[1], fields[0]]),
            ),
            (&format!("{construct}/fields/1/field"), json!(1)),
            (&format!("{construct}/fields/0/span/end"), json!(40)),
            ("/entry/top_level/1/op/print_i64/op/field/field", json!(2)),
            (
                "/entry/top_level/1/op/print_i64/op/field/base/start",
                json!(0),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(15)),
            ("/entry/slots/0/ty/record", json!(1)),
            ("/entry/instructions/2/op/construct/record", json!(1)),
            ("/entry/instructions/2/op/construct/has_base", json!(true)),
            ("/entry/instructions/2/op/construct/fields", json!([0])),
            ("/entry/instructions/2/op/construct/fields", json!([0, 1])),
            ("/entry/instructions/2/op/construct/fields", json!([1, 1])),
            ("/entry/instructions/2/op/construct/fields", json!([1, 2])),
            ("/entry/instructions/5/op/field/field", json!(2)),
        ],
    );
}

#[test]
fn record_and_field_counts_select_the_oldest_compatible_format() {
    for (n, ir_version, vm_version) in [(64, 21, 16), (65, 22, 17)] {
        let fields = (0..n)
            .map(|i| format!("x{i}:i64"))
            .collect::<Vec<_>>()
            .join(",");
        let values = (0..n)
            .map(|i| format!("x{i}:{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let types = (0..n)
            .map(|i| format!("type T{i} {{ x:i64 }} "))
            .collect::<String>();
        let last = n - 1;
        for source in [
            format!("type P {{{fields}}} p:=P{{{values}}}; print(p.x{last});"),
            format!("{types} p:=T{last}{{x:7}}; print(p.x);"),
        ] {
            let (ir, vm) = images(&source);
            assert_eq!(ir["format_version"], ir_version);
            assert_eq!(vm["vm_format_version"], vm_version);
            if n == 65 {
                reject_edits(&ir, &[("/format_version", json!(21))]);
                reject_edits(&vm, &[("/vm_format_version", json!(16))]);
            }
        }
    }
}

#[test]
fn even_unused_definitions_have_bounded_finite_values() {
    let (ir, vm) =
        images("type Outer { a:Inner, b:Inner } type Inner { grid:[[i64;32];64] } print(3);");
    for image in [ir, vm] {
        reject_edits(
            &image,
            &[
                ("/records/1/name", json!("Outer")),
                ("/records/1/fields/0/ty", json!({"record":0})),
                // Two 64 x 32 grids fit. Adding a column to each exceeds 4,096.
                ("/records/1/fields/0/ty/element/dimensions/0", json!(33)),
                ("/records/1/fields/0/ty/element/dimensions/0", json!(null)),
                ("/records/1/fields/0/ty", json!({"dynamic":"i64"})),
            ],
        );
    }
    let chain = (1..8)
        .map(|n| format!("type T{n} {{ next:T{} }} ", n + 1))
        .collect::<String>();
    let (ir, vm) = images(&format!(
        "{chain} type T8 {{ last:i64 }} type T9 {{ n:i64 }} print(1);"
    ));
    for image in [ir, vm] {
        reject_edits(&image, &[("/records/7/fields/0/ty", json!({"record":8}))]);
    }
}

#[test]
fn records_cannot_hide_owned_strings_or_dynamic_rows() {
    let (ir, vm) = images(r#"type Point { x:i64 } print(concat("a","b"));"#);
    for image in [ir, vm] {
        reject_edits(
            &image,
            &[
                ("/records/0/fields/0/ty", json!("string")),
                (
                    "/records/0/fields/0/ty",
                    json!({"element":"string","length":1}),
                ),
            ],
        );
    }
}

#[test]
fn equal_layouts_do_not_make_two_records_interchangeable() {
    let (ir, vm) = images("type A{x:i64} type B{x:i64} a:=A{x:1}; print(a.x);");
    reject_edits(
        &ir,
        &[("/entry/top_level/1/op/print_i64/op/field/record", json!(1))],
    );
    reject_edits(&vm, &[("/entry/instructions/4/op/field/record", json!(1))]);
}
