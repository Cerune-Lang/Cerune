//! Compile once, then measure VM execution with or without the counting allocator.
use cerune_lang::{bytecode, compile_to_ir, ir, ir_executor, modules, vm};

#[cfg(count_allocs)]
mod allocations;

fn measure(case: &str, source: &str, expected: &str) {
    measure_program(case, compile_to_ir(source).unwrap(), expected);
}

fn measure_program(case: &str, hir: ir::Program, expected: &str) {
    assert_eq!(ir_executor::run(&hir).unwrap(), expected);
    let program = bytecode::lower(&hir).unwrap();
    let run = || vm::run(&program).unwrap();
    for _ in 0..3 {
        assert_eq!(run(), expected);
    }
    for _ in 0..10 {
        #[cfg(count_allocs)]
        {
            let (result, calls, bytes, peak) = allocations::measure(run);
            assert_eq!(result, expected);
            println!("{case} {calls} {bytes} {peak}");
        }
        #[cfg(not(count_allocs))]
        {
            let start = std::time::Instant::now();
            let result = run();
            let ns = start.elapsed().as_nanos();
            assert_eq!(result, expected);
            println!("{case} {ns}");
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => {}
        [flag, file, expected] if flag == "--program" => {
            let hir = modules::load(file.as_ref()).unwrap().to_ir().unwrap();
            let expected = std::fs::read_to_string(expected).unwrap();
            measure_program("program", hir, &expected);
            return;
        }
        _ => panic!("usage: vm_arrays [--program FILE.ceru EXPECTED.stdout]"),
    }

    // The same 10,000 iterations visit an alternating pair for every array length.
    // Keeping a second binding in the write case also checks copy independence.
    for length in [2, 64, 1024] {
        let init = vec!["2, 5"; length / 2].join(", ");
        let read = format!(
            r#"
            values: [i64; {length}] = [{init}];
            mut sum: i64 = 0;
            for (mut i: i64 = 0; i < 10000; i = i + 1) {{
                sum = sum + values[i % array_len(values)];
            }}
            print(sum);
        "#
        );
        let case = if length == 2 {
            "read".to_owned()
        } else {
            format!("read{length}")
        };
        measure(&case, &read, "35000\n");
        let write = format!(
            r#"
            mut values: [i64; {length}] = [{init}];
            saved: = values;
            for (mut i: i64 = 0; i < 10000; i = i + 1) {{
                values[i % {length}] = i;
            }}
            print(values[9999 % {length}] - saved[9999 % {length}]);
        "#
        );
        measure(&format!("write{length}"), &write, "9994\n");
    }
    for (case, source, expected) in [
        (
            "nested",
            r#"
            mut rows: [[i64; 2]; 2] = [[0, 0], [0, 0]];
            saved: = rows;
            for (mut i: i64 = 0; i < 10000; i = i + 1) {
                rows[i / 2 % 2][i % 2] = i;
            }
            print(rows[1][1] - saved[1][1]);
        "#,
            "9999\n",
        ),
        (
            "dynamic",
            r#"
            mut a: [i64] = array_copy([0, 0]);
            for (mut i: i64 = 0; i < 10000; i = i + 1) {
                a[i % 2] = i;
            }
            print(a[1]);
        "#,
            "9999\n",
        ),
    ] {
        measure(case, source, expected);
    }

    // Each input selects 2 and 5. The subrange skips the values at both ends.
    for (case, parameter, data, argument) in [
        (
            "owned_read",
            "values: [i64]",
            "array_copy([2, 5])",
            "values",
        ),
        (
            "borrow_read",
            "borrow values: [i64]",
            "array_copy([2, 5])",
            "borrow values",
        ),
        (
            "slice_read",
            "borrow values: [i64]",
            "array_copy([13, 2, 5, 17])",
            "borrow values[1 .. 3]",
        ),
        (
            "fixed_borrow_read",
            "borrow values: [i64]",
            "[2, 5]",
            "borrow values",
        ),
        (
            "fixed_slice_read",
            "borrow values: [i64]",
            "[13, 2, 5, 17]",
            "borrow values[1 .. 3]",
        ),
    ] {
        let source = format!(
            r#"
            fn sum({parameter}) -> i64 {{
                mut total: i64 = 0;
                for (mut i: i64 = 0; i < 10000; i = i + 1) {{
                    total = total + values[i % 2];
                }}
                return total;
            }}
            values: = {data};
            print(sum({argument}));
        "#
        );
        measure(case, &source, "35000\n");
    }
}
