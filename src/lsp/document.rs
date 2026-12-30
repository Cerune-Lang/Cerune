//! All spans refer to one immutable revision. An editor URI is only an identifier.
use cerune_lang::{
    diagnostic::Diagnostic,
    format::{self, Style},
    modules, semantic,
    source::{SourceId, SourceKind, SourceMap, Span},
};
use serde_json::{Value, json};

pub(super) struct Document {
    pub version: i32,
    pub text: String,
    #[cfg(any(unix, windows))]
    pub path: Option<std::path::PathBuf>,
}

// The frontend uses UTF-8 byte offsets. Walk forward through the text so a
// long line with many declarations only has to be decoded once.
#[derive(Default)]
struct Position {
    offset: usize,
    line: usize,
    character: usize,
}

impl Position {
    fn at(&mut self, text: &str, offset: usize) -> Value {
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
        json!({"line": self.line, "character": self.character})
    }

    fn range(&mut self, text: &str, span: Span) -> Value {
        let start = self.at(text, span.start());
        let end = self.at(text, span.end());
        json!({"start":start,"end":end})
    }
}

impl Document {
    pub fn diagnostics(&self) -> Vec<Value> {
        let (diag, sources) = match modules::from_source(&self.text) {
            Ok(unit) => (semantic::check(&unit.program).err(), unit.sources),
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

    pub fn symbols(&self, uri: &str) -> Value {
        let Ok(unit) =
            cerune_lang::lexer::lex(&self.text).and_then(cerune_lang::parser::parse_module)
        else {
            return Value::Null;
        };
        let mut names: Vec<_> = unit
            .program
            .items
            .iter()
            .filter_map(|item| {
                let cerune_lang::ast::Item::FunctionDefinition(f) = item else {
                    return None;
                };
                (self.text.get(f.name_span.start()..f.name_span.end()) == Some(f.name.as_str()))
                    .then_some(f)
            })
            .collect();
        names.sort_unstable_by_key(|f| f.name_span.start());
        let mut pos = Position::default();
        Value::Array(
            names
                .into_iter()
                .map(|f| {
                    let range = pos.range(&self.text, f.name_span);
                    json!({"name":f.name,"kind":12,"location":{"uri":uri,"range":range}})
                })
                .collect(),
        )
    }
}
