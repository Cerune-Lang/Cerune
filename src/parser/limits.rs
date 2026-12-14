//! Bound recursive syntax before descent and expression trees during construction.
use crate::{
    ast::{Expr, ExprKind},
    diagnostic::Diagnostic,
    lexer::{Token, TokenKind},
};

pub const MAX_SYNTAX_NESTING: usize = 16;
pub const MAX_EXPRESSION_DEPTH: usize = 32;

pub(super) fn delimiters(tokens: &[Token]) -> Result<(), Diagnostic> {
    let mut stack = Vec::new();
    // Both ? and let-else place the rest of the block inside a match arm.
    // Count those two implicit braces with the explicit delimiters.
    let mut implied = 0;
    for (i, token) in tokens.iter().enumerate() {
        let closing = match token.kind {
            TokenKind::LeftParen => Some(TokenKind::RightParen),
            TokenKind::LeftBracket => Some(TokenKind::RightBracket),
            TokenKind::LeftBrace => Some(TokenKind::RightBrace),
            _ => None,
        };
        if let Some(closing) = closing {
            if stack.len() + implied >= MAX_SYNTAX_NESTING {
                return Err(Diagnostic::new(
                    format!("syntax nesting exceeds {MAX_SYNTAX_NESTING} delimiters"),
                    token.span,
                ));
            }
            stack.push((closing, implied));
        } else if token.kind == TokenKind::Question
            || matches!(&token.kind,TokenKind::Identifier(name) if name=="let")
                && matches!(
                    tokens.get(i + 1).map(|t| &t.kind),
                    Some(TokenKind::Identifier(_))
                )
                && matches!(
                    tokens.get(i + 2).map(|t| &t.kind),
                    Some(TokenKind::ColonColon)
                )
        {
            implied += 2;
            if stack.len() + implied > MAX_SYNTAX_NESTING {
                return Err(Diagnostic::new(
                    format!(
                        "syntax nesting exceeds {MAX_SYNTAX_NESTING} delimiters after expanding {}",
                        if token.kind == TokenKind::Question {
                            "?"
                        } else {
                            "let-else"
                        }
                    ),
                    token.span,
                ));
            }
        } else if stack.last().is_some_and(|(k, _)| k == &token.kind) {
            implied = stack.pop().unwrap().1;
        }
    }
    Ok(())
}

pub(super) fn expression(root: &Expr, blocks: usize) -> Result<(), Diagnostic> {
    let mut pending = vec![(root, blocks + 1)];
    while let Some((expr, depth)) = pending.pop() {
        if depth > MAX_EXPRESSION_DEPTH {
            return Err(Diagnostic::new(
                format!(
                    "expression tree depth including blocks exceeds {MAX_EXPRESSION_DEPTH} nodes"
                ),
                root.span,
            ));
        }
        let mut push = |child| pending.push((child, depth + 1));
        match &expr.kind {
            ExprKind::Unary { value, .. } | ExprKind::Convert { value, .. } => push(value),
            ExprKind::BorrowSlice(slice) => {
                push(&slice.source);
                if let Some(bounds) = &slice.bounds {
                    for bound in bounds.iter() {
                        push(bound);
                    }
                }
            }
            ExprKind::FieldAccess { base, .. } => push(base),
            ExprKind::Binary { left, right, .. } | ExprKind::Logical { left, right, .. } => {
                push(left);
                push(right);
            }
            ExprKind::Index { base, index } => {
                push(base);
                push(index);
            }
            ExprKind::Let { value, body, .. } => {
                push(value);
                push(body);
            }
            ExprKind::Conditional {
                condition,
                then_value,
                else_value,
            } => {
                push(condition);
                push(then_value);
                push(else_value);
            }
            ExprKind::Array(values)
            | ExprKind::Call {
                arguments: values, ..
            } => {
                for value in values {
                    push(value);
                }
            }
            ExprKind::GenericCall(call) => {
                for value in &call.arguments {
                    push(value);
                }
            }
            ExprKind::Construct { base, fields, .. } => {
                if let Some(base) = base {
                    push(base);
                }
                for field in fields {
                    push(&field.value);
                }
            }
            ExprKind::Match { value, arms } => {
                push(value);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        push(guard);
                    }
                    if let Some(result) = &arm.result {
                        push(result);
                    }
                    // Parser expression arms have results, not statement bodies.
                    debug_assert!(arm.body.is_empty());
                }
            }
            ExprKind::FunctionRef { .. }
            | ExprKind::Boolean(_)
            | ExprKind::String(_)
            | ExprKind::Integer(_)
            | ExprKind::Float { .. }
            | ExprKind::Variable(_) => {}
        }
    }
    Ok(())
}
