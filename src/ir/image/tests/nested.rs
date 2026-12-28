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
fn copying_fixed_rows_preserves_each_allocation_and_failure_site() {
    use crate::runtime::array_heap::{ArrayCounts, count_array_ops};

    let depth = NonZeroU32::new(128).unwrap();
    let rows = (
        "mut row:[[i64];2]=[array_copy([2]),array_copy([3])];",
        "[[2], [3]]",
        "[[9], [3]]",
    );
    let nested = (
        "mut row:[[[i64];2];2]=[[array_copy([2]),array_copy([3])],[array_copy([4]),array_copy([5])]];",
        "[[[2], [3]], [[4], [5]]]",
        "[[[2], [9]], [[4], [5]]]",
    );
    // Each nonempty row needs eight bytes. Replacing a row allocates the
    // new one before releasing the old one, while editing an item does not.
    for ((init, before, after), write, limit, stop) in [
        (rows, "row[0][0]=9;", 31, Some((3, 7, "row"))),
        (rows, "row[0][0]=9;", 32, None),
        (
            rows,
            "row[0]=array_copy([9]);",
            39,
            Some((4, 8, "array_copy([9])")),
        ),
        (rows, "row[0]=array_copy([9]);", 40, None),
        (nested, "row[0][1][0]=9;", 63, Some((3, 7, "row"))),
        (nested, "row[0][1][0]=9;", 64, None),
        (
            nested,
            "row[0][1]=array_copy([9]);",
            71,
            Some((4, 11, "array_copy([9])")),
        ),
        (nested, "row[0][1]=array_copy([9]);", 72, None),
    ] {
        let code = format!("{init}\nprint(row);\ncopy:=row;\n{write}\nprint(copy);print(row);");
        let map = SourceMap::with_anonymous("rows.ceru", code);
        let file = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
        let mut original = crate::compile_source_to_ir(file).unwrap();
        original.array_heap_limit = limit;
        let bytecode = crate::bytecode::lower(&original).unwrap();
        let ir = save_ir(&original, file, depth).unwrap();
        let vm = save_vm(&original, file, depth).unwrap();
        let ir = load_ir(&ir[..]).unwrap();
        let vm = load_vm(&vm[..]).unwrap();
        let (result, counts) = count_array_ops(|| ir_executor::run(ir.program()));
        let (machine, vm_counts) = count_array_ops(|| crate::run_bytecode(vm.program()));
        assert_eq!(result, ir_executor::run(&original));
        assert_eq!(machine, crate::run_bytecode(&bytecode));
        assert_eq!(counts, vm_counts);
        if let Some((line, column, expression)) = stop {
            let error = result.unwrap_err();
            let vm_error = machine.unwrap_err();
            assert_eq!(error.output(), format!("{before}\n"));
            assert_eq!(vm_error.vm_error().output(), error.output());
            let failure = error.runtime_failure().unwrap();
            assert_eq!(vm_error.runtime_failure(), Some(failure));
            assert_eq!(failure.code.name(), "allocation-limit-exceeded");
            let (_, pos) = map.resolve(failure.span).unwrap();
            assert_eq!((pos.line(), pos.column()), (line, column));
            assert_eq!(map.slice(failure.span), Some(expression));
        } else {
            let expected = format!("{before}\n{before}\n{after}\n");
            assert_eq!(result.unwrap(), expected);
            assert_eq!(machine.unwrap(), expected);
            let allocations = (limit / 8) as usize;
            assert_eq!(
                counts,
                ArrayCounts {
                    allocations,
                    retains: 0,
                    releases: allocations,
                    frees: allocations,
                }
            );
        }
    }
}

#[test]
fn fixed_row_copies_must_finish_each_row_before_advancing() {
    let (ir, vm) = images("row:[[i64];2]=[array_copy([2]),array_copy([3])]; copy:=row;");
    let copy = &ir["entry"]["top_level"][1]["op"]["bind"]["value"]["op"]["call"]["id"];
    let body = format!("/functions/{copy}/body");
    let outer = format!("{body}/2/op/for");
    let rows = format!("{outer}/body");
    let row = ir.pointer(&rows).unwrap();
    let borrowed = &row[0]["op"]["bind"]["declaration"];
    let length = &row[2]["op"]["bind"]["declaration"];
    let partial = &row[3]["op"]["bind"]["declaration"];
    reject_edits(
        &ir,
        &[
            (
                &format!("{outer}/initializer/op/bind/value/op/i64"),
                json!(1),
            ),
            (&format!("{outer}/condition/op/less_i64/1/op/i64"), json!(1)),
            (
                &format!("{outer}/update/op/assign/value/op/add_i64/1/op/i64"),
                json!(2),
            ),
            (
                &format!("{rows}/4/op/for/body/2/op/bind/value/op/i64"),
                json!(1),
            ),
            (
                &format!("{rows}/4/op/for/body/5/op/bind/value/op"),
                json!({"i64": 99}),
            ),
            // All three substituted reads have the expected type.
            (
                &format!("{rows}/4/op/for/body/0/op/bind/value/op/read"),
                partial.clone(),
            ),
            (
                &format!("{rows}/5/op/set_element/index/op/read"),
                length.clone(),
            ),
            (
                &format!("{rows}/5/op/set_element/value/op/read"),
                borrowed.clone(),
            ),
        ],
    );

    let steps = format!("{body}/instructions");
    // Slot 3 counts rows. The inner loop fills slot 6 from slot 4.
    // Only the complete copy may be stored at the current index.
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/4/op/i64"), json!(1)),
            (&format!("{steps}/7/op/i64"), json!(1)),
            (&format!("{steps}/34/op/load"), json!(6)),
            (&format!("{steps}/38/op/i64"), json!(1)),
            (&format!("{steps}/48/op"), json!({"i64": 99})),
            (&format!("{steps}/51/op/load"), json!(5)),
            (&format!("{steps}/58/op/load"), json!(5)),
            (&format!("{steps}/60/op/load"), json!(4)),
            (&format!("{steps}/63/op/i64"), json!(2)),
            (&format!("{steps}/33/op/for"), json!(62)),
            (&format!("{steps}/66/op/jump"), json!(30)),
        ],
    );
}

#[test]
fn nested_fixed_row_copies_match_the_parent_cursor_and_finish_before_writeback() {
    let (ir, vm) = images("row:[[[i64];1];1]=[[array_copy([2])]]; copy:=row;");
    let copy = &ir["entry"]["top_level"][1]["op"]["bind"]["value"]["op"]["call"]["id"];
    let body = format!("/functions/{copy}/body");
    let outer = format!("{body}/2/op/for");
    let inner = format!("{outer}/body/1/op/for");
    let cursor = ir
        .pointer(&format!("{outer}/initializer/op/bind/declaration"))
        .unwrap();
    let borrowed = ir
        .pointer(&format!("{inner}/body/0/op/bind/declaration"))
        .unwrap();
    reject_edits(
        &ir,
        &[
            (&format!("{outer}/condition/op/less_i64/1/op/i64"), json!(0)),
            (&format!("{inner}/condition/op/less_i64/1/op/i64"), json!(0)),
            (&format!("{outer}/body/0/op/bind/mutable"), json!(false)),
            (
                &format!("{inner}/body/5/op/set_element/index/op/read"),
                cursor.clone(),
            ),
            (
                &format!("{inner}/body/5/op/set_element/value/op/read"),
                borrowed.clone(),
            ),
        ],
    );

    let steps = format!("{body}/instructions");
    // Slots 3 and 5 are distinct counters even when both dimensions are one.
    // The inner loop ends at 77, where the outer loop writes back slot 4.
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/7/op/i64"), json!(0)),
            (&format!("{steps}/10/op/load"), json!(1)),
            (&format!("{steps}/17/op/i64"), json!(0)),
            (&format!("{steps}/19/op/for"), json!(78)),
            (&format!("{steps}/21/op/load"), json!(3)),
            (&format!("{steps}/68/op/load"), json!(3)),
            (&format!("{steps}/70/op/load"), json!(6)),
            (&format!("{steps}/76/op/jump"), json!(6)),
            (&format!("{steps}/77/op/load"), json!(5)),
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
        bytes.resize(LEGACY_BYTES + 1, b' ');
        if image.get("vm_format_version").is_some() {
            assert_eq!(load_vm(&bytes[..]).err(), Some("image too large"));
        } else {
            assert_eq!(load_ir(&bytes[..]).err(), Some("image too large"));
        }
    }
}
