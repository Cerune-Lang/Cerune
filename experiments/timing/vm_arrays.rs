//! Compile once, then measure VM execution with or without the counting allocator.
use cerune_lang::{bytecode, compile_to_ir, ir_executor, vm};

#[cfg(count_allocs)]
mod allocations;

fn main() {
    for (case, source, expected) in [
        (
            "read",
            r#"
            values: [i64; 2] = [2, 5];
            mut sum: i64 = 0;
            for (mut i: i64 = 0; i < 10000; i = i + 1) {
                sum = sum + values[i % array_len(values)];
            }
            print(sum);
        "#,
            "35000\n",
        ),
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
        let hir = compile_to_ir(source).unwrap();
        assert_eq!(ir_executor::run(&hir).unwrap(), expected);
        let program = bytecode::lower(&hir).unwrap();
        let run = || vm::run(&program).unwrap();
        for _ in 0..3 {
            assert_eq!(run(), expected);
        }
        for _ in 0..10 {
            #[cfg(count_allocs)]
            {
                let (result, calls, bytes, _) = allocations::measure(run);
                assert_eq!(result, expected);
                println!("{case} {calls} {bytes}");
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
}
