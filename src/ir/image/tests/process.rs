use super::*;
use serde_json::json;

#[test]
fn saved_session_operations_without_a_process_connection_return_no_line() {
    let (ir, vm) = save(
        r#"import "std:process::session" as session;
           import "std:process" as p;
           import "std:process::task" as jobs;

           req := p::Request {
               target: "demo", arguments: array_copy(["arg"]), stdin: array_copy([10u8]),
               stdout_limit: 32, stderr_limit: 16, timeout_ms: 5000,
           };
           ticket := session::start(req, 17, 230);
           print(ticket.state);
           line := session::wait_line(ticket.id);
           print(line.state);
           print(array_len(line.bytes));
           print(session::close_stdin(ticket.id));
           print(jobs::wait(ticket.id));"#,
    );
    let expected = "Unconfigured{}\nUnknown{}\n0\nUnknown{}\nUnknown{}\n";
    let source = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(ir_executor::run(source.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), expected);
}

#[test]
fn unused_sessions_still_require_the_bundled_notification_and_their_own_format() {
    let (ir, vm) = save(r#"import "std:process::session" as session; print(7);"#);
    let source = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(source.format_version(), IR_PROCESS_SESSIONS);
    assert_eq!(machine.format_version(), VM_PROCESS_SESSIONS);
    let expected = std::collections::BTreeSet::from([
        "session.start",
        "session.wait_line",
        "session.close_stdin",
        "stdout.print",
    ]);
    assert_eq!(source.operations(), expected);
    assert_eq!(machine.operations(), expected);

    for (bytes, header, previous, clock) in [
        (ir, "/format_version", IR_PROCESS_TASKS, IR_CLOCK),
        (vm, "/vm_format_version", VM_PROCESS_TASKS, VM_CLOCK),
    ] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        let module = &image["imports"][0];
        assert_eq!(module["name"], "std:process::session");
        let name = format!("module_{}_Notification", module["id"]);
        let id = image["records"]
            .as_array()
            .unwrap()
            .iter()
            .position(|r| r["name"] == name)
            .unwrap();
        let record = format!("/records/{id}");
        reject_edits(
            &image,
            &[
                (header, json!(previous)),
                (header, json!(clock)),
                ("/imports/0/standard_version", json!(999)),
                ("/imports/0/text", json!("")),
                (&format!("{record}/name"), json!("OtherNotification")),
                (&format!("{record}/fields/0/name"), json!("status")),
                (&format!("{record}/fields/0/ty"), json!("u64")),
                (&format!("{record}/fields/1/name"), json!("text")),
                (&format!("{record}/fields/1/ty/dynamic"), json!("i8")),
            ],
        );
    }
}

#[test]
fn session_wrappers_check_limit_order_and_operation_origins() {
    // Both close_stdin and wait are available and have the same signature.
    let source = r#"import "std:process::task" as jobs;
           import "std:process::session" as session;
           print(7);"#;
    let (ir, vm) = save(source);
    check_session_edits(&ir, &vm);

    // Large origin IDs change the header. Session wrappers still have to
    // forward the two u64 arguments in their declared order.
    let (ast, sources) = crate::modules::parse_inline_with_sources("<memory>", source).unwrap();
    let mut program = crate::ir::builder::build(&ast).unwrap();
    program.statements[0].id = NodeId(131_072);
    let ir = save_ir_with_sources(&program, &sources, NonZeroU32::MIN).unwrap();
    let vm = save_vm_with_sources(&program, &sources, NonZeroU32::MIN).unwrap();
    assert_eq!(load_ir(&ir[..]).unwrap().format_version(), IR_EXPANDED_IDS);
    assert_eq!(load_vm(&vm[..]).unwrap().format_version(), VM_EXPANDED_IDS);
    check_session_edits(&ir, &vm);

    let (ir, vm) = save(&source.replace("print(7)", "print(if true { 7 } else { 0 })"));
    assert_eq!(
        load_ir(&ir[..]).unwrap().format_version(),
        IR_VALUE_SELECTION
    );
    assert_eq!(
        load_vm(&vm[..]).unwrap().format_version(),
        VM_VALUE_SELECTION
    );
    check_session_edits(&ir, &vm);
}

fn check_session_edits(ir: &[u8], vm: &[u8]) {
    load_vm(vm).unwrap();
    let ir: Json = serde_json::from_slice(ir).unwrap();
    let vm: Json = serde_json::from_slice(vm).unwrap();
    let body = |pc: usize, name: &str| {
        let path = format!("/body/instructions/{pc}/2/process_task/operation");
        let id = vm["functions"]
            .as_array()
            .unwrap()
            .iter()
            .position(|f| f.pointer(&path).and_then(Json::as_str) == Some(name))
            .unwrap();
        format!("/functions/{id}/body")
    };
    // Swap the two public parameters before the call to the helper.
    let public = vm["functions"]
        .as_array()
        .unwrap()
        .iter()
        .position(|f| {
            f["name"]
                .as_str()
                .is_some_and(|name| name.ends_with("_start"))
                && f["parameter_count"] == 3
        })
        .unwrap();
    let call = format!("/functions/{public}/body/0/4/bind/5/4/call/arguments");
    let mut passed = ir.pointer(&call).unwrap().clone();
    let limit = passed[1][4].take();
    passed[1][4] = passed[2][4].take();
    passed[2][4] = limit;
    reject_edits(&ir, &[(&call, passed)]);
    let loads = format!("/functions/{public}/body/instructions");
    let mut passed = vm.pointer(&loads).unwrap().clone();
    passed[1][2]["load"] = json!(2);
    passed[2][2]["load"] = json!(1);
    reject_edits(&vm, &[(&loads, passed)]);

    let start = body(9, "session_start");
    let line = body(3, "wait_line");
    let close = body(3, "close_stdin");

    // Swap only the two u64 reads, preserving their node IDs and source spans.
    let read = format!("{start}/3/4/bind/5");
    let args = format!("{read}/4/process_session_start");
    let arguments = ir.pointer(&args).unwrap();
    let mut swapped = arguments.clone();
    let limit = swapped[1][4].take();
    swapped[1][4] = swapped[2][4].take();
    swapped[2][4] = limit;
    reject_edits(
        &ir,
        &[
            (&args, swapped),
            // The unary task encoding cannot supply the session limits.
            (
                &format!("{read}/4"),
                json!({"process_task":["session_start", arguments[0]]}),
            ),
            (
                &format!("{start}/1/4/bind/5/4/read"),
                ir.pointer(&format!("{start}/2/4/bind/5/4/read"))
                    .unwrap()
                    .clone(),
            ),
            (&format!("{read}/2"), json!(0)),
            (&format!("{start}/0/4/bind/3"), json!(false)),
            (&format!("{start}/3/4/bind/4"), json!(true)),
            (&format!("{line}/1/4/bind/5/2"), json!(0)),
            (
                &format!("{close}/1/4/bind/5/4/process_task/0"),
                json!("wait"),
            ),
        ],
    );

    let steps = format!("{start}/instructions");
    let mut swapped = vm.pointer(&steps).unwrap().clone();
    swapped[7][2]["load"] = json!(5);
    swapped[8][2]["load"] = json!(4);
    let close_op = format!("{close}/instructions/3/2/process_task");
    let state = vm.pointer(&format!("{close_op}/outcome")).unwrap();
    reject_edits(
        &vm,
        &[
            (&steps, swapped),
            (&format!("{steps}/2/2/load"), json!(2)),
            (&format!("{steps}/9/0/2"), json!(0)),
            (
                &format!("{steps}/9/2/process_task/operation"),
                json!("start"),
            ),
            (&format!("{steps}/9/2/process_task/outcome"), state.clone()),
            (&format!("{line}/instructions/3/0/2"), json!(0)),
            (
                &format!("{line}/instructions/3/2/process_task/outcome"),
                state.clone(),
            ),
            (&format!("{close_op}/operation"), json!("wait")),
        ],
    );
}

#[test]
fn validate_process_wrapper_even_when_unused() {
    for (tail, ir_version, vm_version) in [
        ("", IR_PROCESS, VM_PROCESS),
        ("flush();", IR_FLUSH, VM_FLUSH),
    ] {
        check_process_wrapper(tail, ir_version, vm_version);
    }
}

fn check_process_wrapper(tail: &str, ir_version: u16, vm_version: u16) {
    let (ir, vm) = save(&format!(
        r#"import "std:process::run" as child; print(7);{tail}"#
    ));
    load_vm(&vm[..]).unwrap();
    for (bytes, machine) in [(ir, false), (vm, true)] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        let (key, version) = if machine {
            ("vm_format_version", vm_version)
        } else {
            ("format_version", ir_version)
        };
        assert_eq!(image[key], version);
        assert_eq!(image["imports"][0]["name"], "std:process::run");
        assert_eq!(image["imports"][1]["name"], "std:process");
        reject_edits(
            &image,
            &[
                (&format!("/{key}"), json!(version - 1)),
                ("/imports/0/text", json!("")),
                ("/imports/1/standard_version", json!(999)),
                ("/records/0/name", json!("OtherRequest")),
                ("/records/11/name", json!("OtherOutcome")),
                ("/records/0/fields/0/name", json!("other_target")),
                ("/records/10/fields/0/name", json!("other_field")),
                ("/records/11/fields/1/name", json!("other_output")),
            ],
        );
        let op = if machine {
            "/body/instructions/3/2/process_run"
        } else {
            "/body/1/4/bind/5/4/process_run"
        };
        let id = image["functions"]
            .as_array()
            .unwrap()
            .iter()
            .position(|f| f.pointer(op).is_some())
            .unwrap();
        let body = format!("/functions/{id}/body");
        if machine {
            let ops = format!("{body}/instructions");
            reject_edits(
                &image,
                &[
                    (&format!("{ops}/3/0/2"), json!(0)),
                    (&format!("{ops}/3/2/process_run/request"), json!(11)),
                    (&format!("{ops}/3/2/process_run/outcome"), json!(0)),
                    (&format!("{ops}/1/2"), json!({"store":1})),
                    (&format!("{ops}/2/2/load"), json!(0)),
                    (&format!("{body}/slots/2/mutable"), json!(true)),
                ],
            );
        } else {
            let bind = format!("{body}/1/4/bind");
            reject_edits(
                &image,
                &[
                    (&format!("{bind}/5/2"), json!(0)),
                    (&format!("{bind}/5/4/process_run/4/read/0"), json!(1)),
                    (&format!("{body}/0/4/bind/3"), json!(false)),
                    (&format!("{bind}/4"), json!(true)),
                ],
            );
        }
    }
}

#[test]
fn process_tasks_require_their_own_types_inputs_and_source_operations() {
    // The wrappers are saved even when only the import appears in user code.
    let (ir, vm) = save(r#"import "std:process::task" as jobs; print(1);"#);
    load_vm(&vm[..]).unwrap();
    for (bytes, machine) in [(ir, false), (vm, true)] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        let (key, version, operation) = if machine {
            (
                "vm_format_version",
                VM_PROCESS_TASKS,
                "/body/instructions/3/2/process_task/operation",
            )
        } else {
            (
                "format_version",
                IR_PROCESS_TASKS,
                "/body/1/4/bind/5/4/process_task/0",
            )
        };
        assert_eq!(image[key], version);
        let wrapper = |name: &str| {
            let id = image["functions"]
                .as_array()
                .unwrap()
                .iter()
                .position(|f| f.pointer(operation).and_then(Json::as_str) == Some(name))
                .unwrap();
            format!("/functions/{id}")
        };
        let start = wrapper("start");
        let wait = wrapper("wait");
        // Wait and cancel share their argument and result types. Their origins differ.
        reject_edits(
            &image,
            &[
                (&format!("/{key}"), json!(version - 1)),
                ("/imports/0/text", json!("")),
                ("/records/0/variants/0", json!("Different")),
                ("/records/1/fields/0/name", json!("other_id")),
                ("/records/1/fields/1/ty/record", json!(2)),
                ("/records/2/name", json!("OtherRequest")),
                (&format!("{wait}{operation}"), json!("cancel")),
                (&format!("{start}{operation}"), json!("tcp_send")),
            ],
        );
        if machine {
            let ops = format!("{start}/body/instructions");
            reject_edits(
                &image,
                &[
                    (&format!("{ops}/1/2"), json!({"store":1})),
                    (&format!("{ops}/2/2/load"), json!(0)),
                    (&format!("{ops}/3/2/process_task/outcome"), json!(0)),
                    (&format!("{start}/body/slots/2/mutable"), json!(true)),
                ],
            );
        } else {
            let parameter = image
                .pointer(&format!("{start}/body/0/4/bind/5/4/read"))
                .unwrap();
            reject_edits(
                &image,
                &[
                    (&format!("{start}/body/0/4/bind/3"), json!(false)),
                    (
                        &format!("{start}/body/1/4/bind/5/4/process_task/1/4/read"),
                        parameter.clone(),
                    ),
                    (&format!("{start}/body/1/4/bind/4"), json!(true)),
                ],
            );
        }
    }
}
