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

#[test]
fn a_replacement_in_a_loop_expires_reads_only_on_paths_that_reach_them() {
    for edge in ["", "continue;", "break;"] {
        let (ir, vm) = images(&format!(
            r#"
            mut s := concat("a","b");
            print(s);
            while false {{ print(s); s = concat("c","d"); {edge} }}
            print(s);
        "#
        ));
        // Replace a fresh read by the temporary from the first print.
        let old = ir["entry"]["top_level"][1]["op"]["bind"]["declaration"].clone();
        let after = "/entry/top_level/5/op/print_string/op/read";
        let inside = "/entry/top_level/3/op/while/body/1/op/print_string/op/read";
        reject_edits(&ir, &[(after, old.clone())]);
        reject_edits(&vm, &[("/entry/instructions/19/op", json!({"load":1}))]);
        if edge != "break;" {
            reject_edits(&ir, &[(inside, old)]);
            reject_edits(&vm, &[("/entry/instructions/10/op", json!({"load":1}))]);
        } else {
            // No second iteration can reach this read.
            let mut before_break = ir;
            *before_break.pointer_mut(inside).unwrap() = old;
            load_ir(&serde_json::to_vec(&before_break).unwrap()[..]).unwrap();
        }
    }
}

#[test]
fn fixed_iteration_needs_no_retain_for_static_strings() {
    for range in ["", "[0..1]"] {
        let (ir, vm) = images(&format!(
            r#"
            words := ["a", "b"];
            for (word: in borrow words{range}) {{ print(word); }}
            mut label := "A";
            label = "B";
            print(label);
        "#
        ));
        let borrow = "/entry/top_level/1/op/bind";
        assert_eq!(ir.pointer(borrow).unwrap()["borrowed"], true);
        reject_edits(&ir, &[("/entry/top_level/1/op/bind/mutable", json!(true))]);
        reject_edits(&vm, &[("/entry/slots/1/mutable", json!(true))]);
    }
}

#[test]
fn fixed_iteration_preserves_ownership_checks_for_dynamic_strings() {
    let (ir, vm) = images(
        r#"
        s := concat("a","b");
        values := [1,2];
        for (v: in borrow values[0..1]) { print(v); }
        print(s);
    "#,
    );
    let mut body = ir["entry"]["top_level"].clone();
    let last = body.as_array_mut().unwrap().pop().unwrap();
    assert!(last["op"].get("release").is_some());
    reject_edits(&ir, &[("/entry/top_level", body)]);
    let mut steps = vm["entry"]["instructions"].clone();
    let list = steps.as_array_mut().unwrap();
    let end = list.len() - 1;
    assert_eq!(list[end - 1]["op"], "release");
    list.drain(end - 2..end);
    reject_edits(&vm, &[("/entry/instructions", steps)]);
}
