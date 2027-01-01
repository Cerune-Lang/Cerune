//! Check the source markers for borrowed inputs. Both readers keep function
//! ranges, but only IR has a separate range for each parameter.
use super::*;
use crate::lexer::{Token, TokenKind as K};
use crate::source::SourceId;

#[derive(Default)]
pub(super) struct Declarations {
    files: HashMap<SourceId, File>,
    checked: HashSet<usize>,
    borrowed_callbacks: Option<bool>,
}

struct File {
    tokens: Vec<Token>,
    types: HashMap<String, LocalType>,
}

enum LocalType {
    Definition(Span),
    Alias(String),
}

impl File {
    fn new(tokens: Vec<Token>) -> Self {
        let mut types = HashMap::new();
        for (index, pair) in tokens.windows(2).enumerate() {
            let K::Identifier(name) = &pair[1].kind else {
                continue;
            };
            if !matches!(pair[0].kind, K::Type | K::Enum) {
                continue;
            }
            let mut tail = tokens[index + 2..].iter().map(|t| &t.kind);
            let item = match tail.next() {
                Some(K::Equal) => {
                    let (Some(K::Identifier(target)), Some(K::Semicolon | K::Less)) =
                        (tail.next(), tail.next())
                    else {
                        continue;
                    };
                    LocalType::Alias(target.clone())
                }
                Some(K::LeftBrace) => LocalType::Definition(pair[0].span),
                Some(K::Less)
                    if tail.find(|k| {
                        !matches!(k, K::Identifier(_) | K::Colon | K::Comma | K::Greater)
                    }) == Some(&K::LeftBrace) =>
                {
                    LocalType::Definition(pair[0].span)
                }
                _ => continue,
            };
            types.insert(name.clone(), item);
        }
        Self { tokens, types }
    }

    fn tokens(&self, span: Span) -> Result<&[Token], &'static str> {
        let tokens = &self.tokens;
        let start = tokens.partition_point(|t| t.span.start() < span.start());
        let end = tokens.partition_point(|t| t.span.start() < span.end());
        tokens
            .get(start..end)
            .filter(|ts| ts.first().is_some_and(|t| t.span.start() == span.start()))
            .ok_or("missing declaration tokens")
    }

    // A local record and its aliases all lead to the same source declaration,
    // including when a module prefix or a specialization ID was added later.
    fn matches_record<'a>(&'a self, mut name: &'a str, definition: Span) -> bool {
        for _ in 0..=self.types.len() {
            match self.types.get(name) {
                Some(LocalType::Definition(at)) => {
                    return at.source_id() == definition.source_id()
                        && at.start() == definition.start();
                }
                Some(LocalType::Alias(target)) => name = target,
                // An outer template parameter or imported alias is resolved
                // when its specialization and the actual record are checked.
                None => return crate::ast::Type::from_name(name).is_none(),
            }
        }
        false
    }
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
    fn file(&mut self, sources: &SourceMap, span: Span) -> Result<&File, &'static str> {
        Ok(match self.files.entry(span.source_id()) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let source = sources
                    .get(span.source_id())
                    .ok_or("missing declaration file")?;
                e.insert(File::new(
                    crate::lexer::lex_source(source).map_err(|_| "invalid declaration source")?,
                ))
            }
        })
    }

    pub(super) fn tokens(
        &mut self,
        sources: &SourceMap,
        span: Span,
    ) -> Result<&[Token], &'static str> {
        self.file(sources, span)?.tokens(span)
    }

    pub(super) fn record(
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

    pub(super) fn record_argument(
        &mut self,
        sources: &SourceMap,
        argument: Span,
        definition: Span,
    ) -> Result<(), &'static str> {
        let file = self.file(sources, argument)?;
        let tokens = file.tokens(argument)?;
        if let K::Identifier(name) = &tokens[0].kind
            && !file.matches_record(name, definition)
        {
            return Err("Record argument does not match the written type");
        }
        Ok(())
    }

    // Inspect the declaration even when the saved marker is missing. A type
    // parameter can have a Record constraint without appearing in an input.
    pub(super) fn constraints(
        &mut self,
        sources: &SourceMap,
        origin: &crate::ast::GenericOrigin,
    ) -> Result<(), &'static str> {
        let mut saved = origin
            .parameters
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                if let Some((crate::ast::TypeConstraint::Record, at)) = p.constraint {
                    Some((i, &p.name, p.span, at))
                } else {
                    None
                }
            })
            .peekable();
        if saved.peek().is_none()
            && !sources
                .slice(origin.definition)
                .is_some_and(|s| s.contains("Record"))
        {
            return Ok(());
        }
        let tokens = self.tokens(sources, origin.definition)?;
        let open = tokens
            .iter()
            .position(|t| t.kind == K::Less)
            .ok_or("missing generic parameters")?;
        let params = &tokens[open + 1..];
        let end = params
            .iter()
            .position(|t| t.kind == K::Greater)
            .ok_or("missing generic parameters")?;
        let written = params[..end]
            .split(|t| t.kind == K::Comma)
            .enumerate()
            .filter_map(|(i, ts)| {
                let [p, colon, marker] = ts else { return None };
                let K::Identifier(name) = &p.kind else {
                    return None;
                };
                (colon.kind == K::Colon
                    && matches!(&marker.kind, K::Identifier(n) if n == "Record"))
                .then_some((i, name, p.span, marker.span))
            });
        if !written.eq(saved) {
            return Err("Record constraint does not match source");
        }
        Ok(())
    }

    // A generated dispatcher has no source parameter list. Its borrowed
    // inputs point to the actual arguments written inside the invocation.
    pub(super) fn argument(
        &mut self,
        sources: &SourceMap,
        invocation: Span,
        argument: Span,
    ) -> Result<(), &'static str> {
        if invocation.source_id() != argument.source_id()
            || argument.start() <= invocation.start()
            || argument.end() >= invocation.end()
        {
            return Err("borrowed argument outside invocation");
        }
        let tokens = self.tokens(sources, invocation)?;
        let start = tokens.partition_point(|t| t.span.start() < argument.start());
        let end = tokens.partition_point(|t| t.span.start() < argument.end());
        if start == 0
            || end < start + 2
            || !matches!(tokens[start - 1].kind, K::Comma | K::LeftParen)
            || !matches!(
                tokens.get(end).map(|t| &t.kind),
                Some(K::Comma | K::RightParen)
            )
            || !matches!(&tokens[start].kind, K::Identifier(marker) if marker == "borrow")
            || !matches!(tokens[start + 1].kind, K::Identifier(_))
            || tokens[start].span.start() != argument.start()
            || tokens[end - 1].span.end() != argument.end()
        {
            return Err("borrowed argument does not match source");
        }
        Ok(())
    }

    pub(super) fn check<'a>(
        &mut self,
        sources: &SourceMap,
        definitions: &[crate::ir::TypeDefinition],
        declaration: Span,
        source_function: bool,
        origin: Option<&crate::ast::GenericOrigin>,
        parameters: impl Iterator<Item = Parameter<'a>>,
    ) -> Result<(), &'static str> {
        let callbacks = *self.borrowed_callbacks.get_or_insert_with(|| {
            definitions
                .iter()
                .any(|d| crate::generics::has_borrowed_inputs(&d.name))
        });
        let mut inputs = Vec::new();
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
                inputs.push(p);
            } else if callbacks && source_function && p.borrowed {
                inputs.push(p);
            }
        }
        if !source_function || inputs.is_empty() {
            return Ok(());
        }

        // Parameter names precede a colon. Nested tuples, function types and
        // generic arguments can contain commas, but they introduce no names.
        let file = self.file(sources, declaration)?;
        let tokens = file.tokens(declaration)?;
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
        for p in inputs {
            let (_, before, ty) = names
                .find(|(n, _, _)| *n == p.name)
                .ok_or("parameter does not match source")?;
            let borrowed = matches!(&before.kind, K::Identifier(n) if n == "borrow");
            if borrowed != p.borrowed || p.marker.is_some_and(|s| s != before.span) {
                return Err("borrow marker does not match source");
            }
            if borrowed && let Some(id) = p.record {
                let K::Identifier(name) = &ty.kind else {
                    return Err("expected a named record parameter");
                };
                let type_parameter = header.windows(2).any(|w| {
                    matches!(w[0].kind, K::Less | K::Comma)
                        && matches!(&w[1].kind, K::Identifier(n) if n == name)
                });
                if crate::ast::Type::from_name(name).is_some()
                    || (callbacks && !file.matches_record(name, definitions[id].span))
                    || (type_parameter
                        && !origin.is_some_and(|origin| {
                            origin
                                .parameters
                                .iter()
                                .zip(&origin.arguments)
                                .any(|(p, argument)| {
                                    p.name == *name
                                        && matches!(
                                            p.constraint,
                                            Some((crate::ast::TypeConstraint::Record, _))
                                        )
                                        && definitions[id].name == *argument
                                })
                        }))
                {
                    return Err("expected a record declaration or a Record constraint");
                }
            }
        }
        Ok(())
    }
}
