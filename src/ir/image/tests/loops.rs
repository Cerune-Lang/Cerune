use super::*;
use serde_json::json;

#[test]
fn loop_control_needs_an_enclosing_loop_and_the_new_format() {
    let (ir, vm) = images("while false {continue;}print(true);");
    assert_eq!(ir["format_version"], 10);
    assert_eq!(vm["vm_format_version"], 5);
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(9)),
            ("/entry/top_level/0/op", json!("break")),
            ("/entry/top_level/1/op", json!("continue")),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(4)),
            ("/entry/instructions/2/op/continue", json!(1)),
            ("/entry/instructions/3/op", json!({"break":5})),
        ],
    );
    let (ir, vm) = images("while false {print(1);}");
    assert_eq!(ir["format_version"], 6);
    assert_eq!(vm["vm_format_version"], 1);
}

#[test]
fn validate_for_clauses_even_if_break_always_skips_the_update() {
    let (ir, vm) = images("for(mut i:i64=0;i<2;i=i+1){break;}print(7);");
    let binding =
        &ir["entry"]["top_level"][0]["op"]["for"]["initializer"]["op"]["bind"]["declaration"];
    assert!(!binding.is_null());
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(9)),
            (
                "/entry/top_level/0/op/for/initializer/op",
                json!("continue"),
            ),
            ("/entry/top_level/0/op/for/condition/op", json!({"i64":0})),
            ("/entry/top_level/0/op/for/update/op", json!("break")),
            (
                "/entry/top_level/0/op/for/update/op/assign/value/op",
                json!({"bool":true}),
            ),
            (
                "/entry/top_level/1/op/print_i64/op",
                json!({"read":binding}),
            ),
        ],
    );
    // 0..2 initialize, 2..6 test, 6 break, 7..11 update, 11 back edge, 12..15 print and halt.
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(4)),
            ("/entry/instructions/5/op/for", json!(usize::MAX)),
            ("/entry/instructions/5/op/for", json!(6)),
            ("/entry/instructions/6/op/break", json!(7)),
            ("/entry/instructions/6/op", json!({"continue":2})),
            ("/entry/instructions/7/op", json!({"load":23})),
            ("/entry/instructions/8/op", json!({"bool":true})),
            ("/entry/instructions/10/op", json!({"store":0})),
            ("/entry/instructions/11/op/jump", json!(0)),
            ("/entry/instructions/12/op", json!({"load":0})),
        ],
    );
}

#[test]
fn update_does_not_see_a_body_local_even_when_the_body_always_initializes_it() {
    let (ir, vm) = images("for(mut i:i64=0;i<2;i=i+1){local:i64=1;continue;}");
    let local = &ir["entry"]["top_level"][0]["op"]["for"]["body"][0]["op"]["bind"]["declaration"];
    assert_eq!(local["name"], "local");
    reject_edits(
        &ir,
        &[(
            "/entry/top_level/0/op/for/update/op/assign/value/op",
            json!({"read":local}),
        )],
    );
    let steps = &vm["entry"]["instructions"];
    assert_eq!(steps[8]["op"]["continue"], 9);
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/8/op/continue", json!(2)),
            ("/entry/instructions/8/op/continue", json!(10)),
            ("/entry/instructions/9/op/load", json!(1)),
        ],
    );
}

#[test]
fn transfers_must_stay_with_the_innermost_loop() {
    let (_, vm) = images("while true {while false {if true {continue;} break;} break;}");
    let steps = &vm["entry"]["instructions"];
    assert_eq!(steps[6]["op"]["continue"], 2);
    assert_eq!(steps[7]["op"]["break"], 8);
    assert_eq!(steps[8]["op"]["break"], 9);
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/6/op/continue", json!(0)),
            ("/entry/instructions/7/op/break", json!(9)),
            ("/entry/instructions/8/op/break", json!(8)),
            ("/entry/instructions/5/op/jump_if_false", json!(9)),
            ("/entry/instructions/3/op/jump_if_false", json!(9)),
        ],
    );
}

#[test]
fn a_branch_cannot_jump_past_the_initializer() {
    let (_, vm) = images("mut i:i64=0;if true {for(i=0;i<1;i=i+1){print(i);}}");
    // Branch into the loop body. The slot already has a value before the if.
    let mut changed = vm;
    changed["entry"]["instructions"][3]["op"]["jump_if_false"] = json!(10);
    let bytes = serde_json::to_vec(&changed).unwrap();
    assert_eq!(
        load_vm(bytes.as_slice()).unwrap_err(),
        "jump crosses loop body"
    );
}

#[test]
fn the_range_check_ends_before_the_borrowed_cursor_initializer() {
    let (_, vm) = images(include_str!(
        "../../../../examples/dynamic_arrays/borrowed_range.ceru"
    ));
    let code = vm["entry"]["instructions"].as_array().unwrap();
    let check = code.iter().position(|i| i["op"] == "range_check").unwrap();
    let end = code[check]["origin"][1]["end"].as_u64().unwrap();
    let mut late = code.clone();
    late.swap(check, check + 1);
    reject_edits(
        &vm,
        &[
            (
                &format!("/entry/instructions/{check}/origin/1/end"),
                json!(end - 1),
            ),
            ("/entry/instructions", json!(late)),
            (
                &format!("/entry/instructions/{}/op", check + 1),
                json!("range_check"),
            ),
        ],
    );
}
