use super::*;

fn render(src: &str, blocks: BlockStyle) -> String {
    format_with_style(
        src,
        Style {
            blocks,
            ..Style::default()
        },
    )
    .unwrap()
}

#[test]
fn changing_block_delimiters_preserves_the_selected_else_and_scope() {
    let inner = "let mut x: = 0;\nif x == 0:\n    n: = 0;\n    if n == 1:\n        x = 42;\n    else:\n        x = 7;\nprint(x);";
    let outer = inner.replace("    else:\n        x", "else:\n    x");
    for (src, want) in [
        (inner.to_owned(), "7\n"),
        (outer.clone(), "0\n"),
        (outer.replace("n: = 0", "n: = 1"), "42\n"),
        (
            outer.replace("if n == 1:\n        x = 42;", "if n == 1 { x = 42; }"),
            "0\n",
        ),
        (
            inner
                .replace("if x == 0:", "if x == 0 {")
                .replace("print(x);", "}\nprint(x);"),
            "7\n",
        ),
    ] {
        assert_eq!(crate::run_ir(&src).unwrap(), want);
        for blocks in [BlockStyle::Preserve, BlockStyle::Indent, BlockStyle::Braces] {
            for let_prefix in STYLES {
                for infer in STYLES {
                    let style = Style {
                        let_prefix,
                        infer,
                        blocks,
                        ..Style::default()
                    };
                    let formatted = format_with_style(&src, style).unwrap();
                    assert_eq!(format_with_style(&formatted, style).unwrap(), formatted);
                    assert_eq!(crate::run_ir(&formatted).unwrap(), want, "{style:?}");
                }
            }
        }
    }
    assert!(crate::compile_to_ir(&inner.replace("print(x);", "print(n);")).is_err());
}

#[test]
fn block_conversion_keeps_non_statement_braces_and_multiline_declarations() {
    let src = "type Pair<T, U> { a: T, b: U }\n\
               fn pair(v:\n i64) -> Pair<i64, i64> {\n\
                   a:\n = if v > 0 { v } else { 0 };\n\
                   return Pair::<i64, i64> { a: a, b: 0 };\n\
               }\n\
               fn nop() -> void {}\n\
               for (i:\n, n:\n in [1, 0]) { if n == 1 { print(i); } else if n == 0 { print(n); } }\n";
    let indented = render(src, BlockStyle::Indent);
    assert!(indented.contains("-> Pair<i64, i64>:"), "{indented}");
    assert!(indented.contains("fn nop() -> void {}"), "{indented}");
    assert!(indented.contains("else if n == 0:"), "{indented}");
    assert!(indented.contains("if v > 0 {"), "{indented}");
    assert_eq!(
        render(&indented, BlockStyle::Braces),
        render(src, BlockStyle::Preserve)
    );
    let expr = "if true:\n    v: = if true {\n        4\n    } else { 1 };\n    print(v);\n";
    assert_eq!(crate::run_ir(expr).unwrap(), "4\n");
    let fields = "type Gate { enabled: bool }\nif false { print(0); }\nx:\n Gate = Gate { enabled: true };\nif x.enabled:\n    print(2);";
    assert_eq!(crate::run_ir(fields).unwrap(), "2\n");
}

#[test]
fn indentation_follows_statements_and_comments_keep_their_lines() {
    let source = "if true: // start\r\n\r\n  // 港\r\n  print(\r\n1 +\r\n   2); // sum\r\n  /* outer /* nested */ */\r\n// done\r\nprint(4);";
    let braces = render(source, BlockStyle::Braces);
    assert!(
        braces.contains("print(1 + 2); // sum\n    /* outer /* nested */ */\n}\n// done\n"),
        "{braces}"
    );
    assert_eq!(crate::run_ir(source).unwrap(), "3\n4\n");
    let indented = render(&braces, BlockStyle::Indent);
    assert_eq!(render(&indented, BlockStyle::Preserve), indented);
    assert_eq!(render(&indented, BlockStyle::Braces), braces);
    let mixed = "if true:\n  if true:\n    print(1); // inside\n  // outer\n// top\n";
    assert_eq!(
        render(mixed, BlockStyle::Braces),
        "if true {\n    if true {\n        print(1); // inside\n    }\n    // outer\n}\n// top\n"
    );
}

#[test]
fn multiline_results_align_the_body_with_fn() {
    let src = r#"fn add(x: i64, y: i64)
    -> i64: // result
    return x + y;
fn choose()
    -> fn(i64, i64)
        -> i64:
    return fn add;
print(7.add(3));
print(invoke(choose(), 2, 3));"#;
    assert_eq!(crate::run_ir(src).unwrap(), "10\n5\n");
    let formatted = render(src, BlockStyle::Braces);
    assert_eq!(crate::run_ir(&formatted).unwrap(), "10\n5\n");
}

#[test]
fn else_continues_a_multiline_value_even_at_a_different_margin() {
    let src = r#"enum Mode { On, Off }
type Item { count: i64 }
fn choose(b: bool) -> Mode:
    return if b { Mode::On {} }
        else { Mode::Off {} };
if true:
    x: = if true { 1 }
         else { 2 };
    y: = if false { 3 }
else { 4 };
    item: = if false { Item { count: 1 } }
         else { Item { count: 2 } };
    print(x + y + item.count);
    print(choose(true) == Mode::On {});
    if false { print(99); }
else:
    print(98);"#;
    for style in [BlockStyle::Preserve, BlockStyle::Indent, BlockStyle::Braces] {
        let out = render(src, style);
        assert_eq!(out, render(&out, style));
        assert_eq!(crate::run_ir(&out).unwrap(), "7\ntrue\n");
    }
}

#[test]
fn array_receivers_start_statements_but_indices_continue_expressions() {
    let src = r#"fn show(a: [i64; 2]) -> void { print(a[0]); }
if false:
    if true { print(1); } // end of the inner block
[7, 8].show();
if true:
    n: = if false { [1, 2] } else { [3, 4] }
[0];
    print(n);"#;
    assert_eq!(crate::run_ir(src).unwrap(), "7\n3\n");
    for style in [BlockStyle::Preserve, BlockStyle::Indent, BlockStyle::Braces] {
        let formatted = render(src, style);
        assert_eq!(render(&formatted, style), formatted);
        assert_eq!(crate::run_ir(&formatted).unwrap(), "7\n3\n");
    }
}

#[test]
fn malformed_indentation_and_missing_semicolons_are_errors() {
    for (src, reason) in [
        ("if true:\n// empty\n", "expected an indented statement"),
        ("if true:\nprint(1);", "expected an indented statement"),
        ("if true:\n\tprint(1);", "use spaces"),
        ("if true:\n  print(1);\n   print(2);", "expected 2 spaces"),
        ("if true:\n  print(1);\n print(2);", "expected 2 spaces"),
        (
            "    if true:\n        print(1);\nelse:\n  print(2);",
            "align 'else'",
        ),
        ("if true:\n  print(1)", "Semicolon"),
    ] {
        let err = format(src, LetStyle::Preserve).unwrap_err();
        assert!(err.message().contains(reason), "{src:?} {err:?}");
        assert!(err.primary_span().is_some());
    }
    for invalid in [
        "if true: print(1);",
        "if true:\n  print(0);\n  else:\n    print(1);",
    ] {
        assert!(format(invalid, LetStyle::Preserve).is_err());
    }
    let nested = (0..18)
        .map(|n| format!("{}if true:\n", " ".repeat(n)))
        .collect::<String>()
        + "                  print(0);";
    let err = format(&nested, LetStyle::Preserve).unwrap_err();
    assert!(err.message().contains("syntax nesting"), "{err:?}");
}
