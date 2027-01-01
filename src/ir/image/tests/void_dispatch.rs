use super::*;
use crate::runtime::trace::Event;
use serde_json::json;

const VISITS: &str = r#"
    fn show(x: string) -> void { print(x); }
    fn visit(f: fn(string) -> void) -> void { invoke(f, concat("it", "em")); }
    for (mut i: = 0; i < 24; i = i + 1) {
        prefix: = concat("tag", "-");
        g: = fn [prefix: string](x: string) -> void { print(concat(prefix, x)); };
        visit(fn show);
        visit(g);
    }"#;

const EFFECTS: &str = "
    fn divide(a: i64, b: i64) -> void { print(9); print(a / b); }
    fn show(a: i64, b: i64) -> void { print(a * 10 + b); }
    fn choose(bad: bool) -> fn(i64, i64) -> void {
        print(6);
        if bad { return fn divide; }
        return fn show;
    }
    fn mark(n: i64) -> i64 { print(n); return n; }
    fn apply(bad: bool) -> void {
        invoke(choose(bad), mark(4), mark(0));
        print(8);
    }
    apply(false);
    apply(true);
    print(99);";

#[test]
fn a_single_nullary_target_returns_to_the_next_statement() {
    for (source, expected, versions) in [
        (
            "fn tick() -> void { print(1); } invoke(fn tick); print(2);",
            "1\n2\n",
            (IR_DIRECT_DISPATCH, VM_DIRECT_DISPATCH),
        ),
        (
            "f: = fn []() -> void { print(1); }; invoke(f); print(2);",
            "1\n2\n",
            (IR_DIRECT_DISPATCH, VM_DIRECT_DISPATCH),
        ),
        (
            r#"
        name: = concat("東", "京");
        f: = fn [name: string]() -> void { print(name); };
        invoke(f);
        print(3);"#,
            "東京\n3\n",
            (IR_FUNCTION_DISPATCH, VM_FUNCTION_DISPATCH),
        ),
    ] {
        let (ir, vm) = save(source);
        let ir = load_ir(&ir[..]).unwrap();
        let vm = load_vm(&vm[..]).unwrap();
        assert_eq!((ir.format_version(), vm.format_version()), versions);
        assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
        assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
    }
}

#[test]
fn a_void_dispatcher_must_call_the_only_referenced_target() {
    let (ir, vm) = images(
        "fn tick() -> void { print(1); }
         fn other() -> void { print(2); }
         invoke(fn tick);",
    );
    let call = "/functions/2/body/0/4/call";
    let mut wrong = ir.pointer(call).unwrap().clone();
    assert_eq!(wrong["name"], "tick");
    wrong["name"] = json!("other");
    wrong["id"] = json!(1);
    reject_edits(
        &ir,
        &[
            (call, wrong),
            ("/format_version", json!(IR_FUNCTION_DISPATCH)),
        ],
    );

    let steps = "/functions/2/body/instructions";
    let code = vm.pointer(steps).unwrap();
    assert_eq!(code.as_array().unwrap().len(), 2);
    assert_eq!(code[0][2]["call"]["function"], 0);
    assert_eq!(code[1][2]["return"], false);
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/0/2/call/function"), json!(1)),
            ("/vm_format_version", json!(VM_FUNCTION_DISPATCH)),
        ],
    );
}

#[test]
fn a_single_target_releases_the_first_string_before_the_second_call_stops() {
    let (mut ir, mut vm) = images(
        r#"
        fn show(s: string, n: i64) -> void { print(s); print(u8(n)); }
        invoke(fn show, concat("a", "b"), 7);
        invoke(fn show, concat("c", "d"), 256);
        print(99);"#,
    );
    // The two-byte limit fits "cd" only after the first call releases "ab".
    for image in [&mut ir, &mut vm] {
        image["string_heap_limit"] = json!(2);
    }
    let ir = load_ir(serde_json::to_vec(&ir).unwrap().as_slice()).unwrap();
    let vm = load_vm(serde_json::to_vec(&vm).unwrap().as_slice()).unwrap();
    assert_eq!(ir.format_version(), IR_DIRECT_DISPATCH);
    assert_eq!(vm.format_version(), VM_DIRECT_DISPATCH);

    let error = ir_executor::run(ir.program()).unwrap_err();
    let other = crate::run_bytecode(vm.program()).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(
        stop.code,
        crate::runtime::FailureCode::IntegerConversionOutOfRange
    );
    assert_eq!(ir.sources().slice(stop.span), Some("u8(n)"));
    assert_eq!(error.output(), "ab\n7\ncd\n");
    assert_eq!(other.runtime_failure(), Some(stop));
    assert_eq!(other.vm_error().output(), error.output());
}

#[test]
fn both_arms_release_their_arguments_and_the_captured_prefix() {
    // Every visit allocates the argument. Only the closure uses the prefix.
    // The loop needs both paths to clean up before the next iteration.
    let map = SourceMap::with_anonymous("visit.ceru", VISITS);
    let file = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
    let mut program = crate::compile_source_to_ir(file).unwrap();
    program.string_heap_limit = 32;
    let limit = NonZeroU32::new(2).unwrap();
    let ir = save_ir(&program, file, limit).unwrap();
    let vm = save_vm(&program, file, limit).unwrap();
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let expected = "item\ntag-item\n".repeat(24);
    assert_eq!(
        ir_executor::run_with_call_limit(ir.program(), ir.call_depth_limit()).unwrap(),
        expected
    );
    assert_eq!(
        crate::vm::run_with_call_limit(vm.program(), vm.call_depth_limit()).unwrap(),
        expected
    );
}

#[test]
fn invoke_evaluates_the_target_then_each_argument_once_and_stops_in_the_chosen_body() {
    let (ir, vm) = save(EFFECTS);
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let (result, trace) = ir_executor::run_with_trace(ir.program(), 64);
    assert_eq!(trace.incomplete(), None);
    let selected: Vec<_> = trace
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::Call { function, site }
                if ir.sources().slice(site.span)
                    == Some("invoke(choose(bad), mark(4), mark(0))") =>
            {
                Some(ir.program().function_definitions[function.0].name.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(selected, ["show", "divide"]);

    let error = result.unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "6\n4\n0\n40\n8\n6\n4\n0\n9\n");
    assert_eq!(stop.code, crate::runtime::FailureCode::DivisionByZero);
    assert_eq!(ir.sources().slice(stop.span), Some("a / b"));
    let other = crate::run_bytecode(vm.program()).unwrap_err();
    assert_eq!(other.runtime_failure(), Some(stop));
    assert_eq!(other.vm_error().output(), error.output());
}

#[test]
fn a_branch_must_call_exactly_its_own_target_before_the_join() {
    let (ir, vm) = images(EFFECTS);
    let call = "/functions/5/body/1/4/if/then_body/0/4/call";
    let mut wrong = ir.pointer(call).unwrap().clone();
    assert_eq!(wrong["name"], "divide");
    wrong["name"] = json!("show");
    wrong["id"] = json!(1);
    let mut reversed = wrong["arguments"].clone();
    let first = reversed[0][4].take();
    reversed[0][4] = reversed[1][4].take();
    reversed[1][4] = first;
    reject_edits(
        &ir,
        &[(call, wrong), (&format!("{call}/arguments"), reversed)],
    );

    // Both edges below land on valid instruction boundaries. One skips the
    // selected call and the other would execute both branches.
    let path = "/functions/5/body/instructions";
    let steps = vm.pointer(path).unwrap();
    assert_eq!(steps[6][2]["jump_if_false"], 11);
    assert_eq!(steps[10][2]["jump"], 14);
    reject_edits(
        &vm,
        &[
            (&format!("{path}/6/2/jump_if_false"), json!(14)),
            (&format!("{path}/10/2/jump"), json!(11)),
            (&format!("{path}/9/2/call/function"), json!(1)),
        ],
    );
}

#[test]
fn the_closure_arm_must_release_its_capture_and_reach_shared_cleanup() {
    let (ir, vm) = images(VISITS);
    let drop = "/functions/3/body/1/4/if/then_body/3/4";
    let release = ir.pointer(drop).unwrap().get("release").unwrap();
    reject_edits(&ir, &[(drop, json!({"retain": release}))]);

    let path = "/functions/3/body/instructions";
    let steps = vm.pointer(path).unwrap();
    assert_eq!(steps[16][2], "release");
    assert_eq!(steps[17][2]["jump"], 20);
    assert_eq!(steps[24][2]["return"], false);
    reject_edits(
        &vm,
        &[
            (&format!("{path}/16/2"), json!("retain")),
            (&format!("{path}/17/2/jump"), json!(24)),
        ],
    );
}
