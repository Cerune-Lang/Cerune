use super::{Diagnostic, Expr, ParseResult, Parser, TokenKind as K, Type, limits};

pub(super) fn literal(kind: &K) -> bool {
    matches!(
        kind,
        K::Integer(_) | K::Float(_) | K::String(_) | K::True | K::False
    )
}

impl Parser {
    // A declaration, an indexed assignment, and a call can start with
    // the same target. Look only for a top-level ".name(" or ".name::"
    // before the first assignment. Calls inside an index are irrelevant.
    pub(super) fn receiver_statement(&self) -> bool {
        let mut depth = 0usize;
        for triple in self.tokens[self.current..].windows(3) {
            match triple[0].kind {
                K::LeftParen | K::LeftBracket | K::LeftBrace => depth += 1,
                K::RightParen | K::RightBracket | K::RightBrace if depth > 0 => depth -= 1,
                _ if depth > 0 => {}
                K::Dot
                    if matches!(triple[1].kind, K::Identifier(_))
                        && matches!(triple[2].kind, K::LeftParen | K::ColonColon) =>
                {
                    return true;
                }
                K::Equal | K::Colon | K::Semicolon | K::RightBrace | K::Dedent | K::Indent => break,
                _ => {}
            }
        }
        false
    }

    pub(super) fn parse_member(&mut self, base: Expr) -> ParseResult<Expr> {
        if !matches!(self.peek_n(2).kind, K::LeftParen | K::ColonColon) {
            return self.parse_field_access(base);
        }
        self.expect_simple(K::Dot)?;
        let (name, span) = self.expect_identifier()?;
        let (name, span) = self.finish_path(name, span)?;
        if Type::from_name(&name).is_some() {
            return Err(Diagnostic::new(
                format!("write a conversion as {name}(value)"),
                span,
            ));
        }
        let call = if self.peek().kind == K::ColonColon {
            self.parse_generic_call(name, span, Some(base))?
        } else {
            self.parse_call(name, span, Some(base), Vec::new())?
        };
        // A call chain can grow arbitrarily deep without nested parentheses.
        limits::expression(&call, self.block_nesting)?;
        Ok(call)
    }
}
