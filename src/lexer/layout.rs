//! Only an end-of-line colon after a control header or a function result
//! starts a suite. Plain whitespace, including inside an expression or a
//! type annotation, never terminates a statement.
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

struct Block {
    header: usize,
    body: usize,
    depth: usize,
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
    let mut headers: Vec<Option<Margin>> = vec![None];
    let mut stack = Vec::<Block>::new();
    let mut result: Vec<Token> = Vec::with_capacity(tokens.len());
    let mut margin = Margin::at(source, 0);
    let mut end = 0;
    for token in tokens {
        let gap = &source[end..token.span.start()];
        let newline = gap.rfind('\n');
        if let Some(break_at) = newline {
            margin = Margin::at(source, end + break_at + 1);
        }
        let depth = headers.len() - 1;
        let eof = token.kind == K::Eof;
        // A constructor can finish a condition, e.g. "if item == Key { n: 1 }:".
        // A brace followed by the next statement ends the previous header.
        let after_brace = result.last().is_some_and(|last| last.kind == K::RightBrace)
            && !matches!(token.kind, K::Colon | K::LeftBracket)
            && (!super::continues_expression(&token.kind) || token.kind == K::Else);
        if after_brace {
            headers[depth] = None;
        }
        if let Some(last) = result.last_mut()
            && last.kind == K::Colon
            && let Some(parent) = headers[depth].take()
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

        match token.kind {
            K::If | K::Else | K::While | K::For => headers[depth] = Some(margin),
            // Only a module-level arrow can start the result of a named function.
            // Keep the marker over commas in a result such as Result<T, E>.
            K::Arrow if depth == 0 => headers[depth] = Some(margin),
            K::LeftParen | K::LeftBracket | K::LeftBrace => headers.push(None),
            K::RightParen | K::RightBracket | K::RightBrace if depth > 0 => {
                headers.pop();
            }
            K::Semicolon | K::Equal | K::FatArrow => headers[depth] = None,
            _ => {}
        }
        end = token.span.end();
        result.push(token);
    }
    Ok(result)
}
