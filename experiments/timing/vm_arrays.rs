//! Compile each input once. The timed MIR and SSA runs include validation on every call.
use cerune_lang::{
    bytecode, compile_to_ir, ir, ir_executor, mir, mir_executor, modules,
    runtime::arguments::{Arguments, Limits},
    ssa_executor, vm,
};

#[cfg(count_allocs)]
mod allocations;
mod record_cases;

const USAGE: &str = "usage: vm_arrays [--route hir|mir|ssa|vm] \
    [--records | --program FILE.ceru EXPECTED.stdout [-- ARGS...]]";

// Keep argument capture outside the timed runs. A bare -- supplies an empty list.
fn program_arguments(tail: &[std::ffi::OsString]) -> Arguments {
    let values = match tail {
        [] => return Arguments::unconfigured(),
        [separator, values @ ..] if separator == "--" => values,
        _ => panic!("{USAGE}"),
    };
    let bytes: Vec<_> = values
        .iter()
        .map(|s| {
            s.to_str()
                .expect("program arguments must be UTF-8")
                .as_bytes()
        })
        .collect();
    Arguments::capture(&bytes, Limits::default()).expect("cannot capture program arguments")
}

#[derive(Clone, Copy)]
enum Route {
    Hir,
    Mir,
    Ssa,
    Vm,
}

fn measure_program(route: Route, case: &str, hir: ir::Program, expected: &str, args: &Arguments) {
    let run_hir = || ir_executor::run_with_arguments(&hir, args).unwrap();
    assert_eq!(run_hir(), expected);
    match route {
        Route::Hir => samples(case, expected, run_hir),
        Route::Mir => {
            let program = mir::lower(&hir).unwrap();
            samples(case, expected, || {
                mir_executor::run_with_arguments(&program, args).unwrap()
            });
        }
        Route::Ssa => {
            let program = mir::ssa::construct(&mir::lower(&hir).unwrap()).unwrap();
            samples(case, expected, || {
                ssa_executor::run_with_arguments(&program, args).unwrap()
            });
        }
        Route::Vm => {
            let program = bytecode::lower(&hir).unwrap();
            samples(case, expected, || {
                vm::run_with_arguments(&program, args).unwrap()
            });
        }
    }
}

fn samples(case: &str, expected: &str, run: impl Fn() -> String) {
    for _ in 0..3 {
        assert_eq!(run(), expected);
    }
    for _ in 0..10 {
        #[cfg(count_allocs)]
        {
            let (result, calls, bytes, peak) = allocations::measure(&run);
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
    let (route, args) = match args.as_slice() {
        [flag, name, rest @ ..] if flag == "--route" => {
            let route = match name.to_str() {
                Some("hir") => Route::Hir,
                Some("mir") => Route::Mir,
                Some("ssa") => Route::Ssa,
                Some("vm") => Route::Vm,
                _ => panic!("{USAGE}"),
            };
            (route, rest)
        }
        args => (Route::Vm, args),
    };
    let measure = |case: &str, source: &str, expected: &str| {
        measure_program(
            route,
            case,
            compile_to_ir(source).unwrap(),
            expected,
            &Arguments::unconfigured(),
        );
    };

    match args {
        [] => {}
        [flag] if flag == "--records" => return record_cases::measure(measure),
        [flag, file, expected, tail @ ..] if flag == "--program" => {
            let arguments = program_arguments(tail);
            let hir = modules::load(file.as_ref()).unwrap().to_ir().unwrap();
            let expected = std::fs::read_to_string(expected).unwrap();
            measure_program(route, "program", hir, &expected, &arguments);
            return;
        }
        _ => panic!("{USAGE}"),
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
