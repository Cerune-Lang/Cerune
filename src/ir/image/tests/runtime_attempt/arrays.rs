use super::*;
use serde_json::json;

const SLICE: &str = include_str!("../../../../../examples/runtime_slice.ceru");
const ASSIGN: &str = include_str!("../../../../../examples/runtime_assignment.ceru");
const ASSIGN_OUTPUT: &str = "array-index-out-of-bounds\ncolumn\narray-index-out-of-bounds\ncolumn\nvalue\ndivision-by-zero\ncolumn\nvalue\n8\n";

#[test]
fn a_failed_slice_keeps_the_original_array_available() {
    replay_example(
        SLICE,
        1,
        "20\narray-index-out-of-bounds\narray-range-out-of-bounds\n40\n",
    );
}

#[test]
fn a_failed_assignment_stops_before_the_next_operand() {
    let (ir, trace) = replay_example(ASSIGN, 2, ASSIGN_OUTPUT);
    let calls: Vec<_> = trace
        .events()
        .iter()
        .filter_map(|event| match event {
            Event::Call { site, .. } => ir.sources().slice(site.span),
            _ => None,
        })
        .filter(|s| matches!(*s, "column(col)" | "replacement(divisor)"))
        .collect();
    assert_eq!(
        calls,
        [
            "column(col)",
            "column(col)",
            "replacement(divisor)",
            "column(col)",
            "replacement(divisor)"
        ]
    );
}

#[test]
fn the_right_side_reads_the_old_value_before_writing_the_new_one() {
    let source = ASSIGN.replace(
        " = replacement(divisor);",
        " = rows[row][col] + replacement(divisor);",
    );
    // The final call adds 24 / 3 to rows[0][1], initially 2.
    replay_example(&source, 2, &ASSIGN_OUTPUT.replace("8\n", "10\n"));
}

#[test]
fn fixed_rows_preserve_the_same_assignment_order_with_static_storage() {
    let source = ASSIGN.replace(
        "[[i64; 2]] = array_copy([[1, 2], [3, 4]])",
        "[[i64; 2]; 2] = [[1, 2], [3, 4]]",
    );
    assert!(!source.contains("array_copy"));
    replay_example(&source, 2, ASSIGN_OUTPUT);
}

#[test]
fn each_update_releases_the_array_on_every_return_and_respects_the_saved_limit() {
    let (ast, sources) = crate::modules::parse_inline_with_sources("<memory>", ASSIGN).unwrap();
    let mut p = crate::ir::builder::build(&ast).unwrap();
    let depth = NonZeroU32::new(2).unwrap();
    for limit in [32, 31] {
        p.array_heap_limit = limit;
        let a = save_ir_with_sources(&p, &sources, depth).unwrap();
        let b = save_vm_with_sources(&p, &sources, depth).unwrap();
        let ir = load_ir(&a[..]).unwrap();
        let vm = load_vm(&b[..]).unwrap();
        let original = ir_executor::run(&p);
        assert_eq!(ir_executor::run(ir.program()), original);
        let machine = crate::run_bytecode(vm.program());
        if limit == 32 {
            assert_eq!(original.unwrap(), ASSIGN_OUTPUT);
            assert_eq!(machine.unwrap(), ASSIGN_OUTPUT);
        } else {
            let failure = original.unwrap_err();
            let stop = failure.runtime_failure().unwrap();
            assert_eq!(stop.code.name(), "allocation-limit-exceeded");
            assert_eq!(failure.output(), "");
            assert_eq!(machine.unwrap_err().runtime_failure(), Some(stop));
        }
    }
}

#[test]
fn the_same_bracket_stops_an_ordinary_call_and_identifies_a_captured_error() {
    for (sample, marker, name, args, where_, output) in [
        (
            SLICE,
            "show(rt::attempt",
            "stop",
            "read(borrow values, 4)",
            "values[index]",
            "",
        ),
        (
            ASSIGN,
            "show(rt::attempt",
            "e",
            "update(0, 2, 3)",
            "[column(col)]",
            "column\n",
        ),
        (
            ASSIGN,
            "show(rt::attempt",
            "e",
            "update(2, 0, 3)",
            "[row]",
            "",
        ),
    ] {
        let head = sample.split_once(marker).unwrap().0.replace(&format!("print({name}.code);"),
            &format!("print({name}.code); print({name}.node_id); print({name}.source_id); print({name}.byte_start); print({name}.byte_end);"));
        let source = format!("{head}show(rt::attempt::<i64>({args}));\nprint({args});\nprint(99);");
        let (p, ir, vm) = round_trip(&source, 2);
        let direct = ir_executor::run(&p).unwrap_err();
        let stop = direct.runtime_failure().unwrap();
        assert_eq!(ir.sources().slice(stop.span), Some(where_));
        assert_eq!(vm.sources().slice(stop.span), Some(where_));
        assert_eq!(
            direct.output(),
            format!(
                "{output}array-index-out-of-bounds\n{}\n{}\n{}\n{}\n{output}",
                stop.node_id.0,
                stop.span.source_id().index(),
                stop.span.start(),
                stop.span.end()
            )
        );
        let (result, trace) = ir_executor::run_with_trace(ir.program(), 128);
        assert_eq!(result.unwrap_err(), direct);
        assert_eq!(trace.events().last(), Some(&Event::Stop(stop)));
        let machine = crate::run_bytecode(vm.program()).unwrap_err();
        assert_eq!(machine.runtime_failure(), Some(stop));
        assert_eq!(machine.vm_error().output(), direct.output());
    }
}

fn saved(source: &str) -> (Json, Json) {
    let (ir, vm) = save(source);
    (
        serde_json::from_slice(&ir).unwrap(),
        serde_json::from_slice(&vm).unwrap(),
    )
}

#[test]
fn the_range_check_uses_the_same_window_and_endpoints_as_the_read() {
    let (ir, vm) = saved(SLICE);
    let id = ir["functions"]
        .as_array()
        .unwrap()
        .iter()
        .position(|f| {
            f["signature"]["name"]
                .as_str()
                .unwrap()
                .starts_with("$slice_range_")
        })
        .unwrap();
    let body = format!("/functions/{id}/body");
    let block = ir.pointer(&body).unwrap();
    let check = &block[4][4]["range_check"];
    let error =
        format!("{body}/3/4/if/then_body/0/4/return/4/construct/fields/2/value/4/construct/fields");
    assert_eq!(
        ir.pointer(&error).unwrap()[0]["value"][4]["string"],
        "array-range-out-of-bounds"
    );
    let mut swapped = block.clone();
    swapped.as_array_mut().unwrap().swap(1, 2);
    reject_edits(
        &ir,
        &[
            (&body, swapped),
            (
                &format!("{body}/4/4/range_check/1/4/read"),
                check[2][4]["read"].clone(),
            ),
            (
                &format!("{body}/0/4/bind/5/4/binary/operands/0/4/index/1/4/i64"),
                json!(0),
            ),
            (
                &format!("{error}/0/value/4/string"),
                json!("array-index-out-of-bounds"),
            ),
            (
                &format!("{error}/1/value/4/integer/value"),
                block[3][0].clone(),
            ),
        ],
    );
    let steps = format!("{body}/instructions");
    let ops = vm.pointer(&steps).unwrap().as_array().unwrap();
    let at = ops.iter().position(|s| s[2] == "range_check").unwrap();
    let fail = ops
        .iter()
        .position(|s| s[2]["string"] == "array-range-out-of-bounds")
        .unwrap();
    reject_edits(
        &vm,
        &[
            (&format!("{steps}/1/2/i64"), json!(0)),
            (
                &format!("{steps}/{}/2/load", at - 2),
                ops[at - 1][2]["load"].clone(),
            ),
            (&format!("{steps}/{}/2/load", at + 5), json!(2)),
            (
                &format!("{steps}/{fail}/2/string"),
                json!("array-index-out-of-bounds"),
            ),
            (
                &format!("{steps}/{}/2/integer/value", fail + 1),
                ops[at - 1][0][0].clone(),
            ),
        ],
    );
}

#[test]
fn the_write_must_use_the_checked_row_then_column_before_releasing_the_owner() {
    let (ir, vm) = saved(ASSIGN);
    let body = "/functions/2/body";
    let block = ir.pointer(body).unwrap();
    let statements = block.as_array().unwrap();
    let at = statements
        .iter()
        .position(|s| s[4].get("set_element").is_some())
        .unwrap();
    let write = format!("{body}/{at}/4/set_element");
    let row = &ir.pointer(&write).unwrap()["index"][4]["read"];
    let mut early = block.clone();
    let count = statements.len();
    assert!(statements[count - 2][4].get("call").is_some());
    early.as_array_mut().unwrap().swap(count - 3, count - 2);
    let mut missing = block.clone();
    missing.as_array_mut().unwrap().remove(count - 2);
    reject_edits(
        &ir,
        &[
            (&format!("{write}/rest/0/index/4/read"), row.clone()),
            (body, early),
            (body, missing),
        ],
    );
    let steps = format!("{body}/instructions");
    let ops = vm.pointer(&steps).unwrap().as_array().unwrap();
    let at = ops
        .iter()
        .position(|s| s[2].get("check_element").is_some())
        .unwrap();
    let first = ops.iter().position(|s| s[2] == "index_check").unwrap();
    assert!(ops[at + 2][2].get("check_path").is_some());
    let count = ops.len();
    let mut early = ops.clone();
    early[count - 5..count - 2].rotate_left(1);
    let mut missing = ops.clone();
    missing.drain(count - 4..count - 2);
    reject_edits(
        &vm,
        &[
            (
                &format!("{steps}/{}/2/load", at + 1),
                ops[at - 1][2]["load"].clone(),
            ),
            (&format!("{steps}/{}/2/load", first - 1), json!(1)),
            (&steps, Json::Array(early)),
            (&steps, Json::Array(missing)),
        ],
    );
}

#[test]
fn an_attempt_borrows_the_selected_array_when_two_have_the_same_length() {
    let source = SLICE.replace(
        "values: [i64; 4]",
        "spare: [i64; 4] = [1, 2, 3, 4];\nvalues: [i64; 4]",
    );
    let (ir, vm) = saved(&source);
    let backing = "/entry/top_level/2/4/bind/5/4/call/arguments/0/4/borrow_fixed";
    let mut other = ir.pointer(backing).unwrap().clone();
    assert_eq!(other["name"], "values");
    other["id"] = ir["entry"]["top_level"][0][4]["bind"][0].clone();
    other["name"] = json!("spare");
    reject_edits(&ir, &[(backing, other)]);
    let slot = "/entry/instructions/4/2/borrow_fixed/slot";
    assert_eq!(vm.pointer(slot).unwrap(), 1);
    reject_edits(&vm, &[(slot, json!(0))]);
}

#[test]
fn a_depth_failure_inside_the_column_stops_before_the_call_prints() {
    let (original, ir, vm) = round_trip(ASSIGN, 1);
    let direct = ir_executor::run_with_call_limit(&original, ir.call_depth_limit()).unwrap_err();
    let failure = direct.call_failure().unwrap();
    assert_eq!(
        ir.sources().slice(failure.attempted().origin.unwrap().span),
        Some("column(col)")
    );
    assert_eq!(direct.output(), "array-index-out-of-bounds\n");
    assert_eq!(
        ir_executor::run_with_call_limit(ir.program(), ir.call_depth_limit()).unwrap_err(),
        direct
    );
    let other = crate::vm::run_with_call_limit(vm.program(), vm.call_depth_limit()).unwrap_err();
    assert_eq!(other.call_failure(), Some(failure));
    assert_eq!(other.output(), direct.output());
}
