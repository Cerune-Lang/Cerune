//! Resolve user-selected entry-module functions before checking a backend's ABI.
use crate::{
    ast,
    diagnostic::Diagnostic,
    ir,
    modules::{Compilation, FunctionDeclaration},
};
use std::collections::{HashMap, HashSet};

/// Callers can edit the public AST after module resolution. Match each declaration
/// exactly once, even if the caller has reordered items.
pub(super) fn validate_declarations(compilation: &Compilation) -> Result<(), Diagnostic> {
    let mismatch =
        || Diagnostic::without_span("function declarations no longer match the resolved program");
    let mut pending = HashMap::new();
    for d in compilation.function_declarations() {
        if pending.insert(d.resolved_name(), d).is_some() {
            return Err(mismatch());
        }
    }
    for item in &compilation.program.items {
        let ast::Item::FunctionDefinition(f) = item else {
            continue;
        };
        let d = pending.remove(f.name.as_str()).ok_or_else(mismatch)?;
        if f.span != d.span()
            || f.name_span != d.name_span()
            || f.is_const != d.is_const()
            || f.generic_parameters.is_empty() == d.is_generic()
        {
            return Err(mismatch());
        }
    }
    if !pending.is_empty() {
        return Err(mismatch());
    }
    Ok(())
}

/// Preserve the requested order and use the declared name for diagnostics.
pub(super) fn select<'a>(
    compilation: &'a Compilation,
    program: &'a ir::Program,
    selected: &'a [&'a str],
) -> impl Iterator<Item = Result<(&'a FunctionDeclaration, &'a ir::FunctionDefinition), Diagnostic>>
{
    let entries: HashMap<_, _> = compilation
        .function_declarations()
        .iter()
        .filter(|d| d.is_entry())
        .map(|d| (d.name(), d))
        .collect();
    let functions: HashMap<_, _> = program
        .function_definitions
        .iter()
        .map(|f| (f.name.as_str(), f))
        .collect();
    let mut seen = HashSet::new();
    selected.iter().map(move |&name| {
        let &d = entries.get(name).ok_or_else(|| {
            Diagnostic::without_span(format!("unknown entry-module function `{name}`"))
        })?;
        if !seen.insert(name) {
            return Err(Diagnostic::new(
                format!("duplicate export `{name}`"),
                d.name_span(),
            ));
        }
        if !d.is_public() {
            return Err(Diagnostic::new(
                format!("function `{name}` is not pub"),
                d.name_span(),
            ));
        }
        let &f = functions
            .get(d.resolved_name())
            .filter(|f| f.span == d.span())
            .ok_or_else(|| {
                Diagnostic::new(
                    "resolved declaration is missing from completed IR",
                    d.name_span(),
                )
            })?;
        Ok((d, f))
    })
}
