//! Parse an if in value position. Each arm contains exactly one expression.
use super::*;

impl Parser {
    pub(super) fn parse_if_expression(&mut self) -> ParseResult<Expr> {
        let start = self.expect_simple(TokenKind::If)?.start();
        let condition = self.parse_block_condition()?;
        let (then_value, _) = self.parse_value_arm()?;
        if self.peek().kind != TokenKind::Else {
            return Err(self.error("an if expression needs an else value".into()));
        }
        self.advance();
        let (else_value, end) = if self.peek().kind == TokenKind::If {
            // An else-if chain can grow without adding a pair of delimiters.
            // Parse just the next if so a trailing operator applies to the whole choice.
            if self.expression_nesting + self.block_nesting >= MAX_SYNTAX_NESTING {
                return Err(self.error(format!("expression nesting exceeds {MAX_SYNTAX_NESTING}")));
            }
            self.expression_nesting += 1;
            let nested = self.parse_if_expression();
            self.expression_nesting -= 1;
            let nested = nested?;
            let end = nested.span.end();
            (nested, end)
        } else {
            self.parse_value_arm()?
        };
        Ok(Expr {
            kind: ExprKind::Conditional {
                syntax: crate::source::SelectionSyntax::If,
                condition: Box::new(condition),
                then_value: Box::new(then_value),
                else_value: Box::new(else_value),
            },
            span: self.span(start, end),
        })
    }

    fn parse_value_arm(&mut self) -> ParseResult<(Expr, usize)> {
        let opening = self.expect_simple(TokenKind::LeftBrace)?;
        self.syntax.inline_braces.push(opening);
        let value = self.parse_expression()?;
        let end = self.expect_simple(TokenKind::RightBrace)?.end();
        Ok((value, end))
    }
}
