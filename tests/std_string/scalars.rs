use super::{check_stop, compile_hir, run_four_executors};
use cerune_lang::modules;
use std::fmt::Write;

#[test]
fn next_and_fold_match_char_indices_without_allocating_strings_or_arrays() {
    let mut source = String::from(
        r#"import "std:string::scalars" as s;
fn add(total: u32, scalar: s::Scalar) -> u32 {
    print(scalar);
    return total + scalar.value;
}
fn inspect(text: string) -> void {
    print(s::next(text, -9223372036854775808));
    for (mut i: i64 = -1; i <= byte_len(text) + 1; i = i + 1) {
        print(s::next(text, i));
    }
    print(s::next(text, 9223372036854775807));
    print(s::fold(text, 7u32, fn add));
}
"#,
    );
    // Both ends of each UTF-8 width, including the gap for surrogate code points.
    let edges = "\0\u{7f}\u{80}\u{7ff}\u{800}\u{d7ff}\u{e000}\u{ffff}\u{10000}\u{10ffff}";
    let mut expected = String::new();
    for text in ["", edges, "é海🚀e\u{301}\r\n"] {
        writeln!(source, "inspect(\"{}\");", text.escape_unicode()).unwrap();
        expected.push_str("OutOfBounds{}\nOutOfBounds{}\n");
        let mut steps = String::new();
        let mut total = 7u32;
        for (start, ch) in text.char_indices() {
            let end = start + ch.len_utf8();
            let value = ch as u32;
            let scalar = format!("{{value: {value}, start: {start}, end: {end}}}");
            writeln!(expected, "Value{{scalar: {scalar}}}").unwrap();
            for _ in start + 1..end {
                expected.push_str("Inside{}\n");
            }
            writeln!(steps, "{scalar}").unwrap();
            total += value;
        }
        expected.push_str("End{}\nOutOfBounds{}\nOutOfBounds{}\n");
        expected.push_str(&steps);
        writeln!(expected, "{total}").unwrap();
    }
    let mut program = compile_hir(&source);
    program.string_heap_limit = 0;
    program.array_heap_limit = 0;
    for (route, run) in run_four_executors(&program).into_iter().enumerate() {
        assert_eq!(run.unwrap(), expected, "route {route}");
    }
}

#[test]
fn fold_stops_at_the_failing_step_and_keeps_prior_output() {
    let module = modules::from_source(
        r#"import "std:string::scalars" as s;
stop_at: i64 = 4;
step: = fn [stop_at: i64](total: i64, scalar: s::Scalar) -> i64 {
    print(scalar.start);
    divisor: = stop_at - scalar.start;
    return total / divisor;
};
print(s::fold("A海🚀z", 28, step));"#,
    )
    .unwrap();
    check_stop(
        &module,
        &module.to_ir().unwrap(),
        "division-by-zero",
        "total / divisor",
        "0\n1\n4\n",
    );
}
