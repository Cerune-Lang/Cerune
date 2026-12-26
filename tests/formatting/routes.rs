use super::{execute, hir, snapshot};
use cerune_lang::{
    format::{LetStyle, format},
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
