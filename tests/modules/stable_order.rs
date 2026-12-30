use super::check_output;
use cerune_lang::{
    bytecode, compile_to_ir, ir, ir_executor, mir, mir_executor, modules, run_bytecode,
    ssa_executor,
};
use std::{cmp::Reverse, fmt::Write};

#[test]
fn saved_comparators_switch_between_stable_name_and_line_order() {
    let module = modules::from_source(
        r#"import "std:collections::sort" as sort;
        import "std:string::order" as order;

        type Symbol { name: string, line: i64 }
        fn by_name(a: Symbol, b: Symbol) -> bool {
            return order::less(a.name, b.name);
        }
        fn by_line(descending: bool) -> fn(Symbol, Symbol) -> bool {
            return fn [descending: bool](a: Symbol, b: Symbol) -> bool {
                if descending { return a.line > b.line; }
                return a.line < b.line;
            };
        }

        symbols: = [
            Symbol { name: "size", line: 5 },
            Symbol { name: "add", line: 9 },
            Symbol { name: "size", line: 9 },
            Symbol { name: "add", line: 3 }
        ];
        mut less: fn(Symbol, Symbol) -> bool = fn by_name;
        print(sort::stable_indices_by(borrow symbols, less));
        less = by_line(true);
        print(sort::stable_indices_by(borrow symbols, less));
        less = by_line(false);
        print(sort::stable_indices_by(borrow symbols, less));
        print(symbols);"#,
    )
    .unwrap();
    let expected = r#"[1, 3, 0, 2]
[1, 2, 0, 3]
[3, 0, 1, 2]
[{name: "size", line: 5}, {name: "add", line: 9}, {name: "size", line: 9}, {name: "add", line: 3}]
"#;
    check_saved(&module, expected, 4);
}

fn check_saved(module: &modules::Compilation, expected: &str, depth: u32) {
    use cerune_lang::{ir::image, vm};

    let program = module.to_ir().unwrap();
    check_output(&program, expected);
    let depth = std::num::NonZeroU32::new(depth).unwrap();
    let ir = image::save_ir_with_sources(&program, &module.sources, depth).unwrap();
    let saved = image::load_ir(ir.as_slice()).unwrap();
    assert_eq!(
        ir_executor::run_with_call_limit(saved.program(), saved.call_depth_limit()).unwrap(),
        expected
    );
    let code = image::save_vm_with_sources(&program, &module.sources, depth).unwrap();
    let saved = image::load_vm(code.as_slice()).unwrap();
    assert_eq!(
        vm::run_with_call_limit(saved.program(), saved.call_depth_limit()).unwrap(),
        expected
    );
}

#[test]
fn captured_cutoff_preserves_input_order_within_each_priority_group() {
    let module = modules::from_source(
        r#"import "std:collections::sort" as sort;
        cutoff: i64 = 10;
        priority: = fn [cutoff: i64](a: i64, b: i64) -> bool {
            return a >= cutoff && b < cutoff;
        };
        values: [i64; 5] = [12, 2, 11, 5, 10];
        print(sort::stable_indices_by(borrow values, priority));"#,
    )
    .unwrap();
    let mut ir = module.to_ir().unwrap();
    // 戻り値をコピーするときに、5 件分の添字が 2 組だけ同時に残ります。
    ir.array_heap_limit = 2 * 5 * 8;
    check_output(&ir, "[0, 2, 4, 1, 3]\n");
    ir.array_heap_limit -= 1;
    check_stop(&module, &ir, "allocation-limit-exceeded", "order", "");
}

#[test]
fn every_dynamic_subslice_matches_rust_stable_sort_with_relative_indices() {
    let values = [-4, -1, 0, 2, 5, 2, 2, 2, 1, 0, -4];
    let source = format!(
        r#"import "std:collections::sort" as sort;
        fn greater(a: i64, b: i64) -> bool {{ return a > b; }}
        values: [i64] = array_copy({values:?});
        for (mut start: i64 = 0; start <= array_len(values); start = start + 1) {{
            for (mut end: i64 = start; end <= array_len(values); end = end + 1) {{
                print(sort::stable_indices_by::<i64>(borrow values[start .. end], fn greater));
            }}
        }}
        print(values);"#
    );
    let mut expected = String::new();
    for start in 0..=values.len() {
        for end in start..=values.len() {
            let slice = &values[start..end];
            let mut indices: Vec<_> = (0..slice.len()).collect();
            indices.sort_by_key(|&i| Reverse(slice[i]));
            writeln!(expected, "{indices:?}").unwrap();
        }
    }
    writeln!(expected, "{values:?}").unwrap();
    check_output(&compile_to_ir(&source).unwrap(), &expected);
}

#[test]
fn merges_compare_right_against_left_only_while_both_runs_have_items() {
    let source = r#"import "std:collections::sort" as sort;
        fn less(a: i64, b: i64) -> bool { print((a, b)); return a < b; }
        values: [i64; 5] = [4, 1, 3, 2, 5];
        print(sort::stable_indices_by(borrow values[1 .. 1], fn less));
        print(sort::stable_indices_by(borrow values[1 .. 2], fn less));
        print(sort::stable_indices_by(borrow values, fn less));"#;
    check_output(
        &compile_to_ir(source).unwrap(),
        concat!(
            "[]\n[0]\n",
            "(1, 4)\n(2, 3)\n",
            "(2, 1)\n(2, 4)\n(3, 4)\n",
            "(5, 1)\n(5, 2)\n(5, 3)\n(5, 4)\n",
            "[1, 3, 2, 0, 4]\n",
        ),
    );
}

#[test]
fn failing_comparison_stops_at_the_callback_and_preserves_prior_output() {
    let module = modules::from_source(
        r#"import "std:collections::sort" as sort;
        fn less(a: i64, b: i64) -> bool {
            print((a, b));
            if a == b { return 1 / (a - b) > 0; }
            return a < b;
        }
        values: [i64; 5] = [4, 1, 3, 1, 5];
        print(sort::stable_indices_by(borrow values, fn less));"#,
    )
    .unwrap();
    check_stop(
        &module,
        &module.to_ir().unwrap(),
        "division-by-zero",
        "1 / (a - b)",
        "(1, 4)\n(1, 3)\n(1, 1)\n",
    );
}

#[test]
fn positions_if_keeps_the_captured_query_when_saved() {
    let module = modules::from_source(include_str!("../../examples/matching_rows.ceru")).unwrap();
    check_saved(
        &module,
        "[1, 3, 4]\n-港 08:30\n+港 08:45\n+空港 09:30\n[1, 2]\n[]\n",
        16,
    );
}

#[test]
fn positions_if_indexes_each_dynamic_subslice_from_zero() {
    let values = [1, 4, 4, 0, 2, 3, -2];
    let source = format!(
        r#"import "std:collections::select" as select;
        fn even(n: i64) -> bool {{ return n % 2 == 0; }}
        data: [i64] = array_copy({values:?});
        for (mut start: = 0; start <= array_len(data); start = start + 1) {{
            for (mut end: = start; end <= array_len(data); end = end + 1) {{
                print(select::positions_if::<i64>(borrow data[start .. end], fn even));
            }}
        }}
        print(data);"#
    );
    let mut expected = String::new();
    for start in 0..=values.len() {
        for end in start..=values.len() {
            let slice = &values[start..end];
            let indices: Vec<_> = (0..slice.len()).filter(|&i| slice[i] % 2 == 0).collect();
            writeln!(expected, "{indices:?}").unwrap();
        }
    }
    writeln!(expected, "{values:?}").unwrap();
    check_output(&compile_to_ir(&source).unwrap(), &expected);
}

#[test]
fn positions_if_allocates_only_on_a_match_and_visits_each_item_once() {
    let mut empty = compile_to_ir(
        r#"import "std:collections::select" as select;
        fn positive(n: i64) -> bool { print(n); return n > 0; }
        data: [i64; 2] = [0, -1];
        print(select::positions_if(borrow data[0 .. 0], fn positive));
        print(select::positions_if(borrow data, fn positive));"#,
    )
    .unwrap();
    empty.array_heap_limit = 0;
    check_output(&empty, "[]\n0\n-1\n[]\n");

    let module = modules::from_source(
        r#"import "std:collections::select" as select;
        fn small(n: i64) -> bool { print(n); return n < 3; }
        data: [i64; 5] = [1, 2, 3, 4, 5];
        rows: = select::positions_if(borrow data, fn small);
        print(rows);
        print(array_capacity(rows));"#,
    )
    .unwrap();
    let mut ir = module.to_ir().unwrap();
    // Three reserved slots and the two matching indices copied on return.
    ir.array_heap_limit = (3 + 2) * 8;
    check_output(&ir, "1\n2\n3\n4\n5\n[0, 1]\n2\n");
    ir.array_heap_limit -= 1;
    check_stop(
        &module,
        &ir,
        "allocation-limit-exceeded",
        "positions",
        "1\n2\n3\n4\n5\n",
    );
    ir.array_heap_limit = 3 * 8 - 1;
    check_stop(
        &module,
        &ir,
        "allocation-limit-exceeded",
        "array_reserve(positions, used + extra)",
        "1\n2\n",
    );
}

#[test]
fn positions_if_copies_only_the_callback_argument_and_keeps_the_input() {
    let module = modules::from_source(
        r#"import "std:collections::select" as select;
        type Box { data: [i64] }
        fn hit(b: Box) -> bool { print(2); return b.data[0] == 7; }
        data: [Box; 1] = [Box { data: array_copy([7, 8]) }];
        print(select::positions_if(borrow data, fn hit));
        print(data[0].data);"#,
    )
    .unwrap();
    let mut ir = module.to_ir().unwrap();
    ir.array_heap_limit = 2 * 2 * 8;
    check_output(&ir, "2\n[0]\n[7, 8]\n");
    ir.array_heap_limit -= 1;
    check_stop(
        &module,
        &ir,
        "allocation-limit-exceeded",
        "items[index]",
        "",
    );
}

#[test]
fn positions_if_stops_at_the_failing_predicate_before_the_next_item() {
    let module = modules::from_source(
        r#"import "std:collections::select" as select;
        fn hit(n: i64) -> bool { print(n); return 6 / n > 1; }
        data: [i64; 4] = [2, 7, 0, 1];
        print(select::positions_if(borrow data, fn hit));"#,
    )
    .unwrap();
    check_stop(
        &module,
        &module.to_ir().unwrap(),
        "division-by-zero",
        "6 / n",
        "2\n7\n0\n",
    );
}

fn check_stop(
    module: &modules::Compilation,
    ir: &ir::Program,
    code: &str,
    site: &str,
    output: &str,
) {
    let stop = ir_executor::run(ir).unwrap_err();
    let failure = stop.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), code);
    assert_eq!(module.sources.slice(failure.span), Some(site));
    assert_eq!(stop.output(), output);

    let mir = mir::lower(ir).unwrap();
    let ssa = mir::ssa::construct(&mir).unwrap();
    let m = mir_executor::run(&mir).unwrap_err();
    let s = ssa_executor::run(&ssa).unwrap_err();
    let v = run_bytecode(&bytecode::lower(ir).unwrap()).unwrap_err();
    for (reason, prior) in [
        (m.runtime_failure(), m.output()),
        (s.runtime_failure(), s.output()),
        (v.runtime_failure(), v.vm_error().output()),
    ] {
        assert_eq!(reason, Some(failure));
        assert_eq!(prior, stop.output());
    }
    for pass in mir::ssa::Pass::ALL {
        let optimized = pass.apply(&ssa).unwrap();
        let stopped = ssa_executor::run(optimized.program()).unwrap_err();
        assert_eq!(stopped.runtime_failure(), Some(failure), "{}", pass.name());
        assert_eq!(stopped.output(), stop.output(), "{}", pass.name());
    }
}
