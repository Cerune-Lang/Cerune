//! Syntax-only source formatting. No imports, name resolution or execution.
use crate::{
    diagnostic::Diagnostic,
    lexer::{self, Token, TokenKind as K},
    parser::{self, BindingSyntax},
    source::SourceFile,
};
use std::collections::BTreeSet;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum LetStyle {
    #[default]
    Preserve,
    Show,
    Hide,
}

/// Preserve or rewrite each spelling across an entire source file.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub let_prefix: LetStyle,
    pub infer: LetStyle,
    pub blocks: BlockStyle,
    pub conditions: ConditionStyle,
    pub function_bodies: FunctionBodyStyle,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum FunctionBodyStyle {
    #[default]
    Preserve,
    Block,
    Expression,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ConditionStyle {
    #[default]
    Preserve,
    Parenthesized,
    Bare,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum BlockStyle {
    #[default]
    Preserve,
    Braces,
    Indent,
}

pub fn format(source: &str, let_prefix: LetStyle) -> Result<String, Diagnostic> {
    format_with_style(
        source,
        Style {
            let_prefix,
            ..Style::default()
        },
    )
}
pub fn format_source(source: &SourceFile, let_prefix: LetStyle) -> Result<String, Diagnostic> {
    format_source_with_style(
        source,
        Style {
            let_prefix,
            ..Style::default()
        },
    )
}
pub fn format_with_style(source: &str, style: Style) -> Result<String, Diagnostic> {
    format_tokens(source, lexer::lex(source)?, style)
}
pub fn format_source_with_style(source: &SourceFile, style: Style) -> Result<String, Diagnostic> {
    format_tokens(source.text(), lexer::lex_source(source)?, style)
}

fn infer_keywords(bindings: &[BindingSyntax]) -> impl Iterator<Item = usize> {
    bindings
        .iter()
        .filter_map(|b| b.inference.as_ref()?.keyword.map(|s| s.start()))
}
fn prefixes(bindings: &[BindingSyntax]) -> BTreeSet<usize> {
    bindings
        .iter()
        .filter_map(|b| b.let_span.map(|s| s.start()))
        .collect()
}
fn condition_parentheses(syntax: &parser::SourceSyntax) -> impl Iterator<Item = usize> {
    syntax
        .conditions
        .iter()
        .flat_map(|c| &c.optional)
        .flat_map(|(open, close)| [open.start(), close.start()])
}
fn meaning(tokens: &[Token], syntax: &parser::SourceSyntax, omitted: &BTreeSet<usize>) -> Vec<K> {
    // Keep identifiers such as the name in "infer: infer = 1;" in the comparison.
    let mut optional = prefixes(&syntax.bindings);
    optional.extend(infer_keywords(&syntax.bindings));
    optional.extend(condition_parentheses(syntax));
    tokens
        .iter()
        .filter(|t| !optional.contains(&t.span.start()))
        .filter(|t| t.kind == K::Eof || !omitted.contains(&t.span.start()))
        .map(|t| t.kind.clone())
        .collect()
}
// Compare both spellings with a semicolon after each binding-else. Only
// the formatter sees this token. Several dedents can share a position, so
// pair them in closing order, after moving past trailing body comments.
fn normalized_tokens(tokens: Vec<Token>, syntax: &parser::SourceSyntax) -> Vec<Token> {
    let starts: BTreeSet<_> = syntax.type_angles.iter().map(|s| s.start()).collect();
    let mut closes = syntax.blocks.iter().filter(|b| b.indented);
    let mut result = Vec::with_capacity(tokens.len());
    for token in tokens {
        if token.span.start() == token.span.end()
            && matches!(token.kind, K::Dedent | K::RightBrace)
            && closes
                .next()
                .expect("parser pairs each dedent")
                .binding_else
        {
            let span = token.span;
            result.push(token);
            result.push(Token {
                kind: K::Semicolon,
                span,
            });
        } else if matches!(token.kind, K::ShiftRight | K::GreaterEqual)
            && starts.contains(&token.span.start())
        {
            let span = token.span;
            let half = span.start() + 1;
            result.push(Token {
                kind: K::Greater,
                span: crate::source::Span::in_source(span.source_id(), span.start(), half),
            });
            result.push(Token {
                kind: if token.kind == K::ShiftRight {
                    K::Greater
                } else {
                    K::Equal
                },
                span: crate::source::Span::in_source(span.source_id(), half, span.end()),
            });
        } else {
            result.push(token);
        }
    }
    result
}
// Change only the delimiters paired by the parser. In particular, braces
// around a record, an expression arm or an empty body are never edited.
fn choose_blocks(tokens: &mut [Token], blocks: &[parser::BlockSyntax], style: BlockStyle) {
    let indent = match style {
        BlockStyle::Preserve => return,
        BlockStyle::Braces => false,
        BlockStyle::Indent => true,
    };
    let positions: BTreeSet<_> = blocks
        .iter()
        .filter(|b| b.indented != indent)
        .flat_map(|b| [b.open.start(), b.close.start()])
        .collect();
    for token in tokens {
        if positions.contains(&token.span.start()) {
            token.kind = match (&token.kind, indent) {
                (K::LeftBrace, true) => K::Indent,
                (K::RightBrace, true) => K::Dedent,
                (K::Indent, false) => K::LeftBrace,
                (K::Dedent, false) => K::RightBrace,
                _ => continue,
            };
        }
    }
}

// A named function has no enclosing function, so edits are disjoint and
// ordered. Only the parser's single-return bodies can change spelling.
// Retain skipped tokens until the writer has consumed their comment gaps.
fn choose_function_bodies(
    tokens: Vec<Token>,
    bodies: &[parser::FunctionBodySyntax],
    style: Style,
    omitted: &mut BTreeSet<usize>,
) -> Vec<Token> {
    let expression = match style.function_bodies {
        FunctionBodyStyle::Preserve => return tokens,
        FunctionBodyStyle::Block => false,
        FunctionBodyStyle::Expression => true,
    };
    let indent = style.blocks == BlockStyle::Indent;
    let mut output = Vec::with_capacity(tokens.len());
    let mut input = tokens.into_iter();
    for body in bodies.iter().filter(|body| body.expression != expression) {
        let mut through = |end: crate::source::Span, output: &mut Vec<Token>| loop {
            let token = input.next().expect("parser recorded this function body");
            if token.span == end {
                break token;
            }
            output.push(token);
        };
        let mut open = through(body.open, &mut output);
        if expression {
            open.kind = K::FatArrow;
            output.push(open);
        } else {
            // Split => into two printing positions before the next comment.
            let at = open.span;
            let half = at.start() + 1;
            output.push(Token {
                kind: if indent { K::Indent } else { K::LeftBrace },
                span: crate::source::Span::in_source(at.source_id(), at.start(), half),
            });
            output.push(Token {
                kind: K::Return,
                span: crate::source::Span::in_source(at.source_id(), half, at.end()),
            });
        }
        let first = output.len();
        let semi = through(body.semicolon, &mut output);
        if expression {
            debug_assert_eq!(output[first].kind, K::Return);
            omitted.insert(output[first].span.start());
            output.push(semi);
            let close = input.next().expect("parser paired the return block");
            debug_assert!(matches!(close.kind, K::RightBrace | K::Dedent));
            omitted.insert(close.span.start());
            output.push(close);
        } else {
            // Keep the close inside the old semicolon's span. A binding
            // immediately after it can have its own let or infer edit.
            let at = semi.span;
            output.push(Token {
                kind: K::Semicolon,
                span: crate::source::Span::in_source(at.source_id(), at.start(), at.start()),
            });
            output.push(Token {
                kind: if indent { K::Dedent } else { K::RightBrace },
                span: at,
            });
        }
    }
    output.extend(input);
    output
}

// The parser closes a block immediately after its last statement. When
// printing a closing brace, keep trailing comments with that statement.
// A comment on its own line follows the indentation of the enclosing code.
fn keep_body_comments(
    source: &str,
    tokens: &mut [Token],
    blocks: &[parser::BlockSyntax],
) -> Result<(), Diagnostic> {
    let mut closes = blocks.iter().filter(|b| b.indented).peekable();
    if closes.peek().is_none() {
        return Ok(());
    }
    let mut position = 0;
    for token in tokens {
        if !matches!(token.kind, K::Dedent | K::RightBrace)
            || token.span.start() != token.span.end()
        {
            continue;
        }
        let block = closes.next().expect("parser pairs each dedent");
        position = position.max(block.close.start());
        let line = source[..block.open.start()].rsplit('\n').next().unwrap();
        let indent = line.bytes().take_while(|b| *b == b' ').count();
        loop {
            let rest = &source[position..];
            let comment = rest.trim_start();
            let gap = &rest[..rest.len() - comment.len()];
            if let Some((_, padding)) = gap.rsplit_once('\n')
                && padding.len() <= indent
            {
                break;
            }
            let start = position + gap.len();
            if comment.starts_with("//") {
                position = start + comment.find('\n').unwrap_or(comment.len());
            } else if comment.starts_with("/*") {
                position = lexer::block_comment_end(source.as_bytes(), start)?;
            } else {
                break;
            }
        }
        token.span = crate::source::Span::empty(position);
    }
    Ok(())
}

fn format_tokens(source: &str, mut tokens: Vec<Token>, style: Style) -> Result<String, Diagnostic> {
    let (_, syntax) = parser::parse_module_with_syntax(tokens.clone())?;
    choose_blocks(&mut tokens, &syntax.blocks, style.blocks);
    keep_body_comments(source, &mut tokens, &syntax.blocks)?;
    let tokens = normalized_tokens(tokens, &syntax);
    let mut omitted = BTreeSet::new();
    let tokens = choose_function_bodies(tokens, &syntax.function_bodies, style, &mut omitted);
    let mut written = prefixes(&syntax.bindings);
    let mut removed = omitted.clone();
    if style.let_prefix == LetStyle::Hide {
        removed.extend(written.iter().copied());
    }
    written.extend(syntax.function_type_borrows.iter().map(|s| s.start()));
    if style.infer == LetStyle::Hide {
        removed.extend(infer_keywords(&syntax.bindings));
    }
    if style.conditions == ConditionStyle::Bare {
        removed.extend(condition_parentheses(&syntax));
    }
    let (wrap_start, wrap_end): (BTreeSet<_>, BTreeSet<_>) = syntax
        .conditions
        .iter()
        .filter(|c| style.conditions == ConditionStyle::Parenthesized && !c.parenthesized())
        .map(|c| (c.span.start(), c.span.end()))
        .unzip();
    let add_let: BTreeSet<_> = syntax
        .bindings
        .iter()
        .filter(|b| style.let_prefix == LetStyle::Show && b.let_span.is_none())
        .map(|b| b.start.start())
        .collect();
    let add_infer: BTreeSet<_> = syntax
        .bindings
        .iter()
        .filter_map(|b| b.inference.as_ref())
        .filter(|i| style.infer == LetStyle::Show && i.keyword.is_none())
        .map(|i| i.colon.start())
        .collect();
    let inline: BTreeSet<_> = syntax.inline_braces.iter().map(|s| s.start()).collect();
    let arrays: BTreeSet<_> = syntax.array_literals.iter().map(|s| s.start()).collect();
    let angles: BTreeSet<_> = syntax.type_angles.iter().map(|s| s.start()).collect();
    let mut writer = Writer::default();
    let mut end = 0;
    for (index, token) in tokens.iter().enumerate() {
        writer.gap(&source[end..token.span.start()])?;
        end = token.span.end();
        if token.kind == K::Eof {
            break;
        }
        // A binding-else ends at the dedent. Consume the gap before the
        // semicolon too, since it can contain a comment after the brace.
        if removed.contains(&token.span.start())
            || (token.kind == K::Semicolon && writer.previous == Some(K::Dedent))
        {
            continue;
        }
        if wrap_start.contains(&token.span.start()) {
            writer.token(&K::LeftParen, "(", Some(&token.kind), false, false);
        }
        if add_let.contains(&token.span.start()) {
            writer.keyword("let", Some(&token.kind));
            writer.after_prefix = true;
        }
        let next = tokens[index + 1..]
            .iter()
            .find(|t| !removed.contains(&t.span.start()))
            .map(|t| &t.kind);
        let close = wrap_end.contains(&end);
        // A newline before the first element requests one element per line.
        // Other bracket pairs (types, captures, indices) keep their inline layout.
        let inline = if token.kind == K::LeftBracket {
            !arrays.contains(&token.span.start())
                || !source[end..tokens[index + 1].span.start()].contains('\n')
        } else {
            inline.contains(&token.span.start())
        };
        writer.token(
            &token.kind,
            match token.kind {
                K::Indent => ":",
                K::Dedent => "",
                K::LeftBrace => "{",
                K::RightBrace => "}",
                K::Semicolon => ";",
                K::FatArrow => "=>",
                K::Return => "return",
                _ => &source[token.span.start()..end],
            },
            if close { Some(&K::RightParen) } else { next },
            inline,
            angles.contains(&token.span.start()),
        );
        if close {
            writer.token(&K::RightParen, ")", next, false, false);
        }
        writer.after_prefix = written.contains(&token.span.start());
        if add_infer.contains(&token.span.start()) {
            // Insert before the next gap so a line comment stays after the annotation.
            writer.keyword("infer", next);
        }
    }
    let output = writer.finish();
    let internal_error = |e: Diagnostic| {
        let action = if wrap_start.is_empty() {
            "formatter produced invalid syntax"
        } else {
            "cannot add condition parentheses"
        };
        Diagnostic::without_span(format!("{action}: {}", e.message()))
    };
    let after = lexer::lex(&output).map_err(internal_error)?;
    let (_, after_syntax) =
        parser::parse_module_with_syntax(after.clone()).map_err(internal_error)?;
    let after = normalized_tokens(after, &after_syntax);
    if meaning(&tokens, &syntax, &omitted) != meaning(&after, &after_syntax, &BTreeSet::new()) {
        return Err(Diagnostic::without_span(
            "formatter changed the source token meaning",
        ));
    }
    Ok(output)
}

#[derive(Default)]
struct Writer {
    output: String,
    depth: usize,
    // Inline delimiters keep the surrounding indentation level.
    delimiters: Vec<(K, bool)>,
    previous: Option<K>,
    pending_break: bool,
    tight_after: bool,
    previous_angle: bool,
    after_block_comment: bool,
    after_prefix: bool,
}
impl Writer {
    fn at_start(&self) -> bool {
        self.output.is_empty() || self.output.ends_with('\n')
    }
    fn newline(&mut self) {
        if !self.at_start() {
            self.output.push('\n');
        }
        self.pending_break = false;
        self.after_block_comment = false;
    }
    fn put(&mut self, text: &str, space: bool) {
        if self.at_start() {
            self.output.push_str(&"    ".repeat(self.depth));
        } else if space && !self.output.ends_with(' ') {
            self.output.push(' ');
        }
        self.output.push_str(text);
    }
    fn gap(&mut self, gap: &str) -> Result<(), Diagnostic> {
        let mut rest = gap;
        // The lexer has already checked that the gap contains only whitespace
        // and comments. Consume one whole comment before looking for another.
        while let Some(at) = rest.find('/') {
            let before = &rest[..at];
            if before.contains('\n') {
                self.newline();
            }
            self.blank_line(before);
            let tail = &rest[at..];
            if tail.starts_with("/*") {
                let end = lexer::block_comment_end(tail.as_bytes(), 0)?;
                self.put(&tail[..end], true);
                self.after_block_comment = true;
                rest = &tail[end..];
            } else {
                let end = tail.find('\n').unwrap_or(tail.len());
                let comment = tail[..end].strip_suffix('\r').unwrap_or(&tail[..end]);
                self.put(comment, true);
                self.newline();
                rest = &tail[end..];
            }
        }
        if self.after_block_comment && rest.contains('\n') {
            self.newline();
        }
        self.blank_line(rest);
        Ok(())
    }
    fn blank_line(&mut self, whitespace: &str) {
        if whitespace.bytes().filter(|b| *b == b'\n').count() >= 2 && !self.output.is_empty() {
            self.newline();
            if !self.output.ends_with("\n\n") {
                self.output.push('\n');
            }
        }
    }
    fn keyword(&mut self, word: &str, next: Option<&K>) {
        self.token(&K::Identifier(word.into()), word, next, false, false);
    }
    fn token(&mut self, kind: &K, text: &str, next: Option<&K>, inline: bool, angle: bool) {
        if *kind == K::Dedent {
            self.depth -= 1;
            self.delimiters.pop();
            // A comment after an explicit '}' belongs outside the block.
            self.newline();
            self.previous = Some(K::Dedent);
            return;
        }
        if self.pending_break {
            self.newline();
        }
        if matches!(kind, K::RightBrace | K::RightBracket)
            && self.delimiters.last().is_some_and(|(_, inline)| !inline)
        {
            self.depth -= 1;
            if self.previous != Some(K::LeftBrace) {
                self.newline();
            }
        }
        let space = self.previous.as_ref().is_some_and(|prev| {
            needs_space(prev, kind, self.tight_after, self.previous_angle, angle)
        });
        let after_comment = self.after_block_comment
            && !matches!(
                kind,
                K::Comma
                    | K::Semicolon
                    | K::RightParen
                    | K::RightBracket
                    | K::Colon
                    | K::Indent
                    | K::Dot
            );
        // Prefixes need space before a tuple pattern or a borrowed slice type.
        self.put(text, space || after_comment || self.after_prefix);
        self.after_block_comment = false;
        self.tight_after = (angle && *kind == K::Less)
            || matches!(kind, K::Bang | K::Tilde)
            || (*kind == K::Minus && self.previous.as_ref().is_none_or(|p| !ends_expression(p)));
        match kind {
            K::LeftBrace | K::Indent | K::LeftBracket => {
                let open = if *kind == K::Indent {
                    K::LeftBrace
                } else {
                    kind.clone()
                };
                self.delimiters.push((open, inline));
                if !inline {
                    self.depth += 1;
                    self.pending_break = next != Some(&K::RightBrace);
                }
            }
            K::Less if angle => self.delimiters.push((K::Less, true)),
            K::Greater if angle => {
                self.delimiters.pop();
            }
            K::LeftParen => self.delimiters.push((K::LeftParen, true)),
            K::RightBrace => {
                let inline = self.delimiters.pop().unwrap().1;
                self.pending_break =
                    !inline && next.is_some_and(|n| !lexer::continues_expression(n));
            }
            K::RightParen | K::RightBracket => {
                self.delimiters.pop();
            }
            K::Semicolon => {
                self.pending_break = self
                    .delimiters
                    .last()
                    .is_none_or(|(k, _)| *k == K::LeftBrace);
            }
            K::Comma => {
                self.pending_break = matches!(
                    self.delimiters.last(),
                    Some((K::LeftBrace | K::LeftBracket, false))
                );
            }
            _ => {}
        }
        self.previous = Some(kind.clone());
        self.previous_angle = angle;
    }
    fn finish(mut self) -> String {
        while self.output.ends_with("\n\n") {
            self.output.pop();
        }
        self.newline();
        self.output
    }
}
fn ends_expression(kind: &K) -> bool {
    matches!(
        kind,
        K::Identifier(_)
            | K::Integer(_)
            | K::Float(_)
            | K::String(_)
            | K::True
            | K::False
            | K::RightParen
            | K::RightBracket
            | K::RightBrace
    )
}
fn needs_space(
    previous: &K,
    current: &K,
    tight_after: bool,
    previous_angle: bool,
    angle: bool,
) -> bool {
    if angle {
        return false;
    }
    if matches!(
        current,
        K::Comma
            | K::Question
            | K::Semicolon
            | K::Colon
            | K::Indent
            | K::ColonColon
            | K::Dot
            | K::RightParen
            | K::RightBracket
    ) {
        return false;
    }
    if *current == K::RightBrace && *previous == K::LeftBrace {
        return false;
    }
    if matches!(
        previous,
        K::LeftParen | K::LeftBracket | K::ColonColon | K::Dot
    ) || tight_after
    {
        return false;
    }
    if *current == K::LeftParen && previous_angle {
        return false;
    }
    if *current == K::LeftParen
        && matches!(
            previous,
            K::Identifier(_) | K::Fn | K::Print | K::Flush | K::RightParen | K::RightBracket
        )
    {
        return false;
    }
    if *current == K::LeftBracket && ends_expression(previous) {
        return false;
    }
    true
}

#[cfg(test)]
#[path = "format/tests.rs"]
mod tests;
