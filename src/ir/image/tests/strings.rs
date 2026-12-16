use super::*;
use crate::vm;
use serde_json::json;

#[test]
fn signatures_and_intermediate_values_require_the_string_format() {
    for code in [
        r#"fn ignore(s:string)->void{return;}"#,
        r#"fn get()->string{return "abc";}"#,
        r#"print("a"!="A");"#,
        r#"print(byte_len(""));"#,
        r#"print("桜"[2]);"#,
        r#"print(5u8);print("ok");"#,
    ] {
        let (a, b) = images(code);
        assert_eq!(a["format_version"], 8);
        assert_eq!(b["vm_format_version"], 3);
        reject_edits(&a, &[("/format_version", json!(7))]);
        reject_edits(&b, &[("/vm_format_version", json!(2))]);
    }
}

#[test]
fn saved_literals_outlive_source_changes_and_keep_original_bytes() {
    let code = r#"fn echo(s:string)->string{return s;}
        mut t:string = echo("桜\0\r\n");
        saved: = t;
        t = "";
        print(saved);
        print(byte_len(t));
        print(saved[2]);
        print("e\u{301}" == "\u{e9}");"#;
    let (mut a, mut b) = images(code);
    let source = json!(code.replace('桜', "月"));
    a["source_text"] = source.clone();
    b["source_text"] = source;
    let ir = load_ir(serde_json::to_vec(&a).unwrap().as_slice()).unwrap();
    let machine = load_vm(serde_json::to_vec(&b).unwrap().as_slice()).unwrap();
    let expected = "桜\0\r\n\n0\n156\nfalse\n";
    assert_eq!(
        ir_executor::run_with_call_limit(ir.program(), ir.call_depth_limit()).unwrap(),
        expected
    );
    assert_eq!(vm::run(machine.program()).unwrap(), expected);
}

#[test]
fn reject_mixed_operands_and_numeric_opcodes_on_text() {
    let (a, b) = images(r#"print("ab"=="ab");"#);
    let pair = &a["entry"]["top_level"][0]["op"]["print_bool"]["op"]["string_equal"];
    reject_edits(
        &a,
        &[
            (
                "/entry/top_level/0/op/print_bool/op/string_equal/1/op",
                json!({"i64":1}),
            ),
            (
                "/entry/top_level/0/op/print_bool/op",
                json!({"less":{"ty":"string","operands":pair}}),
            ),
        ],
    );
    reject_edits(
        &b,
        &[
            ("/entry/instructions/1/op", json!({"i64":1})),
            ("/entry/instructions/2/op", json!({"less":"string"})),
        ],
    );
    let (a, b) = images(r#"print("ok");"#);
    let val = &a["entry"]["top_level"][0]["op"]["print_string"];
    reject_edits(
        &a,
        &[(
            "/entry/top_level/0/op",
            json!({"print_number":{"ty":"string","value":val}}),
        )],
    );
    reject_edits(&b, &[("/entry/instructions/1/op", json!({"print":"u8"}))]);
}

#[test]
fn lookup_and_conversion_must_be_a_single_entry_pair_with_distinct_ids() {
    let (a, b) = images(r#"print("ok"[0]);"#);
    let outer = &a["entry"]["top_level"][0]["op"]["print_number"]["value"];
    reject_edits(
        &a,
        &[
            (
                "/entry/top_level/0/op/print_number/value/op/string_index/id",
                outer["id"].clone(),
            ),
            (
                "/entry/top_level/0/op/print_number/value/op/string_index/start",
                json!(0),
            ),
            (
                "/entry/top_level/0/op/print_number/value/op/string_index/op/1/op",
                json!({"string":"0"}),
            ),
        ],
    );
    reject_edits(
        &b,
        &[
            ("/entry/instructions/2/op", json!("byte_length")),
            ("/entry/instructions/3/op", json!("byte_at")),
            ("/entry/instructions/3/origin/1/start", json!(0)),
            ("/entry/instructions/1/op", json!({"string":"0"})),
        ],
    );
    let (_, b) = images(r#"if true {print("ok"[0]);}"#);
    let index = b["entry"]["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .position(|s| s["op"] == "string_index")
        .unwrap();
    let mut jump = b;
    jump["entry"]["instructions"][1]["op"]["jump_if_false"] = json!(index);
    assert_eq!(
        load_vm(serde_json::to_vec(&jump).unwrap().as_slice()).unwrap_err(),
        "jump into string index"
    );
}
