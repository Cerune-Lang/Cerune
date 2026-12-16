use super::*;
use serde_json::json;

#[test]
fn both_loaders_require_allocation_to_be_owned_and_released_once() {
    let (a, b) = images(r#"print(concat("a","b"));"#);
    assert_eq!(a["format_version"], 13);
    assert_eq!(b["vm_format_version"], 8);
    let mut body = a["entry"]["top_level"].clone();
    body.as_array_mut().unwrap().pop();
    let mut steps = b["entry"]["instructions"].clone();
    steps.as_array_mut().unwrap().drain(10..12);
    reject_edits(
        &a,
        &[
            ("/format_version", json!(12)),
            ("/entry/top_level/0/op/bind/borrowed", json!(false)),
            ("/entry/top_level", body),
            (
                "/entry/top_level/4/op/release/op/read",
                a["entry"]["top_level"][0]["op"]["bind"]["declaration"].clone(),
            ),
        ],
    );
    reject_edits(
        &b,
        &[
            ("/vm_format_version", json!(7)),
            ("/entry/instructions/1/op", json!({"store":0})),
            ("/entry/instructions/7/op", json!({"borrow":2})),
            ("/entry/instructions/10/op", json!({"load":0})),
            ("/entry/instructions/11/op", json!("retain")),
            ("/entry/instructions", steps),
        ],
    );
}

#[test]
fn releasing_the_owner_expires_an_already_bound_read() {
    let (a, b) = images(r#"s:=concat("a","b");print(s);"#);
    let mut body = a["entry"]["top_level"].clone();
    body.as_array_mut().unwrap().swap(2, 3);
    reject_edits(&a, &[("/entry/top_level", body)]);
    let mut steps = b["entry"]["instructions"].clone();
    steps.as_array_mut().unwrap()[4..8].rotate_left(2);
    reject_edits(&b, &[("/entry/instructions", steps)]);
}

#[test]
fn copies_require_a_retain_and_reassignment_consumes_the_old_reference() {
    let (a, b) = images(include_str!("../../../../experiments/images/joined.ceru"));
    let mut body = a["functions"][1]["body"].clone();
    assert!(
        body.as_array_mut().unwrap().remove(2)["op"]
            .get("retain")
            .is_some()
    );
    let mut steps = b["functions"][1]["body"]["instructions"].clone();
    assert_eq!(steps[5]["op"], "retain");
    steps.as_array_mut().unwrap().drain(4..6);
    reject_edits(
        &a,
        &[
            ("/functions/1/body", body),
            ("/functions/1/signature/helper", json!(null)),
            ("/functions/3/signature/helper", json!("expression")),
            (
                "/entry/top_level/7/op/release/op/read",
                a["entry"]["top_level"][0]["op"]["bind"]["declaration"].clone(),
            ),
        ],
    );
    reject_edits(
        &b,
        &[
            ("/functions/1/body/instructions", steps),
            ("/functions/1/helper", json!(null)),
            ("/functions/3/helper", json!("expression")),
            ("/functions/3/body/instructions/0/op", json!({"load":1})),
        ],
    );
}

#[test]
fn releasing_indexed_text_cannot_cancel_or_redirect_the_byte_check() {
    let (a, b) = images(r#"print(concat("a","b")[0]);"#);
    reject_edits(
        &a,
        &[
            ("/entry/top_level/4/op/bind/mutable", json!(true)),
            ("/entry/top_level/6/op/bind/value/start", json!(0)),
            (
                "/entry/top_level/6/op/bind/value/op/checked_byte/op/read",
                a["entry"]["top_level"][3]["op"]["bind"]["declaration"].clone(),
            ),
        ],
    );
    reject_edits(
        &b,
        &[
            ("/entry/instructions/16/op", json!({"load":3})),
            ("/entry/instructions/17/op", json!("byte_length")),
            ("/entry/slots/4/mutable", json!(true)),
        ],
    );
}
