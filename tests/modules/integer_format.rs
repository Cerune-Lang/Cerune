use super::check_output;
use cerune_lang::{
    bytecode, ir::image, ir_executor, mir, mir_executor, modules, run_bytecode, ssa_executor,
};
use std::{fmt::Write, num::NonZeroU32};

#[test]
fn code_report_and_packet_log_replay_in_both_images() {
    check_images(
        include_str!("../../examples/integer_format.ceru"),
        "code offset=0x1af0 bytes=960 delta=-64\n",
    );
    check_images(
        include_str!("../../examples/packet_log.ceru"),
        "packet=0007 flags=0x0a delta=-003\n",
    );
}

fn check_images(source: &str, expected: &str) {
    let module = modules::from_source(source).unwrap();
    let mut program = module.to_ir().unwrap();
    program.array_heap_limit = 0;
    check_output(&program, expected);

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
        expected
    );
    assert_eq!(
        cerune_lang::vm::run_with_call_limit(vm.program(), vm.call_depth_limit()).unwrap(),
        expected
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
fn padding_counts_digits_and_retains_longer_values_at_every_width() {
    let signed = [i64::MIN, -42, -1, 0, 9, 42, i64::MAX];
    let unsigned = [0, 1, 6896, u64::MAX];
    let source = format!(
        r#"import "std:num::format" as fmt;
        signed: [i64; {}] = {signed:?};
        unsigned: [u64; {}] = {unsigned:?};
        for (mut digits: i64 = 0; digits <= 20; digits = digits + 1) {{
            for (n: i64 in borrow signed) {{
                print(fmt::decimal_i64_padded(n, digits));
            }}
            for (n: u64 in borrow unsigned) {{
                print(fmt::decimal_u64_padded(n, digits));
                print(fmt::hex_u64_padded(n, digits));
            }}
        }}"#,
        signed.len(),
        unsigned.len(),
    );
    let mut expected = String::new();
    for digits in 0..=20 {
        for n in signed {
            // Rust の表示幅は負号を含むため、負の数では 1 文字分を足します。
            let width = digits + usize::from(n < 0);
            writeln!(expected, "Some{{value: \"{n:0width$}\"}}").unwrap();
        }
        for n in unsigned {
            writeln!(expected, "Some{{value: \"{n:0digits$}\"}}").unwrap();
            writeln!(expected, "Some{{value: \"{n:0digits$x}\"}}").unwrap();
        }
    }
    let mut program = modules::from_source(&source).unwrap().to_ir().unwrap();
    program.array_heap_limit = 0;
    program.string_heap_limit = 21;
    check_output(&program, &expected);
}

#[test]
fn invalid_widths_return_none_with_zero_heap_budgets() {
    let source = r#"import "std:num::format" as fmt;
        import "std:num::limits" as limits;
        widths: [i64; 4] = [limits::I64_MIN, -1, 21, limits::I64_MAX];
        for (digits: i64 in borrow widths) {
            print(fmt::decimal_i64_padded(limits::I64_MIN, digits));
            print(fmt::decimal_u64_padded(limits::U64_MAX, digits));
            print(fmt::hex_u64_padded(0, digits));
        }"#;
    let mut program = modules::from_source(source).unwrap().to_ir().unwrap();
    program.array_heap_limit = 0;
    program.string_heap_limit = 0;
    check_output(&program, &"None{}\n".repeat(12));
}

#[test]
fn twenty_string_bytes_are_reusable_and_one_less_preserves_prior_output() {
    let source = r#"import "std:num::format" as fmt;
        import "std:num::limits" as limits;
        print(fmt::hex_u64(limits::U64_MAX));
        print(fmt::decimal_i64(limits::I64_MIN));
        print(fmt::decimal_u64(limits::U64_MAX));"#;
    check_string_limit(
        source,
        20,
        "ffffffffffffffff\n-9223372036854775808\n18446744073709551615\n",
        "ffffffffffffffff\n",
    );
}

#[test]
fn twenty_padded_digits_and_a_minus_sign_use_twenty_one_string_bytes() {
    let source = r#"import "std:num::format" as fmt;
        print(fmt::hex_u64_padded(10, 2));
        print(fmt::decimal_i64_padded(-3, 20));"#;
    check_string_limit(
        source,
        21,
        "Some{value: \"0a\"}\nSome{value: \"-00000000000000000003\"}\n",
        "Some{value: \"0a\"}\n",
    );
}

fn check_string_limit(source: &str, limit: u64, expected: &str, prior: &str) {
    let module = modules::from_source(source).unwrap();
    let mut program = module.to_ir().unwrap();
    program.array_heap_limit = 0;
    program.string_heap_limit = limit;
    check_output(&program, expected);

    program.string_heap_limit -= 1;
    let stop = ir_executor::run(&program).unwrap_err();
    let failure = stop.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "allocation-limit-exceeded");
    assert_eq!(stop.output(), prior);
    assert_eq!(
        module.sources.slice(failure.span),
        Some("__cerune_string_from_utf8_bytes(bytes)")
    );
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
    for pass in mir::ssa::Pass::ALL {
        let optimized = pass.apply(&ssa).unwrap();
        let stop = ssa_executor::run(optimized.program()).unwrap_err();
        assert_eq!(stop.runtime_failure(), Some(failure), "{}", pass.name());
        assert_eq!(stop.output(), prior, "{}", pass.name());
    }
}
