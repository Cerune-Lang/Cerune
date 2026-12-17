use super::*;
use serde_json::json;

#[test]
fn enum_tags_and_inactive_storage_are_checked_before_use() {
    let (ir, vm) = images("enum Sample{Value{x:i64}, Empty} x:=Sample::Empty{};");
    assert_eq!(ir["format_version"], 22);
    assert_eq!(vm["vm_format_version"], 17);
    assert_eq!(ir["records"], vm["records"]);
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                ("/records/0/variants", json!(["Value", "Value"])),
                ("/records/0/variants", json!(["Other", "Empty"])),
                ("/records/0/fields/0/name", json!("index")),
                ("/records/0/fields/1/name", json!("$Other$x")),
                ("/records/0/fields/1/name", json!("$Value$")),
            ],
        );
    }
    let fields = "/entry/top_level/0/op/bind/value/op/construct/fields";
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(21)),
            (&format!("{fields}/0/generated"), json!(false)),
            (&format!("{fields}/0/value/op/i64"), json!(2)),
            (&format!("{fields}/0/value/op/i64"), json!(0)),
            (&format!("{fields}/1/value/op/i64"), json!(9)),
            (&format!("{fields}/1/generated"), json!(false)),
            (&format!("{fields}/1/span/start"), json!(30)),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(16)),
            ("/entry/instructions/0/op/i64", json!(-1)),
            ("/entry/instructions/0/op/i64", json!(0)),
            ("/entry/instructions/1/op/i64", json!(9)),
            ("/entry/instructions/2/op/construct/fields/0", json!(0)),
            ("/entry/instructions/2/op/construct/fields/1", json!(1)),
        ],
    );
}

#[test]
fn nested_inactive_payloads_must_be_literal_zeroes() {
    let (ir, vm) = images(
        "type Point{x:i64,y:i64} enum Inner{Value{p:Point},Empty}
      enum Outer{Good{n:i64},Other{v:Inner}} x:=Outer::Good{n:3};print(x);",
    );
    let inner = "/entry/top_level/0/op/bind/value/op/construct/fields/2/value/op/construct/fields";
    reject_edits(
        &ir,
        &[
            (
                &format!("{inner}/1/value/op/construct/fields/0/value/op/i64"),
                json!(1),
            ),
            (&format!("{inner}/1/generated"), json!(false)),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/3/op/i64", json!(1)),
            ("/entry/instructions/5/op/construct/fields/1", json!(1)),
        ],
    );
    images(include_str!("../../../../examples/aggregate_display.ceru"));
    images(include_str!("../../../../examples/array_window.ceru"));
}

#[test]
fn only_a_generated_tag_check_can_precede_a_guard_outside_its_span() {
    let (ir, vm) = images(
        "enum Sample{Value{x:i64},Empty}
    fn get(s:Sample)->i64{match s {
    Sample::Value{x:n} if n>1=>{return 1;},
    Sample::Value{x:n}=>{return n;}, Sample::Empty{}=>{return -1;},}}
    print(get(Sample::Empty{}));",
    );
    let lhs = "/functions/0/body/1/op/if/condition/op/and_then/0/op/binary";
    reject_edits(
        &ir,
        &[
            (&format!("{lhs}/operator"), json!("not_equal")),
            (&format!("{lhs}/operands/0/op/field/field"), json!(1)),
            (&format!("{lhs}/operands/1/op/i64"), json!(2)),
            ("/functions/1/signature/helper", json!("match_select")),
        ],
    );
    let body = "/functions/0/body/instructions";
    reject_edits(
        &vm,
        &[
            (&format!("{body}/3/op/field/field"), json!(1)),
            (&format!("{body}/4/op/i64"), json!(2)),
            (&format!("{body}/5/op/binary/operator"), json!("not_equal")),
            ("/functions/1/helper", json!("match_select")),
        ],
    );
}

#[test]
fn match_helpers_can_call_lower_ids_but_cannot_cycle() {
    let (ir, vm) = images(
        "enum Sample{Value{x:i64}, Empty} x:=Sample::Value{x:7};
      y:=match x{Sample::Value{x:n}=>n, Sample::Empty{}=>0,};print(y);",
    );
    let path = "/functions/1/body/0/op/if/then_body/0/op/return/op/call";
    let mut cycle = ir.pointer(path).unwrap().clone();
    assert_eq!(cycle["id"], 0);
    cycle["id"] = json!(1);
    cycle["name"] = json!("$match_select1");
    reject_edits(
        &ir,
        &[
            (path, cycle),
            ("/functions/0/body/0/op/bind/mutable", json!(true)),
        ],
    );
    reject_edits(
        &vm,
        &[
            (
                "/functions/1/body/instructions/6/op/call/function",
                json!(1),
            ),
            ("/functions/0/body/slots/1/mutable", json!(true)),
        ],
    );
}

#[test]
fn display_checks_even_unselected_branches_and_quoted_fields() {
    let (ir, vm) = images("enum Mode{A,B} x:=Mode::A{};print(x);");
    reject_edits(
        &ir,
        &[
            (
                "/functions/0/body/1/op/if/then_body/0/op/write/value/op/string",
                json!("A"),
            ),
            (
                "/functions/0/body/1/op/if/condition/op/binary/operands/1/op/i64",
                json!(0),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            (
                "/functions/0/body/instructions/4/op/jump_if_false",
                json!(22),
            ),
            ("/functions/0/body/instructions/13/op/i64", json!(0)),
            ("/functions/0/body/instructions/16/op/string", json!("A")),
        ],
    );
    let (ir, vm) = images(
        r#"type Pair{label:string,flags:[bool;2]} print(Pair{label:"桜",flags:[true,false]});"#,
    );
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(21)),
            ("/functions/0/body/2/op/write/quoted", json!(false)),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(16)),
            (
                "/functions/0/body/instructions/6/op/write/quoted",
                json!(false),
            ),
        ],
    );
}

#[test]
fn number_of_variants_does_not_depend_on_slot_count_or_tag_width() {
    let names = (0..257)
        .map(|i| format!("V{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let (ir, vm) = images(&format!("enum Test {{{names}}} x:=Test::V256{{}};"));
    let tag = "/entry/top_level/0/op/bind/value/op/construct/fields/0/value/op/i64";
    assert_eq!(ir.pointer(tag), Some(&json!(256)));
    reject_edits(&ir, &[(tag, json!(257))]);
    reject_edits(&vm, &[("/entry/instructions/0/op/i64", json!(257))]);
    let payloads = (0..65)
        .map(|i| format!("V{i}{{x:i64}}"))
        .collect::<Vec<_>>()
        .join(",");
    images(&format!("enum Test {{{payloads}}} x:=Test::V64{{x:7}};"));
}

#[test]
fn generated_tags_follow_immutable_values_and_display_checks_the_same_tag() {
    let (ir, vm) = images(r#"enum S{V{x:i64},B} x:=S::B{};print(concat("a","b"));print(x);"#);
    reject_edits(
        &ir,
        &[
            ("/functions/3/body/0/op/bind/mutable", json!(true)),
            ("/functions/3/body/0/op/bind/value/op/i64", json!(2)),
            ("/functions/3/body/1/op/bind/value/op/i64", json!(1)),
            ("/functions/1/body/2/op/bind/value/op/i64", json!(1)),
            (
                "/functions/0/body/0/op/if/then_body/0/op/bind/value/op/string",
                json!("B"),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/functions/3/body/slots/0/mutable", json!(true)),
            ("/functions/3/body/instructions/0/op/i64", json!(2)),
            ("/functions/3/body/instructions/2/op/i64", json!(1)),
            ("/functions/1/body/instructions/5/op/i64", json!(1)),
            ("/functions/0/body/instructions/3/op/string", json!("B")),
        ],
    );
}
