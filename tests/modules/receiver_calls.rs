use super::route_checks::{check_saved, check_stop};
use cerune_lang::{
    format::{BlockStyle, Style, format_with_style},
    lexer, modules, parser,
};

#[test]
fn dot_calls_preserve_source_ranges_evaluation_order_and_results() {
    let src = r#"fn report(n: i64) -> i64 { print(n); return n; }
fn delta(a: i64, b: i64) -> i64 { print(3); return b - a; }
fn same<T>(value: T) -> T { return value; }
print(report(1).delta(report(4)).same::<i64>());"#;
    let (_, spelling) = parser::parse_module_with_syntax(lexer::lex(src).unwrap()).unwrap();
    let sites: Vec<_> = spelling
        .receiver_calls
        .iter()
        .map(|c| {
            (
                &src[c.call.start()..c.call.end()],
                &src[c.name.start()..c.name.end()],
                &src[c.receiver.start()..c.receiver.end()],
            )
        })
        .collect();
    assert_eq!(sites.len(), 2);
    let (inner, name, receiver) = sites[0];
    let (outer, generic, chain) = sites[1];
    assert_eq!(inner, "report(1).delta(report(4))");
    assert_eq!((name, receiver), ("delta", "report(1)"));
    assert_eq!(outer, "report(1).delta(report(4)).same::<i64>()");
    assert_eq!((generic, chain), ("same", inner));
    for source in [
        src.to_owned(),
        src.replace(outer, "same::<i64>(delta(report(1), report(4)))"),
    ] {
        check_saved(&modules::from_source(&source).unwrap(), "1\n4\n3\n3\n", 2);
    }
    check_saved(
        &modules::from_source(include_str!("../../examples/point_path.ceru")).unwrap(),
        "(10, 20)\n(15, 22)\ntrue\n",
        2,
    );
}

#[test]
fn receiver_calls_respect_fields_generics_and_explicit_imports() {
    let src = r#"import "std:string" as text;
type Item { label: string, count: i64 }
fn count(item: Item) -> i64 { return item.count + 1; }
fn echo<T>(v: T) -> T { return v; }
fn show(x: i64) -> void { print(x); }
fn use_item(item: Item) -> void:
    defer item.count.show();
    print(item.count());
    print(item.label.text::scalar_count());
    print(item.label.byte_len());
    print(item.echo().label);
    print(false && 0.echo::<i64>() == 1 / 0);
items: = [Item { label: "海", count: 7 }];
items[0].use_item();
(1 + 2).show();
4.show();
"#;
    for blocks in [BlockStyle::Preserve, BlockStyle::Braces, BlockStyle::Indent] {
        let style = Style {
            blocks,
            ..Style::default()
        };
        let output = format_with_style(src, style).unwrap();
        assert_eq!(format_with_style(&output, style).unwrap(), output);
        check_saved(
            &modules::from_source(&output).unwrap(),
            "8\n1\n3\n海\nfalse\n7\n3\n4\n",
            8,
        );
    }
}

#[test]
fn literal_receivers_can_be_deferred_without_reserving_a_function_named_defer() {
    let src = r#"fn show(x: i64) -> void { print(x); }
fn defer(x: i64) -> i64 { return x + 1; }
fn finish() -> void:
    defer 4.show();
    defer(1).show();
    print(3);
finish();"#;
    for blocks in [BlockStyle::Preserve, BlockStyle::Indent, BlockStyle::Braces] {
        let style = Style {
            blocks,
            ..Style::default()
        };
        let output = format_with_style(src, style).unwrap();
        assert_eq!(cerune_lang::run_ir(&output).unwrap(), "2\n3\n4\n");
    }
}

#[test]
fn failure_in_the_receiver_skips_remaining_arguments_and_records_the_expression() {
    let src = "fn later() -> i64 { print(9); return 9; }\nfn add(a:i64, b:i64) -> i64 { return a+b; }\nitems: = [2];\nprint(7);\nprint(items[3].add(later()));";
    let module = modules::from_source(src).unwrap();
    check_stop(
        &module,
        &module.to_ir().unwrap(),
        "array-index-out-of-bounds",
        "items[3]",
        "7\n",
    );
}

#[test]
fn calls_never_imply_borrowing_and_diagnostics_target_the_original_spelling() {
    for (src, site) in [
        ("x: = 1; print(x.unknown(2));", "unknown"),
        (
            "fn head(borrow a:[i64])->i64 { return a[0]; } a: = [1]; print(a.head());",
            "a",
        ),
        ("x: = 1; print(x.i64());", "i64"),
    ] {
        let err = cerune_lang::compile_to_ir(src).unwrap_err();
        let pos = err.primary_span().unwrap();
        assert_eq!(&src[pos.start()..pos.end()], site, "{err:?}");
    }
    let chain = format!("print(1{});", ".f()".repeat(600));
    let err = parser::parse(lexer::lex(&chain).unwrap()).unwrap_err();
    assert!(err.message().contains("expression tree depth"), "{err:?}");
}
