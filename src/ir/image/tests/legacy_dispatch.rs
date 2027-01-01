use super::*;
use crate::bytecode::{InstructionKind as Op, InstructionOrigin};
use crate::runtime::trace::Event;
use serde_json::json;

// The old dispatcher used nodes 2 and 3 to copy its first argument into $match0.
// Both IR nodes and VM origins start with [id, file, start, end].
fn shift_after_copy(value: &mut Json) {
    match value {
        Json::Array(row) => {
            if row.len() >= 4 && row[..4].iter().all(Json::is_u64) {
                row[0] = json!(row[0].as_u64().unwrap() + 2);
            }
            row.iter_mut().for_each(shift_after_copy);
        }
        Json::Object(fields) => fields.values_mut().for_each(shift_after_copy),
        _ => {}
    }
}

fn legacy_images() -> (Json, Json) {
    let (mut ir, mut vm) = images("fn id(x:i64)->i64 { return x; } print(invoke(fn id,7));");
    for image in [&mut ir, &mut vm] {
        shift_after_copy(&mut image["functions"][1]["body"]);
        shift_after_copy(&mut image["entry"]);
    }

    ir["format_version"] = json!(70);
    let read = json!([3, 0, 38, 53, {"read": 1}]);
    let binding = json!([3, "$match0", {"record": 0}, false, false, read]);
    let body = ir["functions"][1]["body"].as_array_mut().unwrap();
    body.insert(0, json!([2, 0, 38, 53, {"bind": binding}]));

    vm["vm_format_version"] = json!(63);
    let body = &mut vm["functions"][1]["body"];
    let slot = json!({"name": "$match0", "ty": {"record": 0}, "mutable": false});
    body["slots"].as_array_mut().unwrap().push(slot);
    let steps = body["instructions"].as_array_mut().unwrap();
    steps.insert(0, json!([[3, 0, 38, 53], null, {"load": 0}]));
    steps.insert(1, json!([[2, 0, 38, 53], null, {"store": 2}]));
    (ir, vm)
}

#[test]
fn ir_70_and_vm_63_keep_the_single_target_call_and_check_the_tag_copy() {
    let (ir, vm) = legacy_images();
    let program = load_ir(&serde_json::to_vec(&ir).unwrap()[..]).unwrap();
    let machine = load_vm(&serde_json::to_vec(&vm).unwrap()[..]).unwrap();
    assert_eq!(program.format_version(), 70);
    assert_eq!(machine.format_version(), 63);

    let (output, trace) = ir_executor::run_with_trace(program.program(), 4);
    assert_eq!(output.unwrap(), "7\n");
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), "7\n");
    let [Event::Call { function, site }, Event::Return { .. }] = trace.events() else {
        panic!("expected just the call to id and its return");
    };
    assert_eq!(function.0, 0);
    assert_eq!(site.node.unwrap().0, 5);
    assert_eq!(program.sources().slice(site.span), Some("invoke(fn id,7)"));
    let call = &machine.program().functions[1].instructions[3];
    assert!(matches!(call.kind, Op::Call { function_id: 0, .. }));
    assert_eq!(
        call.origin,
        InstructionOrigin::Source {
            node_id: site.node.unwrap(),
            span: site.span,
        }
    );

    reject_edits(
        &ir,
        &[
            ("/functions/1/body/0/4/bind/1", json!("$other")),
            ("/functions/1/body/1/4/return/2", json!(39)),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/functions/1/body/slots/2/name", json!("$other")),
            ("/functions/1/body/instructions/3/0/2", json!(39)),
        ],
    );
}
