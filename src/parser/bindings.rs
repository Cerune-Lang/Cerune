//! Check names before either shorthand creates a nested success arm.
use super::*;

pub(super) fn prepare<'b>(
    body: &mut Vec<Stmt>,
    bound: impl Iterator<Item = &'b str>,
) -> ParseResult<()> {
    if !body.iter().any(|s| {
        matches!(
            s.kind,
            StmtKind::BindingElse { .. }
                | StmtKind::Propagate { .. }
                | StmtKind::TupleBinding {
                    operator: Some(_),
                    ..
                }
        )
    }) {
        return Ok(());
    }
    check_names(body, bound)?;
    // Work backwards. No statement in the suffix is cloned, even when an
    // enum has many variants. The delimiter limit also bounds this nesting.
    for i in (0..body.len()).rev() {
        if matches!(body[i].kind, StmtKind::BindingElse { .. }) {
            let rest = body.split_off(i + 1);
            if let StmtKind::BindingElse { arm, .. } = &mut body[i].kind {
                arm.body = rest;
            }
        }
    }
    Ok(())
}

fn check_names<'a, 'b: 'a>(
    body: &'a [Stmt],
    bound: impl Iterator<Item = &'b str>,
) -> ParseResult<()> {
    let mut names: std::collections::HashSet<&'a str> = bound.filter(|name| *name != "_").collect();
    let mut add = |name: &'a str, span| {
        if names.insert(name) {
            Ok(())
        } else {
            Err(Diagnostic::new(format!("duplicate binding `{name}`"), span))
        }
    };
    for stmt in body {
        match &stmt.kind {
            StmtKind::Binding { name, .. } | StmtKind::Propagate { name, .. } => {
                add(name, stmt.span)?
            }
            StmtKind::TupleBinding { pattern, .. } => add_tuple_names(pattern, &mut add)?,
            StmtKind::BindingElse { arm, .. } => {
                for f in &arm.fields {
                    if f.binding != "_" {
                        add(&f.binding, f.binding_span)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn add_tuple_names<'a>(
    pattern: &'a crate::ast::TuplePattern,
    add: &mut impl FnMut(&'a str, Span) -> ParseResult<()>,
) -> ParseResult<()> {
    use crate::ast::TuplePatternItem;
    for item in &pattern.items {
        match item {
            TuplePatternItem::Name(name, span) if name != "_" => add(name, *span)?,
            TuplePatternItem::Name(..) => {}
            TuplePatternItem::Tuple(inner) => add_tuple_names(inner, add)?,
        }
    }
    Ok(())
}
