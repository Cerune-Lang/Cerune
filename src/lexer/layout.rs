//! A line-ending colon starts the body of a control statement, a named
//! function or a binding-else fallback. Expressions and type annotations
//! can continue across lines.
use super::{Diagnostic, Span, Token, TokenKind as K};

#[derive(Clone, Copy)]
struct Margin {
    width: usize,
    invalid: Option<Span>,
}

impl Margin {
    fn at(source: &str, start: usize) -> Self {
        let bytes = &source.as_bytes()[start..];
        let width = bytes.iter().take_while(|&&b| b == b' ').count();
        let invalid = bytes
            .get(width)
            .filter(|b| b.is_ascii_whitespace() && **b != b'\n' && **b != b'\r')
            .map(|_| Span::new(start + width, start + width + 1));
        Self { width, invalid }
    }

    fn spaces(self) -> Result<usize, Diagnostic> {
        if let Some(at) = self.invalid {
            return Err(Diagnostic::new("use spaces for block indentation", at));
        }
        Ok(self.width)
    }
}

#[derive(Default)]
struct Delimiter {
    header: Option<Margin>,
    // A pattern, its value and the final `else:` can occupy different lines.
    statement: Option<Margin>,
    // The semicolon of a binding, assignment or return still lies ahead.
    // An empty constructor, as in "if c { Mode::On {} }", can otherwise
    // look like the end of an empty statement block.
    in_value: bool,
    // Only the value after a variant pattern and `=` can end with `else:`.
    binding_else: bool,
}

struct Block {
    header: usize,
    body: usize,
    depth: usize,
}

// A line starting with 'else' or '[' may continue an expression. Look
// through nested closing braces and trailing commas of match arms for
// the end of a statement, e.g. 'print(1);' in an inner braced if.
fn closes_statement_block(tokens: &[Token]) -> bool {
    tokens
        .iter()
        .rev()
        .find(|t| !matches!(t.kind, K::RightBrace | K::Comma))
        .is_some_and(|t| matches!(t.kind, K::LeftBrace | K::Semicolon | K::Dedent))
}

/// Keep the colon's source range. Each implicit close has an empty range
/// just after the last token inside that block, before trailing comments.
pub(super) fn blocks(source: &str, tokens: Vec<Token>) -> Result<Vec<Token>, Diagnostic> {
    if !tokens.windows(2).any(|pair| {
        pair[0].kind == K::Colon
            && (pair[1].kind == K::Eof
                || source[pair[0].span.end()..pair[1].span.start()].contains('\n'))
    }) {
        return Ok(tokens);
    }

    // A parenthesized condition, a for header, or an index can contain
    // its own colons. Remember the pending header at each explicit depth.
    let mut groups = vec![Delimiter::default()];
    let mut stack = Vec::<Block>::new();
    let mut result: Vec<Token> = Vec::with_capacity(tokens.len());
    let mut margin = Margin::at(source, 0);
    let mut function_margin = margin;
    let mut end = 0;
    for token in tokens {
        let gap = &source[end..token.span.start()];
        let newline = gap.rfind('\n');
        if let Some(break_at) = newline {
            margin = Margin::at(source, end + break_at + 1);
        }
        let depth = groups.len() - 1;
        let group = &mut groups[depth];
        let eof = token.kind == K::Eof;
        // A constructor can finish a condition, e.g. "if item == Key { n: 1 }:".
        // A brace followed by the next statement ends the previous header.
        let after_brace = !group.in_value
            && result.last().is_some_and(|last| last.kind == K::RightBrace)
            && match token.kind {
                K::Colon | K::Equal => false,
                K::Else | K::LeftBracket => closes_statement_block(&result),
                _ => !super::continues_expression(&token.kind),
            };
        if after_brace {
            *group = Delimiter::default();
        }
        if let Some(last) = result.last_mut()
            && last.kind == K::Colon
            && let Some(parent) = group.header.take()
            && (newline.is_some() || eof)
        {
            let header = parent.spaces()?;
            if eof || token.kind == K::RightBrace || margin.spaces()? <= header {
                return Err(Diagnostic::new(
                    "expected an indented statement after ':'",
                    last.span,
                ));
            }
            last.kind = K::Indent;
            *group = Delimiter::default();
            stack.push(Block {
                header,
                body: margin.width,
                depth,
            });
        }

        // A line break matters between statements. An unfinished expression
        // can continue over any number of lines, as in a brace block.
        let after_statement =
            after_brace || result.last().is_some_and(|last| last.kind == K::Semicolon);
        let closing = token.kind == K::RightBrace;
        if eof || closing || (after_statement && newline.is_some()) {
            let mut closed = None;
            while let Some(b) = stack.last().filter(|b| b.depth == depth) {
                if !eof && !closing {
                    let width = margin.spaces()?;
                    if width == b.body {
                        break;
                    }
                    if width > b.header {
                        return Err(Diagnostic::new(
                            format!(
                                "expected {} spaces for a statement in this block, or a return to {} spaces",
                                b.body, b.header
                            ),
                            token.span,
                        ));
                    }
                }
                closed = Some(b.header);
                result.push(Token {
                    kind: K::Dedent,
                    span: Span::empty(end),
                });
                stack.pop();
            }
            if token.kind == K::Else && closed.is_some_and(|header| header != margin.width) {
                return Err(Diagnostic::new("align 'else' with its 'if'", token.span));
            }
        }

        let start = *group.statement.get_or_insert(margin);
        match token.kind {
            K::If | K::Else | K::While | K::For if !group.in_value => group.header = Some(margin),
            // An if expression on the right can have its own `else { ... }`.
            // Only `else:` ends the value and starts a new statement context.
            K::Colon if group.binding_else && result.last().is_some_and(|t| t.kind == K::Else) => {
                *group = Delimiter {
                    header: Some(start),
                    ..Delimiter::default()
                };
            }
            // A result may wrap onto another line and contain another arrow.
            // Wait for the first arrow so a constraint like T: Number stays a type.
            K::Fn if depth == 0 => function_margin = margin,
            K::Arrow if depth == 0 && !group.in_value && group.header.is_none() => {
                group.header = Some(function_margin)
            }
            K::LeftParen | K::LeftBracket | K::LeftBrace => groups.push(Delimiter::default()),
            K::RightParen | K::RightBracket | K::RightBrace if depth > 0 => {
                groups.pop();
            }
            K::Equal | K::Return | K::FatArrow => {
                group.header = None;
                group.in_value = true;
                group.binding_else = token.kind == K::Equal
                    && result.last().is_some_and(|t| t.kind == K::RightBrace);
            }
            K::Semicolon => *group = Delimiter::default(),
            _ => {}
        }
        end = token.span.end();
        result.push(token);
    }
    Ok(result)
}
