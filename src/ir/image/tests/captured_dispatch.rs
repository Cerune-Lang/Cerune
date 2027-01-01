use super::*;
use crate::runtime::{self, trace::Event};
use serde_json::json;

const DIGITS: &str = "
    first: i64 = 1;
    second: i64 = 2;
    f: = fn [first: i64, second: i64](a: i64, b: i64) -> i64 {
        return first * 1000 + second * 100 + a * 10 + b;
    };
    print(invoke(f, 3, 4));";

fn replay(
    source: &str,
    expected: &str,
) -> (Loaded<Program>, Loaded<crate::bytecode::BytecodeProgram>) {
    let (ir, vm) = save(source);
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    assert_eq!(ir.format_version(), IR_FUNCTION_DISPATCH);
    assert_eq!(vm.format_version(), VM_FUNCTION_DISPATCH);
    assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
    (ir, vm)
}

#[test]
fn an_empty_capture_list_uses_direct_dispatch() {
    let (ir, vm) = save("f: = fn [](n: i64) -> i64 { return n + 1; }; print(invoke(f, 6));");
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    assert_eq!(ir.format_version(), IR_DIRECT_DISPATCH);
    assert_eq!(vm.format_version(), VM_DIRECT_DISPATCH);
    assert_eq!(ir_executor::run(ir.program()).unwrap(), "7\n");
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), "7\n");
}

#[test]
fn numeric_captures_forward_arguments_in_order() {
    replay(DIGITS, "1234\n");
    replay(
        "weight: f64 = 0.25;
         f: = fn [weight: f64](n: f64) -> f64 { return n * weight; };
         print(invoke(f, 3.0));",
        "0.75\n",
    );
}

#[test]
fn copies_keep_their_captured_strings_after_reassignment() {
    replay(
        r#"
        fn label(city: string) -> fn(string) -> string {
            prefix: = concat(city, "\0");
            valid: bool = true;
            count: i64 = 1;
            return fn [prefix: string, valid: bool, count: i64](text: string) -> string {
                if valid && count == 1 { return concat(prefix, text); }
                return text;
            };
        }
        mut current: = label("東京");
        saved: = current;
        current = label("京都");
        print(invoke(saved, "駅"));
        print(invoke(current, "駅"));"#,
        "東京\0駅\n京都\0駅\n",
    );
    replay(
        r#"
        text: = concat("ab", "cd");
        f: = fn [text: string]() -> string { return text; };
        print(invoke(f));"#,
        "abcd\n",
    );
}

#[test]
fn library_search_invokes_closures_that_capture_values_in_the_callers_module() {
    check_predicate_calls(
        include_str!("../../../../examples/first_alert.ceru"),
        "Some{value: 1}\nSome{value: 1}\nNone{}\n",
        "invoke(matches, items[index])",
        2 + 2 + 5,
    );
    replay(
        include_str!("../../../../examples/lookup_binding.ceru"),
        "Some{value: (2, 30)}\nSome{value: (0, 10)}\nSome{value: (1, 30)}\nNone{}\n",
    );
}

#[test]
fn thresholds_keep_the_call_sites_and_count_only_source_frames() {
    check_predicate_calls(
        include_str!("../../../../examples/thresholds.ceru"),
        "4\n2\n",
        "invoke(keep, value)",
        10,
    );
}

fn check_predicate_calls(source: &str, expected: &str, invocation: &str, expected_calls: usize) {
    #[cfg(not(any(windows, target_os = "linux")))]
    use runtime::process::configuration::OsBackend as Backend;
    #[cfg(target_os = "linux")]
    use runtime::process::linux::Linux as Backend;
    #[cfg(windows)]
    use runtime::process::windows::Windows as Backend;

    let (ir, vm) = replay(source, expected);
    let depth = NonZeroU32::new(2).unwrap();
    assert_eq!(
        ir_executor::run_with_call_limit(ir.program(), depth).unwrap(),
        expected
    );
    assert_eq!(
        crate::vm::run_with_call_limit(vm.program(), depth).unwrap(),
        expected
    );
    let closure = ir
        .program()
        .function_definitions
        .iter()
        .find(|f| {
            f.lowering.is_none()
                && ir
                    .sources()
                    .slice(f.span)
                    .is_some_and(|text| text.starts_with("fn [limit: i64]"))
        })
        .expect("the predicate keeps its declaration in the calling module");
    let (output, trace) = ir_executor::run_with_trace(ir.program(), 256);
    assert_eq!(output.unwrap(), expected);
    assert_eq!(trace.incomplete(), None);
    let mut calls = 0;
    for event in trace.events() {
        if let Event::Call { function, site } = event
            && *function == closure.id
        {
            assert!(site.node.is_some());
            assert_eq!(ir.sources().slice(site.span), Some(invocation));
            calls += 1;
        }
    }
    assert_eq!(calls, expected_calls);

    let mut stdout = runtime::output::Output::new(Vec::new());
    let (result, machine) = crate::run_bytecode_connected::<_, _, _, Backend>(
        vm.program(),
        &mut runtime::input::unconfigured(),
        &mut stdout,
        &mut runtime::files::Files::<runtime::files::Directory>::unconfigured(),
        &runtime::arguments::Arguments::unconfigured(),
        None,
        runtime::RunOptions {
            call_depth_limit: depth,
            trace_event_limit: Some(256),
        },
    );
    result.unwrap();
    assert_eq!(stdout.into_inner(), expected.as_bytes());
    let machine = machine.unwrap();
    assert_eq!(machine.incomplete(), None);
    assert_eq!(machine.events(), trace.events());

    let limit = NonZeroU32::new(1).unwrap();
    let err = ir_executor::run_with_call_limit(ir.program(), limit).unwrap_err();
    let failure = err.call_failure().unwrap();
    let site = failure.attempted().origin.unwrap().span;
    assert_eq!(ir.sources().slice(site), Some(invocation));
    assert_eq!(err.output(), "");
    let other = crate::vm::run_with_call_limit(vm.program(), limit).unwrap_err();
    assert_eq!(other.call_failure(), Some(failure));
    assert_eq!(other.output(), "");
}

#[test]
fn a_stop_inside_the_closure_keeps_the_argument_output_and_source_span() {
    let (ir, vm) = save(
        "fn mark(n: i64) -> i64 { print(n); return n; }
         denominator: i64 = 0;
         f: = fn [denominator: i64](n: i64) -> i64 {
             print(8);
             return n / denominator;
         };
         print(invoke(f, mark(7)));
         print(9);",
    );
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let error = ir_executor::run(ir.program()).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(stop.code, runtime::FailureCode::DivisionByZero);
    assert_eq!(ir.sources().slice(stop.span), Some("n / denominator"));
    assert_eq!(error.output(), "7\n8\n");
    let other = crate::run_bytecode(vm.program()).unwrap_err();
    assert_eq!(other.runtime_failure(), Some(stop));
    assert_eq!(other.vm_error().output(), error.output());
}

#[test]
fn both_readers_require_the_dispatcher_to_release_captured_strings() {
    let source = r#"
        a: = concat("x", "a");
        b: = concat("y", "b");
        f: = fn [a: string, b: string](u: string, v: string) -> string {
            return concat(concat(a, u), concat(b, v));
        };
        print(invoke(f, "1", "2"));"#;
    replay(source, "xa1yb2\n");

    let (ir, vm) = images(source);
    let mut body = ir["functions"][1]["body"].clone();
    let release = body
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s[4].get("release").is_some())
        .unwrap();
    release[4] = json!({"retain": release[4]["release"]});
    reject_edits(&ir, &[("/functions/1/body", body)]);

    let mut steps = vm["functions"][1]["body"]["instructions"].clone();
    let release = steps
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s[2] == "release")
        .unwrap();
    release[2] = json!("retain");
    reject_edits(&vm, &[("/functions/1/body/instructions", steps)]);
}

fn swapped(value: &Json, a: &str, b: &str) -> Json {
    let mut changed = value.clone();
    *changed.pointer_mut(a).unwrap() = value.pointer(b).unwrap().clone();
    *changed.pointer_mut(b).unwrap() = value.pointer(a).unwrap().clone();
    assert_ne!(&changed, value);
    changed
}

#[test]
fn readers_check_capture_names_types_and_field_positions() {
    let (ir, vm) = images(DIGITS);
    reject_edits(&ir, &[("/format_version", json!(IR_DIRECT_DISPATCH))]);
    reject_edits(&vm, &[("/vm_format_version", json!(VM_DIRECT_DISPATCH))]);
    for image in [&ir, &vm] {
        let record = &image["records"][0];
        assert_eq!(record["variants"][0], "$closure_0");
        assert_eq!(record["fields"][1]["name"], "$$closure_0$$capture_0");
        reject_edits(
            image,
            &[
                ("/records/0/fields/1/name", json!("$$closure_0$$capture_9")),
                ("/records/0/fields/2/ty", json!("bool")),
                ("/records/0/variants/0", json!("$closure_1")),
            ],
        );
    }
    // Both names occupy five bytes. A span-length check alone would pass.
    let ir_name = "/functions/0/signature/parameters/0/binding/name";
    let vm_name = "/functions/0/body/slots/0/name";
    for (image, name) in [(&ir, ir_name), (&vm, vm_name)] {
        assert_eq!(image.pointer(name).unwrap(), "first");
        reject_edits(image, &[(name, json!("other"))]);
    }

    let body = "/functions/1/body";
    let code = ir.pointer(body).unwrap();
    let ops = vm.pointer(body).unwrap();
    reject_edits(
        &ir,
        &[
            (
                "/functions/1/signature/parameters/1/binding/name",
                json!("$arg_9"),
            ),
            (
                "/functions/1/signature/parameters/2/binding/ty",
                json!("u64"),
            ),
            ("/functions/1/body/1/4/bind/1", json!("$capture_9")),
            (
                body,
                swapped(
                    code,
                    "/1/4/bind/5/4/field/field",
                    "/2/4/bind/5/4/field/field",
                ),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/functions/1/body/slots/1/name", json!("$arg_9")),
            ("/functions/1/body/slots/2/ty", json!("u64")),
            ("/functions/1/body/slots/4/name", json!("$capture_9")),
            (
                body,
                swapped(
                    ops,
                    "/instructions/3/2/field/field",
                    "/instructions/6/2/field/field",
                ),
            ),
        ],
    );
}

#[test]
fn same_typed_captures_and_arguments_cannot_trade_places() {
    let (ir, vm) = images(DIGITS);
    let args = "/functions/1/body/3/4/return/4/call/arguments";
    let ops = "/functions/1/body/instructions";
    let arguments = ir.pointer(args).unwrap();
    let steps = vm.pointer(ops).unwrap();
    assert_eq!(arguments.as_array().unwrap().len(), 4);
    assert_eq!(steps[12][2]["call"]["arguments"], 4);

    // Only swap the two reads. Keep the node IDs and source spans intact.
    for (a, b) in [(0, 1), (2, 3), (1, 2)] {
        let reversed = swapped(arguments, &format!("/{a}/4/read"), &format!("/{b}/4/read"));
        reject_edits(&ir, &[(args, reversed)]);
        let reversed = swapped(
            steps,
            &format!("/{}/2/load", 8 + a),
            &format!("/{}/2/load", 8 + b),
        );
        reject_edits(&vm, &[(ops, reversed)]);
    }
}
