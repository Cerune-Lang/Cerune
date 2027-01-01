use super::*;
use FunctionBodyStyle::{Block, Expression, Preserve};

fn render(source: &str, function_bodies: FunctionBodyStyle, blocks: BlockStyle) -> String {
    let style = Style {
        function_bodies,
        blocks,
        ..Style::default()
    };
    let formatted = format_with_style(source, style).unwrap();
    assert_eq!(
        format_with_style(&formatted, style).unwrap(),
        formatted,
        "{style:?}"
    );
    formatted
}

#[test]
fn named_functions_and_const_functions_preserve_call_order_and_short_circuit() {
    let source = r#"const fn twice(n: i64) -> i64 { return n * 2; }
fn mark(n: i64) -> i64 { print(n); return n; }
fn choose(n: i64) -> i64:
    return if mark(n) > 0 && mark(1) == 1 { twice(n) } else { 7 };
fn same<T>(value: T) -> T => value;
fn stop() -> void { return; }
fn main() -> void {
    f: = fn [](value: i64) -> i64 { return value; };
    print(invoke(f, same(choose(2))));
    print(choose(0));
    stop();
}"#;
    let expected = "2\n1\n4\n0\n7\n";
    for blocks in [BlockStyle::Preserve, BlockStyle::Indent, BlockStyle::Braces] {
        for bodies in [Preserve, Block, Expression] {
            let text = render(source, bodies, blocks);
            assert_eq!(crate::run_ir(&text).unwrap(), expected, "{text}");
            assert_eq!(text.contains("=> n * 2;"), bodies == Expression, "{text}");
            assert_eq!(text.contains("=> if mark"), bodies == Expression, "{text}");
            assert_eq!(text.contains("-> T => value;"), bodies != Block, "{text}");
            assert!(text.contains("fn [](value: i64) -> i64 {"), "{text}");
            assert!(text.contains("return;\n"), "{text}");
            assert!(text.contains("print(n);\n    return n;"), "{text}");
            let long = render(&text, Block, blocks);
            assert_eq!(crate::run_ir(&long).unwrap(), expected);
            assert_eq!(long.contains("-> T:"), blocks == BlockStyle::Indent);
            assert_eq!(
                render(&long, Expression, blocks),
                render(&text, Expression, blocks)
            );
        }
    }
}

#[test]
fn only_the_function_arrow_changes_and_comments_stay_in_source_order() {
    let source = r#"enum Flag { On, Off }
fn number(flag: Flag) -> i64 /* head */ { // body
    /* start */ return /* value */ match flag {
        Flag::On {} => 1,
        Flag::Off {} => 0,
    }; // tail
    /* before close */
} // after close
fn next(n: i64) -> i64:
    return n + 1; // final
print(next(number(Flag::On {})));"#;
    let short = render(
        &source.replace('\n', "\r\n"),
        Expression,
        BlockStyle::Indent,
    );
    assert_eq!(short.matches("=>").count(), 4, "{short}");
    for form in [Preserve, Expression, Block] {
        for blocks in [BlockStyle::Indent, BlockStyle::Braces] {
            let text = render(&short, form, blocks);
            assert_eq!(crate::run_ir(&text).unwrap(), "2\n", "{text}");
            let mut rest = text.as_str();
            for marker in [
                "/* head */",
                "// body",
                "/* start */",
                "/* value */",
                "Flag::On {} => 1",
                "Flag::Off {} => 0",
                "// tail",
                "/* before close */",
                "// after close",
                "// final",
            ] {
                assert_eq!(text.matches(marker).count(), 1, "{text}");
                rest = rest.split_once(marker).unwrap().1;
            }
        }
    }
}

#[test]
fn tokens_next_to_body_edits_preserve_their_own_positions() {
    let src =
        "type Box<T>{n:T} fn wrap(n:i64)->Box<i64>=>Box::<i64>{n:n};let x:=wrap(42);print(x.n);";
    let mut sources = crate::source::SourceMap::new();
    let id = sources.add("input", src);
    let file = sources.get(id).unwrap();
    let (_, syntax) = parser::parse_module_with_syntax(lexer::lex_source(file).unwrap()).unwrap();
    let [site] = syntax.function_bodies.as_slice() else {
        panic!()
    };
    assert!(site.expression);
    for (span, expected) in [(site.open, "=>"), (site.semicolon, ";")] {
        assert_eq!(span.source_id(), id);
        assert_eq!(&src[span.start()..span.end()], expected);
    }
    let style = Style {
        let_prefix: LetStyle::Hide,
        infer: LetStyle::Show,
        blocks: BlockStyle::Indent,
        function_bodies: Block,
        ..Default::default()
    };
    let text = format_source_with_style(file, style).unwrap();
    assert!(
        text.contains("Box<i64>:\n    return Box::<i64> { n: n };\nx: infer = wrap(42);"),
        "{text}"
    );
    assert_eq!(crate::run_ir(&text).unwrap(), "42\n");
    assert_eq!(format_with_style(&text, style).unwrap(), text);
    let eof = "fn id(x: i64) -> i64:\n    return x;";
    assert_eq!(
        render(eof, Expression, BlockStyle::Preserve),
        "fn id(x: i64) -> i64 => x;\n"
    );
}

#[test]
fn invalid_expression_bodies_keep_the_first_syntax_error() {
    for invalid in [
        "fn f() -> i64 => ;",
        "fn f() -> void => 1;",
        "fn f() -> i64 => return 1;",
        "fn f() -> i64 => 1",
        "extern \"C\" fn f() -> i64 => 1;",
        "f: = fn []() -> i64 => 1;",
    ] {
        let error = format(invalid, LetStyle::Preserve).unwrap_err();
        assert!(error.primary_span().is_some(), "{invalid}");
    }
    for src in ["fn f() -> i64 { return false; }", "fn f() -> i64 => false;"] {
        assert!(format(src, LetStyle::Preserve).is_ok());
        assert!(crate::compile_to_ir(src).is_err());
    }
}
