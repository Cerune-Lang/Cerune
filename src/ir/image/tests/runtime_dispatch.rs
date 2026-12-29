use super::runtime_attempt::round_trip;
use crate::{ir_executor, vm};

#[test]
fn a_captured_threshold_selects_the_divisor_again_after_a_caught_stop() {
    let source = r#"import "std:runtime" as rt;

fn above(limit: i64) -> fn(i64) -> bool {
    return fn [limit: i64](value: i64) -> bool { return value > limit; };
}

fn report(keep: fn(i64) -> bool) -> void {
    count: i64 = if invoke(keep, 20) { 1 } else { 0 };
    match rt::attempt::<i64>(12 / count) {
        rt::result::Result::<i64, rt::Stop>::Ok { value: v } => { print(v); },
        rt::result::Result::<i64, rt::Stop>::Err { error: e } => { print(e.code); },
    }
}

report(above(20));
report(above(19));"#;
    let (_, ir, vm) = round_trip(source, 2);
    let expected = "division-by-zero\n12\n";
    assert_eq!(
        ir_executor::run_with_call_limit(ir.program(), ir.call_depth_limit()).unwrap(),
        expected
    );
    assert_eq!(
        vm::run_with_call_limit(vm.program(), vm.call_depth_limit()).unwrap(),
        expected
    );
}
