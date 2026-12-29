use cerune_lang::{
    bytecode, compile_to_ir, ir, ir_executor, mir, mir_executor, modules, run_bytecode,
    ssa_executor,
};
use std::{cmp::Reverse, fmt::Write};

fn check_output(ir: &ir::Program, expected: &str) {
    let code = bytecode::lower(ir).unwrap();
    let mir = mir::lower(ir).unwrap();
    let ssa = mir::ssa::construct(&mir).unwrap();
    assert_eq!(ir_executor::run(ir).unwrap(), expected, "IR");
    assert_eq!(run_bytecode(&code).unwrap(), expected, "VM");
    assert_eq!(mir_executor::run(&mir).unwrap(), expected, "MIR");
    assert_eq!(ssa_executor::run(&ssa).unwrap(), expected, "SSA");
    for pass in mir::ssa::Pass::ALL {
        let optimized = pass.apply(&ssa).unwrap();
        assert_eq!(
            ssa_executor::run(optimized.program()).unwrap(),
            expected,
            "{}",
            pass.name()
        );
    }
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
