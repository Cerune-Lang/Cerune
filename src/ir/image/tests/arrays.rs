use super::*;
use serde_json::json;

#[test]
fn managers_must_visit_each_item_once_and_in_order() {
    let (a, b) = images(r#"a:[string;2]=[concat("a","b"),"c"];saved:=a;print(saved[0]);"#);
    assert_eq!(a["format_version"], 15);
    assert_eq!(b["vm_format_version"], 10);
    // Change one operand at a time. The altered loops still type check.
    reject_edits(
        &a,
        &[
            ("/format_version", json!(14)),
            ("/entry/top_level/0/id", json!(256)),
            ("/functions/2/signature/helper", json!("release")),
            (
                "/functions/2/body/0/op/for/condition/op/less_i64/1/op/i64",
                json!(1),
            ),
            (
                "/functions/2/body/0/op/for/update/op/assign/value/op/add_i64/1/op/i64",
                json!(0),
            ),
            (
                "/functions/3/body/0/op/for/initializer/op/bind/value/op/i64",
                json!(1),
            ),
            (
                "/functions/3/body/0/op/for/body/0/op/release/op/index/1/op/binary/operands/1/op/i64",
                json!(0),
            ),
            (
                "/entry/top_level/6/op/call/arguments/0/op/read",
                a["entry"]["top_level"][0]["op"]["bind"]["declaration"].clone(),
            ),
        ],
    );
    reject_edits(
        &b,
        &[
            ("/vm_format_version", json!(9)),
            ("/entry/instructions/0/origin/0", json!(256)),
            ("/functions/2/helper", json!("release")),
            ("/functions/2/body/instructions/3/op/i64", json!(1)),
            ("/functions/2/body/instructions/11/op/i64", json!(0)),
            ("/functions/3/body/instructions/0/op/i64", json!(1)),
            ("/functions/3/body/instructions/8/op/i64", json!(0)),
            ("/functions/3/body/instructions/11/op", json!("retain")),
            ("/entry/instructions/15/op/load", json!(0)),
        ],
    );
}

#[test]
fn element_replacement_cannot_release_a_different_index() {
    let (a, b) = images(r#"mut a:[string;2]=["a","b"];a[0]=concat("b","c");print(a[0]);"#);
    reject_edits(
        &a,
        &[
            (
                "/entry/top_level/3/op/set_element/value/op/call/arguments/0/op/index/1/op",
                json!({"i64":1}),
            ),
            (
                "/entry/top_level/3/op/set_element/value/op/call/arguments/0/op",
                json!({"string":"a"}),
            ),
        ],
    );
    reject_edits(
        &b,
        &[
            ("/entry/instructions/11/op", json!({"i64":1})),
            ("/entry/instructions/8/op", json!({"i64":1})),
        ],
    );
}

#[test]
fn escaping_element_requires_retain_before_releasing_the_array() {
    let (a, b) = images(r#"print([concat("a","b")][0]);"#);
    let mut body = a["entry"]["top_level"].as_array().unwrap().clone();
    assert!(body.remove(6)["op"].get("retain").is_some());
    let mut ops = b["entry"]["instructions"].as_array().unwrap().clone();
    assert_eq!(ops[18]["op"], "retain");
    ops.drain(17..19);
    reject_edits(&a, &[("/entry/top_level", Json::Array(body))]);
    reject_edits(&b, &[("/entry/instructions", Json::Array(ops))]);
}
