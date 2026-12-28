use super::*;

#[test]
fn helper_calls_allow_shared_targets_and_reject_cycles_and_unknown_ids() {
    use crate::ir::image::functions::check_helper_calls;
    let valid = [vec![1, 2, 1], vec![3], vec![3], vec![]];
    assert_eq!(check_helper_calls(&valid), Ok(()));
    for calls in [
        vec![vec![0]],
        vec![vec![usize::MAX]],
        vec![vec![], vec![2], vec![1]],
    ] {
        assert_eq!(
            check_helper_calls(&calls),
            Err("recursive or unknown helper call")
        );
    }
    let mut chain: Vec<_> = (1..function_limit(MAX_IR_FORMAT))
        .map(|id| vec![id])
        .collect();
    chain.push(vec![]);
    assert_eq!(check_helper_calls(&chain), Ok(()));
    chain.last_mut().unwrap().push(1);
    assert_eq!(
        check_helper_calls(&chain),
        Err("recursive or unknown helper call")
    );
}

#[test]
fn overflow_in_called_function_preserves_prior_output_and_callee_origin() {
    let (image, original) = compiled(
        "fn next(value: i64) -> i64 {\n    return value + 1;\n}\nprint(7);\nprint(next(9223372036854775807));\nprint(9);",
    );
    let (restored, sources, limit) = reload_file("call-overflow", &image);
    assert_eq!(restored, original);
    let failure = ir_executor::run_with_call_limit(&restored, limit).unwrap_err();
    assert_eq!(
        failure,
        ir_executor::run_with_call_limit(&original, limit).unwrap_err()
    );
    assert_eq!(failure.output(), "7\n");
    let stop = failure.runtime_failure().unwrap();
    assert_eq!(stop.code.name(), "integer-overflow");
    let (file, pos) = sources.resolve(stop.span).unwrap();
    assert_eq!((file.name(), pos.line(), pos.column()), ("sum.ceru", 2, 12));
    assert_eq!(sources.slice(stop.span), Some("value + 1"));
}

#[test]
fn loaded_calls_use_the_saved_depth_limit() {
    let (image, original) =
        compiled("fn again(x: i64) -> i64 { return again(x); }\nprint(7); print(again(1));");
    let (restored, _, limit) = reload_file("recursive-call", &image);
    assert_eq!(limit.get(), 3);
    let stop = ir_executor::run_with_call_limit(&restored, limit).unwrap_err();
    assert!(stop.call_failure().is_some());
    assert_eq!(stop.output(), "7\n");
    assert_eq!(
        stop,
        ir_executor::run_with_call_limit(&original, limit).unwrap_err()
    );
}

#[test]
fn check_call_signatures_and_function_scopes_before_execution() {
    use serde_json::json;
    let (image, _) = compiled(NEXT);
    let original = serde_json::to_value(image).unwrap();
    let parameter = &original["functions"][0]["signature"]["parameters"][0]["binding"];
    for (field, invalid, reason) in [
        ("/format_version", json!(3), "functions require format 4"),
        ("/functions/0/signature/id", json!(1), "invalid function id"),
        (
            "/entry/top_level/0/op/print_i64/op/call/id",
            json!(1),
            "unknown function id",
        ),
        (
            "/entry/top_level/0/op/print_i64/op/call/name",
            json!("other"),
            "function name mismatch",
        ),
        (
            "/entry/top_level/0/op/print_i64/op/call/arguments",
            json!([]),
            "argument count mismatch",
        ),
        (
            "/entry/top_level/0/op/print_i64/op/call/arguments/0/op",
            json!({"bool": true}),
            "expression type mismatch",
        ),
        (
            "/entry/top_level/0/op/print_i64/op/call/result",
            json!("bool"),
            "call result type mismatch",
        ),
        (
            "/functions/0/body/0/op/return/op",
            json!({"bool": true}),
            "expression type mismatch",
        ),
        (
            "/functions/0/body",
            json!([]),
            "function may finish without returning",
        ),
        (
            "/entry/top_level/0/op/print_i64/op/call/arguments/0/op",
            json!({"read":parameter}),
            "unknown binding id",
        ),
        (
            "/functions/0/signature/parameters/0/span/file",
            json!(2),
            "invalid source reference or UTF-8 span",
        ),
        (
            "/entry/top_level/0/op",
            json!({"return":original["entry"]["top_level"][0]["op"]["print_i64"]}),
            "return outside function",
        ),
    ] {
        let mut damaged = original.clone();
        *damaged.pointer_mut(field).unwrap() = invalid;
        assert_eq!(
            load(serde_json::to_vec(&damaged).unwrap().as_slice()).unwrap_err(),
            reason,
            "{field}"
        );
    }
}
