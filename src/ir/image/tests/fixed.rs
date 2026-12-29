use super::*;
use serde_json::json;

const WRITTEN: &str = "mut a:[i64;2]=[3,4];a[1]=8;print(a[1]);";

#[test]
fn read_only_local_table_keeps_index_effects_and_the_first_stop_in_both_images() {
    let source = r#"
        const fn inc(n:i64)->i64 { return n + 1; }
        const TABLE:[i64;2] = [inc(3),inc(4)];
        fn mark(n:i64)->i64 { print(n); return n; }
        fn lookup(i:i64)->i64 {
            sizes:[i64;2] = TABLE;
            return mark(9) + sizes[mark(i)] + mark(7);
        }
        print(lookup(1));
        print(lookup(2));"#;

    // Allocating elsewhere should leave the entire lookup function, including
    // source nodes and operand order, identical to the one without a heap.
    let (plain, _) = save(source);
    let reference = load_ir(&plain[..]).unwrap();
    let (ir, vm) = save(&format!(r#"{source} print(concat("a","b"));"#));
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let lookup = reference
        .program()
        .function_definitions
        .iter()
        .find(|f| f.name == "lookup")
        .unwrap();
    assert_eq!(&ir.program().function_definitions[lookup.id.0], lookup);
    assert_eq!(ir.program().constant_definitions, vm.constants());

    let (_, expected) = ir_executor::run_with_trace(reference.program(), 32);
    let (outcome, trace) = ir_executor::run_with_trace(ir.program(), 32);
    assert_eq!(trace.incomplete(), None);
    assert_eq!(trace.events(), expected.events());
    let error = outcome.unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(
        stop.code,
        crate::runtime::FailureCode::ArrayIndexOutOfBounds
    );
    assert_eq!(
        &source[stop.span.start()..stop.span.end()],
        "sizes[mark(i)]"
    );
    assert_eq!(error.output(), "9\n1\n7\n21\n9\n2\n");
    let machine = crate::run_bytecode(vm.program()).unwrap_err();
    assert_eq!(machine.runtime_failure(), Some(stop));
    assert_eq!(machine.vm_error().output(), error.output());
}

#[test]
fn string_table_releases_its_elements_between_calls() {
    let mut ir = crate::compile_to_ir(
        r#"fn length()->i64 {
            words:[string;1]=[concat("a","b")];
            return byte_len(words[0]);
        }
        print(length()); print(length());"#,
    )
    .unwrap();
    ir.string_heap_limit = 2;
    let vm = crate::bytecode::lower(&ir).unwrap();
    assert_eq!(ir_executor::run(&ir).unwrap(), "2\n2\n");
    assert_eq!(crate::run_bytecode(&vm).unwrap(), "2\n2\n");
}

#[test]
fn array_shapes_and_indices_must_agree_before_execution() {
    let (ir, vm) = images(WRITTEN);
    assert_eq!(ir["format_version"], 12);
    assert_eq!(vm["vm_format_version"], 7);
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(11)),
            ("/entry/top_level/0/op/bind/declaration/ty/length", json!(3)),
            (
                "/entry/top_level/0/op/bind/value/op/array/element",
                json!("bool"),
            ),
            (
                "/entry/top_level/0/op/bind/value/op/array/values",
                json!([]),
            ),
            ("/entry/top_level/0/op/bind/mutable", json!(false)),
            (
                "/entry/top_level/1/op/set_element/index/op",
                json!({"bool":true}),
            ),
            ("/entry/top_level/1/op/set_element/range/end", json!(21)),
            (
                "/entry/top_level/1/op/set_element/value/op",
                json!({"bool":true}),
            ),
            (
                "/entry/top_level/2/op/print_i64/op/index/1/op",
                json!({"bool":true}),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(6)),
            ("/entry/slots/0/ty/length", json!(0)),
            ("/entry/slots/0/mutable", json!(false)),
            ("/entry/instructions/2/op/array/length", json!(usize::MAX)),
            ("/entry/instructions/2/op/array/element", json!("bool")),
            ("/entry/instructions/10/op/index/length", json!(1)),
            ("/entry/instructions/10/op/index/element", json!("bool")),
        ],
    );
}

#[test]
fn element_assignment_preserves_the_index_until_the_matching_write() {
    let (_, vm) = images(WRITTEN);
    let steps = &vm["entry"]["instructions"];
    assert_eq!(steps[5]["op"], json!({"check_element":0}));
    assert_eq!(steps[7]["op"], json!({"set_element":0}));
    // The remaining instructions still leave an i64 index and value on the stack.
    let mut unchecked = steps.clone();
    unchecked.as_array_mut().unwrap().remove(5);
    reject_edits(&vm, &[("/entry/instructions", unchecked)]);
    reject_edits(
        &vm,
        &[
            ("/entry/instructions/4/op", json!({"bool":true})),
            ("/entry/instructions/5/op", json!({"set_element":0})),
            ("/entry/instructions/5/origin/1/end", json!(29)),
            ("/entry/instructions/6/op", json!({"negate":"i64"})),
            ("/entry/instructions/6/op", json!({"bool":false})),
            ("/entry/instructions/7/origin/0", json!(12)),
            ("/entry/instructions/7/op", json!({"check_element":0})),
        ],
    );
    let (_, vm) = images("mut a:[i64;1]=[1];mut b:[i64;1]=[2];a[0]=b[0];");
    let write = vm["entry"]["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .position(|s| s["op"]["set_element"] == 0)
        .unwrap();
    reject_edits(
        &vm,
        &[(
            &format!("/entry/instructions/{write}/op/set_element"),
            json!(1),
        )],
    );
}

#[test]
fn signatures_require_fixed_array_support_even_without_an_array_literal() {
    for code in [
        "fn size(a:[i64;2])->i64{return array_len(a);}",
        // The version check must catch a changed length even if no instruction reads a.
        "fn f(a:[i64;64])->i64{return 0;}",
    ] {
        let (ir, vm) = images(code);
        reject_edits(
            &ir,
            &[
                ("/format_version", json!(11)),
                (
                    "/functions/0/signature/parameters/0/binding/ty/length",
                    json!(65),
                ),
            ],
        );
        reject_edits(
            &vm,
            &[
                ("/vm_format_version", json!(6)),
                ("/functions/0/body/slots/0/ty/length", json!(65)),
            ],
        );
    }
}

#[test]
fn shared_for_in_origins_do_not_allow_skipping_the_cursor_update() {
    let (_, vm) = images("a:[i64;2]=[4,5];for(n:i64 in a){continue;}");
    let steps = vm["entry"]["instructions"].as_array().unwrap();
    let next = steps
        .iter()
        .position(|s| s["op"].get("continue").is_some())
        .unwrap();
    let test = steps
        .iter()
        .position(|s| s["op"].get("for").is_some())
        .unwrap();
    let exit = steps[test]["op"]["for"].as_u64().unwrap() as usize;
    let head = steps[exit - 1]["op"]["jump"].as_u64().unwrap() as usize;
    assert_eq!(steps[next]["op"]["continue"], next + 1);
    assert_eq!(steps[head - 1]["origin"][1], steps[test]["origin"][1]);
    reject_edits(
        &vm,
        &[
            (
                &format!("/entry/instructions/{next}/op/continue"),
                json!(head),
            ),
            (
                &format!("/entry/instructions/{next}/op/continue"),
                json!(next + 2),
            ),
            (
                &format!("/entry/instructions/{}/op/jump", exit - 1),
                json!(head - 2),
            ),
        ],
    );
}

#[test]
fn wide_fixed_literals_keep_copy_semantics_and_previous_lengths_keep_their_formats() {
    for n in [64, 65, 128] {
        let index = n - 1;
        let code = format!(
            "mut a:[i64;{n}]=[{}7]; b:=a; a[{index}]=4; print(b[{index}]); print(a[{index}]);",
            "0,".repeat(index)
        );
        let (ir, vm) = save(&code);
        let hir = load_ir(&ir[..]).unwrap();
        let machine = load_vm(&vm[..]).unwrap();
        assert_eq!(ir_executor::run(hir.program()).unwrap(), "7\n4\n");
        assert_eq!(crate::run_bytecode(machine.program()).unwrap(), "7\n4\n");
        for (bytes, key, legacy, wide) in [
            (ir, "/format_version", 14, IR_WIDE_ARRAYS),
            (vm, "/vm_format_version", 9, VM_WIDE_ARRAYS),
        ] {
            let image: Json = serde_json::from_slice(&bytes).unwrap();
            if n == 64 {
                assert_eq!(*image.pointer(key).unwrap(), legacy);
                reject_edits(&image, &[(key, json!(wide))]);
            } else {
                assert_eq!(*image.pointer(key).unwrap(), wide);
                reject_edits(&image, &[(key, json!(wide - 1))]);
            }
        }
    }
}

#[test]
fn inner_width_counts_in_fields_and_unused_function_parameters() {
    for code in [
        "type Buffer { data: [u8;128] } print(1);",
        "fn f(rows:[[i64;128];32])->i64{return 0;} print(1);",
        "type Pair{x:i64,y:i64} fn f(rows:[[[Pair;128];16]])->i64{return 0;} print(1);",
        "fn f(rows:[[[i64;128]];64])->i64{return 0;} print(1);",
        // Repolarium's board imports more than 32 KiB of bundled sources.
        r#"import "std:gui" as ui;
           import "std:bytes" as scan;
           import "std:env" as env;
           import "std:process::run" as child;
           import "std:process::task" as jobs;
           fn f(a:[i64;65])->i64{return 0;} print(1);"#,
    ] {
        let (ir, vm) = save(code);
        let hir = load_ir(&ir[..]).unwrap();
        let machine = load_vm(&vm[..]).unwrap();
        assert_eq!(hir.format_version(), IR_WIDE_ARRAYS);
        assert_eq!(machine.format_version(), VM_WIDE_ARRAYS);
        assert_eq!(ir_executor::run(hir.program()).unwrap(), "1\n");
        assert_eq!(crate::run_bytecode(machine.program()).unwrap(), "1\n");
    }
}

#[test]
fn wide_fixed_dimensions_keep_the_total_item_limit() {
    for (code, reason) in [
        (
            "fn f(a:[i64;129])->i64{return 1;}",
            "invalid fixed array length",
        ),
        ("fn f(a:[[i64;129]])->i64{return 1;}", "invalid row length"),
        (
            "fn f(a:[[i64;128];33])->i64{return 1;}",
            "too many fixed array elements",
        ),
        (
            "type Pair{x:i64,y:i64} fn f(rows:[[[Pair;128];17]])->i64{return 0;}",
            "too many elements in an array of records",
        ),
    ] {
        let map = SourceMap::with_anonymous("wide.ceru", code);
        let file = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
        let program = crate::compile_source_to_ir(file).unwrap();
        let depth = NonZeroU32::new(128).unwrap();
        assert_eq!(
            save_ir(&program, file, depth).unwrap_err(),
            reason,
            "{code}"
        );
        assert_eq!(
            save_vm(&program, file, depth).unwrap_err(),
            reason,
            "{code}"
        );
    }
}
