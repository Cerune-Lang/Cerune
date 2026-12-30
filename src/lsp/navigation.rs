//! Type names from the last successful analysis of these open documents.
use super::document::Position;
use cerune_lang::{
    lexer,
    modules::Compilation,
    source::{SourceFile, SourceId, SourceKind, Span},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) struct Point {
    pub line: usize,
    pub character: usize,
}

struct Site {
    alias: usize,
    declaration: bool,
    start: Point,
    end: Point,
}

// Alias numbers identify entries in one Compilation, never names in another revision.
#[derive(Default)]
pub(super) struct Aliases(BTreeMap<String, Vec<Site>>);

impl Aliases {
    pub(super) fn new<'a>(
        unit: &Compilation,
        open_uri: impl Fn(&SourceFile) -> Option<&'a str>,
    ) -> Self {
        let mut sites = BTreeMap::<SourceId, Vec<_>>::new();
        for (id, alias) in unit.type_aliases().iter().enumerate() {
            let mut add = |span: Span, qualifiers, declaration| {
                sites.entry(span.source_id()).or_default().push((
                    span,
                    qualifiers,
                    id,
                    declaration,
                ));
            };
            add(alias.definition.name_span, 0, true);
            for (span, qualifiers) in alias.use_paths() {
                add(span, qualifiers, false);
            }
        }
        let mut files = BTreeMap::new();
        for (source, mut applications) in sites {
            let file = if source == SourceId::ANONYMOUS {
                unit.sources.files().next()
            } else {
                unit.sources.get(source)
            };
            let Some(file) = file.filter(|file| file.kind() == SourceKind::User) else {
                continue;
            };
            let Some(uri) = open_uri(file) else { continue };
            let text = file.text();
            // A generic use includes its arguments, and a constructor includes
            // the variant. Keep only the identifier chosen by the resolver.
            // For qualified paths, lex once so comments between :: and the
            // next name, including nested block comments, keep their offsets.
            let mut tokens = None;
            let mut position = Position::default();
            applications.sort_unstable_by_key(|(span, ..)| span.start());
            let mut names = Vec::new();
            let mut previous_end = 0;
            for (span, qualifiers, alias, declaration) in applications {
                let name = &unit.type_aliases()[alias].definition.name;
                let mut start = span.start();
                if qualifiers != 0 {
                    let tokens = tokens.get_or_insert_with(|| lexer::lex(text).unwrap_or_default());
                    let first = tokens.partition_point(|t| t.span.start() < start);
                    let Some(token) = tokens.get(first + 2 * qualifiers).filter(|token| {
                        matches!(&token.kind, lexer::TokenKind::Identifier(id) if id == name)
                    }) else {
                        continue;
                    };
                    start = token.span.start();
                }
                let end = start + name.len();
                // A source type may be reused by more than one generated node.
                if start >= previous_end
                    && end <= span.end()
                    && text.get(start..end) == Some(name.as_str())
                {
                    previous_end = end;
                    names.push(Site {
                        alias,
                        declaration,
                        start: position.at(text, start),
                        end: position.at(text, end),
                    });
                }
            }
            files.insert(uri.to_owned(), names);
        }
        Self(files)
    }

    pub(super) fn locations(
        &self,
        uri: &str,
        method: &str,
        params: &Value,
    ) -> Result<Value, (i32, &'static str)> {
        let coordinate = |field: &str| {
            params["position"][field]
                .as_u64()
                .filter(|&n| n <= i32::MAX as u64)
                .map(|n| n as usize)
                .ok_or((-32602, "Expected a UTF-16 document position"))
        };
        let cursor = Point {
            line: coordinate("line")?,
            character: coordinate("character")?,
        };
        let definition = method == "textDocument/definition";
        let include = definition
            || params["context"]["includeDeclaration"]
                .as_bool()
                .ok_or((-32602, "Missing includeDeclaration"))?;
        let Some(selected) = self.0.get(uri).and_then(|sites| {
            let index = sites.partition_point(|s| s.end <= cursor);
            sites.get(index).filter(|s| s.start <= cursor)
        }) else {
            return Ok(Value::Null);
        };
        let mut locations = Vec::new();
        let mut remaining = crate::editor_wire::MESSAGE;
        for (uri, sites) in &self.0 {
            let mut cost = None;
            for site in sites.iter().filter(|s| s.alias == selected.alias) {
                if (site.declaration && !include) || (!site.declaration && definition) {
                    continue;
                }
                // A long client URI can repeat thousands of times in the reply.
                let size = *cost.get_or_insert_with(|| json!(uri).to_string().len() + 160);
                remaining = remaining
                    .checked_sub(size)
                    .ok_or((-32803, "Too many type references for one response"))?;
                let location = json!({"uri":uri, "range":{"start":site.start,"end":site.end}});
                if definition {
                    return Ok(location);
                }
                locations.push(location);
            }
        }
        Ok(if definition {
            Value::Null
        } else {
            Value::Array(locations)
        })
    }
}
