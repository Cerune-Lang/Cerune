use super::route_checks::{check_saved, check_stop};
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
fn symbol_lookup_by_name_survives_both_image_formats() {
    let module = modules::from_source(include_str!("../../examples/symbol_lookup.ceru")).unwrap();
    check_saved(&module, "(3, 5)\n3\n10\n(3, 3)\n", 3);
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
        fn compare(item: i64, key: i32) -> i64 {
            if item < i64(key) { return -9223372036854775808; }
            if item > i64(key) { return 9223372036854775807; }
            return 0;
        }
        a: [i64] = array_copy([-5, -1, -1, -1, 1, 3]);
        for (mut start: i64 = 0; start <= array_len(a); start = start + 1) {
            for (mut end: i64 = start; end <= array_len(a); end = end + 1) {
                for (mut key: i64 = -6; key <= 4; key = key + 1) {
                    print(ordered::equal_range(borrow a[start .. end], key));
                    print(ordered::equal_range_by::<i64, i32>(borrow a[start .. end], i32(key), fn compare));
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
                writeln!(expected, "({first}, {limit})\n({first}, {limit})").unwrap();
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
fn lower_and_upper_bounds_preserve_comparison_order_and_failure_sites() {
    let source = |stop| {
        format!(
            r#"import "std:collections::ordered" as ordered;
            fn lookup() -> i64 {{ print(100); return 10; }}
            rows: = [(9, 0), (10, 1), (10, 2), (10, 3), (12, 4), (14, 5)];
            stop: i64 = {stop};
            compare: = fn [stop: i64](row: (i64, i64), key: i64) -> i64 {{
                print(row._1);
                if row._1 == stop {{ return 1 / (row._1 - stop); }}
                return row._0 - key;
            }};
            print(ordered::equal_range_by(borrow rows[2 .. 2], 10, compare));
            print(ordered::equal_range_by(borrow rows, lookup(), compare));"#
        )
    };
    let mut program = compile_to_ir(&source(6)).unwrap();
    program.array_heap_limit = 0;
    super::check_output(&program, "(0, 0)\n100\n3\n1\n0\n3\n5\n4\n(1, 4)\n");

    for (stop, prior) in [
        (1, "(0, 0)\n100\n3\n1\n"),
        (5, "(0, 0)\n100\n3\n1\n0\n3\n5\n"),
    ] {
        let module = modules::from_source(&source(stop)).unwrap();
        check_stop(
            &module,
            &module.to_ir().unwrap(),
            "division-by-zero",
            "1 / (row._1 - stop)",
            prior,
        );
    }
}

#[test]
fn comparator_argument_copies_are_released_between_visits() {
    let module = modules::from_source(
        r#"import "std:collections::ordered" as ordered;
        type Row { values: [i64] }
        type Key { wanted: [i64] }
        fn by_value(row: Row, query: Key) -> i64 {
            print((row.values[0], query.wanted[0]));
            return row.values[0] - query.wanted[0];
        }
        rows: = [Row { values: array_copy([7, 8]) }];
        needle: = Key { wanted: array_copy([7]) };
        print(ordered::equal_range_by(borrow rows, needle, fn by_value));
        print(rows[0].values);
        print(needle.wanted);"#,
    )
    .unwrap();
    let mut program = module.to_ir().unwrap();
    // Input row and key, key passed to the search, then both comparator arguments.
    program.array_heap_limit = 16 + 8 + 8 + 16 + 8;
    super::check_output(&program, "(7, 7)\n(7, 7)\n(0, 1)\n[7, 8]\n[7]\n");
    for (limit, site) in [(31, "needle"), (47, "items[mid]"), (55, "key")] {
        program.array_heap_limit = limit;
        check_stop(&module, &program, "allocation-limit-exceeded", site, "");
    }
}

#[test]
fn invalid_bounds_stop_before_the_key_with_the_original_slice_position() {
    for lookup in [
        "equal_range(borrow a[mark(1) .. mark(4)], mark(7))",
        "equal_range_by(borrow a[mark(1) .. mark(4)], mark(7), fn compare)",
    ] {
        let source = format!(
            r#"import "std:collections::ordered" as ordered;
            fn mark(x: i64) -> i64 {{ print(x); return x; }}
            fn compare(a: i64, b: i64) -> i64 {{ return a - b; }}
            a: [i64; 3] = [1, 2, 3];
            print(ordered::{lookup});"#
        );
        let module = modules::from_source(&source).unwrap();
        check_stop(
            &module,
            &module.to_ir().unwrap(),
            "array-range-out-of-bounds",
            "borrow a[mark(1) .. mark(4)]",
            "1\n4\n",
        );
    }
}

#[test]
fn equal_range_by_checks_the_borrow_and_comparator_signature() {
    for args in [
        "a, 2, fn compare",
        "borrow a, 2i32, fn compare",
        "borrow a, 2, fn less",
        "borrow a, 2i64, fn single",
    ] {
        let source = format!(
            r#"import "std:collections::ordered" as ordered;
            fn compare(a: i64, b: i64) -> i64 {{ return a - b; }}
            fn less(a: i64, b: i64) -> bool {{ return a < b; }}
            fn single(a: i64) -> i64 {{ return a; }}
            a: [i64; 3] = [1, 2, 3];
            print(ordered::equal_range_by({args}));"#
        );
        assert!(compile_to_ir(&source).is_err(), "{args}");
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
