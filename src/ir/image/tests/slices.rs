use super::*;
use serde_json::json;

#[test]
fn borrowed_parameters_and_checked_windows_survive_both_readers() {
    let (ir, vm) = images(
        "fn first(borrow xs: [i64]) -> i64 { return xs[0]; }\na: [i64;3] = [10,20,30];\nprint(first(borrow a[1..3]));",
    );
    assert_eq!(ir["format_version"], 33);
    assert_eq!(vm["vm_format_version"], 28);
    let range = &ir["functions"][2]["body"][0]["op"]["range_check"];
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(32)),
            ("/functions/0/signature/parameters/0/borrow", Json::Null),
            ("/functions/0/signature/parameters/0/borrow/start", json!(0)),
            ("/functions/0/signature/parameters/1/span/start", json!(0)),
            (
                "/functions/0/signature/parameters/1/binding/name",
                json!("other"),
            ),
            (
                "/entry/top_level/1/op/bind/value/op/borrow_fixed/ty/length",
                json!(2),
            ),
            ("/entry/top_level/1/op/bind/borrowed", json!(false)),
            ("/functions/1/signature/helper", Json::Null),
            (
                "/functions/1/body/0/op/index_check/0/op/binary/operands/0/op/index/1/op/i64",
                json!(0),
            ),
            (
                "/functions/2/body/0/op/range_check/1/op",
                range[2]["op"].clone(),
            ),
            (
                "/functions/2/body/0/op",
                json!({"index_check":[range[0],range[1]]}),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(27)),
            ("/functions/0/body/slots/0/borrowed", json!(false)),
            ("/functions/0/body/slots/1/name", json!("other")),
            (
                "/entry/instructions/2/op/borrow_fixed/array/length",
                json!(2),
            ),
            ("/entry/instructions/2/op/borrow_fixed/slot", json!(1)),
            ("/entry/instructions/3/op", json!({"store":1})),
            ("/functions/1/helper", Json::Null),
            ("/functions/1/body/instructions/1/op/i64", json!(0)),
            ("/functions/2/body/instructions/7/op/load", json!(2)),
            ("/functions/2/body/instructions/11/op/load", json!(2)),
        ],
    );
}

#[test]
fn a_view_of_a_numeric_array_cannot_be_retained_as_owned_storage() {
    let mut state = owners::Owners::default();
    state.borrow_fixed(0, false).unwrap();
    assert!(state.bind(1, false, true).is_err());
}

#[test]
fn an_argument_cannot_take_the_owner_of_another_borrowed_argument() {
    for borrowed in [[true, false], [false, true]] {
        let mut state = owners::Owners::default();
        state.parameter(0, false);
        state.read(0).unwrap();
        state.bind(1, true, true).unwrap();
        for arg in borrowed {
            state.read(usize::from(arg)).unwrap();
        }
        assert!(state.call(None, borrowed.into_iter(), false).is_err());
    }
}

fn replay(code: &str, expected: &str, versions: (u16, u16)) -> (Json, Json) {
    let (ir, vm) = save(code);
    let source = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(
        (source.format_version(), machine.format_version()),
        versions
    );
    assert_eq!(ir_executor::run(source.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), expected);
    (
        serde_json::from_slice(&ir).unwrap(),
        serde_json::from_slice(&vm).unwrap(),
    )
}

#[test]
fn fixed_field_views_and_stop_capture_require_the_exact_format() {
    let code = r#"import "std:runtime" as rt;
        type Row { a: [i64; 2] }
        fn first(borrow cells: [i64]) -> i64 { return cells[0]; }
        row: Row = Row { a: [4, 5] };
        other: [i64; 2] = [6, 7];
        print(first(borrow row.a));
        result: = rt::attempt::<i64>(other[2]);
        match result {
            rt::result::Result::<i64, rt::Stop>::Ok { value: n } => { print(n); },
            rt::result::Result::<i64, rt::Stop>::Err { error: e } => { print(e.code); },
        }"#;
    let (ir, vm) = replay(code, "4\narray-index-out-of-bounds\n", (72, 65));
    reject_edits(&ir, &[("/format_version", json!(71))]);
    reject_edits(&vm, &[("/vm_format_version", json!(64))]);

    // Changing only the borrowed source leaves the older stop checks intact.
    let plain = code.replace("borrow row.a", "borrow other");
    let (ir, vm) = replay(&plain, "6\narray-index-out-of-bounds\n", (71, 64));
    reject_edits(&ir, &[("/format_version", json!(72))]);
    reject_edits(&vm, &[("/vm_format_version", json!(65))]);
}

#[test]
fn fixed_field_views_check_every_record_and_keep_the_owner_borrowed() {
    let (ir, vm) = replay(
        r#"type Neighbors { left: [i64; 2], right: [i64; 2] }
        type Graph { edges: Neighbors, label: string }
        fn first(borrow cells: [i64]) -> i64 { return cells[0]; }
        spare: Graph = Graph { edges: Neighbors { left: [1, 2], right: [3, 4] }, label: "a" };
        graph: Graph = Graph { edges: Neighbors { left: [5, 6], right: [8, 9] }, label: "b" };
        print(first(borrow graph.edges.right[1 .. 2]));
        print(first(borrow spare.edges.left));"#,
        "9\n1\n",
        (72, 65),
    );
    let ir_view = "/entry/top_level/2/4/bind/5/4/borrow_fixed_field";
    let vm_view = "/entry/instructions/4/2/borrow_fixed_field";
    // The owners have the same type, and so do both arrays in Neighbors.
    for (image, view) in [(&ir, ir_view), (&vm, vm_view)] {
        assert_eq!(
            image.pointer(view).unwrap()["path"],
            json!([
                {"record":1,"field":0,"name":"edges"},
                {"record":0,"field":1,"name":"right"}
            ])
        );
        reject_edits(
            image,
            &[
                (&format!("{view}/path"), json!([])),
                (&format!("{view}/path/0/record"), json!(0)),
                (&format!("{view}/path/1/record"), json!(1)),
                (&format!("{view}/path/1/field"), json!(0)),
                (&format!("{view}/path/1/name"), json!("left")),
                (&format!("{view}/array/length"), json!(3)),
                (&format!("{view}/array/element"), json!("bool")),
            ],
        );
    }
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(70)),
            (
                &format!("{ir_view}/root/id"),
                ir["entry"]["top_level"][0][4]["bind"][0].clone(),
            ),
            (&format!("{ir_view}/root/ty/record"), json!(0)),
            ("/entry/top_level/2/4/bind/3", json!(false)),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(63)),
            (&format!("{vm_view}/slot"), json!(0)),
            (&format!("{vm_view}/name"), json!("spare")),
            ("/entry/instructions/5/2", json!({"store":2})),
        ],
    );
}
