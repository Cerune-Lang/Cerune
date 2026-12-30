use super::runtime_attempt::round_trip;
use crate::{ir_executor, vm};

const CONVERSION: &str = include_str!("../../../../examples/runtime_conversion.ceru");

fn check(source: &str, expected: &str) {
    let (original, saved_ir, saved_vm) = round_trip(source, 1);
    let bytecode = crate::bytecode::lower(&original).unwrap();
    let limit = saved_ir.call_depth_limit();
    for program in [&original, saved_ir.program()] {
        assert_eq!(
            ir_executor::run_with_call_limit(program, limit).unwrap(),
            expected
        );
    }
    for program in [&bytecode, saved_vm.program()] {
        assert_eq!(vm::run_with_call_limit(program, limit).unwrap(), expected);
    }
}

#[test]
fn unsigned_packet_sizes_and_shift_counts_keep_their_full_width() {
    check(
        include_str!("../../../../examples/runtime_arithmetic.ceru"),
        "20\ninteger-overflow\ninteger-overflow\n18446744073709551615\ninvalid-shift-count\n16\n",
    );
}

#[test]
fn converting_to_u8_accepts_both_limits_and_catches_their_neighbors() {
    check(
        CONVERSION,
        "integer-conversion-out-of-range\n0\n255\ninteger-conversion-out-of-range\ncontinued\n",
    );
}

#[test]
fn changing_signedness_at_the_same_width_checks_only_one_limit() {
    fn at_limit<T: TryFrom<i16>>(from: &str, to: &str, limit: i16) {
        use std::fmt::Write;

        let (show, _) = CONVERSION.split_once("\nshow(").unwrap();
        let mut source = show.replace("u8", to).replace("i64", from);
        let mut expected = String::new();
        for n in limit - 1..=limit + 1 {
            writeln!(source, "show({n});").unwrap();
            if T::try_from(n).is_ok() {
                writeln!(expected, "{n}").unwrap();
            } else {
                expected.push_str("integer-conversion-out-of-range\n");
            }
        }
        check(&source, &expected);
    }

    at_limit::<u8>("i8", "u8", u8::MIN.into());
    at_limit::<i8>("u8", "i8", i8::MAX.into());
}

#[test]
fn short_circuit_skips_the_call_and_its_output() {
    check(
        include_str!("../../../../examples/runtime_boolean.ceru"),
        "false\ntrue\n0\ndivision-by-zero\n3\ntrue\n",
    );
}

#[test]
fn signed_checks_preserve_the_minimum_value_and_report_the_first_failure() {
    // MIN / -1 overflows, while MIN % -1 is zero. Shifting -1 left by
    // seven bits reaches MIN exactly, but shifting 1 overflows an i8.
    check(
        r#"import "std:runtime" as rt;

fn show(result: rt::result::Result<i8, rt::Stop>) -> void {
    match result {
        rt::result::Result::<i8, rt::Stop>::Ok { value: n } => { print(n); },
        rt::result::Result::<i8, rt::Stop>::Err { error: e } => { print(e.code); },
    }
}

min: i8 = -128;
neg: i8 = -1;
show(rt::attempt::<i8>(-neg));
show(rt::attempt::<i8>(-min));
show(rt::attempt::<i8>(min - 1));
show(rt::attempt::<i8>(min * neg));
show(rt::attempt::<i8>(min / neg));
show(rt::attempt::<i8>(min % neg));
show(rt::attempt::<i8>(min % 0));
show(rt::attempt::<i8>(1i8 << neg));
show(rt::attempt::<i8>(1i8 << 7));
show(rt::attempt::<i8>(neg << 7));
show(rt::attempt::<i8>(min >> 7));"#,
        concat!(
            "1\ninteger-overflow\n",
            "integer-overflow\ninteger-overflow\ndivision-overflow\n0\nremainder-by-zero\n",
            "invalid-shift-count\ninteger-overflow\n-128\n-1\n",
        ),
    );
}
