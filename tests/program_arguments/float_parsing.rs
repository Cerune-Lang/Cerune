use super::{execute, hir, snapshot};
use cerune_lang::ir;

// Build the exact decimal expansion of coefficient * 2^exponent for midpoint tests.
fn dyadic(coefficient: u64, exponent: i32) -> String {
    let mut digits: Vec<_> = coefficient
        .to_string()
        .bytes()
        .rev()
        .map(|b| b - b'0')
        .collect();
    for _ in 0..exponent.unsigned_abs() {
        let mut carry = 0;
        for digit in &mut digits {
            let product = *digit * if exponent < 0 { 5 } else { 2 } + carry;
            *digit = product % 10;
            carry = product / 10;
        }
        if carry != 0 {
            digits.push(carry);
        }
    }
    let mut result: String = digits.iter().rev().map(|d| char::from(b'0' + d)).collect();
    if exponent < 0 {
        let places = (-exponent) as usize;
        if result.len() <= places {
            result = format!("{}{}", "0".repeat(places + 1 - result.len()), result);
        }
        result.insert(result.len() - places, '.');
    }
    result
}

pub(super) struct Case {
    pub program: ir::Program,
    inputs: Vec<(String, bool)>,
}

impl Case {
    pub fn args(&self) -> Vec<&str> {
        self.inputs.iter().map(|(text, _)| text.as_str()).collect()
    }

    pub fn os_args(&self) -> Vec<&std::ffi::OsStr> {
        self.inputs
            .iter()
            .map(|(text, _)| std::ffi::OsStr::new(text))
            .collect()
    }

    pub fn check_output(&self, output: &std::process::Output) {
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{output:?}"
        );
        self.check(std::str::from_utf8(&output.stdout).unwrap());
    }

    fn check(&self, output: &str) {
        let mut lines = output.lines();
        let fixed = [
            ("1\0", false),
            ("-.5e+2", true),
            ("16777217", true),
            ("-0", true),
            ("1e309", true),
            ("1e", false),
            ("1e+", false),
        ];
        for (text, valid) in fixed.into_iter().chain(
            self.inputs
                .iter()
                .map(|(text, valid)| (text.as_str(), *valid)),
        ) {
            for width in [32, 64] {
                let line = lines.next().expect("one result per type and input");
                if !valid {
                    assert_eq!(line, "InvalidFormat{}", "{text:?}");
                    continue;
                }
                let expected = if width == 32 {
                    f64::from(text.parse::<f32>().unwrap())
                } else {
                    text.parse::<f64>().unwrap()
                };
                if expected.is_infinite() {
                    assert_eq!(line, "OutOfRange{}", "{text:?}");
                } else {
                    let number = line
                        .strip_prefix("Value{value: ")
                        .and_then(|n| n.strip_suffix('}'))
                        .unwrap_or_else(|| panic!("f{width}({text:?}): {line}"));
                    let actual = if width == 32 {
                        f64::from(number.parse::<f32>().unwrap())
                    } else {
                        number.parse::<f64>().unwrap()
                    };
                    assert_eq!(
                        actual.to_bits(),
                        expected.to_bits(),
                        "f{width}({text:?}): {line}"
                    );
                }
            }
        }
        assert_eq!(lines.next(), None);
    }
}

pub(super) fn case() -> Case {
    let program = hir(r#"import "std:num::float" as num;
        import "std:env" as env;
        fn show(text: string) -> void {
            print(num::parse_f32(text));
            print(num::parse_f64(text));
        }
        fn field(text: string, start: i64, end: i64) -> void {
            print(num::parse_f32_in(text, start, end));
            print(num::parse_f64_in(text, start, end));
        }
        show("1\0");
        field("値|-.5e+2!", 4, 10);
        field("x167772179", 1, 9);
        field("x-0.5", 1, 3);
        field("x1e309!", 1, 6);
        field("x1e+2", 1, 3);
        field("x1e+2", 1, 4);
        for (mut i: i64 = 0; i < env::arg_count(); i = i + 1) {
            match env::arg(i) {
                env::Argument::Value { text: text } => { show(text); },
                env::Argument::Missing {} => { print("missing argument"); },
            }
        }"#);
    let mut inputs = Vec::new();
    let mut check = |text: &str, valid: bool| inputs.push((text.to_owned(), valid));
    for text in [
        "",
        "+",
        ".",
        "-.",
        "1e",
        "1E+",
        "1.2.3",
        "1e--5",
        " 1",
        "1\n",
        "1_0",
        "NaN",
        "inf",
        "0x1p2",
        "１２",
        "1e999999999999z",
    ] {
        check(text, false);
    }
    for text in [
        "0",
        "-0.0e9999999999999",
        "+.125",
        "123.",
        "-42.e-3",
        "1e+2",
        "0.1",
        "16777217",
        "16777219",
        "9007199254740993",
        "9007199254740995",
        "3.4028235e38",
        "-3.5e38",
        "1.17549435e-38",
        "1.40129846e-45",
        "1.7976931348623157e308",
        "2.2250738585072014e-308",
        "4.9406564584124654e-324",
        "1e999999999999999",
        "-1e-999999999999999",
    ] {
        check(text, true);
    }
    for (coefficient, exp) in [
        (1, -150),
        (1, -1075),
        ((1 << 24) + 1, -24),
        ((1 << 53) + 1, -53),
        ((1 << 53) - 1, -1075),
    ] {
        let midpoint = dyadic(coefficient, exp);
        check(&midpoint, true);
        check(&format!("{midpoint}{}1", "0".repeat(810)), true);
        let mut below = midpoint.into_bytes();
        *below.last_mut().unwrap() -= 1;
        check(std::str::from_utf8(&below).unwrap(), true);
    }
    for (coefficient, exp) in [((1 << 25) - 1, 103), ((1 << 54) - 1, 970)] {
        let midpoint = dyadic(coefficient, exp);
        check(&midpoint, true);
        let mut below = midpoint.into_bytes();
        *below.last_mut().unwrap() -= 1;
        check(std::str::from_utf8(&below).unwrap(), true);
    }
    check(&format!("0.{}123e903", "0".repeat(900)), true);
    for text in [
        "1e18446744073709551615",
        "-1e-18446744073709551616",
        "-0e99999999999999999999999",
    ] {
        check(text, true);
    }
    check("1e184467440737095516160x", false);
    Case { program, inputs }
}

// Give each executor its own libtest slot. Even when run alone, each
// route must match Rust's IEEE bits, including the sign of zero.
fn check_ieee(route: usize) {
    let case = case();
    let args = snapshot(&case.args());
    case.check(&execute(route, &case.program, &args).unwrap());
}

#[test]
fn float_parsing_matches_rust_ieee_hir() {
    check_ieee(0);
}

#[test]
fn float_parsing_matches_rust_ieee_mir() {
    check_ieee(1);
}

#[test]
fn float_parsing_matches_rust_ieee_ssa() {
    check_ieee(2);
}

#[test]
fn float_parsing_matches_rust_ieee_vm() {
    check_ieee(3);
}

#[test]
fn float_parsing_example_and_virtual_source_are_observable() {
    let source = include_str!("../../examples/float_parsing/values.ceru");
    let program = hir(source);
    assert_eq!(
        execute(0, &program, &snapshot(&[])).unwrap(),
        "Value{value: -125}\nValue{value: 16777216}\nValue{value: 16777220}\nValue{value: -0}\nOutOfRange{}\nInvalidFormat{}\n"
    );
    let compilation = cerune_lang::modules::from_source(source).unwrap();
    let module = compilation
        .sources
        .files()
        .find(|file| {
            matches!(
                file.kind(),
                cerune_lang::source::SourceKind::Standard {
                    identifier: "std:num::float",
                    version: 1
                }
            )
        })
        .unwrap();
    assert!(module.text().contains("fn round_ratio("));
}

#[test]
fn float_parsing_evaluates_owned_input_once_and_shares_public_type_identity() {
    let mut program = hir(r#"import "std:num::float" as first;
        import "std:num::float" as second;
        fn text() -> string { print("read"); return concat("12", ".5"); }
        fn parsed() -> bool {
            result: first::ParseF32 = second::parse_f32(text());
            match result {
                first::ParseF32::Value { value: n } => { return n == 12.5; },
                first::ParseF32::InvalidFormat {} => { return false; },
                first::ParseF32::OutOfRange {} => { return false; },
            }
        }
        print(false && parsed());
        print(true || parsed());
        print(parsed());
        print(parsed());"#);
    program.string_heap_limit = 4;
    for route in 0..4 {
        assert_eq!(
            execute(route, &program, &snapshot(&[])).unwrap(),
            "false\ntrue\nread\ntrue\nread\ntrue\n"
        );
    }
}

#[test]
fn decimal_fields_require_no_dynamic_array_or_extra_string() {
    let mut program = hir(include_str!("../../examples/float_parsing/ranges.ceru"));
    program.array_heap_limit = 0;
    program.string_heap_limit = 0;
    for route in 0..4 {
        assert_eq!(
            execute(route, &program, &snapshot(&[])).unwrap(),
            "Value{value: 1.5}\nValue{value: -0.5}\nValue{value: 0.25}\n",
        );
    }
}

#[test]
fn decimal_fields_stay_between_the_requested_byte_offsets() {
    let mut program = hir(r#"import "std:num::float" as num;
        fn invalid(text: string, start: i64, end: i64) -> void {
            print(num::parse_f32_in(text, start, end) == num::ParseF32::InvalidFormat {}
                && num::parse_f64_in(text, start, end) == num::ParseF64::InvalidFormat {});
        }
        invalid("1", 0, 0);
        invalid("1", 1, 1);
        invalid("1", 1, 0);
        invalid("1", -1, 1);
        invalid("1", 0, 9223372036854775807);
        invalid("値1", 2, 4);
        invalid("1値", 0, 2);
        invalid("x-1", 1, 2);
        invalid("x.1", 1, 2);
        invalid("x1\02", 1, 4);
        invalid("x1e309!", 1, 7);
        print(num::parse_f64_in("x1.5", 1, 3));
        print(num::parse_f64_in("x1e9", 1, 2));
        print(num::parse_f64_in("値.125星", 3, 7));
        print(num::parse_f32_in("x3.5e38", 1, 7));"#);
    program.array_heap_limit = 0;
    program.string_heap_limit = 0;
    let expected = "true\n".repeat(11)
        + "Value{value: 1}\nValue{value: 1}\nValue{value: 0.125}\nOutOfRange{}\n";
    for route in 0..4 {
        assert_eq!(execute(route, &program, &snapshot(&[])).unwrap(), expected);
    }
}
