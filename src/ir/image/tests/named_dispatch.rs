use super::*;
use serde_json::json;

const ENUM_CALL: &str = "
    enum Order { Less, Greater }
    const fn keep(value: Order) -> Order { return value; }
    const ORDER: Order = keep(Order::Less {});
    print(ORDER);";

const DIRECT: (u16, u16) = (IR_DIRECT_DISPATCH, VM_DIRECT_DISPATCH);

fn check_output(code: &str, versions: (u16, u16), expected: &str) {
    let (ir, vm) = save(code);
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    assert_eq!((ir.format_version(), vm.format_version()), versions);
    assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
}

#[test]
fn older_programs_keep_their_formats() {
    check_output(
        ENUM_CALL,
        (IR_ENUM_FUNCTIONS, VM_ENUM_FUNCTIONS),
        "Less{}\n",
    );
    check_output(
        include_str!("../../../../examples/function_values.ceru"),
        (IR_RECORDS, VM_RECORDS),
        "10\n15\n20\n1\n2\n",
    );
}

#[test]
fn symbol_order_keeps_equal_names_in_source_order() {
    check_output(
        include_str!("../../../../examples/symbol_order.ceru"),
        DIRECT,
        r#"(1, "add", 7)
(4, "add", 12)
(3, "append", 11)
(0, "size", 3)
(2, "size", 10)
{name: "size", line: 3}
"#,
    );
}

#[test]
fn dispatch_forwards_strings_and_records_without_heap_allocations() {
    check_output(
        r#"
        fn shorter(a: string, b: string) -> bool { return byte_len(a) < byte_len(b); }
        print(invoke(fn shorter, "a", "ab"));
        print(invoke(fn shorter, "ab", "a"));"#,
        DIRECT,
        "true\nfalse\n",
    );
    check_output(
        r#"
        type Name { text: string, }
        fn shorter(a: Name, b: Name) -> bool { return byte_len(a.text) < byte_len(b.text); }
        print(invoke(fn shorter, Name { text: "a" }, Name { text: "ab" }));
        print(invoke(fn shorter, Name { text: "ab" }, Name { text: "a" }));"#,
        DIRECT,
        "true\nfalse\n",
    );
}

#[test]
fn one_named_target_per_signature_supports_nested_calls_and_mixed_types() {
    check_output(
        r#"
        fn one() -> i64 { return 1; }
        fn next(n: i64) -> i64 { return n + 1; }
        fn add(a: i64, b: i64) -> i64 { return a + b; }
        print(invoke(fn add, invoke(fn one), invoke(fn next, 1)));"#,
        DIRECT,
        "3\n",
    );
    check_output(
        r#"
        fn row(label: string, n: i64, valid: bool) -> (string, i64, bool) {
            return (label, n, valid);
        }
        print(invoke(fn row, "sum", 3, true));"#,
        DIRECT,
        "(\"sum\", 3, true)\n",
    );
}

#[test]
fn dispatch_returns_owned_strings_and_enum_values() {
    check_output(
        r#"
        fn read() -> string { return concat("one", "two"); }
        print(invoke(fn read));"#,
        DIRECT,
        "onetwo\n",
    );
    check_output(
        r#"
        fn label(text: string) -> string { return concat(">", text); }
        print(invoke(fn label, "value"));"#,
        DIRECT,
        ">value\n",
    );
    check_output(
        r#"
        enum Reading { Value { n: u8 }, Missing }
        fn decode(p: (u8, bool)) -> Reading {
            (n, valid): = p;
            return if valid { Reading::Value { n: n } } else { Reading::Missing {} };
        }
        print(invoke(fn decode, (255, true)));
        print(invoke(fn decode, (0, false)));"#,
        DIRECT,
        "Value{n: 255}\nMissing{}\n",
    );
}

#[test]
fn direct_dispatch_evaluates_the_function_before_the_arguments() {
    check_output(
        "fn pair(a: i64, b: i64) -> i64 { return a * 10 + b; }
         fn choose() -> fn(i64, i64) -> i64 { print(1); return fn pair; }
         fn mark(n: i64) -> i64 { print(n); return n; }
         print(invoke(choose(), mark(2), mark(3)));",
        DIRECT,
        "1\n2\n3\n23\n",
    );
}

#[test]
fn comparator_arguments_run_once_in_order_and_stop_inside_the_comparator() {
    let (ir, vm) = save(
        "
        fn mark(n: i64) -> i64 { print(n); return n; }
        fn less(a: i64, b: i64) -> bool { print(7); return a / b < 1; }
        print(invoke(fn less, mark(4), mark(0)));
        print(99);",
    );
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let error = ir_executor::run(ir.program()).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "4\n0\n7\n");
    assert_eq!(stop.code, crate::runtime::FailureCode::DivisionByZero);
    assert_eq!(ir.sources().slice(stop.span), Some("a / b"));
    let machine = crate::run_bytecode(vm.program()).unwrap_err();
    assert_eq!(machine.runtime_failure(), Some(stop));
    assert_eq!(machine.vm_error().output(), error.output());
}

#[test]
fn only_source_calls_count_toward_the_depth_limit() {
    let (ir, vm) = save(
        "
        fn less(a: i64, b: i64) -> bool { return a < b; }
        fn check(f: fn(i64, i64) -> bool) -> bool { return invoke(f, 1, 2); }
        print(invoke(fn less, 1, 2));
        print(check(fn less));",
    );
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let limit = NonZeroU32::new(1).unwrap();
    let error = ir_executor::run_with_call_limit(ir.program(), limit).unwrap_err();
    let failure = error.call_failure().unwrap();
    assert_eq!(error.output(), "true\n");
    let span = failure.attempted().origin.unwrap().span;
    assert_eq!(ir.sources().slice(span), Some("invoke(f, 1, 2)"));
    let other = crate::vm::run_with_call_limit(vm.program(), limit).unwrap_err();
    assert_eq!(other.call_failure(), Some(failure));
    assert_eq!(other.output(), error.output());
}

#[test]
fn each_invoke_site_can_select_a_different_named_function() {
    check_output(
        "
        fn less(a: i64, b: i64) -> bool { return a < b; }
        fn greater(a: i64, b: i64) -> bool { return a > b; }
        print(invoke(fn less, 1, 2));
        print(invoke(fn greater, 1, 2));",
        (IR_FUNCTION_DISPATCH, VM_FUNCTION_DISPATCH),
        "true\nfalse\n",
    );
}

#[test]
fn both_readers_check_the_named_target_and_argument_order() {
    let (ir, vm) = images(
        "
        fn less(a: i64, b: i64) -> bool { return a < b; }
        fn other(a: i64, b: i64) -> bool { return a > b; }
        print(invoke(fn less, 1, 2));",
    );
    assert_eq!(ir["format_version"], IR_DIRECT_DISPATCH);
    assert_eq!(vm["vm_format_version"], VM_DIRECT_DISPATCH);
    for signature in [&ir["functions"][2]["signature"], &vm["functions"][2]] {
        assert_eq!(signature["name"], "$invoke_0");
        assert_eq!(signature["helper"], "dispatch");
    }

    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                ("/records/0/name", json!("$fn_i64_i64_to_i64")),
                ("/records/0/variants/0", json!("other")),
                ("/records/0/variants", json!(["less", "other"])),
            ],
        );
    }

    // Both functions take the same types. Change the callee's name and ID
    // together so the call still type checks, then test reversed operands alone.
    assert_eq!(ir["functions"][2]["body"].as_array().unwrap().len(), 1);
    let call = "/functions/2/body/0/4/return/4/call";
    let mut wrong = ir.pointer(call).unwrap().clone();
    assert_eq!(wrong["name"], "less");
    wrong["id"] = json!(1);
    wrong["name"] = json!("other");
    let mut reversed = wrong["arguments"].clone();
    let left = reversed[0][4].take();
    reversed[0][4] = reversed[1][4].take();
    reversed[1][4] = left;
    reject_edits(
        &ir,
        &[
            (call, wrong),
            (&format!("{call}/arguments"), reversed),
            ("/functions/2/signature/helper", Json::Null),
            ("/format_version", json!(IR_FUNCTION_DISPATCH)),
            ("/format_version", json!(IR_ENUM_FUNCTIONS)),
        ],
    );

    // Keep the text at the IR call site consistent with the renamed helper.
    let mut renamed = ir;
    let caller = renamed
        .pointer_mut("/entry/top_level/0/4/print_bool/4/call/name")
        .unwrap();
    assert_eq!(*caller, "$invoke_0");
    *caller = json!("$invoke_99");
    reject_edits(
        &renamed,
        &[("/functions/2/signature/name", json!("$invoke_99"))],
    );

    let steps = "/functions/2/body/instructions";
    let mut reversed = vm.pointer(steps).unwrap().clone();
    assert_eq!(reversed.as_array().unwrap().len(), 4);
    assert_eq!(reversed[0][2]["load"], 1);
    assert_eq!(reversed[1][2]["load"], 2);
    assert_eq!(reversed[2][2]["call"]["function"], 0);
    reversed[0][2]["load"] = json!(2);
    reversed[1][2]["load"] = json!(1);
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/2/2/call/function"), json!(1)),
            (steps, reversed),
            ("/functions/2/helper", Json::Null),
            ("/functions/2/name", json!("$invoke_99")),
            ("/vm_format_version", json!(VM_FUNCTION_DISPATCH)),
            ("/vm_format_version", json!(VM_ENUM_FUNCTIONS)),
        ],
    );
}

#[test]
fn raising_the_version_alone_cannot_turn_an_enum_call_into_dispatch() {
    let (ir, vm) = images(ENUM_CALL);
    for (ir_version, vm_version) in [(IR_FUNCTION_DISPATCH, VM_FUNCTION_DISPATCH), DIRECT] {
        reject_edits(&ir, &[("/format_version", json!(ir_version))]);
        reject_edits(&vm, &[("/vm_format_version", json!(vm_version))]);
    }
}

#[test]
fn readers_reject_plain_dispatch_after_ownership_lowering() {
    let source = "
        fn less(a: i64, b: i64) -> bool { return a < b; }
        fn greater(a: i64, b: i64) -> bool { return a > b; }
        print(invoke(fn less, 1, 2));
        print(invoke(fn greater, 1, 2));";
    let (plain_ir, plain_vm) = images(source);
    let (ir, vm) = images(&format!(r#"{source} print(concat("x", "y"));"#));

    // The appended allocation leaves the invocation's span unchanged. The
    // original tag read moved to the copy helper, so use the new read here
    // to keep every node ID unique when substituting the shorter bodies.
    let body = "/functions/2/body";
    let mut short_ir = plain_ir.pointer(body).unwrap().clone();
    let tag = &ir.pointer(body).unwrap()[0][4]["bind"][5];
    short_ir[0][4]["bind"][5] = tag[4]["call"]["arguments"][0].clone();
    reject_edits(&ir, &[(body, short_ir)]);

    let mut short_vm = plain_vm.pointer(body).unwrap().clone();
    short_vm["instructions"][0] = vm.pointer(body).unwrap()["instructions"][0].clone();
    reject_edits(&vm, &[(body, short_vm)]);
}

#[test]
fn direct_dispatch_forwards_the_result_even_when_the_program_allocates() {
    let source = r#"
        fn less(a: i64, b: i64) -> bool { return a < b; }
        print(invoke(fn less, 1, 2));
        print(concat("x", "y"));"#;
    check_output(source, DIRECT, "true\nxy\n");

    // Lowering the condition creates an ownership helper elsewhere. Even in
    // that program the direct call must return its result immediately.
    let (ir, vm) = images(&format!("{source} if true {{ print(3); }}"));
    let body = "/functions/1/body";
    let helper = ir.pointer(body).unwrap().as_array().unwrap();
    assert_eq!(helper.len(), 1);
    let ret = &helper[0];
    let call = &ret[4]["return"];
    assert_eq!(call[4]["call"]["name"], "less");

    // Insert a well-typed temporary for the result. The two fresh node IDs
    // keep both the original call and the return at their invoke site.
    let node = |id, op: Json| json!([id, ret[1], ret[2], ret[3], op]);
    let bind = node(
        100,
        json!({"bind": [100, "$owned100", "bool", false, false, call]}),
    );
    let mut wrapped = ret.clone();
    wrapped[4]["return"] = node(101, json!({"read": 100}));
    reject_edits(&ir, &[(body, json!([bind, wrapped]))]);

    let mut code = vm.pointer(body).unwrap().clone();
    let slots = code["slots"].as_array_mut().unwrap();
    assert_eq!(slots.len(), 3);
    slots.push(json!({"name": "$owned100", "ty": "bool", "mutable": false}));
    let steps = code["instructions"].as_array_mut().unwrap();
    assert_eq!(steps.len(), 4);
    assert_eq!(steps[2][2]["call"]["function"], 0);
    let site = steps[2][0].clone();
    let step = |id, op: Json| json!([[id, site[1], site[2], site[3]], null, op]);
    steps.insert(3, step(100, json!({"store": 3})));
    steps.insert(4, step(101, json!({"load": 3})));
    reject_edits(&vm, &[(body, code)]);
}
