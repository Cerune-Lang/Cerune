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
