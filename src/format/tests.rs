use super::*;

#[path = "blocks.rs"]
mod blocks;
#[path = "conditions.rs"]
mod conditions;
#[path = "function_bodies.rs"]
mod function_bodies;
const STYLES: [LetStyle; 3] = [LetStyle::Preserve, LetStyle::Show, LetStyle::Hide];

#[test]
fn array_literal_layout_follows_the_first_element_and_nested_commas() {
    let source = "type Box{items:[i64;2]}\r\n\
                  boxes: = [\r\nBox{items:[2,5]}, // first\r\nBox{items:[8,1]},\r\n];\r\n\
                  print(boxes[\n0].items[1]);";
    let expected = "type Box {\n    items: [i64; 2]\n}\nboxes: = [\n    Box { items: [2, 5] }, // first\n    Box { items: [8, 1] },\n];\nprint(boxes[0].items[1]);\n";
    let formatted = format(source, LetStyle::Preserve).unwrap();
    assert_eq!(formatted, expected);
    assert_eq!(format(&formatted, LetStyle::Preserve).unwrap(), formatted);
    assert_eq!(crate::run_ir(&formatted).unwrap(), "5\n");
}

#[test]
fn multiline_arrays_keep_their_layout_in_each_block_style() {
    let source = "fn total() -> i64 {\n    rows: = [\n        [\n            1, 2\n        ],\n        [3, 4]\n    ];\n    return rows[1][0];\n}\nprint(total());";
    for blocks in [BlockStyle::Preserve, BlockStyle::Braces, BlockStyle::Indent] {
        let style = Style {
            blocks,
            ..Style::default()
        };
        let text = format_with_style(source, style).unwrap();
        assert!(text.contains("    rows: = [\n        [\n            1,\n            2\n        ],\n        [3, 4]\n    ];"), "{text}");
        assert_eq!(format_with_style(&text, style).unwrap(), text);
        assert_eq!(crate::run_ir(&text).unwrap(), "3\n");
    }
}

#[test]
fn a_multiline_array_in_an_inline_record_indents_only_once() {
    let source = "type Data { weights: [i64; 2] }\nbox: = Data { weights: [ // grams\n1, 2,] };\nprint(box.weights);";
    let text = format(source, LetStyle::Preserve).unwrap();
    assert!(
        text.contains("box: = Data { weights: [ // grams\n    1,\n    2,\n] };"),
        "{text}"
    );
    assert_eq!(format(&text, LetStyle::Preserve).unwrap(), text);
    assert_eq!(crate::run_ir(&text).unwrap(), "[1, 2]\n");
}

#[test]
fn multiline_indices_types_and_capture_lists_are_not_array_literals() {
    let source = "values:[\ni64;2]=[3,\n4]; bias:=1; f:=fn [\nbias:i64](x:i64)->i64{return x+bias;}; print(invoke(f,values[\n1]));";
    let text = format(source, LetStyle::Preserve).unwrap();
    assert!(text.contains("values: [i64; 2] = [3, 4];"), "{text}");
    assert!(text.contains("fn [bias: i64]"), "{text}");
    assert!(text.contains("values[1]"), "{text}");
    assert_eq!(format(&text, LetStyle::Preserve).unwrap(), text);
    assert_eq!(crate::run_ir(&text).unwrap(), "5\n");
}

#[test]
fn contextual_let_preserves_identifiers_and_for_binding_forms() {
    let source = r#"
        fn let(x: i64) -> i64 { return x; }
        let mut let: i64 = let(1);
        let = let + 1;
        for (let mut i: i64 = 0; i < 2; i = i + 1) { print(i); }
        for (let index: i64, let value: infer in [3,4]) { print(index + value); }
        print(let);
    "#;
    for style in STYLES {
        let text = format(source, style).unwrap();
        assert_eq!(format(&text, style).unwrap(), text);
        let p = crate::compile_to_ir(&text).unwrap();
        assert_eq!(crate::ir_executor::run(&p).unwrap(), "0\n1\n3\n5\n2\n");
        assert!(text.contains("fn let("));
        assert!(text.contains("let = let + 1;"));
    }
    for invalid in [
        "let x = 1;",
        "mut let x: i64 = 1;",
        "let const X:i64=1;",
        "for (mut i:i64=0;i<1;let i=1) {}",
        "fn f(let x:i64)->void{}",
        "type T{let x:i64}",
    ] {
        assert!(format(invalid, LetStyle::Preserve).is_err(), "{invalid}");
    }
}

#[test]
fn const_fn_preserves_modifiers_comments_and_constant_declarations() {
    let source = "const/**/fn inc(x:i64)->i64{return x+1;}pub const  fn twice(x:i64)->i64{\
                  let y:i64=inc(x);return inc(y);}pub const N:i64=twice(2);";
    for style in STYLES {
        let text = format(source, style).unwrap();
        assert_eq!(format(&text, style).unwrap(), text);
        assert!(text.starts_with("const /**/ fn inc(x: i64) -> i64 {"));
        assert!(text.contains("\npub const fn twice(x: i64) -> i64 {"));
        assert_eq!(text.contains("let y: i64"), style != LetStyle::Hide);
        assert!(text.ends_with("pub const N: i64 = twice(2);\n"));
    }
}

#[test]
fn contextual_defer_preserves_calls_and_argument_values() {
    let source = "fn defer(n:i64)->void{print(n);}mut x:i64=1;defer defer ( x );x=2;defer(x);";
    for style in STYLES {
        let text = format(source, style).unwrap();
        assert!(text.contains("defer defer(x);"), "{text}");
        assert_eq!(format(&text, style).unwrap(), text);
        let program = crate::compile_to_ir(&text).unwrap();
        assert_eq!(crate::ir_executor::run(&program).unwrap(), "2\n1\n");
    }
}

#[test]
fn else_if_chains_format_idempotently_and_preserve_execution() {
    let source =
        "mut x:i64=2;if x<0{print(0);}else if x<2{print(1);}else if x<3{print(2);}else{print(3);}";
    for style in STYLES {
        let formatted = format(source, style).unwrap();
        assert!(formatted.contains("} else if x < 2 {"), "{formatted}");
        assert!(formatted.contains("} else if x < 3 {"), "{formatted}");
        assert_eq!(format(&formatted, style).unwrap(), formatted);
        let original = crate::ir_executor::run(&crate::compile_to_ir(source).unwrap()).unwrap();
        let after = crate::ir_executor::run(&crate::compile_to_ir(&formatted).unwrap()).unwrap();
        assert_eq!(original, "2\n");
        assert_eq!(original, after);
    }
}

#[test]
fn else_if_keeps_its_layout_comments_and_optional_final_else() {
    let compact = "if false{print(1);}else if true{print(2);}else{print(3);}";
    let expected =
        "if false {\n    print(1);\n} else if true {\n    print(2);\n} else {\n    print(3);\n}\n";
    assert_eq!(format(compact, LetStyle::Preserve).unwrap(), expected);

    let commented = "if false{}else // reasoning\nif true{print(5);}";
    let formatted = format(commented, LetStyle::Preserve).unwrap();
    assert!(formatted.contains("} else // reasoning\nif true {"));
    assert_eq!(format(&formatted, LetStyle::Preserve).unwrap(), formatted);
    assert_eq!(
        crate::ir_executor::run(&crate::compile_to_ir(&formatted).unwrap()).unwrap(),
        "5\n"
    );
}

#[test]
fn block_comments_survive_formatting_and_optional_prefixes() {
    let comment = "/* 港\r\n   /* nested // */\r\n   end */";
    let source = format!(
        "{comment}\r\nlet/* binding */n:i64=12; // /* line\r\n\
         if true{{print(n/ /* divisor */3);}}/* trailing */\n\
         print(\"/* not a comment */\");/**/"
    );
    for style in STYLES {
        let output = format(&source, style).unwrap();
        assert_eq!(format(&output, style).unwrap(), output);
        assert!(output.starts_with(&format!("{comment}\n")));
        for part in [
            "/* binding */",
            "// /* line\n",
            "n / /* divisor */ 3",
            "/* trailing */",
            "/**/",
        ] {
            assert_eq!(output.matches(part).count(), 1, "{output}");
        }
        assert_eq!(crate::run_ir(&output).unwrap(), "4\n/* not a comment */\n");
    }
}

#[test]
fn block_comment_spacing_does_not_merge_operators_or_tokens() {
    let source = "print(8/**// /* gap */2); print(!/**/false);";
    let output = format(source, LetStyle::Preserve).unwrap();
    assert_eq!(
        output,
        "print(8 /**/ / /* gap */ 2);\nprint(! /**/ false);\n"
    );
    assert_eq!(crate::run_vm(&output).unwrap(), "4\ntrue\n");
    assert!(format("pri/**/nt(1);", LetStyle::Preserve).is_err());
    assert!(format("print(1); /*", LetStyle::Preserve).is_err());
    assert_eq!(format("/**/", LetStyle::Preserve).unwrap(), "/**/\n");
}

#[test]
fn exact_layout_and_comments_do_not_rewrite_literals() {
    let source = "// heading\r\nlet// prefix\r\nmut x:i64=001; // tail  \r\nif true{print(\"a\\0\\r\\n//日本語\");}\r\n";
    let expected = "// heading\nlet // prefix\nmut x: i64 = 001; // tail  \nif true {\n    print(\"a\\0\\r\\n//日本語\");\n}\n";
    assert_eq!(format(source, LetStyle::Preserve).unwrap(), expected);
    for style in STYLES {
        let once = format(source, style).unwrap();
        assert_eq!(format(&once, style).unwrap(), once);
        assert!(once.contains("// tail  \n"));
        assert!(once.contains("\"a\\0\\r\\n//日本語\""));
    }
    assert_eq!(
        format("print(match x { X::A{} => 1, });", LetStyle::Show).unwrap(),
        "print(match x {\n    X::A {} => 1,\n});\n"
    );
}

#[test]
fn all_example_sources_and_standard_modules_format_idempotently() {
    fn files(dir: &std::path::Path, result: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                files(&p, result);
            } else if p.extension().is_some_and(|s| s == "ceru") {
                result.push(p);
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut paths = vec![];
    files(&root.join("examples"), &mut paths);
    files(&root.join("src/standard"), &mut paths);
    for path in paths {
        let source = std::fs::read_to_string(&path).unwrap();
        for (blocks, conditions) in [
            (BlockStyle::Indent, ConditionStyle::Parenthesized),
            (BlockStyle::Braces, ConditionStyle::Bare),
        ] {
            let style = Style {
                blocks,
                conditions,
                function_bodies: if blocks == BlockStyle::Indent {
                    FunctionBodyStyle::Expression
                } else {
                    FunctionBodyStyle::Block
                },
                ..Style::default()
            };
            let output = format_with_style(&source, style)
                .unwrap_or_else(|e| panic!("{} {style:?}: {e:?}", path.display()));
            assert_eq!(
                format_with_style(&output, style).unwrap(),
                output,
                "{}",
                path.display()
            );
        }
        for style in STYLES {
            let text = format(&source, style)
                .unwrap_or_else(|e| panic!("{} {style:?}: {e:?}", path.display()));
            assert_eq!(
                format(&text, style).unwrap(),
                text,
                "{} {style:?}",
                path.display()
            );
        }
    }
}

#[test]
fn all_self_contained_examples_preserve_semantic_ir() {
    // Iteration temporaries include source offsets, but their binding IDs and uses
    // are stable. Ignore only that spelling, outside quoted string values.
    fn without_temporary_origins(line: &str) -> String {
        let mut out = String::new();
        let mut rest = line;
        let mut quoted = false;
        let mut escaped = false;
        while !rest.is_empty() {
            if !quoted {
                let prefix = [
                    "%$for_in_snapshot_",
                    "%$for_in_borrow_",
                    "%$for_in_cursor_",
                    "%$for_in_length_",
                    "%$for_in_start_",
                    "%$for_in_end_",
                ]
                .into_iter()
                .find(|p| rest.starts_with(p));
                if let Some(prefix) = prefix {
                    let suffix = &rest[prefix.len()..];
                    let end = suffix
                        .find(|c: char| !c.is_ascii_digit() && c != '_')
                        .unwrap_or(suffix.len());
                    if suffix[end..].starts_with('@') {
                        out.push_str(prefix.trim_end_matches('_'));
                        rest = &suffix[end..];
                        continue;
                    }
                }
            }
            let c = rest.chars().next().unwrap();
            rest = &rest[c.len_utf8()..];
            out.push(c);
            if escaped {
                escaped = false;
            } else if quoted && c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = !quoted;
            }
        }
        out
    }
    fn semantic_text(program: &crate::ir::Program) -> String {
        use crate::ir::{ExprKind, FieldValueOrigin, StatementKind};
        use std::collections::{HashMap, HashSet};
        // Formatting moves the failing expression. Verify the generated Stop against
        // its own program before comparing the two programs by operation ID.
        let mut spans = HashMap::new();
        let mut literals = HashMap::new();
        let mut check_spans = HashMap::new();
        crate::ir::visit_program(
            program,
            &mut |e| {
                spans.insert(e.id.0 as i128, e.span);
            },
            &mut |s| {
                if matches!(
                    s.kind,
                    StatementKind::ArrayIndexCheck { .. } | StatementKind::ArrayRangeCheck { .. }
                ) {
                    check_spans.insert(s.id.0 as i128, s.span);
                }
                // Array ownership lowering can bind each Stop field to a temporary.
                if let StatementKind::Binding {
                    id,
                    mutable: false,
                    value,
                    ..
                } = &s.kind
                    && matches!(value.kind, ExprKind::Integer(_) | ExprKind::String(_))
                {
                    literals.insert(*id, value.clone());
                }
            },
        );
        spans.extend(check_spans);
        let mut offsets = HashSet::new();
        crate::ir::visit_program(
            program,
            &mut |e| {
                let ExprKind::Construct { fields, .. } = &e.kind else {
                    return;
                };
                let [code, node, source, start, end] = fields.as_slice() else {
                    return;
                };
                if !matches!(code.origin, FieldValueOrigin::Generated { .. })
                    || [
                        code.name.as_str(),
                        node.name.as_str(),
                        source.name.as_str(),
                        start.name.as_str(),
                        end.name.as_str(),
                    ] != ["code", "node_id", "source_id", "byte_start", "byte_end"]
                {
                    return;
                }
                let [code, node, source, start, end] = [code, node, source, start, end].map(|f| {
                    if let ExprKind::Variable { id, .. } = f.value.kind {
                        literals.get(&id).unwrap_or(&f.value)
                    } else {
                        &f.value
                    }
                });
                if !matches!(&code.kind, ExprKind::String(name) if !name.is_empty()) {
                    return;
                }
                let ExprKind::Integer(id) = node.kind else {
                    panic!("expected a Stop node ID")
                };
                let span = *spans.get(&id).unwrap_or_else(|| {
                    panic!("Stop refers to missing operation {id} at {:?}", e.span)
                });
                assert_eq!(e.span, span);
                assert_eq!(
                    source.kind,
                    ExprKind::Integer(span.source_id().index() as i128)
                );
                assert_eq!(start.kind, ExprKind::Integer(span.start() as i128));
                assert_eq!(end.kind, ExprKind::Integer(span.end() as i128));
                offsets.extend([start.id, end.id]);
            },
            &mut |_| {},
        );
        let mut normalized = program.clone();
        crate::ir::visit_program_mut(
            &mut normalized,
            &mut |e| {
                if offsets.contains(&e.id) {
                    e.kind = ExprKind::Integer(0);
                }
            },
            &mut |_| {},
        );
        crate::ir::text::emit(&normalized)
            .lines()
            .map(|line| {
                if line.starts_with(';') || line.starts_with("  array-length ") {
                    line.split(" [").next().unwrap().to_owned()
                } else {
                    line.to_owned()
                }
            })
            .map(|line| without_temporary_origins(&line))
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn visit(dir: &std::path::Path) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                // These sources are deliberately combined by compile_sources.
                if path.file_name().unwrap() == "source_files" {
                    continue;
                }
                visit(&path);
                continue;
            }
            if !path.extension().is_some_and(|s| s == "ceru") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            let module = parser::parse_module(lexer::lex(&source).unwrap()).unwrap();
            if module.imports.iter().any(|i| !i.path.starts_with("std:")) {
                continue;
            }
            let before = crate::modules::from_source(&source)
                .unwrap()
                .to_ir()
                .unwrap();
            for style in STYLES
                .map(|let_prefix| Style {
                    let_prefix,
                    ..Style::default()
                })
                .into_iter()
                .chain(
                    [BlockStyle::Indent, BlockStyle::Braces].map(|blocks| Style {
                        blocks,
                        ..Style::default()
                    }),
                )
            {
                let output = format_with_style(&source, style).unwrap();
                let after = crate::modules::from_source(&output)
                    .unwrap()
                    .to_ir()
                    .unwrap();
                assert_eq!(
                    semantic_text(&after),
                    semantic_text(&before),
                    "{} {style:?}",
                    path.display()
                );
            }
        }
    }
    visit(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples"));
}

#[test]
fn binding_syntax_retains_source_ids_and_distinguishes_identifier_let() {
    let mut sources = crate::source::SourceMap::new();
    sources.add("unrelated", "");
    let text = "let let:i64=1; for(let i:infer, value:infer in [let]){print(value);}";
    let id = sources.add("bindings.ceru", text);
    let source = sources.get(id).unwrap();
    let (_, syntax) = parser::parse_module_with_syntax(lexer::lex_source(source).unwrap()).unwrap();
    assert_eq!(syntax.bindings.len(), 3);
    for binding in &syntax.bindings {
        assert_eq!(binding.start.source_id(), id);
        if let Some(span) = binding.let_span {
            assert_eq!(span.source_id(), id);
            assert_eq!(&text[span.start()..span.end()], "let");
        }
    }
    assert!(syntax.bindings[0].let_span.is_some());
    assert!(syntax.bindings[1].let_span.is_some());
    assert!(syntax.bindings[2].let_span.is_none());
    assert_eq!(
        format_source(source, LetStyle::Hide).unwrap(),
        format(text, LetStyle::Hide).unwrap()
    );
}

#[test]
fn type_angles_are_distinguished_from_comparisons() {
    let source = "fn id <T>(x:T)->T{return x;} print(id :: <i64>(convert <i64>(1))); print(2>(1));";
    let output = format(source, LetStyle::Preserve).unwrap();
    assert!(output.contains("fn id<T>(x: T) -> T"));
    assert!(output.contains("id::<i64>(convert<i64>(1))"));
    assert!(output.contains("2 > (1)"));
    assert_eq!(format(&output, LetStyle::Preserve).unwrap(), output);
}

#[test]
fn blank_lines_and_comments_stay_in_order_when_prefixes_change() {
    let source = "// first\n\n// second\nlet // binding\nx:i64=1;\n\n\n// next\nprint(x);";
    for style in STYLES {
        let text = format(source, style).unwrap();
        assert!(text.starts_with("// first\n\n// second\n"));
        assert!(text.contains("= 1;\n\n// next\n"));
        assert_eq!(text.matches("// binding").count(), 1);
        assert_eq!(format(&text, style).unwrap(), text);
    }
}

#[test]
fn omitted_infer_keeps_the_same_ast_and_ir_when_offsets_are_held_constant() {
    let source = include_str!("../../examples/formatting/infer.ceru").replace(": =", ": infer =");
    // Padding isolates inference semantics from source-offset changes.
    let omitted = source.replace(": infer =", ":       =");
    assert_eq!(
        parser::parse(lexer::lex(&source).unwrap()).unwrap(),
        parser::parse(lexer::lex(&omitted).unwrap()).unwrap()
    );
    assert_eq!(
        crate::compile_to_ir(&source).unwrap(),
        crate::compile_to_ir(&omitted).unwrap()
    );
    for style in STYLES {
        let output = format(&omitted, style).unwrap();
        assert!(output.contains("total: = 0;"));
        assert!(output.contains("i: = 0;"));
        assert_eq!(format(&output, style).unwrap(), output);
    }
}

#[test]
fn iteration_inference_preserves_types_control_flow_and_binding_spans() {
    let source = "a: [i64] = array_copy([1,2,3]); for (let i: infer, mut v: infer in borrow a[1..3]) { v = v + i; print(v); }";
    // An inferred binding ends at the colon. Pad before it so that both
    // spellings have the same start and end, including the loop body.
    let aligned = source.replace(": infer", "      :");
    assert_eq!(
        parser::parse(lexer::lex(source).unwrap()).unwrap(),
        parser::parse(lexer::lex(&aligned).unwrap()).unwrap()
    );
    assert_eq!(
        crate::compile_to_ir(source).unwrap(),
        crate::compile_to_ir(&aligned).unwrap()
    );

    let input = "for(let i:,mut v: // element\r\nin [3,4]){print(i+v);}";
    for style in STYLES {
        let text = format(input, style).unwrap();
        assert!(text.contains("i:,"));
        assert!(text.contains("v: // element\n"));
        assert_eq!(format(&text, style).unwrap(), text);
        let program = crate::compile_to_ir(&text).unwrap();
        assert_eq!(crate::ir_executor::run(&program).unwrap(), "3\n5\n");
    }
}

#[test]
fn omitted_infer_keeps_declaration_rules_and_inference_errors() {
    for input in [
        "let mut value: = 1; value = true;",
        "let value: = 1; value = 2;",
        "value: = 9223372036854775808;",
        "value: = missing;",
        "fn f()->void{} value: = f();",
    ] {
        let explicit = input.replace(": =", ": infer =");
        let compact_error = crate::compile_to_ir(input).unwrap_err();
        let explicit_error = crate::compile_to_ir(&explicit).unwrap_err();
        assert_eq!(compact_error.message(), explicit_error.message(), "{input}");
        let c = compact_error.primary_span().unwrap();
        let e = explicit_error.primary_span().unwrap();
        assert_eq!(
            input[c.start()..c.end()].replace(": =", ": infer ="),
            explicit[e.start()..e.end()],
            "{input}"
        );
    }
    for invalid in [
        "let value = 1;",
        "value: ;",
        "value: =;",
        "value: in [1];",
        "const VALUE: = 1;",
        "fn f(x: =) -> i64 {return 1;}",
        "fn f() -> {return 1;}",
        "type T { x: = }",
        "enum E{V{x: =}}",
        "for(value in [1]){}",
        "for(i, value: in [1]){}",
        "for(i:, value in [1]){}",
        "for(i:, value:, extra: in [1]){}",
        "for(i:, in [1]){}",
        "for(i:; i<1; i=i+1){}",
        "fn f(a:, b:i64) -> i64 {return b;}",
        "for(value: = in [1]){}",
        "for(i: =, value: infer in [1]){}",
        "for(i: i64, value: = in [1]){}",
        "for(mut i: = 0; i<1; i: = 1){}",
    ] {
        assert!(format(invalid, LetStyle::Preserve).is_err(), "{invalid}");
    }
    let input = "let mut let: = 1; let = 2; for(let v: infer in [let]){print(v);}";
    assert_eq!(
        crate::ir_executor::run(&crate::compile_to_ir(input).unwrap()).unwrap(),
        "2\n"
    );
}

#[test]
fn formatter_preserves_inference_spelling_comments_and_positions() {
    let input = "let x:// before initializer\r\n=1; let y:infer=x; print(y);";
    for style in STYLES {
        let output = format(input, style).unwrap();
        assert!(output.contains("x: // before initializer\n= 1;"));
        assert!(output.contains("y: infer = x;"));
        assert_eq!(format(&output, style).unwrap(), output);
    }
    let mut sources = crate::source::SourceMap::new();
    let id = sources.add("infer.ceru", "let value: = ;");
    let error = format_source(sources.get(id).unwrap(), LetStyle::Show).unwrap_err();
    let span = error.primary_span().unwrap();
    assert_eq!(span.source_id(), id);
    assert_eq!(
        &sources.get(id).unwrap().text()[span.start()..span.end()],
        ";"
    );
}

#[test]
fn tuple_bindings_keep_their_prefix_distinct_from_a_call_named_let() {
    let source = "fn let(a:i64,b:i64)->void{}let(1,2);let(x,(y,_)):(i64,(bool,u8))=(3,(true,4u8));(z,):=(x,);mut(a,b):infer=(y,z);";
    for style in STYLES {
        let text = format(source, style).unwrap();
        assert_eq!(format(&text, style).unwrap(), text);
        assert!(text.contains("fn let(a: i64, b: i64) -> void {}"));
        assert!(text.contains("\nlet(1, 2);\n"));
        let shown = if style == LetStyle::Hide { "" } else { "let " };
        let added = if style == LetStyle::Show { "let " } else { "" };
        assert!(text.contains(&format!(
            "\n{shown}(x, (y, _)): (i64, (bool, u8)) = (3, (true, 4u8));\n{added}(z,): = (x,);\n{added}mut (a, b): infer = (y, z);\n"
        )), "{text}");
    }
}

#[test]
fn let_and_infer_choices_preserve_names_patterns_and_execution() {
    let source = r#"
        enum Choice { Value { n: i64 }, Empty }
        fn unwrap(item: Choice) -> i64 {
            let Choice::Value{n:infer}=item else {return 0;};
            return infer;
        }
        mut infer:infer=1;
        infer=infer+1;
        let (x,y):=(infer,3);
        for(let mut i:=0;i<1;i=i+1){print(i);}
        for(index:,let value:infer in [x,y]){print(index+value);}
        let shown:i64=unwrap(Choice::Value{n:infer});
        print(shown);
        print("infer");
    "#;
    let mut sources = crate::source::SourceMap::new();
    sources.add("other.ceru", "");
    let id = sources.add("styles.ceru", source);
    let file = sources.get(id).unwrap();
    for let_prefix in STYLES {
        for infer in STYLES {
            let style = Style {
                let_prefix,
                infer,
                ..Style::default()
            };
            let text = format_with_style(source, style).unwrap();
            assert_eq!(format_source_with_style(file, style).unwrap(), text);
            assert_eq!(format_with_style(&text, style).unwrap(), text);
            if infer == LetStyle::Preserve {
                assert_eq!(format(source, let_prefix).unwrap(), text);
                assert_eq!(format_source(file, let_prefix).unwrap(), text);
            }
            let add_let = if let_prefix == LetStyle::Show {
                "let "
            } else {
                ""
            };
            let keep_let = if let_prefix == LetStyle::Hide {
                ""
            } else {
                "let "
            };
            let add_infer = if infer == LetStyle::Show {
                " infer"
            } else {
                ""
            };
            let keep_infer = if infer == LetStyle::Hide {
                ""
            } else {
                " infer"
            };
            for expected in [
                format!("    {keep_let}Choice::Value {{ n: infer }} = item else {{"),
                format!("{add_let}mut infer:{keep_infer} = 1;"),
                format!("{keep_let}(x, y):{add_infer} = (infer, 3);"),
                format!("for ({keep_let}mut i:{add_infer} = 0; i < 1; i = i + 1) {{"),
                format!(
                    "for ({add_let}index:{add_infer}, {keep_let}value:{keep_infer} in [x, y]) {{"
                ),
                format!("{keep_let}shown: i64 = unwrap(Choice::Value {{ n: infer }});"),
            ] {
                assert!(
                    text.lines().any(|line| line == expected),
                    "{style:?} {expected}\n{text}"
                );
            }
            assert_eq!(crate::run_ir(&text).unwrap(), "0\n2\n4\n2\ninfer\n");
        }
    }
}

#[test]
fn adding_and_removing_infer_preserves_comments_around_the_type() {
    let source = "let x:// before initializer\r\n=1;let y:/* before */infer/* after */=x;\
                  for(i:/* index */,v:// element\r\nin [x,y]){print(i+v);}";
    for (infer, expected) in [
        (
            LetStyle::Show,
            "let x: infer // before initializer\n= 1;\n\
            let y: /* before */ infer /* after */ = x;\n\
            for (i: infer /* index */, v: infer // element\nin [x, y]) {\n    print(i + v);\n}\n",
        ),
        (
            LetStyle::Hide,
            "let x: // before initializer\n= 1;\n\
            let y: /* before */ /* after */ = x;\n\
            for (i: /* index */, v: // element\nin [x, y]) {\n    print(i + v);\n}\n",
        ),
    ] {
        let style = Style {
            infer,
            ..Style::default()
        };
        let output = format_with_style(source, style).unwrap();
        assert_eq!(output, expected);
        assert_eq!(format_with_style(&output, style).unwrap(), output);
        assert_eq!(crate::run_ir(&output).unwrap(), "1\n2\n");
    }
}
