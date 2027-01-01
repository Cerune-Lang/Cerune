//! Match each explicit function reference to its specialization and its tag.
//! The same source expression can be instantiated with different input types.
use super::*;
use crate::lexer::TokenKind as K;
use records::{Fact, Input};

#[derive(Default)]
pub(in crate::ir::image) struct References {
    targets: HashMap<String, usize>,
    tags: HashSet<(usize, usize)>,
    sites: HashMap<SourceRange, HashSet<(usize, usize)>>,
}

impl References {
    pub(in crate::ir::image) fn new(
        enabled: bool,
        origins: &[Origin],
        records: &[records::Record],
    ) -> Result<Self, &'static str> {
        let mut candidates = HashMap::new();
        let mut result = Self::default();
        let borrowed = records
            .iter()
            .any(|r| crate::generics::has_borrowed_inputs(r.name()));
        for (id, record) in records
            .iter()
            .enumerate()
            .filter(|(_, r)| r.is_function_value())
        {
            for (tag, name) in record.variants.iter().flatten().enumerate() {
                if name.starts_with(FUNCTION_PREFIX) {
                    if !enabled || candidates.insert(name.as_str(), (id, tag)).is_some() {
                        return Err("unexpected or repeated generic function candidate");
                    }
                } else if borrowed && result.targets.insert(name.clone(), id).is_some() {
                    return Err("repeated function value candidate");
                }
            }
        }
        for origin in origins
            .iter()
            .filter(|o| o.calls.iter().any(|u| u.function_value))
        {
            let (id, tag) = candidates
                .remove(origin.name.as_str())
                .ok_or("missing or repeated generic function candidate")?;
            result.targets.insert(origin.name.clone(), id);
            result.tags.insert((id, tag));
            for usage in origin.calls.iter().filter(|u| u.function_value) {
                if usage.inferred {
                    return Err("a function reference requires explicit generic arguments");
                }
                result
                    .sites
                    .entry(usage.span.clone())
                    .or_default()
                    .insert((id, tag));
            }
        }
        if !candidates.is_empty() {
            return Err("generic function candidates do not match their uses");
        }
        Ok(result)
    }

    pub(in crate::ir::image) fn contains(&self, name: &str) -> bool {
        name.starts_with(FUNCTION_PREFIX) && self.targets.contains_key(name)
    }

    pub(in crate::ir::image) fn check_declarations(&self) -> Result<(), &'static str> {
        if !self.targets.is_empty() {
            return Err("missing function value declaration");
        }
        Ok(())
    }

    // A saved function value need never be invoked. Check the signature
    // against the declaration even if there is no dispatch helper.
    pub(in crate::ir::image) fn check_target(
        &mut self,
        records: &[records::Record],
        name: &str,
        source_function: bool,
        result: Option<ValueType>,
        mut parameters: impl Iterator<Item = (ValueType, bool)>,
    ) -> Result<(), &'static str> {
        let Some(record) = self.targets.remove(name) else {
            return Ok(());
        };
        // A value-only named target may be a const fn. A closure, explicit
        // specialization or borrowed target must be an ordinary source function.
        if !source_function
            && (name.starts_with(FUNCTION_PREFIX)
                || records::closure_name(name)
                || crate::generics::has_borrowed_inputs(records[record].name()))
        {
            return Err("expected a concrete function value target");
        }
        if records::closure_name(name) {
            let tag = &records[record];
            let (_, fields) = tag
                .candidate_fields()
                .find(|(candidate, _)| *candidate == name)
                .ok_or("missing function value closure")?;
            for field in fields {
                if parameters.next() != Some((tag.field(field)?, false)) {
                    return Err("invalid function value capture");
                }
            }
        }
        owners::check_signature(record, parameters, result, records)?;
        Ok(())
    }

    pub(in crate::ir::image) fn check_tag(
        &self,
        record: usize,
        site: &SourceRange,
        tag_site: Option<&SourceRange>,
        inputs: &[Input],
    ) -> Result<(), &'static str> {
        if self.tags.is_empty() {
            return Ok(());
        }
        let Some(Fact::Literal(tag)) = inputs.first().map(|i| i.fact) else {
            return Err("missing function reference tag");
        };
        if let Some(expected) = self.sites.get(site) {
            if !expected.contains(&(record, tag))
                || !tag_site.is_some_and(|s| {
                    site.contains(s) && s.start > site.start && s.end < site.end && !s.is_empty()
                })
            {
                return Err("function reference selects a different candidate");
            }
        } else if self.tags.contains(&(record, tag)) {
            // A zero in the inactive part of an enum uses the entire
            // constructor as its origin. A written tag points to the name.
            if tag != 0 || tag_site != Some(site) || inputs.iter().any(|i| !i.generated) {
                return Err("missing generic function reference site");
            }
        }
        Ok(())
    }
}

// A template may create the same reference at hundreds of instantiations.
// Parse a given site once, using the original tokens and byte offsets.
#[derive(Default)]
pub(super) struct SourceReferences {
    declarations: borrows::Declarations,
    parsed: HashMap<Span, crate::ast::Expr>,
    bytes: usize,
}

impl SourceReferences {
    pub(super) fn check(
        &mut self,
        origin: &GenericOrigin,
        sources: &SourceMap,
        names: &HashSet<&str>,
    ) -> Result<(), &'static str> {
        use crate::ast::{ExprKind, GenericArgument, TypeRefKind};
        use std::collections::hash_map::Entry;
        let header = self.declarations.tokens(sources, origin.definition)?;
        let Some(K::Identifier(local)) = header.get(1).map(|t| &t.kind) else {
            return Err("missing generic function name");
        };
        let file = origin.definition.source_id();
        if header[0].kind != K::Fn
            || header.get(2).is_none_or(|t| t.kind != K::Less)
            || (origin.template != *local
                && origin.template != crate::modules::qualified_name(file, local))
            || origin
                .parameters
                .iter()
                .any(|p| sources.slice(p.span) != Some(p.name.as_str()))
        {
            return Err("generic function does not match source declaration");
        }
        let local = local.clone();
        let borrowed = names
            .iter()
            .any(|name| crate::generics::has_borrowed_inputs(name));
        for site in origin.calls.iter().filter(|site| site.function_value) {
            let expr = match self.parsed.entry(site.span) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    // Distinct references occupy disjoint ranges. Bound work
                    // even for an image that supplies overlapping ranges.
                    self.bytes += site.span.end() - site.span.start();
                    if self.bytes > MAX_PROJECT_SOURCE_BYTES + MAX_BUNDLED_SOURCE_BYTES {
                        return Err("too many function reference bytes");
                    }
                    let tokens = self.declarations.tokens(sources, site.span)?;
                    entry.insert(
                        crate::parser::parse_function_reference(tokens)
                            .map_err(|_| "invalid generic function reference")?,
                    )
                }
            };
            let ExprKind::FunctionRef {
                name,
                generic_arguments,
                captured: 0,
                ..
            } = &expr.kind
            else {
                return Err("expected a named generic function reference");
            };
            if expr.span != site.span
                || name.rsplit("::").next() != Some(local.as_str())
                || (!name.contains("::") && file != site.span.source_id())
                || generic_arguments.len() != origin.arguments.len()
            {
                return Err("generic function reference does not match its declaration");
            }
            for ((source, &span), actual) in generic_arguments
                .iter()
                .zip(&site.argument_spans)
                .zip(&origin.arguments)
            {
                let valid = match source {
                    GenericArgument::Length { value, span: at } => {
                        *at == span && actual == &value.to_string()
                    }
                    GenericArgument::Type(ty) if ty.span == span => {
                        // A local alias and an outer template parameter can
                        // legitimately differ from the resulting type name.
                        match &ty.kind {
                            TypeRefKind::Named(n)
                                if crate::ast::Type::from_name(n).is_some()
                                    || names.contains(n.as_str()) =>
                            {
                                n == actual
                            }
                            TypeRefKind::Named(n)
                                if borrowed
                                    && span.source_id() != crate::source::SourceId::ANONYMOUS =>
                            {
                                let qualified = crate::modules::qualified_name(span.source_id(), n);
                                !names.contains(qualified.as_str()) || qualified == *actual
                            }
                            _ => true,
                        }
                    }
                    _ => false,
                };
                if !valid {
                    return Err("generic function argument does not match its source");
                }
            }
        }
        Ok(())
    }
}
