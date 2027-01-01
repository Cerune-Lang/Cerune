use super::{execute, hir, snapshot};
use cerune_lang::{
    format::{
        BlockStyle, ConditionStyle, FunctionBodyStyle, LetStyle, Style, format, format_with_style,
    },
    ir,
};

const EXAMPLE: &str = include_str!("../../examples/formatting/bindings.ceru");
const EXPECTED: &str = "6\n2\n5\n[9, 4]\n[2, 4]\nfalse\n";

// The call and subscript delimiters already enclose these constructors.
// A bare name followed by a block must still parse as a condition.
const CONDITIONS: &str = r#"
    type Gate { open: bool }
    type Offset { n: i64 }
    enum Signal { On, Off }
    fn enabled(g: Gate) -> bool { return g.open; }
    fn echo(s: Signal) -> Signal { return s; }
    fn positive(borrow values: [i64]) -> bool { return values[0] > 0; }

    let ready: = true;
    if enabled(Gate { open: true }) && ready {
        answer: = 7;
        print(answer);
    }
    mut again: = true;
    while [Gate { open: again }][Offset { n: 0 }.n].open {
        again = false;
        print(8);
    }
    values: = [0, 9];
    if positive(borrow values[Offset { n: 1 }.n .. Offset { n: 2 }.n]) && i64(Offset { n: 9 }.n) == 9 {
        print(9);
    }
    match echo(Signal::On {}) {
        Signal::On {} => { print(10); },
        Signal::Off {} => { print(0); },
    }
"#;

// Both searches use the readings from examples/first_alert.ceru. Printing each
// visit checks that they stop at index 1, before the reading 23.
const FIRST_ALERT: &str = r#"
import "std:collections::search" as items;
import "std:option" as opt;

type Reading = i64;
type Samples<T> = [T];

fn first_alert(borrow readings: Samples<Reading>) -> opt::Option<i64> {
    for (i:, let reading: infer in borrow readings) {
        print(reading);
        if (reading > 18) { return opt::Option::<i64>::Some { value: i }; }
    }
    return opt::Option::<i64>::None {};
}
fn exceeds(reading: Reading) -> bool { return reading > 18; }
fn above_limit(reading: Reading) -> bool {
    print(reading);
    return exceeds(reading);
}

fn report(found: opt::Option<i64>) -> void {
    opt::Option::<i64>::Some { value: slot } = found else {
        print("clear");
        return;
    };
    print(slot);
}

let readings: = [17, 19, 23, 20, 26];
print(first_alert(borrow readings));
found: infer = items::position_if(borrow readings, fn above_limit);
print(found);
report(found);
report(items::position_if(borrow readings[0 .. 1], fn above_limit));
"#;
const ALERT_TRACE: &str = "17\n19\nSome{value: 1}\n17\n19\nSome{value: 1}\n1\n17\nclear\n";

pub(super) fn cases() -> Vec<(ir::Program, &'static str)> {
    let inferred = include_str!("../../examples/formatting/infer.ceru");
    let explicit = inferred
        .replace(": =", ": infer =")
        .replace(":,", ": infer,")
        .replace(": in ", ": infer in ");
    let inferred_output =
        "6\n[9, 4]\n[2, 4]\n0\n3\n1\n5\n4\n18446744073709551615\n1.5\n日本語\nfalse\n";
    let mut programs = Vec::new();
    for (input, expected) in [
        (
            include_str!("../../examples/formatting/comments.ceru"),
            "4\n/* text */\n",
        ),
        (EXAMPLE, EXPECTED),
        (inferred, inferred_output),
        (&explicit, inferred_output),
        (CONDITIONS, "7\n8\n9\n10\n"),
    ] {
        programs.push((hir(input), expected));
        for style in [LetStyle::Preserve, LetStyle::Show, LetStyle::Hide] {
            let source = format(input, style).unwrap();
            assert_eq!(format(&source, style).unwrap(), source);
            programs.push((hir(&source), expected));
        }
    }
    // Compile just the two opposite settings in the external toolchain tests.
    let buses = include_str!("../../examples/formatting/blocks.ceru");
    for (let_prefix, infer, blocks) in [
        (LetStyle::Show, LetStyle::Hide, BlockStyle::Braces),
        (LetStyle::Hide, LetStyle::Show, BlockStyle::Indent),
    ] {
        let style = Style {
            let_prefix,
            infer,
            blocks,
            function_bodies: if blocks == BlockStyle::Braces {
                FunctionBodyStyle::Expression
            } else {
                FunctionBodyStyle::Block
            },
            conditions: if blocks == BlockStyle::Braces {
                ConditionStyle::Parenthesized
            } else {
                ConditionStyle::Bare
            },
        };
        for (input, expected) in [(FIRST_ALERT, ALERT_TRACE), (buses, "1\n2\n2\nwait\n")] {
            let text = format_with_style(input, style).unwrap();
            if input == FIRST_ALERT {
                assert!(text.contains("borrow readings: Samples<Reading>"), "{text}");
                assert_eq!(
                    text.contains("=> reading > 18;"),
                    style.function_bodies == FunctionBodyStyle::Expression,
                    "{text}"
                );
                let branch = if style.conditions == ConditionStyle::Parenthesized {
                    "if (reading > 18) {"
                } else {
                    "if reading > 18:"
                };
                assert!(text.contains(branch), "{text}");
                assert_eq!(
                    text.contains("found else:"),
                    blocks == BlockStyle::Indent,
                    "{text}"
                );
            }
            assert_eq!(format_with_style(&text, style).unwrap(), text);
            programs.push((hir(&text), expected));
        }
    }
    programs
}
pub(super) fn check(output: &std::process::Output, expected: &str) {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    assert_eq!(output.stdout, expected.as_bytes());
}
#[test]
fn optional_let_formatting_matches_four_executors() {
    for (program, expected) in cases() {
        for route in 0..4 {
            assert_eq!(
                execute(route, &program, &snapshot(&[])).unwrap(),
                expected,
                "route {route}"
            );
        }
    }
}
