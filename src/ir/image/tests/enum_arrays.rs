use super::*;
use serde_json::json;

const COPY: &str = "enum Result{Bytes{data:[u8]},Missing} x: = Result::Bytes{data:array_copy([6u8,8u8])};y: = x;print(y);print(x);";

#[test]
fn copy_keeps_only_the_selected_payload_alive() {
    for (source, output) in [
        (
            include_str!("../../../../experiments/images/packet.ceru"),
            "0\n6\n",
        ),
        (
            r#"enum E{A{x:[u8],v:i64,w:[u8]},B{reason:string}}
            mut a:E=E::A{x:array_copy([3u8]),v:2,w:array_copy([4u8])};
            b:=a;
            a=E::B{reason:concat("a","b")};
            c:=a;
            print(b);print(c);"#,
            "A{x: [3], v: 2, w: [4]}\nB{reason: \"ab\"}\n",
        ),
        (
            r#"enum E{tag{x:[string]},Empty}
            a:=E::tag{x:array_copy([concat("a","b")])};b:=a;print(b);
            c:=E::Empty{};d:=c;print(d);"#,
            "tag{x: [\"ab\"]}\nEmpty{}\n",
        ),
        (
            "enum E{A{x:[i64]},B} a:=E::A{x:array_copy_range([1],0,0)};
          b:=a;print(b==a); print(b);print(E::B{});",
            "true\nA{x: []}\nB{}\n",
        ),
    ] {
        let (ir, vm) = save(source);
        let ir = load_ir(&ir[..]).unwrap();
        let vm = load_vm(&vm[..]).unwrap();
        assert_eq!(ir_executor::run(ir.program()).unwrap(), output);
        assert_eq!(crate::run_bytecode(vm.program()).unwrap(), output);
    }
}

#[test]
fn inactive_array_must_be_empty_even_for_an_in_bounds_range() {
    let (ir, vm) = images("enum Result{Bytes{data:[u8]},Missing} x:=Result::Missing{};print(1);");
    // The filler copies [0..0] of a one-element array. [0..1] would
    // allocate live storage ignored by the release branch for Missing.
    reject_edits(
        &ir,
        &[
            ("/functions/0/body/4/4/bind/value/4/i64", json!(1)),
            (
                "/functions/0/body/6/4/bind/value/4/binary/operator",
                json!("add"),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/functions/0/body/instructions/9/2/i64", json!(1)),
            (
                "/functions/0/body/instructions/17/2/binary/operator",
                json!("add"),
            ),
        ],
    );
}

// A plan contains the array one level below the enum, as in Paletta.
const PLAN: &str = r#"type Row { text: string, n: i64 }
type Plan { name: string, rows: [Row] }
enum Load { Ready { book: Plan }, Invalid }
fn empty() -> Plan { return Plan { name: "", rows: array_repeat::<Row>(Row { text:"", n:0 }, 0) }; }
fn get() -> Load { return Load::Invalid {}; }
mut rows: [Row] = empty().rows;
print(array_len(rows));
a:= get(); print(a);"#;

#[test]
fn take_array_from_temporary_and_copy_nested_enum() {
    for (program, expected) in [
        (format!("{PLAN} b:=a; print(b);"), "0\nInvalid{}\nInvalid{}\n"),
        (PLAN.replace("Load::Invalid {}", r#"Load::Ready { book: Plan { name:"sample", rows: array_copy([Row { text:"ok", n:7 }]) } }"#)
            .replace("print(a);", "b:=a; print(b==a);"), "0\ntrue\n"),
    ] {
        let (ir, vm) = save(&program);
        assert_eq!(ir_executor::run(load_ir(&ir[..]).unwrap().program()).unwrap(),expected);
        assert_eq!(crate::run_bytecode(load_vm(&vm[..]).unwrap().program()).unwrap(),expected);
    }
}

#[test]
fn check_the_zero_seed_empty_range_and_retain_before_parent_release() {
    let (ir, vm) = images(PLAN);
    let mut body = ir["functions"][17]["body"].clone();
    body.as_array_mut().unwrap().swap(2, 3);
    reject_edits(
        &ir,
        &[
            ("/functions/9/body/5/op/bind/value/op/i64", json!(1)),
            ("/functions/9/body/9/op/bind/value/op/i64", json!(1)),
            ("/functions/17/body", body),
        ],
    );
    let mut steps = vm["functions"][17]["body"]["instructions"].clone();
    steps.as_array_mut().unwrap()[5..9].rotate_left(2);
    reject_edits(
        &vm,
        &[
            ("/functions/9/body/instructions/10/op/i64", json!(1)),
            ("/functions/9/body/instructions/21/op/i64", json!(1)),
            ("/functions/17/body/instructions", steps),
        ],
    );
}

#[test]
fn every_copy_branch_must_test_and_replace_the_same_value() {
    let (ir, vm) = images(COPY);
    let copy = &ir["entry"]["top_level"][1][4]["bind"]["value"][4]["call"]["id"];
    let body = format!("/functions/{copy}/body");
    let slot = ir.pointer(&format!("{body}/2/4/bind/declaration")).unwrap();
    let alias = json!({"read":{"id":slot["id"],"name":slot["name"],"ty":slot["ty"]}});
    let arm = format!("{body}/4/4/if");
    let assign = format!("{arm}/then_body/0/4/assign");
    let fields = format!("{assign}/value/4/construct/fields");
    reject_edits(
        &ir,
        &[
            (
                &format!("{arm}/condition/4/binary/operands/1/4/i64"),
                json!(0),
            ),
            (&format!("{arm}/then_body"), json!([])),
            (&format!("{fields}/0/value/4/field/base/4"), alias.clone()),
            (&format!("{fields}/1/value/4/field/base/4"), alias),
            (&format!("{fields}/1/generated"), json!(false)),
        ],
    );

    let steps = format!("{body}/instructions");
    // The loop at 33 must finish at the first field (58). Tag 1 starts
    // at 63. Neither the loop nor the test may skip part of a write.
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/8/2/i64"), json!(1)),
            (&format!("{steps}/65/2/i64"), json!(0)),
            (&format!("{steps}/10/2/jump_if_false"), json!(74)),
            (&format!("{steps}/33/2/for"), json!(63)),
            (&format!("{steps}/11/2/load"), json!(3)),
            (&format!("{steps}/70/2/load"), json!(3)),
            (&format!("{steps}/72/2/construct/fields/1"), json!(1)),
            (&format!("{steps}/73/2/assign"), json!(2)),
        ],
    );
}

#[test]
fn enum_array_images_check_version_columns_and_origins() {
    let (ir, vm) = images(COPY);
    assert_eq!(ir["format_version"], 41);
    assert_eq!(vm["vm_format_version"], 35);
    reject_edits(&ir, &[("/format_version", json!(40))]);
    let first = &vm["entry"]["instructions"][0];
    let o = &first[0];
    let named = json!({"origin":[o[0],{"file":o[1],"start":o[2],"end":o[3]}],"op":first[2]});
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(34)),
            ("/instruction_fields", json!("origin,op")),
            ("/entry/instructions/0", named),
            ("/entry/instructions/0", json!([o, null, first[2], 0])),
            ("/entry/instructions/0/0/1", json!(99)),
            ("/entry/instructions/0/0/2", json!(99999)),
        ],
    );
}
