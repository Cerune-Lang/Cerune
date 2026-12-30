//! All spans refer to one immutable revision. An editor URI is only an identifier.
use super::navigation::{Aliases, Point};
use cerune_lang::{
    ast::Item,
    diagnostic::Diagnostic,
    format::{self, Style},
    modules, semantic,
    source::{SourceId, SourceKind, SourceMap, Span},
};
use serde_json::{Value, json};

// LSP 3.17 SymbolKind. The original client set ends at Array (18).
const CLASS: u64 = 5;
const ENUM: u64 = 10;
const INTERFACE: u64 = 11;
const FUNCTION: u64 = 12;
pub(super) const STRUCT: u64 = 23;

pub(super) struct Document {
    pub version: i32,
    pub text: String,
    pub(super) aliases: Aliases,
    #[cfg(any(unix, windows))]
    pub path: Option<std::path::PathBuf>,
}

// The frontend uses UTF-8 byte offsets. Walk forward through the text so a
// long line with many declarations only has to be decoded once.
#[derive(Default)]
pub(super) struct Position {
    offset: usize,
    line: usize,
    character: usize,
}

impl Position {
    pub(super) fn at(&mut self, text: &str, offset: usize) -> Point {
        let prefix = &text[self.offset..offset];
        for (i, c) in prefix.char_indices() {
            match c {
                '\n' if text[..self.offset + i].ends_with('\r') => (),
                '\r' | '\n' => {
                    self.line += 1;
                    self.character = 0;
                }
                _ => self.character += c.len_utf16(),
            }
        }
        self.offset = offset;
        Point {
            line: self.line,
            character: self.character,
        }
    }

    fn range(&mut self, text: &str, span: Span) -> Value {
        let start = self.at(text, span.start());
        let end = self.at(text, span.end());
        json!({"start":start,"end":end})
    }
}

impl Document {
    pub fn diagnostics(&mut self, uri: &str) -> Vec<Value> {
        let (diag, sources) = match modules::from_source(&self.text) {
            Ok(unit) => {
                let diagnostic = semantic::check(&unit.program).err();
                if diagnostic.is_none() {
                    self.aliases = Aliases::new(&unit, |_| Some(uri));
                }
                (diagnostic, unit.sources)
            }
            Err(e) => (Some(e.diagnostic), e.sources),
        };
        diag.map(|d| self.diagnostic(d, &sources))
            .into_iter()
            .collect()
    }

    fn diagnostic(&self, d: Diagnostic, sources: &SourceMap) -> Value {
        let mut message = d.message().to_owned();
        let span = d
            .primary_span()
            .filter(|span| {
                if span.source_id() != SourceId::ANONYMOUS
                    && !sources
                        .get(span.source_id())
                        .is_some_and(|file| matches!(file.kind(), SourceKind::User))
                {
                    message = format!("In a bundled standard module: {message}");
                    return false;
                }
                self.text.get(span.start()..span.end()).is_some()
            })
            .unwrap_or(Span::empty(0));
        self.at(span, &message)
    }

    pub(super) fn at(&self, span: Span, message: &str) -> Value {
        let span = if self.text.get(span.start()..span.end()).is_some() {
            span
        } else {
            Span::empty(0)
        };
        json!({
            "range":Position::default().range(&self.text, span),
            "severity":1, "source":"cerune", "message":message
        })
    }

    pub fn format(&self, style: Style) -> Value {
        let Ok(output) = format::format_with_style(&self.text, style) else {
            return Value::Null;
        };
        if output == self.text {
            return json!([]);
        }
        let span = Span::new(0, self.text.len());
        json!([{"range":Position::default().range(&self.text, span),"newText":output}])
    }

    pub fn symbols(&self, uri: &str, supports_struct: bool) -> Value {
        let Ok(unit) =
            cerune_lang::lexer::lex(&self.text).and_then(cerune_lang::parser::parse_module)
        else {
            return Value::Null;
        };
        let record_kind = if supports_struct { STRUCT } else { CLASS };
        let mut names: Vec<_> = unit
            .program
            .items
            .iter()
            .filter_map(|item| {
                let (name, span, kind) = match item {
                    Item::FunctionDefinition(f) => (&f.name, f.name_span, FUNCTION),
                    Item::TypeDefinition(t) => {
                        let kind = if t.variants.is_some() {
                            ENUM
                        } else {
                            record_kind
                        };
                        (&t.name, t.name_span, kind)
                    }
                    // Use Interface for named aliases because LSP 3.17 has no alias kind.
                    Item::TypeAlias(a) => (&a.name, a.name_span, INTERFACE),
                    Item::ConstantDefinition(_) | Item::Statement(_) => return None,
                };
                // For a lifted closure, the recorded span contains only the fn keyword.
                (self.text.get(span.start()..span.end()) == Some(name.as_str()))
                    .then_some((name, span, kind))
            })
            .collect();
        names.sort_unstable_by_key(|(_, span, _)| span.start());
        let mut pos = Position::default();
        Value::Array(
            names
                .into_iter()
                .map(|(name, span, kind)| {
                    let range = pos.range(&self.text, span);
                    json!({"name":name,"kind":kind,"location":{"uri":uri,"range":range}})
                })
                .collect(),
        )
    }
}
