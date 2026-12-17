use super::*;

#[test]
fn capacity_and_try_push_round_trip() {
    for src in [
        include_str!("../../../../examples/dynamic_arrays/reserve_retry.ceru"),
        r#"mut a:[string]=array_copy(["a"]);array_reserve(a,2);print(array_try_push(a,concat("b","c")));print(a[1]);"#,
        "mut a:[i64]=array_copy([1]);print(array_try_push(a,2));",
        "a:[i64]=array_copy([1]);print(array_capacity(a));",
    ] {
        let (a, b) = images(src);
        assert_eq!(a["format_version"], 18);
        assert_eq!(b["vm_format_version"], 13);
    }
}

#[test]
fn loaders_require_the_same_array_from_capacity_check_through_store() {
    use serde_json::json;
    let (ir, vm) =
        images("mut a:[i64]=array_copy([1]);array_reserve(a,2);print(array_try_push(a,2));");
    let entry = &ir["entry"]["top_level"];
    let other = entry[0]["op"]["bind"]["declaration"].clone();
    assert!(other.is_object());
    // The read alias and original binding have identical types. The guard
    // and both writes must use the same live alias and the same source span.
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(17)),
            (
                "/entry/top_level/1/op/assign/value/op/reserve/1/op",
                json!({"bool":true}),
            ),
            (
                "/entry/top_level/4/op/bind/value/op/less_i64/1/op/capacity/op/read",
                other.clone(),
            ),
            (
                "/entry/top_level/5/op/if/condition/op",
                json!({"bool":true}),
            ),
            (
                "/entry/top_level/5/op/if/then_body/1/op/open_slot/op/read",
                other.clone(),
            ),
            (
                "/entry/top_level/5/op/if/then_body/2/op/initialize/0/op/read",
                other,
            ),
            ("/entry/top_level/5/op/if/then_body/1/start", json!(0)),
            (
                "/entry/top_level/5/op/if/then_body/2/op/initialize/1/op",
                json!({"i64":3}),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(12)),
            ("/entry/instructions/4/op/reserve", json!(1)),
            ("/entry/instructions/5/op", json!({"store":0})),
            ("/entry/instructions/11/op", json!({"capacity":"i64"})),
            ("/entry/instructions/12/op/load", json!(0)),
            ("/entry/instructions/13/op/capacity", json!("u8")),
            ("/entry/instructions/17/op/jump_if_false", json!(18)),
            ("/entry/instructions/17/if_condition", Json::Null),
            ("/entry/instructions/13/origin/1/start", json!(0)),
            ("/entry/instructions/20/op/load", json!(0)),
            ("/entry/instructions/22/op/load", json!(0)),
            ("/entry/instructions/23/op/load", json!(2)),
            ("/entry/instructions/24/origin/1/start", json!(0)),
        ],
    );
}

#[test]
fn push_must_refer_to_a_mutable_array_even_in_a_generated_helper() {
    use serde_json::json;
    for user in [
        "print(array_try_push(a,2));",
        "ok:=array_try_push(a,2);print(ok);",
    ] {
        let (ir, vm) = images(&format!("mut a:[i64]=array_copy([1]);{user}"));
        reject_edits(&ir, &[("/entry/top_level/0/op/bind/mutable", json!(false))]);
        reject_edits(&vm, &[("/entry/slots/0/mutable", json!(false))]);
    }
}

#[test]
fn reservation_cannot_move_the_contents_of_a_second_live_array() {
    use serde_json::json;
    let (ir, vm) = images(
        "mut a:[i64]=array_copy([1]);mut b:[i64]=array_copy([2]);array_reserve(a,2);print(a[0]);",
    );
    let b = ir["entry"]["top_level"][1]["op"]["bind"]["declaration"].clone();
    assert!(b.is_object());
    reject_edits(
        &ir,
        &[
            (
                "/entry/top_level/2/op/assign/value/op/reserve/0/op/read",
                b.clone(),
            ),
            ("/entry/top_level/2/op/assign/target", b),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/4/op/load", json!(1)),
            ("/entry/instructions/7/op/assign", json!(1)),
        ],
    );
}
