use cerune_lang::{
    bytecode,
    ir::{self, image},
    ir_executor, mir, mir_executor, modules, run_bytecode, ssa_executor,
};
use std::{fmt::Write, num::NonZeroU32};

const EXAMPLE: &str = include_str!("../../examples/integer_format.ceru");
const REPORT: &str = "code offset=0x1af0 bytes=960 delta=-64\n";

fn check_output(program: &ir::Program, expected: &str) {
    assert_eq!(ir_executor::run(program).unwrap(), expected, "IR");
    let code = bytecode::lower(program).unwrap();
    assert_eq!(run_bytecode(&code).unwrap(), expected, "VM");
    let mir = mir::lower(program).unwrap();
    assert_eq!(mir_executor::run(&mir).unwrap(), expected, "MIR");
    let ssa = mir::ssa::construct(&mir).unwrap();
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
fn code_report_keeps_its_prefix_and_signed_change_in_both_images() {
    let module = modules::from_source(EXAMPLE).unwrap();
    let mut program = module.to_ir().unwrap();
    program.array_heap_limit = 0;
    check_output(&program, REPORT);

    let depth = NonZeroU32::new(16).unwrap();
    let ir = image::save_ir_with_sources(&program, &module.sources, depth).unwrap();
    let ir = image::load_ir(ir.as_slice()).unwrap();
    let vm = image::save_vm_with_sources(&program, &module.sources, depth).unwrap();
    let vm = image::load_vm(vm.as_slice()).unwrap();
    for sources in [ir.sources(), vm.sources()] {
        assert!(sources.files().any(|file| file.name() == "std:num::format"));
    }
    assert_eq!(
        ir_executor::run_with_call_limit(ir.program(), ir.call_depth_limit()).unwrap(),
        REPORT
    );
    assert_eq!(
        cerune_lang::vm::run_with_call_limit(vm.program(), vm.call_depth_limit()).unwrap(),
        REPORT
    );
}

#[test]
fn decimal_round_trips_and_lowercase_hex_cover_every_digit_transition() {
    // 10 と 16 の累乗に対し、その値と前後の値を調べます。10 進数は負の値でも確かめます。
    let mut signed = vec![i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX - 1, i64::MAX];
    for digits in 1..=18 {
        let power = 10_i64.pow(digits);
        for n in [power - 1, power, power + 1] {
            signed.extend([-n, n]);
        }
    }
    let mut unsigned = vec![0, 1, 1 << 63, 0xfedc_ba98_7654_3210, u64::MAX - 1, u64::MAX];
    for power in (1..=19)
        .map(|d| 10_u64.pow(d))
        .chain((1..=15).map(|d| 16_u64.pow(d)))
    {
        unsigned.extend([power - 1, power, power + 1]);
    }

    let source = format!(
        r#"import "std:num::format" as fmt;
        import "std:num" as num;
        signed: [i64; {}] = {signed:?};
        unsigned: [u64; {}] = {unsigned:?};
        for (n: i64 in borrow signed) {{
            text: string = fmt::decimal_i64(n);
            print(text);
            print(num::parse_i64(text) == num::ParseI64::Value {{ value: n }});
        }}
        for (n: u64 in borrow unsigned) {{
            text: string = fmt::decimal_u64(n);
            print(text);
            print(num::parse_u64(text) == num::ParseU64::Value {{ value: n }});
            print(fmt::hex_u64(n));
        }}"#,
        signed.len(),
        unsigned.len(),
    );
    // 往復の一致に加え、Rust が出力する各桁と符号を 1 行ずつ照合します。
    let mut expected = String::new();
    for n in signed {
        writeln!(expected, "{n}\ntrue").unwrap();
    }
    for n in unsigned {
        writeln!(expected, "{n}\ntrue\n{n:x}").unwrap();
    }
    let mut program = modules::from_source(&source).unwrap().to_ir().unwrap();
    program.array_heap_limit = 0;
    check_output(&program, &expected);
}

#[test]
fn twenty_string_bytes_are_reusable_and_one_less_preserves_prior_output() {
    let source = r#"import "std:num::format" as fmt;
        import "std:num::limits" as limits;
        print(fmt::hex_u64(limits::U64_MAX));
        print(fmt::decimal_i64(limits::I64_MIN));
        print(fmt::decimal_u64(limits::U64_MAX));"#;
    let module = modules::from_source(source).unwrap();
    let mut program = module.to_ir().unwrap();
    program.array_heap_limit = 0;
    program.string_heap_limit = 20;
    check_output(
        &program,
        "ffffffffffffffff\n-9223372036854775808\n18446744073709551615\n",
    );

    program.string_heap_limit = 19;
    let stop = ir_executor::run(&program).unwrap_err();
    let failure = stop.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "allocation-limit-exceeded");
    assert_eq!(stop.output(), "ffffffffffffffff\n");
    let mir = mir::lower(&program).unwrap();
    let ssa = mir::ssa::construct(&mir).unwrap();
    let m = mir_executor::run(&mir).unwrap_err();
    let s = ssa_executor::run(&ssa).unwrap_err();
    let vm = run_bytecode(&bytecode::lower(&program).unwrap()).unwrap_err();
    for (reason, output) in [
        (m.runtime_failure(), m.output()),
        (s.runtime_failure(), s.output()),
        (vm.runtime_failure(), vm.vm_error().output()),
    ] {
        assert_eq!(reason, Some(failure));
        assert_eq!(output, stop.output());
    }
}
