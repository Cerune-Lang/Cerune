//! A comma distinguishes a one-element tuple from a parenthesized expression.
use super::*;
use crate::ast::{AppliedType, TUPLE, TuplePattern, TuplePatternItem};

impl Parser {
    // `let(a, b);` still calls a function. Only the token after the matching
    // parenthesis can distinguish that name from a declaration prefix.
    pub(super) fn let_before_tuple(&self) -> bool {
        let mut depth = 0;
        for pair in self.tokens[self.current + 1..].windows(2) {
            match pair[0].kind {
                TokenKind::LeftParen => depth += 1,
                TokenKind::RightParen => {
                    depth -= 1;
                    if depth == 0 {
                        return matches!(pair[1].kind, TokenKind::Colon | TokenKind::Equal);
                    }
                }
                _ => {}
            }
        }
        false
    }

    // The caller consumes the first element. All three forms allow a trailing comma.
    fn tuple_tail<T>(
        &mut self,
        first: T,
        parse: fn(&mut Self, usize) -> ParseResult<T>,
    ) -> ParseResult<(Vec<T>, usize)> {
        if self.peek().kind != TokenKind::Comma {
            return Err(
                self.error("expected a comma in a tuple, use (item,) for one element".into())
            );
        }
        let mut items = vec![first];
        while self.peek().kind == TokenKind::Comma {
            self.advance();
            if self.peek().kind == TokenKind::RightParen {
                break;
            }
            items.push(parse(self, items.len())?);
        }
        Ok((items, self.expect_simple(TokenKind::RightParen)?.end()))
    }

    pub(super) fn parse_tuple_type(&mut self) -> ParseResult<TypeRef> {
        let start = self.expect_simple(TokenKind::LeftParen)?.start();
        let first = self.parse_type_ref()?;
        let (arguments, end) = self.tuple_tail(first, |p, _| p.parse_type_ref())?;
        if let Some(arg) = arguments.iter().find(|ty| ty.is_named("infer")) {
            return Err(Diagnostic::new(
                "tuple elements require explicit types",
                arg.span,
            ));
        }
        let span = self.span(start, end);
        Ok(TypeRef {
            kind: TypeRefKind::Applied(Box::new(AppliedType {
                name: TUPLE.into(),
                arguments,
                tuple_span: Some(span),
            })),
            span,
        })
    }

    pub(super) fn parse_tuple_value(&mut self, start: usize, first: Expr) -> ParseResult<Expr> {
        fn field(i: usize, value: Expr) -> FieldValue {
            FieldValue {
                generated: false,
                name: format!("_{i}"),
                name_span: value.span,
                span: value.span,
                value,
            }
        }
        let (fields, end) =
            self.tuple_tail(field(0, first), |p, i| Ok(field(i, p.parse_expression()?)))?;
        let span = self.span(start, end);
        Ok(Expr {
            kind: ExprKind::Construct {
                type_name: TUPLE.into(),
                type_name_span: span,
                type_arguments: Vec::new(),
                base: None,
                fields,
            },
            span,
        })
    }

    pub(super) fn tuple_pattern_item(&mut self) -> ParseResult<TuplePatternItem> {
        if self.peek().kind == TokenKind::LeftParen {
            return self.tuple_pattern().map(TuplePatternItem::Tuple);
        }
        let (name, span) = self.expect_identifier()?;
        Ok(TuplePatternItem::Name(name, span))
    }

    fn tuple_pattern(&mut self) -> ParseResult<TuplePattern> {
        let start = self.expect_simple(TokenKind::LeftParen)?.start();
        let first = self.tuple_pattern_item()?;
        let (items, end) = self.tuple_tail(first, |p, _| p.tuple_pattern_item())?;
        Ok(TuplePattern {
            span: self.span(start, end),
            items,
        })
    }

    pub(super) fn parse_tuple_binding(&mut self, start: usize, mutable: bool) -> ParseResult<Stmt> {
        let pattern = Box::new(self.tuple_pattern()?);
        if self.peek().kind == TokenKind::Equal {
            return Err(self.error(
                "tuple assignment is unsupported, use `(a, b): = value;` to declare bindings"
                    .into(),
            ));
        }
        let type_spec = self.parse_type_spec(&[TokenKind::Equal])?;
        self.expect_simple(TokenKind::Equal)?;
        let value = self.parse_expression()?;
        let operator = self.propagation_operator(&type_spec)?;
        let end = self.expect_simple(TokenKind::Semicolon)?.end();
        Ok(Stmt {
            kind: StmtKind::TupleBinding {
                mutable,
                pattern,
                operator,
                type_spec,
                value,
            },
            span: self.span(start, end),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    #[test]
    fn tuple_spans_keep_each_element_and_nested_binding() {
        let s = "let mut (a, (_, b)): (i64, (bool, u8)) = (f(), (true, 1u8));";
        let p = parse(lex(s).unwrap()).unwrap();
        let source = |span: Span| &s[span.start()..span.end()];
        let StmtKind::TupleBinding {
            mutable: true,
            pattern,
            operator: None,
            type_spec: TypeSpec::Explicit(ty),
            value,
        } = &p.statement(0).kind
        else {
            panic!()
        };
        assert_eq!(source(pattern.span), "(a, (_, b))");
        let [
            TuplePatternItem::Name(a, at),
            TuplePatternItem::Tuple(inner),
        ] = pattern.items.as_slice()
        else {
            panic!()
        };
        assert_eq!((a.as_str(), source(*at)), ("a", "a"));
        assert_eq!(source(inner.span), "(_, b)");
        assert!(
            matches!(&inner.items[0], TuplePatternItem::Name(n, at) if n == "_" && source(*at) == "_")
        );
        let TypeRefKind::Applied(tuple) = &ty.kind else {
            panic!()
        };
        assert_eq!(tuple.name, TUPLE);
        assert_eq!(source(tuple.arguments[1].span), "(bool, u8)");
        let ExprKind::Construct {
            type_name,
            type_name_span,
            fields,
            ..
        } = &value.kind
        else {
            panic!()
        };
        assert_eq!(type_name, TUPLE);
        assert_eq!(*type_name_span, value.span);
        assert_eq!(source(value.span), "(f(), (true, 1u8))");
        for (i, (field, expected)) in fields.iter().zip(["f()", "(true, 1u8)"]).enumerate() {
            assert_eq!(field.name, format!("_{i}"));
            assert_eq!(field.span, field.value.span);
            assert_eq!(field.name_span, field.span);
            assert!(!field.generated);
            assert_eq!(source(field.span), expected);
        }
        assert_eq!(fields.len(), 2);
    }

    #[test]
    fn tuple_comma_distinguishes_a_single_element_from_grouping() {
        let s = "a: = (1); (b,): (i64,) = (a,); print(id::<(i64,)>((b,)));";
        let p = parse(lex(s).unwrap()).unwrap();
        assert!(matches!(
            p.statement(0).kind,
            StmtKind::Binding {
                value: Expr {
                    kind: ExprKind::Integer(_),
                    ..
                },
                ..
            }
        ));
        let StmtKind::TupleBinding { value, pattern, .. } = &p.statement(1).kind else {
            panic!()
        };
        assert_eq!(pattern.items.len(), 1);
        assert!(matches!(&value.kind, ExprKind::Construct { fields, .. } if fields.len() == 1));
    }

    #[test]
    fn tuple_names_share_the_block_before_binding_else_expansion() {
        let src =
            "fn f()->void { (a, (_, b)): = pair(); E::Ok { x: b } = get() else { return; }; }";
        let e = parse(lex(src).unwrap()).unwrap_err();
        assert!(e.message().contains("duplicate binding `b`"));
        parse(lex(&src.replace("x: b", "x: _")).unwrap()).unwrap();
    }

    #[test]
    fn tuple_patterns_require_declarations_and_respect_nesting_limits() {
        for s in [
            "(): = x;",
            "x: () = y;",
            "print(());",
            "(a): = x;",
            "a: (i64) = x;",
            "(a,, b): = x;",
            "(a, b): = (1,, 2);",
            "x: (infer, i64) = y;",
        ] {
            assert!(parse(lex(s).unwrap()).is_err(), "{s}");
        }
        for s in ["(x,y) = f();", "let (x,y) = f();"] {
            let e = parse(lex(s).unwrap()).unwrap_err();
            assert!(e.message().contains("tuple assignment"), "{s}");
            assert_eq!(e.primary_span().unwrap().start(), s.find('=').unwrap());
        }
        let n = MAX_SYNTAX_NESTING + 1;
        let s = format!("{}x{}: = y;", "(".repeat(n), ",)".repeat(n));
        assert!(
            parse(lex(&s).unwrap())
                .unwrap_err()
                .message()
                .contains("nesting")
        );
    }
}
