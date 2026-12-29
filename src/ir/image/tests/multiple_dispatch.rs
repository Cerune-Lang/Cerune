use super::*;
use crate::runtime::trace::Event;
use serde_json::json;
use std::fmt::Write;

const MATCHING: &str = include_str!("../../../../examples/count_matching.ceru");

const THREE: &str = "
    fn first(a: i64, b: i64) -> i64 { return a * 10 + b; }
    fn second(a: i64, b: i64) -> i64 { return b * 10 + a; }
    fn third(a: i64, b: i64) -> i64 { return a - b; }
    fn apply(f: fn(i64, i64) -> i64) -> i64 { return invoke(f, 3, 4); }
    print(apply(fn third));
    print(apply(fn first));
    print(apply(fn second));";

fn replay(source: &str, expected: &str) {
    let map = SourceMap::with_anonymous("sample.ceru", source);
    let file = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
    let mut program = crate::compile_source_to_ir(file).unwrap();
    program.string_heap_limit = 64;
    let depth = NonZeroU32::new(2).unwrap();
    let ir = save_ir(&program, file, depth).unwrap();
    let vm = save_vm(&program, file, depth).unwrap();
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    assert_eq!(ir.format_version(), IR_FUNCTION_DISPATCH);
    assert_eq!(vm.format_version(), VM_FUNCTION_DISPATCH);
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
fn the_same_call_site_uses_the_selected_function() {
    replay(MATCHING, "4\n2\n");
    replay(THREE, "-1\n34\n43\n");
    replay(
        r#"
        fn fixed() -> string { return "fixed"; }
        text: = concat("my", " label");
        f: = fn [text: string]() -> string { return text; };
        choices: [fn() -> string; 2] = [fn fixed, f];
        for (cb: fn() -> string in choices) { print(invoke(cb)); }"#,
        "fixed\nmy label\n",
    );
}

#[test]
fn named_and_captured_callbacks_release_strings_between_iterations() {
    // Each iteration creates a fresh seven-byte prefix. The saved callback
    // must keep it alive across reassignment and release it after the loop body.
    replay(
        r#"
        fn echo(text: string) -> string { return text; }
        fn by_length(n: i64) -> fn(string) -> string {
            return fn [n: i64](s: string) -> string {
                if byte_len(s) == n { return concat("=", s); }
                return "?";
            };
        }
        fn label(city: string) -> fn(string) -> string {
            prefix: = concat(city, "-");
            valid: bool = true;
            return fn [prefix: string, valid: bool](s: string) -> string {
                if valid { return concat(prefix, s); }
                return s;
            };
        }
        mut total: i64 = 0;
        for (mut i: = 0; i < 40; i = i + 1) {
            mut f: fn(string) -> string = label("東京");
            saved: = f;
            f = by_length(1);
            callbacks: [fn(string) -> string; 3] = [f, saved, fn echo];
            for (callback: fn(string) -> string in callbacks) {
                result: = invoke(callback, "x");
                if i == 0 { print(result); }
                total = total + byte_len(result);
            }
        }
        print(total);"#,
        "=x\n東京-x\nx\n440\n",
    );
}

#[test]
fn sixteen_targets_keep_numeric_selection_order_even_when_names_sort_differently() {
    let mut source = String::new();
    let mut choices = Vec::new();
    let mut expected = String::new();
    for i in 0..16 {
        writeln!(source, "fn item{i}(x: i64) -> i64 {{ return x + {i}; }}").unwrap();
        choices.push(format!("fn item{i}"));
        writeln!(expected, "{}", 100 + i).unwrap();
    }
    writeln!(
        source,
        "choices: [fn(i64) -> i64; 16] = [{}];",
        choices.join(", ")
    )
    .unwrap();
    source.push_str("for (f: fn(i64) -> i64 in choices) { print(invoke(f, 100)); }");
    replay(&source, &expected);
}

#[test]
fn only_the_selected_target_runs_and_the_stop_preserves_earlier_output() {
    let (ir, vm) = save(
        "
        fn ok(n: i64) -> i64 { print(11); return n + 1; }
        fn mark(n: i64) -> i64 { print(n); return n; }
        fn apply(f: fn(i64) -> i64, n: i64) -> i64 { return invoke(f, mark(n)); }
        zero: i64 = 0;
        bad: = fn [zero: i64](n: i64) -> i64 { print(22); return n / zero; };
        print(apply(fn ok, 4));
        print(apply(bad, 5));
        print(99);",
    );
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let (result, trace) = ir_executor::run_with_trace(ir.program(), 64);
    assert_eq!(trace.incomplete(), None);
    let calls: Vec<_> = trace
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::Call { function, site } => Some((
                ir.program().function_definitions[function.0].name.as_str(),
                ir.sources().slice(site.span).unwrap(),
            )),
            Event::Branch { .. } => {
                panic!("a generated dispatch test appeared in the source trace")
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        calls,
        [
            ("apply", "apply(fn ok, 4)"),
            ("mark", "mark(n)"),
            ("ok", "invoke(f, mark(n))"),
            ("apply", "apply(bad, 5)"),
            ("mark", "mark(n)"),
            ("$closure_0", "invoke(f, mark(n))"),
        ]
    );
    let error = result.unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "4\n11\n5\n5\n22\n");
    assert_eq!(stop.code, crate::runtime::FailureCode::DivisionByZero);
    assert_eq!(ir.sources().slice(stop.span), Some("n / zero"));
    let other = crate::run_bytecode(vm.program()).unwrap_err();
    assert_eq!(other.runtime_failure(), Some(stop));
    assert_eq!(other.vm_error().output(), error.output());
}

#[test]
fn both_readers_check_candidate_order_tags_and_destinations() {
    let (ir, vm) = images(THREE);
    for image in [&ir, &vm] {
        assert_eq!(
            image["records"][0]["variants"],
            json!(["first", "second", "third"])
        );
        reject_edits(
            image,
            &[("/records/0/variants", json!(["second", "first", "third"]))],
        );
    }

    // Keep the name and ID consistent when redirecting a well-typed call.
    let test = "/functions/4/body/1/4/if";
    let first = format!("{test}/then_body/0/4/return/4/call");
    let mut redirected = ir.pointer(&first).unwrap().clone();
    assert_eq!(redirected["name"], "first");
    redirected["id"] = json!(1);
    redirected["name"] = json!("second");
    let last = format!("{test}/else_body/0/4/if/else_body/0/4/return/4/call/arguments");
    let mut reversed = ir.pointer(&last).unwrap().clone();
    let left = reversed[0][4].take();
    reversed[0][4] = reversed[1][4].take();
    reversed[1][4] = left;
    let tag = "condition/4/binary/operands/1/4/i64";
    reject_edits(
        &ir,
        &[
            (&format!("{test}/{tag}"), json!(1)),
            (&format!("{test}/else_body/0/4/if/{tag}"), json!(2)),
            (&first, redirected),
            (&last, reversed),
        ],
    );

    let path = "/functions/4/body/instructions";
    let mut steps = vm.pointer(path).unwrap().clone();
    assert_eq!(steps[6][2]["jump_if_false"], 11);
    assert_eq!(steps[15][2]["jump_if_false"], 20);
    // The new jump is in range but skips the second candidate's tag test.
    steps[20][2]["load"] = json!(2);
    steps[21][2]["load"] = json!(1);
    reject_edits(
        &vm,
        &[
            (&format!("{path}/4/2/i64"), json!(1)),
            (&format!("{path}/13/2/i64"), json!(2)),
            (&format!("{path}/6/2/jump_if_false"), json!(20)),
            (&format!("{path}/9/2/call/function"), json!(1)),
            (path, steps),
        ],
    );
}

#[test]
fn the_tag_in_the_ownership_helper_must_select_the_expected_candidate() {
    let (ir, vm) = images(MATCHING);
    let ir_guard = &ir["functions"][4]["body"][1][4]["if"]["condition"][4]["call"]["id"];
    let vm_guard = &vm["functions"][4]["body"]["instructions"][4][2]["call"]["function"];
    assert_eq!(ir_guard, vm_guard);
    let tag = format!("/functions/{ir_guard}/body/2/4/bind/5/4/i64");
    let literal = format!("/functions/{vm_guard}/body/instructions/5/2/i64");
    assert_eq!(ir.pointer(&tag).unwrap(), 0);
    assert_eq!(vm.pointer(&literal).unwrap(), 0);
    reject_edits(&ir, &[(&tag, json!(1))]);
    reject_edits(&vm, &[(&literal, json!(1))]);
}
