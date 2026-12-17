use super::*;
use serde_json::json;

const MATRIX: &str = "mut m: [[i64; 2];2] = [[1,2],[3,4]];m[1][0]=5;print(m[1][0]);print(m);";

#[test]
fn rows_preserve_dimensions_and_require_each_index_check_in_source_order() {
    let (ir, vm) = images(MATRIX);
    assert_eq!(ir["format_version"], 20);
    assert_eq!(vm["vm_format_version"], 15);
    let path = "/entry/top_level/1/op/set_element";
    assert_eq!(
        ir.pointer(path).unwrap()["rest"][0]["index"]["op"]["i64"],
        0
    );
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(19)),
            (&format!("{path}/rest"), json!([])),
            (&format!("{path}/rest/0/range/start"), json!(38)),
            (&format!("{path}/rest/0/index/op"), json!({"bool": false})),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(14)),
            ("/entry/instructions/11/op/check_path/depth", json!(1)),
            (
                "/entry/instructions/11/op/check_path/depth",
                json!(usize::MAX),
            ),
            ("/entry/instructions/11/origin/0", json!(9)),
            ("/entry/instructions/11/origin/1/start", json!(39)),
            ("/entry/instructions/11/op/check_path/slot", json!(1)),
            ("/entry/instructions/13/op/set_path/depth", json!(3)),
            ("/entry/instructions/13/op", json!({"set_element":0})),
        ],
    );
    for (image, key) in [
        (&ir, "/entry/top_level/0/op/bind/declaration/ty/element"),
        (&vm, "/entry/slots/0/ty/element"),
    ] {
        for dims in [
            json!([]),
            json!([0]),
            json!([65]),
            json!([null]),
            json!([1, 1, 1, 1, 1, 1, 1, 1]),
        ] {
            reject_edits(image, &[(key, json!({"leaf":"i64", "dimensions":dims}))]);
        }
    }
}

#[test]
fn component_counts_are_bounded_before_expanding_ir_types() {
    let shape = |dims: Json| {
        serde_json::from_value::<Fixed>(json!({
            "element":{"leaf":"i64", "dimensions":dims},"length":64
        }))
        .is_ok()
    };
    assert!(shape(json!([64])));
    assert!(!shape(json!([64, 2])));
    assert!(shape(json!([64, null, 64, 64])));
    assert!(!shape(json!([null, 64, 64, 2])));
    assert!(shape(json!([1, 1, 1, 1, 1, 1, 1])));
    assert!(!shape(json!([1, 1, 1, 1, 1, 1, 1, 1])));
    assert!(!shape(json!([0])));
    assert!(!shape(json!([65])));
}

#[test]
fn releases_must_follow_the_checked_row_and_column() {
    let (ir, vm) = images(
        r#"mut m: [[string; 1];1] = [[concat("x","y")]];copy:=m;m[0][0]=concat("a","b");print(m[0][0]);print(copy[0][0]);"#,
    );
    let old = ir
        .pointer("/entry/top_level/6/op/set_element/value/op/call/arguments/0/op/index")
        .unwrap();
    // Both slots contain zero. Reusing the other slot would pass a value-only test.
    reject_edits(
        &ir,
        &[
            (
                "/entry/top_level/6/op/set_element/value/op/call/arguments/0/op/index/1/op/read",
                old[0]["op"]["index"][1]["op"]["read"].clone(),
            ),
            ("/functions/3/signature/helper", json!("release")),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/24/op/load", json!(4)),
            ("/entry/instructions/26/op/load", json!(2)),
            ("/functions/3/helper", json!("release")),
        ],
    );
}

#[test]
fn a_partial_row_must_not_escape_or_skip_its_counted_loop() {
    let (ir, vm) =
        images("mut m:[[i64]]=array_copy([array_copy([1,2,3])]);m[0][1]=8;print(m[0][1]);");
    let inner = "/functions/0/body/12/op/for/body/9/op/for";
    reject_edits(
        &ir,
        &[
            (
                &format!("{inner}/initializer/op/bind/value/op/i64"),
                json!(1),
            ),
            (
                &format!("{inner}/update/op/assign/value/op/add_i64/1/op/i64"),
                json!(0),
            ),
            (
                "/functions/0/body/12/op/for/body/8/op/bind/mutable",
                json!(true),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/functions/0/body/instructions/102/op/i64", json!(1)),
            ("/functions/0/body/instructions/107/op/for", json!(135)),
            ("/functions/0/body/instructions/131/op/jump", json!(68)),
            ("/functions/0/body/instructions/132/op/load", json!(24)),
        ],
    );
}

#[test]
fn nested_displays_preserve_the_single_outer_newline() {
    for code in [
        r#"print([["x"]]);"#,
        "mut m:[[[i64; 1];1];1]=[[[1]]];m[0][0][0]=3;print(m);",
        "mut m:[[i64];1]=[array_copy([8])];m[0][0]=7;print(m);",
        "mut m:[[i64;2]]=array_copy([[1,2]]);m[0][0]=7;print(m);",
        "mut m:[[i64]]=array_copy([array_copy([1])]);m[0]=array_copy([4,5]);print(m);",
        "fn first(a:[[i64;2];2])->[i64;2]{return a[0];}print(first([[3,5],[7,9]]));",
        "mut a: [[bool;1];1]=[[false]];a[0][0]=true||1/0==0;print(a);",
    ] {
        images(code);
    }
}

#[test]
fn row_copy_and_slot_open_must_stay_inside_the_capacity_guard() {
    let (ir, vm) = images(
        "mut a: [[i64]]=array_copy([array_copy([1])]);item: = array_copy([2]);array_reserve(a, 3);print(array_try_push(a, item));print(a);",
    );
    let body = "/entry/top_level/6/op/if/then_body";
    reject_edits(
        &ir,
        &[
            (
                &format!("{body}/4/op/for/initializer/op/bind/value/op/i64"),
                json!(1),
            ),
            (
                &format!("{body}/6/op/initialize/1/op/read"),
                ir.pointer(&format!("{body}/0/op/bind/declaration"))
                    .unwrap()
                    .clone(),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/19/op/jump_if_false", json!(66)),
            ("/entry/instructions/41/op/for", json!(68)),
            ("/entry/instructions/69/op/load", json!(3)),
        ],
    );
}

#[test]
fn array_size_limits_apply_to_the_operations_even_with_a_new_version_number() {
    let (mut ir, mut vm) = images("print(1);");
    ir["format_version"] = json!(20);
    vm["vm_format_version"] = json!(15);
    for image in [ir, vm] {
        let mut bytes = serde_json::to_vec(&image).unwrap();
        bytes.resize(MAX_SOURCE_BYTES + 1, b' ');
        if image.get("vm_format_version").is_some() {
            assert_eq!(load_vm(&bytes[..]).err(), Some("image too large"));
        } else {
            assert_eq!(load_ir(&bytes[..]).err(), Some("image too large"));
        }
    }
}
