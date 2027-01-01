use super::*;
use crate::{
    bytecode::BytecodeProgram,
    runtime::{
        self,
        trace::{Event, Trace},
    },
};

mod arrays;
mod float;

const CAPTURE: &str = include_str!("../../../../examples/runtime_capture.ceru");
const CONDITIONS: &str = include_str!("../../../../examples/runtime_conditions.ceru");

pub(super) fn round_trip(
    source: &str,
    depth: u32,
) -> (Program, Loaded<Program>, Loaded<BytecodeProgram>) {
    let (ast, sources) = crate::modules::parse_inline_with_sources("<memory>", source).unwrap();
    let program = crate::ir::builder::build(&ast).unwrap();
    let limit = NonZeroU32::new(depth).unwrap();
    let ir = save_ir_with_sources(&program, &sources, limit).unwrap();
    let vm = save_vm_with_sources(&program, &sources, limit).unwrap();
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    assert_eq!(ir.format_version(), IR_STOP_CAPTURE);
    assert_eq!(vm.format_version(), VM_STOP_CAPTURE);
    assert_eq!(ir.call_depth_limit(), limit);
    assert_eq!(vm.call_depth_limit(), limit);
    (program, ir, vm)
}

fn replay_example(source: &str, depth: u32, expected: &str) -> (Loaded<Program>, Trace) {
    #[cfg(not(any(windows, target_os = "linux")))]
    use runtime::process::configuration::OsBackend as Backend;
    #[cfg(target_os = "linux")]
    use runtime::process::linux::Linux as Backend;
    #[cfg(windows)]
    use runtime::process::windows::Windows as Backend;

    let (original, ir, vm) = round_trip(source, depth);
    let (out, reference) = ir_executor::run_with_trace(&original, 128);
    assert_eq!(out.unwrap(), expected);
    assert_eq!(reference.incomplete(), None);
    assert_eq!(
        ir_executor::run_with_call_limit(ir.program(), ir.call_depth_limit()).unwrap(),
        expected
    );
    assert_eq!(
        crate::vm::run_with_call_limit(vm.program(), vm.call_depth_limit()).unwrap(),
        expected
    );

    let (out, trace) = ir_executor::run_with_trace(ir.program(), 128);
    assert_eq!(out.unwrap(), expected);
    assert_eq!(trace.incomplete(), None);
    assert_eq!(trace.events(), reference.events());

    let mut stdout = runtime::output::Output::new(Vec::new());
    let (result, machine) = crate::run_bytecode_connected::<_, _, _, Backend>(
        vm.program(),
        &mut runtime::input::unconfigured(),
        &mut stdout,
        &mut runtime::files::Files::<runtime::files::Directory>::unconfigured(),
        &runtime::arguments::Arguments::unconfigured(),
        None,
        runtime::RunOptions {
            call_depth_limit: vm.call_depth_limit(),
            trace_event_limit: Some(128),
        },
    );
    result.unwrap();
    assert_eq!(stdout.into_inner(), expected.as_bytes());
    let machine = machine.unwrap();
    assert_eq!(machine.incomplete(), None);
    assert_eq!(machine.events(), reference.events());
    (ir, trace)
}

#[test]
fn protected_index_preserves_the_borrowed_array_until_the_next_update() {
    replay_example(
        include_str!("../../../../examples/runtime_index.ceru"),
        1,
        "array-index-out-of-bounds\n20\narray-index-out-of-bounds\n[10, 30]\n[10, 20]\n",
    );
}

#[test]
fn protected_fixed_index_reads_each_operand_once_and_recovers_at_both_bounds() {
    let source = r#"import "std:runtime" as rt;
        fn position(i: i64) -> i64 { print(i); return i; }
        fn read(data: [i64; 2], i: i64) -> i64 { return data[position(i)]; }
        fn show(result: rt::result::Result<i64, rt::Stop>) -> void {
            match result {
                rt::result::Result::<i64, rt::Stop>::Ok { value: n } => { print(n); },
                rt::result::Result::<i64, rt::Stop>::Err { error: e } => { print(e.code); },
            }
        }
        data: [i64; 2] = [10, 20];
        show(rt::attempt::<i64>(data[-1]));
        show(rt::attempt::<i64>(read(data, 1)));
        show(rt::attempt::<i64>(read(data, 2)));
        print(read(data, 0));"#;
    replay_example(
        source,
        3,
        "array-index-out-of-bounds\n1\n20\n2\narray-index-out-of-bounds\n0\n10\n",
    );
}

#[test]
fn capture_returns_both_results_and_continues_at_depth_one() {
    let (_, trace) = replay_example(CAPTURE, 1, "4\ndivision-by-zero\ncontinued\n");
    assert!(
        !trace
            .events()
            .iter()
            .any(|event| matches!(event, Event::Stop(_)))
    );
}

#[test]
fn short_circuit_and_continue_preserve_the_source_branches_and_call_order() {
    let (ir, trace) = replay_example(
        CONDITIONS,
        3,
        "0\n8\n4\n2\n8\n4\ndivision-by-zero\ncontinued\n",
    );
    let mut calls = Vec::new();
    let mut branches = Vec::new();
    let report = CONDITIONS.find("fn report").unwrap();
    for event in trace.events() {
        match event {
            Event::Call { site, .. } => calls.push(ir.sources().slice(site.span).unwrap()),
            // Inspect the two if statements before report's match on the result.
            Event::Branch { site, taken } if site.span.start() < report => {
                assert!(site.node.is_some());
                branches.push((ir.sources().slice(site.span).unwrap(), *taken));
            }
            _ => {}
        }
    }
    assert_eq!(
        calls,
        [
            "report(0, 2);",
            "inspect(n, d)",
            "report(8, 2);",
            "inspect(n, d)",
            "divide(n, d)",
            "divide(i, d)",
            "divide(i, d)",
            "report(8, 0);",
            "inspect(n, d)",
            "divide(i, d)",
        ]
    );
    let test = "n == 0 || (d != 0 && divide(n, d) == 0)";
    assert_eq!(
        branches,
        [
            (test, true),
            (test, false),
            ("i == 1", false),
            ("i == 1", false),
            ("i == 1", true),
            (test, false),
            ("i == 1", false),
        ]
    );
}

#[test]
fn an_attempted_condition_keeps_the_call_node_only_when_it_returns() {
    let source = r#"import "std:runtime" as rt;
        fn ready(d: i64) -> bool { return 12 / d > 1; }
        print(rt::attempt::<i64>(if ready(3) { 5 } else { 6 }));
        print(rt::attempt::<i64>(if ready(12) { 5 } else { 6 }));
        match rt::attempt::<i64>(if ready(0) { 5 } else { 6 }) {
            rt::result::Result::<i64, rt::Stop>::Ok { value: v } => { print(v); },
            rt::result::Result::<i64, rt::Stop>::Err { error: e } => { print(e.code); },
        }"#;
    let (ir, trace) = replay_example(source, 1, "Ok{value: 5}\nOk{value: 6}\ndivision-by-zero\n");
    let mut calls = Vec::new();
    let mut branches = Vec::new();
    for event in trace.events() {
        match event {
            Event::Call { site, .. } => calls.push(*site),
            Event::Branch { site, taken }
                if ir.sources().slice(site.span).unwrap().starts_with("ready(") =>
            {
                branches.push((*site, *taken));
            }
            _ => {}
        }
    }
    assert_eq!(calls.len(), 3);
    assert_eq!(branches, [(calls[0], true), (calls[1], false)]);
}

#[test]
fn an_unprotected_call_stops_at_the_same_node_as_the_captured_error() {
    let mut source = CAPTURE.replace(
        "print(stop.code);",
        "print(stop.code); print(stop.node_id); print(stop.source_id); print(stop.byte_start); print(stop.byte_end);",
    );
    source.push_str("\nprint(divide(8, 0)); print(99);");
    let (original, ir, vm) = round_trip(&source, 1);
    let direct = ir_executor::run(&original).unwrap_err();
    let stop = direct.runtime_failure().unwrap();
    assert_eq!(stop.code, runtime::FailureCode::DivisionByZero);
    assert_eq!(ir.sources().slice(stop.span), Some("n / d"));
    assert_eq!(vm.sources().slice(stop.span), Some("n / d"));
    let expected = format!(
        "4\ndivision-by-zero\n{}\n{}\n{}\n{}\ncontinued\n",
        stop.node_id.0,
        stop.span.source_id().index(),
        stop.span.start(),
        stop.span.end()
    );
    assert_eq!(direct.output(), expected);
    let (result, trace) = ir_executor::run_with_trace(ir.program(), 128);
    assert_eq!(result.unwrap_err(), direct);
    assert_eq!(trace.incomplete(), None);
    assert_eq!(trace.events().last(), Some(&Event::Stop(stop)));
    let machine = crate::run_bytecode(vm.program()).unwrap_err();
    assert_eq!(machine.runtime_failure(), Some(stop));
    assert_eq!(machine.vm_error().output(), expected);
}

#[test]
fn the_call_limit_stops_the_condition_before_divide_can_print() {
    let (original, ir, vm) = round_trip(CONDITIONS, 2);
    let direct = ir_executor::run_with_call_limit(&original, ir.call_depth_limit()).unwrap_err();
    let failure = direct.call_failure().unwrap();
    let site = failure.attempted().origin.unwrap().span;
    assert_eq!(ir.sources().slice(site), Some("divide(n, d)"));
    assert_eq!(direct.output(), "0\n");
    assert_eq!(
        ir_executor::run_with_call_limit(ir.program(), ir.call_depth_limit()).unwrap_err(),
        direct
    );
    let other = crate::vm::run_with_call_limit(vm.program(), vm.call_depth_limit()).unwrap_err();
    assert_eq!(other.call_failure(), Some(failure));
    assert_eq!(other.output(), direct.output());
}
