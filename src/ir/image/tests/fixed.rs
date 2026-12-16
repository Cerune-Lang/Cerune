use super::*;
use serde_json::json;

const WRITTEN: &str = "mut a:[i64;2]=[3,4];a[1]=8;print(a[1]);";

#[test]
fn array_shapes_and_indices_must_agree_before_execution() {
    let (ir, vm) = images(WRITTEN);
    assert_eq!(ir["format_version"], 12);
    assert_eq!(vm["vm_format_version"], 7);
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(11)),
            ("/entry/top_level/0/op/bind/declaration/ty/length", json!(3)),
            (
                "/entry/top_level/0/op/bind/value/op/array/element",
                json!("bool"),
            ),
            (
                "/entry/top_level/0/op/bind/value/op/array/values",
                json!([]),
            ),
            ("/entry/top_level/0/op/bind/mutable", json!(false)),
            (
                "/entry/top_level/1/op/set_element/index/op",
                json!({"bool":true}),
            ),
            ("/entry/top_level/1/op/set_element/range/end", json!(21)),
            (
                "/entry/top_level/1/op/set_element/value/op",
                json!({"bool":true}),
            ),
            (
                "/entry/top_level/2/op/print_i64/op/index/1/op",
                json!({"bool":true}),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(6)),
            ("/entry/slots/0/ty/length", json!(0)),
            ("/entry/slots/0/mutable", json!(false)),
            ("/entry/instructions/2/op/array/length", json!(usize::MAX)),
            ("/entry/instructions/2/op/array/element", json!("bool")),
            ("/entry/instructions/10/op/index/length", json!(1)),
            ("/entry/instructions/10/op/index/element", json!("bool")),
        ],
    );
}

#[test]
fn element_assignment_preserves_the_index_until_the_matching_write() {
    let (_, vm) = images(WRITTEN);
    let steps = &vm["entry"]["instructions"];
    assert_eq!(steps[5]["op"], json!({"check_element":0}));
    assert_eq!(steps[7]["op"], json!({"set_element":0}));
    // The remaining instructions still leave an i64 index and value on the stack.
    let mut unchecked = steps.clone();
    unchecked.as_array_mut().unwrap().remove(5);
    reject_edits(&vm, &[("/entry/instructions", unchecked)]);
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/4/op", json!({"bool":true})),
            ("/entry/instructions/5/op", json!({"set_element":0})),
            ("/entry/instructions/5/origin/1/end", json!(29)),
            ("/entry/instructions/6/op", json!({"negate":"i64"})),
            ("/entry/instructions/6/op", json!({"bool":false})),
            ("/entry/instructions/7/origin/0", json!(12)),
            ("/entry/instructions/7/op", json!({"check_element":0})),
        ],
    );
    let (_, vm) = images("mut a:[i64;1]=[1];mut b:[i64;1]=[2];a[0]=b[0];");
    let write = vm["entry"]["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .position(|s| s["op"]["set_element"] == 0)
        .unwrap();
    reject_edits(
        &vm,
        &[(
            &format!("/entry/instructions/{write}/op/set_element"),
            json!(1),
        )],
    );
}

#[test]
fn signatures_require_fixed_array_support_even_without_an_array_literal() {
    let (ir, vm) = images("fn size(a:[i64;2])->i64{return array_len(a);}");
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(11)),
            (
                "/functions/0/signature/parameters/0/binding/ty/length",
                json!(65),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(6)),
            ("/functions/0/body/slots/0/ty/length", json!(65)),
        ],
    );
}

#[test]
fn shared_for_in_origins_do_not_allow_skipping_the_cursor_update() {
    let (_, vm) = images("a:[i64;2]=[4,5];for(n:i64 in a){continue;}");
    let steps = vm["entry"]["instructions"].as_array().unwrap();
    let next = steps
        .iter()
        .position(|s| s["op"].get("continue").is_some())
        .unwrap();
    let test = steps
        .iter()
        .position(|s| s["op"].get("for").is_some())
        .unwrap();
    let exit = steps[test]["op"]["for"].as_u64().unwrap() as usize;
    let head = steps[exit - 1]["op"]["jump"].as_u64().unwrap() as usize;
    assert_eq!(steps[next]["op"]["continue"], next + 1);
    assert_eq!(steps[head - 1]["origin"][1], steps[test]["origin"][1]);
    reject_edits(
        &vm,
        &[
            (
                &format!("/entry/instructions/{next}/op/continue"),
                json!(head),
            ),
            (
                &format!("/entry/instructions/{next}/op/continue"),
                json!(next + 2),
            ),
            (
                &format!("/entry/instructions/{}/op/jump", exit - 1),
                json!(head - 2),
            ),
        ],
    );
}
