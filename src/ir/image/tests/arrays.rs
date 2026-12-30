use super::*;
use serde_json::json;

#[test]
fn array_empty_requires_a_literal_zero_without_an_initialization_loop() {
    let (ir, vm) = images("a: = array_empty::<i64>(); print(array_len(a));");
    reject_edits(
        &ir,
        &[(
            "/functions/0/body/0/op/bind/value/op/allocate/length/op/i64",
            json!(1),
        )],
    );
    reject_edits(
        &vm,
        &[("/functions/0/body/instructions/0/op/i64", json!(1))],
    );
}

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

#[test]
fn nested_array_copy_must_initialize_every_element_in_the_same_block() {
    let (ir, _) = images(r#"if true {print(array_copy(["x","y"]));}"#);
    let block = "/entry/top_level/0/op/if/then_body";
    let index = ir
        .pointer(block)
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .position(|s| s.pointer("/op/bind/value/op/allocate").is_some())
        .unwrap();
    let cycle = format!("{block}/{}/op/for", index + 1);
    reject_edits(
        &ir,
        &[
            (
                &format!("{cycle}/initializer/op/bind/value/op/i64"),
                json!(1),
            ),
            (
                &format!("{cycle}/condition/op/less_i64/1/op"),
                json!({"i64":1}),
            ),
        ],
    );
}

#[test]
fn dynamic_array_must_be_filled_before_use_and_freed_by_the_last_owner() {
    let (a, b) = images("a:[i64]=array_copy([1,2]);print(a[1]);");
    assert_eq!(a["format_version"], 16);
    assert_eq!(b["vm_format_version"], 11);
    reject_edits(
        &a,
        &[
            ("/format_version", json!(15)),
            ("/entry/top_level/0/id", json!(512)),
            (
                "/functions/0/body/5/op/bind/value/op/allocate/element",
                json!("u8"),
            ),
            (
                "/functions/0/body/5/op/bind/value/op/allocate/length/op",
                json!({"i64":1}),
            ),
            (
                "/functions/0/body/6/op/for/initializer/op/bind/value/op/i64",
                json!(1),
            ),
            (
                "/functions/0/body/6/op/for/condition/op/less_i64/1/op",
                json!({"i64":1}),
            ),
            (
                "/functions/0/body/6/op/for/update/op/assign/value/op/add_i64/1/op/i64",
                json!(2),
            ),
            (
                "/functions/0/body/6/op/for/body/6/op",
                json!({"print_i64":a["functions"][0]["body"][6]["op"]["for"]["body"][6]["op"]["initialize"][1]}),
            ),
            (
                "/functions/1/body/0/op/if/condition/op",
                json!({"bool":true}),
            ),
            (
                "/functions/1/body/0/op/if/then_body/0/op/for/initializer/op/bind/value/op",
                json!({"i64":0}),
            ),
        ],
    );
    reject_edits(
        &b,
        &[
            ("/vm_format_version", json!(10)),
            ("/entry/instructions/0/origin/0", json!(512)),
            ("/functions/0/body/instructions/17/op/allocate", json!("u8")),
            ("/functions/0/body/instructions/19/op/i64", json!(1)),
            ("/functions/0/body/instructions/22/op/load", json!(0)),
            ("/functions/0/body/instructions/45/op/i64", json!(2)),
            (
                "/functions/0/body/instructions/24/op/for",
                json!(usize::MAX),
            ),
            (
                "/functions/1/body/instructions/2/op/jump_if_false",
                json!(15),
            ),
            ("/functions/1/body/instructions/11/op/i64", json!(0)),
            ("/functions/1/body/instructions/16/op", json!("last_owner")),
        ],
    );
}

#[test]
fn append_needs_space_for_one_more_element() {
    let (a, b) = images("a:[i64]=array_append([1],2);print(a[1]);");
    let mut body = a["functions"][0]["body"].as_array().unwrap().clone();
    assert!(body.remove(7)["op"].get("initialize").is_some());
    reject_edits(
        &a,
        &[
            (
                "/functions/0/body/4/op/bind/value/op/allocate/length/op/add_i64/1/op/i64",
                json!(0),
            ),
            ("/functions/0/body", Json::Array(body)),
        ],
    );
    let mut steps = b["functions"][0]["body"]["instructions"]
        .as_array()
        .unwrap()
        .clone();
    let last = steps.iter().rposition(|s| s["op"] == "initialize").unwrap();
    steps.drain(last - 2..=last);
    reject_edits(
        &b,
        &[("/functions/0/body/instructions", Json::Array(steps))],
    );
}

#[test]
fn borrowed_append_counts_the_exact_checked_window() {
    let (ir, vm) = images(
        "fn add(borrow a:[i64])->[i64] { return array_append(a, 4); }
         x: = array_copy([1,2,3]);
         print(add(borrow x[1 .. 3]));",
    );
    // Both bounds have the right type. Reading the end twice would turn
    // a nonempty slice into an empty one even after a valid range check.
    let count = "/functions/3/body/11/op/bind/value/op/binary";
    let read = ir.pointer(&format!("{count}/operands/0/op/read")).unwrap();
    reject_edits(
        &ir,
        &[
            (&format!("{count}/operands/1/op/read"), read.clone()),
            (&format!("{count}/operator"), json!("add")),
        ],
    );
    let steps = "/functions/3/body/instructions";
    let load = vm.pointer(&format!("{steps}/29/op/load")).unwrap();
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/30/op/load"), load.clone()),
            (&format!("{steps}/31/op/binary/operator"), json!("add")),
        ],
    );
}

#[test]
fn unfinished_array_cannot_be_its_own_copy_source() {
    let (a, b) = images("a:[i64]=array_copy([1,2]);b:=array_append(a,3);print(b[2]);");
    let ops = a["functions"][1]["body"].as_array().unwrap();
    let loop_id = ops
        .iter()
        .position(|s| s["op"].get("for").is_some())
        .unwrap();
    let result = ops[loop_id - 1]["op"]["bind"]["declaration"].clone();
    assert!(result.is_object());
    // Both variables have type [i64]. A type check alone cannot catch the change.
    reject_edits(
        &a,
        &[(
            &format!("/functions/1/body/{loop_id}/op/for/body/0/op/bind/value/op/read"),
            result,
        )],
    );
    let steps = b["functions"][1]["body"]["instructions"]
        .as_array()
        .unwrap();
    let head = steps
        .iter()
        .position(|i| i["op"].get("for").is_some())
        .unwrap()
        + 1;
    let allocate = steps
        .iter()
        .position(|s| s["op"].get("allocate").is_some())
        .unwrap();
    let dst = steps[allocate + 1]["op"]["store"].clone();
    assert!(dst.is_number());
    assert_ne!(steps[head]["op"]["load"], dst);
    reject_edits(
        &b,
        &[(
            &format!("/functions/1/body/instructions/{head}/op/load"),
            dst,
        )],
    );
}

#[test]
fn each_image_size_limit_requires_the_matching_operations() {
    for (src, limit) in [
        ("print(1);", LEGACY_BYTES),
        ("a:[bool]=array_copy([true]);print(a[0]);", DYNAMIC_BYTES),
        ("print([true]);", DISPLAY_BYTES),
        ("print([[true]]);", WIDE_BYTES),
        ("print(u8(0));", WIDE_BYTES),
    ] {
        let (a, b) = images(src);
        for image in [a, b] {
            let vm = image.get("vm_format_version").is_some();
            let accepts = |bytes: &[u8]| {
                if vm {
                    load_vm(bytes).is_ok()
                } else {
                    load_ir(bytes).is_ok()
                }
            };
            let mut bytes = serde_json::to_vec(&image).unwrap();
            bytes.resize(limit, b' ');
            assert!(accepts(&bytes));
            bytes.push(b' ');
            assert!(!accepts(&bytes));
        }
    }
}
