use super::*;
use serde_json::json;

#[test]
fn skipped_operands_still_require_valid_types_and_origins() {
    let (ir, vm) = images("print(false && true);");
    assert_eq!(ir["format_version"], 9);
    assert_eq!(vm["vm_format_version"], 4);
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(8)),
            (
                "/entry/top_level/0/op/print_bool/op/and_then/1/start",
                json!(7),
            ),
            (
                "/entry/top_level/0/op/print_bool/op/and_then/1/op",
                json!({"i64":1}),
            ),
        ],
    );
    // 0 false, 1 test, 2 RHS, 3 jump, 4 false, 5 print.
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(3)),
            ("/entry/instructions/1/op/and_then", json!(usize::MAX)),
            ("/entry/instructions/1/op/and_then", json!(3)),
            ("/entry/instructions/1/op", json!({"or_else":4})),
            ("/entry/instructions/1/op", json!({"jump_if_false":4})),
            ("/entry/instructions/1/origin/1/start", json!(7)),
            ("/entry/instructions/2/op", json!({"i64":1})),
            ("/entry/instructions/2/origin/1/start", json!(0)),
            ("/entry/instructions/2/origin/1/start", json!(7)),
            ("/entry/instructions/3/op/jump", json!(usize::MAX)),
            ("/entry/instructions/3/op/jump", json!(4)),
            ("/entry/instructions/3/origin/0", json!(63)),
            ("/entry/instructions/4/origin/1/end", json!(12)),
            ("/entry/instructions/4/op/bool", json!(true)),
        ],
    );
}

#[test]
fn outer_condition_uses_the_expression_id_even_when_two_ors_join_together() {
    let (ir, vm) = images("if true || (false || true) { print(1); }");
    let steps = &vm["entry"]["instructions"];
    assert_eq!(steps[9]["if_condition"], steps[1]["origin"][0]);
    assert_ne!(steps[9]["if_condition"], steps[8]["origin"][0]);
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/2/op/bool", json!(false)),
            ("/entry/instructions/3/op/jump", json!(8)),
            (
                "/entry/instructions/9/if_condition",
                steps[8]["origin"][0].clone(),
            ),
        ],
    );
    reject_edits(&ir, &[("/format_version", json!(8))]);
}

#[test]
fn a_statement_cannot_jump_to_the_middle_of_a_short_circuit() {
    let (_, mut vm) = images("if true {print(true && false);}");
    vm["entry"]["instructions"][1]["op"]["jump_if_false"] = json!(4);
    assert_eq!(
        load_vm(serde_json::to_vec(&vm).unwrap().as_slice()).unwrap_err(),
        "jump into short circuit"
    );
}

#[test]
fn rhs_cannot_borrow_a_previous_call_argument_even_if_the_join_types_match() {
    let (_, mut vm) = images(
        "fn id(x:bool)->bool{return x;}
        fn pick(a:bool,b:bool)->bool{return b;}
        print(pick(true,false && id(true)));",
    );
    // Swap the RHS literal and call. A stack-only check would let id pop
    // the first argument of pick and replace it with a bool of the same type.
    let steps = vm["entry"]["instructions"].as_array_mut().unwrap();
    steps.swap(3, 4);
    assert_eq!(
        load_vm(serde_json::to_vec(&vm).unwrap().as_slice()).unwrap_err(),
        "VM operand type mismatch"
    );
}

#[test]
fn skipped_string_lookups_do_not_stop_but_the_selected_one_does() {
    let (ir, vm) = images(
        r#"print(true || "x"[2] < 1u8);
        print(false && "x"[2] < 1u8);
        print(false || "x"[2] < 1u8);"#,
    );
    let ir = load_ir(serde_json::to_vec(&ir).unwrap().as_slice()).unwrap();
    let vm = load_vm(serde_json::to_vec(&vm).unwrap().as_slice()).unwrap();
    let error = ir_executor::run_with_call_limit(ir.program(), ir.call_depth_limit()).unwrap_err();
    let other = crate::vm::run_with_call_limit(vm.program(), vm.call_depth_limit()).unwrap_err();
    assert_eq!(error.output(), "true\nfalse\n");
    assert_eq!(error.output(), other.output());
    let other = crate::ExecutionError::from_vm_error(vm.program(), other);
    assert!(error.runtime_failure().is_some());
    assert_eq!(error.runtime_failure(), other.runtime_failure());
}
