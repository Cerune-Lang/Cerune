//! Check the source markers for borrowed records. Both readers keep function
//! ranges, but only IR has a separate range for each parameter.
use super::*;
use crate::lexer::{Token, TokenKind as K};
use crate::source::SourceId;

#[derive(Default)]
pub(super) struct Declarations {
    files: HashMap<SourceId, Vec<Token>>,
    checked: HashSet<usize>,
}

pub(super) struct Parameter<'a> {
    pub name: &'a str,
    pub record: Option<usize>,
    pub borrowed: bool,
    pub marker: Option<Span>,
}

impl Declarations {
    // Each file needed for a declaration or a function reference is tokenized once.
    // Comments and whitespace can occur between any two tokens.
    pub(super) fn tokens(
        &mut self,
        sources: &SourceMap,
        span: Span,
    ) -> Result<&[Token], &'static str> {
        let tokens = match self.files.entry(span.source_id()) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let source = sources
                    .get(span.source_id())
                    .ok_or("missing declaration file")?;
                e.insert(
                    crate::lexer::lex_source(source).map_err(|_| "invalid declaration source")?,
                )
            }
        };
        let start = tokens.partition_point(|t| t.span.start() < span.start());
        let end = tokens.partition_point(|t| t.span.start() < span.end());
        tokens
            .get(start..end)
            .filter(|ts| ts.first().is_some_and(|t| t.span.start() == span.start()))
            .ok_or("missing declaration tokens")
    }

    fn record(
        &mut self,
        sources: &SourceMap,
        def: &crate::ir::TypeDefinition,
    ) -> Result<(), &'static str> {
        if !self.checked.insert(def.id.0) {
            return Ok(());
        }
        let tokens = self.tokens(sources, def.span)?;
        let [
            Token { kind: K::Type, .. },
            Token {
                kind: K::Identifier(name),
                ..
            },
            ..,
        ] = tokens
        else {
            return Err("a record borrow needs a source type declaration");
        };
        let saved = def
            .name
            .strip_prefix("$type_")
            .and_then(|n| n.split_once('_'))
            .map_or(def.name.as_str(), |(_, n)| n);
        if def.variants.is_some()
            || def.fields.is_empty()
            || (saved != name
                && saved != crate::modules::qualified_name(def.span.source_id(), name))
            || tokens
                .iter()
                .find(|t| matches!(t.kind, K::Equal | K::LeftBrace))
                .is_none_or(|t| t.kind != K::LeftBrace)
        {
            return Err("invalid borrowed record declaration");
        }
        Ok(())
    }

    pub(super) fn check<'a>(
        &mut self,
        sources: &SourceMap,
        definitions: &[crate::ir::TypeDefinition],
        declaration: Span,
        source_function: bool,
        parameters: impl Iterator<Item = Parameter<'a>>,
    ) -> Result<(), &'static str> {
        let mut records = Vec::new();
        for p in parameters {
            if let Some(id) = p.record {
                if p.borrowed {
                    if !source_function {
                        return Err("record borrow on a generated or constant function");
                    }
                    self.record(
                        sources,
                        definitions.get(id).ok_or("unknown borrowed record")?,
                    )?;
                }
                records.push(p);
            }
        }
        if !source_function || records.is_empty() {
            return Ok(());
        }

        // Parameter names precede a colon. Nested tuples, function types and
        // generic arguments can contain commas, but they introduce no names.
        let tokens = self.tokens(sources, declaration)?;
        let open = tokens
            .iter()
            .position(|t| t.kind == K::LeftParen)
            .ok_or("missing function parameter list")?;
        let header = &tokens[..open];
        let end = tokens[open..]
            .iter()
            .position(|t| matches!(t.kind, K::LeftBrace | K::Indent | K::FatArrow))
            .ok_or("missing function body")?
            + open;
        let mut names = tokens[open..end].windows(4).filter_map(|w| {
            let K::Identifier(name) = &w[1].kind else {
                return None;
            };
            (w[2].kind == K::Colon).then_some((name, &w[0], &w[3]))
        });
        for p in records {
            let (_, before, ty) = names
                .find(|(n, _, _)| *n == p.name)
                .ok_or("record parameter does not match source")?;
            let borrowed = matches!(&before.kind, K::Identifier(n) if n == "borrow");
            if borrowed != p.borrowed || p.marker.is_some_and(|s| s != before.span) {
                return Err("record borrow marker does not match source");
            }
            if borrowed {
                let K::Identifier(name) = &ty.kind else {
                    return Err("expected a named record parameter");
                };
                if crate::ast::Type::from_name(name).is_some()
                    || header.windows(2).any(|w| {
                        matches!(w[0].kind, K::Less | K::Comma)
                            && matches!(&w[1].kind, K::Identifier(n) if n == name)
                    })
                {
                    return Err("expected a concrete record declaration");
                }
            }
        }
        Ok(())
    }
}
