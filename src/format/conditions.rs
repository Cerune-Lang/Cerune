use super::*;
use ConditionStyle::{Bare, Parenthesized, Preserve};

fn render(source: &str, conditions: ConditionStyle, blocks: BlockStyle) -> String {
    let style = Style {
        conditions,
        blocks,
        ..Style::default()
    };
    let output = format_with_style(source, style).unwrap();
    assert_eq!(
        format_with_style(&output, style).unwrap(),
        output,
        "{style:?}"
    );
    output
}

#[test]
fn only_whole_conditions_change_and_each_call_keeps_its_order() {
    let source = r#"fn mark(n: i64) -> bool { print(n); return n > 0; }
mut n: i64 = 0;
while ((n < 1)) {
    if (mark(0)) && (mark(99)) { print(99); }
    else if ((mark(2) || mark(98))) {
        print(if mark(0) { 99 } else if (mark(3)) { 4 } else { 5 });
    }
    n = n + 1;
}
if (if true { false } else { true }) { print(97); }"#;
    let expected = "0\n2\n0\n3\n4\n";
    assert_eq!(crate::run_ir(source).unwrap(), expected);
    for blocks in [BlockStyle::Preserve, BlockStyle::Braces, BlockStyle::Indent] {
        for conditions in [Preserve, Parenthesized, Bare] {
            let text = render(source, conditions, blocks);
            assert_eq!(crate::run_ir(&text).unwrap(), expected, "{text}");
            let wrapped = conditions == Parenthesized;
            assert_eq!(
                text.contains("if ((mark(0)) && (mark(99)))"),
                wrapped,
                "{text}"
            );
            assert_eq!(
                text.contains("else if ((mark(2) || mark(98)))"),
                conditions != Bare
            );
            assert_eq!(text.contains("while n < 1"), conditions == Bare);
            assert_eq!(text.contains("print(if (mark(0))"), wrapped);
            assert_eq!(text.contains("else if mark(3)"), conditions == Bare);
            assert_eq!(text.contains("if if true"), conditions == Bare);
        }
    }
}

#[test]
fn constructors_keep_only_the_grouping_needed_to_parse_the_body() {
    let source = r#"type Flag { yes: bool }
type Box<T> { value: T }
enum Signal { On, Off }
fn ok(f: Flag) -> bool { return f.yes; }
if ((Flag { yes: true }.yes)) { print(1); }
if (Flag { yes: true }).yes { print(2); }
if (true && Box::<bool> { value: true }.value) { print(3); }
if (Signal::On {} == Signal::On {}) { print(4); }
if ((ok(Flag { yes: true }))) { print(5); }
if ([Flag { yes: true }][0].yes) { print(6); }"#;
    for blocks in [BlockStyle::Braces, BlockStyle::Indent] {
        let bare = render(source, Bare, blocks);
        for condition in [
            "if (Flag { yes: true }.yes)",
            "if (Flag { yes: true }).yes",
            "if (true && Box::<bool> { value: true }.value)",
            "if (Signal::On {} == Signal::On {})",
            "if ok(Flag { yes: true })",
            "if [Flag { yes: true }][0].yes",
        ] {
            assert!(bare.contains(condition), "missing {condition} in {bare}");
        }
        let wrapped = render(&bare, Parenthesized, blocks);
        assert_eq!(render(&wrapped, Bare, blocks), bare);
        assert_eq!(crate::run_ir(&wrapped).unwrap(), "1\n2\n3\n4\n5\n6\n");
        assert_eq!(crate::run_ir(&bare).unwrap(), "1\n2\n3\n4\n5\n6\n");
    }
}

#[test]
fn comments_stay_in_order_across_multiline_headers() {
    let source = r#"if /* head */ (
    /* inner */ (
        true // value
        && (false || true)
    ) /* before close */
) /* body */ {
    print(7);
}
while // start
false { print(0); }"#;
    for blocks in [BlockStyle::Braces, BlockStyle::Indent] {
        let bare = render(&source.replace('\n', "\r\n"), Bare, blocks);
        let wrapped = render(&bare, Parenthesized, blocks);
        for text in [bare, wrapped] {
            let mut rest = text.as_str();
            for marker in [
                "/* head */",
                "/* inner */",
                "// value",
                "/* before close */",
                "/* body */",
                "// start",
            ] {
                assert_eq!(text.matches(marker).count(), 1, "{text}");
                rest = rest.split_once(marker).unwrap().1;
            }
            assert!(text.contains("(false || true)"));
            assert_eq!(crate::run_ir(&text).unwrap(), "7\n");
        }
    }
}

#[test]
fn for_headers_match_subjects_and_guards_are_unchanged() {
    let source = r#"enum Mode { On, Off }
for (mut i: i64 = 0; (i < 1); i = i + 1) {
    match (Mode::On {}) {
        Mode::On {} if (i == 0) => { print(1); },
        Mode::On {} => { print(2); },
        Mode::Off {} => { print(3); },
    }
}"#;
    let expected = format(source, LetStyle::Preserve).unwrap();
    assert_eq!(crate::run_ir(&expected).unwrap(), "1\n");
    for conditions in [Bare, Parenthesized] {
        assert_eq!(render(source, conditions, BlockStyle::Preserve), expected);
    }
}
