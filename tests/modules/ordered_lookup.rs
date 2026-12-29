use cerune_lang::{
    bytecode, compile_to_ir, ir, ir_executor, mir, mir_executor, modules, runtime::trace::Event,
    ssa_executor, types::IntegerType, vm,
};
use std::{fmt::Write, num::NonZeroU32};

const EXAMPLE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/examples/ordered_lookup.ceru"
));
const EXPECTED: &str = "(1, 4)\n15\n(4, 4)\n(0, 2)\n";
const DEPTH: NonZeroU32 = NonZeroU32::new(2).unwrap();

fn check(program: &ir::Program, expected: &str) {
    let m = mir::lower(program).unwrap();
    let ssa = mir::ssa::construct(&m).unwrap();
    let bc = bytecode::lower(program).unwrap();
    assert_eq!(
        ir_executor::run_with_call_limit(program, DEPTH).unwrap(),
        expected
    );
    assert_eq!(
        mir_executor::run_with_call_limit(&m, DEPTH).unwrap(),
        expected
    );
    assert_eq!(
        ssa_executor::run_with_call_limit(&ssa, DEPTH).unwrap(),
        expected
    );
    assert_eq!(vm::run_with_call_limit(&bc, DEPTH).unwrap(), expected);
}

#[test]
fn delivery_totals_and_relative_positions_survive_both_image_formats() {
    let module = modules::from_source(EXAMPLE).unwrap();
    let mut program = module.to_ir().unwrap();
    program.array_heap_limit = 0;
    check(&program, EXPECTED);

    let ir = ir::image::save_ir_with_sources(&program, &module.sources, DEPTH).unwrap();
    let loaded = ir::image::load_ir(ir.as_slice()).unwrap();
    assert_eq!(
        ir_executor::run_with_call_limit(loaded.program(), loaded.call_depth_limit()).unwrap(),
        EXPECTED
    );
    let vm = ir::image::save_vm_with_sources(&program, &module.sources, DEPTH).unwrap();
    let loaded = ir::image::load_vm(vm.as_slice()).unwrap();
    assert_eq!(
        vm::run_with_call_limit(loaded.program(), loaded.call_depth_limit()).unwrap(),
        EXPECTED
    );
}

#[test]
fn every_integer_width_infers_the_key_type_and_includes_both_extremes() {
    for ty in IntegerType::ALL {
        let name = ty.name();
        let (min, max) = (ty.minimum(), ty.maximum());
        let source = format!(
            r#"import "std:collections::ordered" as ordered;
            a: [{name}; 4] = [{min}, {min}, {max}, {max}];
            print(ordered::equal_range(borrow a, a[0]));
            print(ordered::equal_range(borrow a, 1{name}));
            print(ordered::equal_range(borrow a, {max}{name}));
            print(ordered::equal_range::<{name}>(borrow a[1..3], a[3]));"#
        );
        let mut program = compile_to_ir(&source).unwrap();
        program.array_heap_limit = 0;
        check(&program, "(0, 2)\n(2, 2)\n(2, 4)\n(1, 2)\n");
    }
}

#[test]
fn dynamic_subslices_match_partition_points_using_only_the_input_allocation() {
    let source = r#"import "std:collections::ordered" as ordered;
        a: [i64] = array_copy([-5, -1, -1, -1, 1, 3]);
        for (mut start: i64 = 0; start <= array_len(a); start = start + 1) {
            for (mut end: i64 = start; end <= array_len(a); end = end + 1) {
                for (mut key: i64 = -6; key <= 4; key = key + 1) {
                    print(ordered::equal_range(borrow a[start .. end], key));
                }
            }
        }"#;
    let a = [-5, -1, -1, -1, 1, 3];
    let mut expected = String::new();
    for start in 0..=a.len() {
        for end in start..=a.len() {
            for key in -6..=4 {
                let slice = &a[start..end];
                let first = slice.partition_point(|&v| v < key);
                let limit = slice.partition_point(|&v| v <= key);
                writeln!(expected, "({first}, {limit})").unwrap();
            }
        }
    }
    let mut program = compile_to_ir(source).unwrap();
    program.array_heap_limit = 48;
    check(&program, &expected);
}

#[test]
fn comparisons_visit_the_lower_bound_before_the_remaining_suffix() {
    let source = r#"import "std:collections::ordered" as ordered;
        a: [i64; 6] = [9, 10, 10, 10, 12, 14];
        print(ordered::equal_range(borrow a, 10i64));"#;
    let module = modules::from_source(source).unwrap();
    let program = module.to_ir().unwrap();
    let stop = ir_executor::run_with_call_limit(&program, NonZeroU32::MIN).unwrap_err();
    assert!(matches!(stop.kind(), ir_executor::ErrorKind::CallDepth(_)));
    let (output, trace) = ir_executor::run_with_trace(&program, 64);
    assert_eq!(output.unwrap(), "(1, 4)\n");
    assert_eq!(trace.incomplete(), None);
    let comparisons: Vec<_> = trace
        .events()
        .iter()
        .filter_map(|event| {
            let Event::Branch { taken, site } = event else {
                return None;
            };
            let expression = module.sources.slice(site.span).unwrap();
            if expression == "low < high" {
                return None;
            }
            Some((expression, *taken))
        })
        .collect();
    assert_eq!(
        comparisons,
        [
            ("items[mid] < needle", false),
            ("items[mid] < needle", false),
            ("items[mid] < needle", true),
            ("key < items[mid]", false),
            ("key < items[mid]", true),
            ("key < items[mid]", true),
        ]
    );
}

#[test]
fn invalid_bounds_stop_before_the_key_with_the_original_slice_position() {
    let source = r#"import "std:collections::ordered" as ordered;
        fn mark(x: i64) -> i64 { print(x); return x; }
        a: [i64; 3] = [1, 2, 3];
        print(ordered::equal_range(borrow a[mark(1) .. mark(4)], mark(7)));"#;
    let module = modules::from_source(source).unwrap();
    let program = module.to_ir().unwrap();
    let stop = ir_executor::run(&program).unwrap_err();
    let reason = stop.runtime_failure().unwrap();
    assert_eq!(reason.code.name(), "array-range-out-of-bounds");
    assert_eq!(
        module.sources.slice(reason.span),
        Some("borrow a[mark(1) .. mark(4)]")
    );
    assert_eq!(stop.output(), "1\n4\n");
    let m = mir::lower(&program).unwrap();
    let ssa = mir::ssa::construct(&m).unwrap();
    let mir_stop = mir_executor::run(&m).unwrap_err();
    let ssa_stop = ssa_executor::run(&ssa).unwrap_err();
    let vm_stop = cerune_lang::run_bytecode(&bytecode::lower(&program).unwrap()).unwrap_err();
    for (failure, prior) in [
        (mir_stop.runtime_failure(), mir_stop.output()),
        (ssa_stop.runtime_failure(), ssa_stop.output()),
        (vm_stop.runtime_failure(), vm_stop.vm_error().output()),
    ] {
        assert_eq!(failure, Some(reason));
        assert_eq!(prior, stop.output());
    }
}

#[test]
fn only_integer_elements_and_a_key_of_the_same_type_are_accepted() {
    for (ty, value, key) in [
        ("bool", "true", "true"),
        ("f64", "1.0", "1.0"),
        ("u8", "1", "1u64"),
    ] {
        let source = format!(
            r#"import "std:collections::ordered" as ordered;
            a: [{ty}; 1] = [{value}];
            print(ordered::equal_range(borrow a, {key}));"#
        );
        assert!(compile_to_ir(&source).is_err(), "{source}");
    }
}
