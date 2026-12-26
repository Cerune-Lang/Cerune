use super::*;
use serde_json::json;

#[test]
fn saved_images_reject_session_operations_before_execution() {
    let (ast, sources) = crate::modules::parse_inline_with_sources(
        "<memory>",
        r#"import "std:process::session" as session; print(7);"#,
    )
    .unwrap();
    let program = crate::ir::builder::build(&ast).unwrap();
    let depth = NonZeroU32::new(128).unwrap();
    for result in [
        save_ir_with_sources(&program, &sources, depth),
        save_vm_with_sources(&program, &sources, depth),
    ] {
        assert_eq!(
            result.unwrap_err(),
            "images do not support process sessions"
        );
    }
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
