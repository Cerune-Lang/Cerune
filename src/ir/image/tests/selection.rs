use super::*;
use serde_json::json;

fn replay(code: &str, expected: &str, versions: (u16, u16)) {
    let (ir, vm) = save(code);
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    assert_eq!(
        (ir.format_version(), vm.format_version()),
        versions,
        "{code}"
    );
    assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
}

#[test]
fn selections_without_enum_records_round_trip() {
    for (source, output) in [
        ("v: = if true { 1 } else { 2 }; print(v);", "1\n"),
        (
            "fn get(xs:[i64;2], i:i64)->i64 {
                return if i == 0 { xs[0] } else if i == 1 { xs[1] } else { -1 };
             }
             print(get([4,7], 0)); print(get([4,7], 1)); print(get([4,7], 2));",
            "4\n7\n-1\n",
        ),
        (
            r#"prefix:=concat("春","風");
               print(if false { "冬" } else { concat(prefix, "。") });"#,
            "春風。\n",
        ),
        (
            "type Point{x:i64} p:=if false {Point{x:0}} else {Point{x:2}}; print(p.x);",
            "2\n",
        ),
    ] {
        replay(source, output, (IR_VALUE_SELECTION, VM_VALUE_SELECTION));
    }
}

#[test]
fn selection_helpers_survive_other_operations_and_existing_matches_keep_their_formats() {
    replay(
        "const N:i64=9; print(if true { N } else { 0 });",
        "9\n",
        (IR_VALUE_SELECTION, VM_VALUE_SELECTION),
    );
    replay(
        "print(if false { 1 / 0 } else { 7 }); flush();",
        "7\n",
        (IR_VALUE_SELECTION, VM_VALUE_SELECTION),
    );
    replay(
        "enum E{A,B} x:=E::A{}; print(match x {E::A{}=>if true { 8 } else { 9 },E::B{}=>0,});",
        "8\n",
        (IR_VALUE_SELECTION, VM_VALUE_SELECTION),
    );
    replay(
        "enum E{A,B} x:=E::A{}; print(match x {E::A{}=>1,E::B{}=>2,});",
        "1\n",
        (IR_VARIANTS, VM_VARIANTS),
    );
}

#[test]
fn a_stop_in_the_selected_value_keeps_its_origin_and_prior_output() {
    let (ir, vm) = save(
        "fn test()->bool {print(7);return false;}
         print(if test() { 1 / 0 } else { 2 / 0 }); print(9);",
    );
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let error = ir_executor::run(ir.program()).unwrap_err();
    let other = crate::run_bytecode(vm.program()).unwrap_err();
    let failure = error.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "division-by-zero");
    assert_eq!(ir.sources().slice(failure.span), Some("2 / 0"));
    assert_eq!(other.runtime_failure(), Some(failure));
    assert_eq!(error.output(), "7\n");
    assert_eq!(other.vm_error().output(), error.output());
}

#[test]
fn reject_wrong_versions_and_malformed_unselected_values() {
    let (ir, vm) = images("print(if true { 1 } else { 2 });");
    assert!(ir.get("records").is_none() && vm.get("records").is_none());
    assert_eq!(ir["functions"][0]["signature"]["helper"], "if_value");
    assert_eq!(vm["functions"][0]["helper"], "if_value");
    let branch = "/functions/0/body/0/4/if";
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(IR_PROCESS_SESSIONS)),
            ("/format_version", json!(IR_EXPANDED_IDS)),
            ("/functions/0/signature/helper", json!("match_select")),
            ("/functions/0/signature/name", json!("$match_select0")),
            ("/functions/0/signature/helper", Json::Null),
            (&format!("{branch}/condition/4"), json!({"i64":1})),
            (
                &format!("{branch}/else_body/0/4/return/4"),
                json!({"bool":true}),
            ),
        ],
    );
    let steps = "/functions/0/body/instructions";
    let skipped = vm
        .pointer(steps)
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .position(|step| step[2]["i64"] == 2)
        .unwrap();
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(VM_PROCESS_SESSIONS)),
            ("/vm_format_version", json!(VM_EXPANDED_IDS)),
            ("/functions/0/helper", json!("match_select")),
            ("/functions/0/name", json!("$match_select0")),
            ("/functions/0/helper", Json::Null),
            (&format!("{steps}/0/2"), json!({"i64":1})),
            (&format!("{steps}/{skipped}/2"), json!({"bool":true})),
        ],
    );
    let (ir, vm) = images("const FLAG:bool=true; print(FLAG);");
    reject_edits(&ir, &[("/format_version", json!(IR_VALUE_SELECTION))]);
    reject_edits(&vm, &[("/vm_format_version", json!(VM_VALUE_SELECTION))]);
}

#[test]
fn changing_helper_kind_and_all_names_cannot_hide_one_of_two_branches() {
    let (ir, vm) = save("print(if true {1} else {2}); print(if false {3} else {4});");
    let loaded = load_ir(&ir[..]).unwrap();
    let (_, trace) = ir_executor::run_with_trace(loaded.program(), 64);
    let branches: Vec<_> = trace
        .events()
        .iter()
        .filter_map(|event| {
            if let crate::runtime::trace::Event::Branch { site, taken } = event {
                Some((loaded.sources().slice(site.span).unwrap(), *taken))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(branches, [("true", true), ("false", false)]);
    assert!(
        load_vm(&vm[..])
            .unwrap()
            .program()
            .functions
            .iter()
            .all(|f| f.lowering == Some(crate::ir::LoweringKind::IfValue))
    );
    for (bytes, machine) in [(ir, false), (vm, true)] {
        // Keep the other if so that the image still needs the same format.
        let changed = String::from_utf8(bytes)
            .unwrap()
            .replace("$if_value0", "$match_select0")
            .replacen("\"if_value\"", "\"match_select\"", 1);
        let error = if machine {
            load_vm(changed.as_bytes()).unwrap_err()
        } else {
            load_ir(changed.as_bytes()).unwrap_err()
        };
        assert_eq!(error, "selection helper origin does not match branch kind");
    }
}

#[test]
fn selections_keep_expanded_ids_and_source_limits() {
    let source = "print(if false { 3 } else { 5 });";
    let (ast, sources) = crate::modules::parse_inline_with_sources("<memory>", source).unwrap();
    let mut program = crate::ir::builder::build(&ast).unwrap();
    let limit = NonZeroU32::MIN;
    let last = ir_node_limit(IR_EXPANDED_IDS) - 1;
    program.statements[0].id = NodeId(last);
    let ir = save_ir_with_sources(&program, &sources, limit).unwrap();
    let vm = save_vm_with_sources(&program, &sources, limit).unwrap();
    let restored = load_ir(&ir[..]).unwrap();
    assert_eq!(restored.format_version(), IR_VALUE_SELECTION);
    assert_eq!(restored.program(), &program);
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(machine.format_version(), VM_VALUE_SELECTION);
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), "5\n");
    for (bytes, header, earlier) in [
        (ir, "/format_version", IR_EXPANDED_IDS),
        (vm, "/vm_format_version", VM_EXPANDED_IDS),
    ] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        reject_edits(
            &image,
            &[
                (header, json!(earlier)),
                ("/source_text", json!(" ".repeat(MAX_SOURCE_BYTES + 1))),
            ],
        );
    }
    program.statements[0].id = NodeId(last + 1);
    assert!(save_ir_with_sources(&program, &sources, limit).is_err());
    assert!(save_vm_with_sources(&program, &sources, limit).is_err());
}

#[test]
fn a_selection_in_a_constant_cannot_impersonate_a_match() {
    let source = "const X:i64=if true { 3 } else { 0 }; print(X);";
    let (ast, sources) = crate::modules::parse_inline_with_sources("<memory>", source).unwrap();
    let program = crate::ir::builder::build(&ast).unwrap();
    let limit = NonZeroU32::new(3).unwrap();
    for result in [
        save_ir_with_sources(&program, &sources, limit),
        save_vm_with_sources(&program, &sources, limit),
    ] {
        assert_eq!(
            result.unwrap_err(),
            "conditional expression in a constant initializer is unsupported"
        );
    }
}
