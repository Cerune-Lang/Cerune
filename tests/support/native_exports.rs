use super::{Target, Workspace, bounded_output};
use cerune_lang::{
    bytecode,
    codegen::x86_64::library::{Abi, Library, Options, emit_library, emit_library_with_pass},
    embedding::{self, HostValue},
    mir::ssa::Pass,
    modules,
};
use std::{fs, process::Command, sync::Arc, time::Duration};

fn check_exports(
    source: &modules::Compilation,
    functions: &[&str],
    options: Options,
    caller: &str,
    expected: &str,
) {
    let baseline = emit_library(source, functions, options).unwrap();
    run_caller(&baseline, caller, expected);
    for pass in Pass::ALL {
        let optimized = emit_library_with_pass(
            source,
            functions,
            Options {
                ssa: true,
                ..options
            },
            pass,
        )
        .unwrap();
        run_caller(&optimized.library, caller, expected);
    }
}

fn run_caller(library: &Library, caller: &str, expected: &str) {
    let workspace = Workspace::new();
    let dir = &workspace.0;
    let cc = std::env::var_os("CERUNE_TEST_CC").unwrap_or_else(|| "cc".into());
    fs::write(dir.join("exports.h"), library.c_header()).unwrap();
    fs::write(dir.join("caller.c"), caller).unwrap();
    let program = library.native_program();
    fs::write(dir.join("exports.s"), program.render_asm().unwrap()).unwrap();
    fs::write(dir.join("exports.o"), program.assemble().unwrap().object).unwrap();

    for input in ["exports.s", "exports.o"] {
        let run = |command: &mut Command, step: &str| {
            let out = bounded_output(command, dir, step, Duration::from_secs(30)).unwrap();
            assert!(out.status.success(), "{input} {step}: {out:?}");
            out
        };
        let shared = dir.join("exports.so");
        let executable = dir.join("caller");
        run(
            Command::new(&cc)
                .args(["-shared", "-nostdlib", "-Wl,-z,defs,-z,text"])
                .arg(dir.join(input))
                .arg("-o")
                .arg(&shared),
            "link-exports",
        );
        run(
            Command::new(&cc)
                .args(["-std=c11", "-O2", "-Wall", "-Werror"])
                .arg(dir.join("caller.c"))
                .arg(&shared)
                .arg("-o")
                .arg(&executable),
            "compile-caller",
        );
        let out = run(&mut Command::new(executable), "invoke-exports");
        assert_eq!(out.stdout, expected.as_bytes(), "{input}");
        assert!(out.stderr.is_empty(), "{input}: {out:?}");
    }
}

#[test]
fn direct_exports_pass_integer_and_float_arguments_to_c_abi_callers() {
    let source = modules::from_source(
        r#"
        pub fn add(a: f64, b: f64) -> f64 { return a + b; }
        pub fn product(a: f32, b: f32) -> f32 { return a * b; }
        pub fn mixed(x: i32, a: f64, y: i32, b: f64) -> f64 {
            if x < y { return a; }
            return b;
        }
        pub fn narrow(use_first: bool, x: i8, y: i8) -> i8 {
            if use_first { return x; }
            return y;
        }
    "#,
    )
    .unwrap();
    let mut options = Options::new(Target::X86_64UnknownLinuxGnu, Abi::Direct);
    options.ssa = true;
    options.reuse_loads = true;
    options.annotate_origins = true;
    check_exports(
        &source,
        &["add", "product", "mixed", "narrow"],
        options,
        r#"
#include "exports.h"
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
int main(void) {
    const double args[][2] = {{0.1, 0.2}, {-0.0, -0.0}, {1.0, -1.0}, {0x1p-1074, 0.0}, {0x1p-1074, 0x1p-1074}, {0x1p53, 1.0}};
    const uint64_t expected[] = {UINT64_C(0x3fd3333333333334), UINT64_C(0x8000000000000000),
                                 0, 1, 2, UINT64_C(0x4340000000000000)};
    for (size_t i = 0; i < sizeof args / sizeof args[0]; ++i) {
        double result = cerune_export_add(args[i][0], args[i][1]);
        uint64_t bits;
        memcpy(&bits, &result, sizeof bits);
        if (bits != expected[i]) return 10 + i;
    }
    if (cerune_export_product(-1.5f, 2.5f) != -3.75f) return 20;
    if (cerune_export_mixed(-3, 1.25, 2, 4.5) != 1.25) return 21;
    if (cerune_export_mixed(2, 1.25, -3, 4.5) != 4.5) return 22;
    if (cerune_export_narrow(true, INT8_MIN, 1) != INT8_MIN) return 23;
    if (cerune_export_narrow(false, 1, -7) != -7) return 24;
    puts("ok");
    return 0;
}
"#,
        "ok\n",
    );
}

#[test]
fn checked_exports_preserve_results_on_failure_and_accept_another_call() {
    let source = modules::from_source(
        r#"
        pub fn contrast(pixel: i32, average: i32) -> i32 { return pixel - average; }
        pub fn small(x: i16) -> i16 { return x; }
        pub fn divide(x:i64, y:i64) -> i64 { return x / y; }
        pub fn spill(a:f64, b:f64, c:f64, d:f64, e:f64, f:f64, g:f64, h:f64,
                     i:i32, j:i32, k:i32, l:i32, m:i32, n:i32, last:f64, flag:i8) -> f64 {
            if flag < 0 { return last; }
            return h;
        }
        pub fn sum7(a:i32, b:i32, c:i32, d:i32, e:i32, f:i32, g:i32) -> i32 {
            return a + b + c + d + e + f + g;
        }
    "#,
    )
    .unwrap();
    let declaration = source
        .function_declarations()
        .iter()
        .find(|d| d.name() == "contrast")
        .unwrap();
    let vm = Arc::new(bytecode::lower(&source.to_ir().unwrap()).unwrap());
    let contrast =
        embedding::resolve_function(Arc::clone(&vm), declaration.resolved_name()).unwrap();
    let embedding::FunctionInvocationError::Execution(error) =
        embedding::invoke_function(&contrast, &[HostValue::I32(i32::MIN), HostValue::I32(1)])
            .unwrap_err()
    else {
        panic!("expected VM integer overflow");
    };
    let divide = source
        .function_declarations()
        .iter()
        .find(|d| d.name() == "divide")
        .unwrap();
    let divide = embedding::resolve_function(vm, divide.resolved_name()).unwrap();
    let mut expected = format!("cerune: {}\n", error.runtime_failure().unwrap().record());
    for divisor in [0, -1] {
        let embedding::FunctionInvocationError::Execution(error) = embedding::invoke_function(
            &divide,
            &[HostValue::I64(i64::MIN), HostValue::I64(divisor)],
        )
        .unwrap_err() else {
            panic!("expected failed VM division")
        };
        expected.push_str(&format!(
            "cerune: {}\n",
            error.runtime_failure().unwrap().record()
        ));
    }
    expected.push_str("ok\n");
    check_exports(
        &source,
        &["contrast", "small", "sum7", "divide", "spill"],
        Options::new(Target::X86_64UnknownLinuxGnu, Abi::Checked),
        r#"
#include "exports.h"
#include <stdint.h>
#include <stdio.h>
int main(void) {
    int32_t value = 42;
    const char *failure = cerune_checked_contrast(INT32_MIN, 1, &value);
    if (!failure || value != 42) return 10;
    if (cerune_checked_contrast(5, 9, &value) || value != -4) return 11;
    if (!cerune_checked_contrast(5, 9, NULL)) return 12;
    int16_t slots[] = {11, 0, 22, 33, 44};
    if (cerune_checked_small(-1234, &slots[1]) || slots[1] != -1234) return 13;
    if (slots[0] != 11 || slots[2] != 22 || slots[3] != 33 || slots[4] != 44) return 14;
    /* Both the last integer and the output pointer arrive on the stack. */
    if (cerune_checked_sum7(1, 2, 3, 4, 5, 6, 7, &value) || value != 28) return 15;
    if (cerune_checked_contrast(value, 3, &value) || value != 25) return 16;
    fputs(failure, stdout);
    int64_t q = 9;
    for (int i = 0; i >= -1; --i) {
        const char *error = cerune_checked_divide(INT64_MIN, i, &q);
        if (!error || q != 9) return 17;
        fputs(error, stdout);
    }
    if (cerune_checked_divide(-8, 2, &q) || q != -4) return 18;
    /* The ninth float, a negative byte and the output pointer all spill. */
    double d = 0;
    if (cerune_checked_spill(1,2,3,4,5,6,7,8, 9,10,11,12,13,14, 15.25,-7,&d)
        || d != 15.25) return 19;
    puts("ok");
    return 0;
}
"#,
        &expected,
    );
}
