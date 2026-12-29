//! A single candidate needs no tag branch. Verify the generated field reads,
//! ownership transfers and final call, including the order of equal-typed values.
use super::*;
use crate::ir::LoweringKind;

type Check<T = ()> = Result<T, &'static str>;

// The match and the call come from invoke. Each field read, copy and drop
// instead uses the name in the closure's capture list.
#[derive(Clone, Copy)]
struct Slot {
    id: BindingId,
    site: Span,
    string: bool,
}

impl Slot {
    fn parameter(p: &Parameter) -> Self {
        Self {
            id: p.id,
            site: p.span,
            string: p.ty == Type::String,
        }
    }

    fn reads(self, e: &Expr) -> bool {
        e.span == self.site && matches!(e.kind, ExprKind::Variable { id, .. } if id == self.id)
    }

    fn field(self, e: &Expr, index: usize) -> bool {
        matches!(&e.kind, ExprKind::FieldAccess { base, field_id, .. }
            if field_id.0 == index + 1 && self.reads(base))
    }
}

fn call<'a>(
    e: &'a Expr,
    functions: &'a [FunctionDefinition],
) -> Check<(&'a FunctionDefinition, &'a [Expr])> {
    let ExprKind::Call {
        function_id,
        arguments,
        ..
    } = &e.kind
    else {
        return Err("expected dispatch call");
    };
    let f = functions
        .get(function_id.0)
        .ok_or("unknown dispatch function")?;
    Ok((f, arguments))
}

fn ownership_helper<'a>(
    e: &'a Expr,
    functions: &'a [FunctionDefinition],
    sources: &[Slot],
) -> Check<&'a FunctionDefinition> {
    let (f, args) = call(e, functions)?;
    if f.is_const
        || f.lowering != Some(LoweringKind::OwnershipExpression)
        || f.name != format!("$ownership{}", f.id.0)
        || f.span != e.span
        || f.return_type != ReturnType::Value(e.ty.clone())
        || f.parameters.len() != sources.len()
        || args.len() != sources.len()
        || args
            .iter()
            .zip(&f.parameters)
            .zip(sources)
            .any(|((arg, p), source)| {
                p.borrow.is_some()
                    || p.name != format!("$owned{}", p.id.0)
                    || p.span != source.site
                    || p.ty != arg.ty
                    || !source.reads(arg)
            })
    {
        return Err("invalid dispatch ownership helper");
    }
    Ok(f)
}

enum Binding {
    Match,
    Capture(usize),
    Read,
    Owned,
}

struct Body<'a> {
    statements: std::slice::Iter<'a, Statement>,
    functions: &'a [FunctionDefinition],
}

impl<'a> Body<'a> {
    fn new(f: &'a FunctionDefinition, functions: &'a [FunctionDefinition]) -> Self {
        Self {
            statements: f.body.iter(),
            functions,
        }
    }

    fn next(&mut self) -> Check<&'a Statement> {
        self.statements.next().ok_or("incomplete dispatch body")
    }

    fn finish(self) -> Check {
        if self.statements.len() != 0 {
            return Err("unexpected dispatch statement");
        }
        Ok(())
    }

    fn binding(&mut self, kind: Binding) -> Check<(Slot, &'a Expr)> {
        let s = self.next()?;
        let StatementKind::Binding {
            id,
            mutable: false,
            borrowed,
            name,
            value,
            ..
        } = &s.kind
        else {
            return Err("expected immutable dispatch temporary");
        };
        let valid = match kind {
            Binding::Match => name.strip_prefix("$match").is_some_and(|suffix| {
                suffix
                    .parse::<usize>()
                    .is_ok_and(|n| n.to_string() == suffix)
            }),
            Binding::Capture(i) => *name == format!("$capture_{i}"),
            Binding::Read => *name == format!("$read{}", id.0),
            Binding::Owned => *name == format!("$owned{}", id.0),
        };
        if !valid || *borrowed != matches!(kind, Binding::Read) || s.span != value.span {
            return Err("invalid dispatch temporary");
        }
        Ok((
            Slot {
                id: *id,
                site: s.span,
                string: value.ty == Type::String,
            },
            value,
        ))
    }

    fn returned(&mut self, site: Span) -> Check<&'a Expr> {
        let s = self.next()?;
        match &s.kind {
            StatementKind::Return { value: Some(value) }
                if s.span == site && value.span == site =>
            {
                Ok(value)
            }
            _ => Err("invalid dispatch return"),
        }
    }

    fn manage(&mut self, slot: Slot, retain: bool) -> Check {
        let s = self.next()?;
        let valid = match &s.kind {
            StatementKind::StringManage {
                value,
                retain: keep,
            } if slot.string => *keep == retain && slot.reads(value),
            StatementKind::Call {
                function_id,
                arguments,
                ..
            } if !slot.string => {
                let kind = if retain {
                    LoweringKind::OwnershipRetain
                } else {
                    LoweringKind::OwnershipRelease
                };
                self.functions
                    .get(function_id.0)
                    .is_some_and(|f| f.lowering == Some(kind))
                    && matches!(arguments.as_slice(), [value] if slot.reads(value))
            }
            _ => false,
        };
        if !valid || s.span != slot.site {
            return Err("invalid dispatch retain or release");
        }
        Ok(())
    }

    fn read(&mut self, source: Slot) -> Check<Slot> {
        let (read, value) = self.binding(Binding::Read)?;
        if !source.reads(value) {
            return Err("wrong dispatch read");
        }
        Ok(read)
    }

    fn copy(&mut self, read: Slot, managed: bool) -> Check<Slot> {
        let (owned, value) = self.binding(Binding::Owned)?;
        if !read.reads(value) {
            return Err("wrong dispatch copy");
        }
        if managed {
            self.manage(owned, true)?;
        }
        Ok(owned)
    }

    // Without ownership lowering the initializer is a direct read of the
    // tag or a field. With lowering, the same read is inside a copy helper.
    fn project(
        &mut self,
        source: Slot,
        field: Option<usize>,
        expanded: bool,
        managed: bool,
    ) -> Check<Slot> {
        let (bound, init) = self.binding(field.map_or(Binding::Match, Binding::Capture))?;
        let source = if field.is_some() {
            Slot {
                site: bound.site,
                ..source
            }
        } else {
            source
        };
        if !expanded {
            if !field.map_or_else(|| source.reads(init), |i| source.field(init, i)) {
                return Err("invalid dispatch initializer");
            }
            return Ok(bound);
        }
        let f = ownership_helper(init, self.functions, &[source])?;
        let mut body = Body::new(f, self.functions);
        let mut read = body.read(Slot::parameter(&f.parameters[0]))?;
        if let Some(i) = field {
            let (selected, value) = body.binding(Binding::Read)?;
            if selected.site != read.site || !read.field(value, i) {
                return Err("invalid dispatch capture field");
            }
            read = selected;
        }
        let copy = body.copy(read, managed)?;
        if !copy.reads(body.returned(bound.site)?) {
            return Err("wrong dispatch projection result");
        }
        body.finish()?;
        Ok(bound)
    }

    fn argument_copies(&mut self, inputs: &mut [Slot]) -> Check {
        for input in inputs {
            let read = self.read(*input)?;
            *input = self.copy(read, input.string)?;
        }
        Ok(())
    }

    // The ownership pass emits cleanup at return and again at lexical
    // scope exit. Both sequences must release the same slots in order.
    fn result(mut self, site: Span, drops: &[Slot]) -> Check<&'a Expr> {
        let (result, value) = self.binding(Binding::Owned)?;
        for &slot in drops {
            self.manage(slot, false)?;
        }
        if !result.reads(self.returned(site)?) {
            return Err("wrong dispatch result");
        }
        for &slot in drops {
            self.manage(slot, false)?;
        }
        self.finish()?;
        Ok(value)
    }
}

pub(super) fn check(
    f: &FunctionDefinition,
    functions: &[FunctionDefinition],
    records: &[records::Record],
    ownership_expanded: bool,
) -> Check {
    let Some((tag, inputs)) = f.parameters.split_first() else {
        return Err("missing function tag");
    };
    let ReturnType::Value(result) = &f.return_type else {
        return Err("dispatch must return a value");
    };
    if f.is_const
        || f.span.start() >= f.span.end()
        || f.parameters
            .iter()
            .enumerate()
            .any(|(i, p)| p.borrow.is_some() || p.span != f.span || p.name != format!("$arg_{i}"))
    {
        return Err("invalid dispatch declaration");
    }
    let params = f
        .parameters
        .iter()
        .map(|p| ValueType::from_ir(&p.ty))
        .collect::<Check<Vec<_>>>()?;
    let ValueType::Record { record } = params[0] else {
        return Err("missing dispatch type");
    };
    let record = records.get(record).ok_or("missing dispatch type")?;
    let Some([name]) = record.variants.as_deref() else {
        return Err("expected one dispatch candidate");
    };
    let types = owners::check_dispatch(&params, Some(ValueType::from_ir(result)?), records, name)?;
    let managed = types.contains(&ValueType::Scalar(Scalar::String));
    let mut body = Body::new(f, functions);
    let tag = Slot::parameter(tag);
    let matched = body.project(tag, None, ownership_expanded, managed)?;
    let mut captures = Vec::with_capacity(types.len());
    for (i, &ty) in types.iter().enumerate() {
        let slot = body.project(
            matched,
            Some(i),
            ownership_expanded,
            ty == ValueType::Scalar(Scalar::String),
        )?;
        if slot.site.start() >= slot.site.end() {
            return Err("missing capture origin");
        }
        captures.push(slot);
    }

    let invocation = if !ownership_expanded {
        let result = body.returned(f.span)?;
        body.finish()?;
        result
    } else {
        let mut drops = Vec::new();
        if managed {
            drops.extend(captures.iter().rev().copied().filter(|s| s.string));
            drops.extend([matched, tag]);
        }
        if inputs.is_empty() {
            // With no forwarded argument, prepare_transfer wraps the whole
            // call. The helper borrows the captures, then copies them.
            let wrapper = body.result(f.span, &drops)?;
            let helper = ownership_helper(wrapper, functions, &captures)?;
            let mut inner = Body::new(helper, functions);
            for (slot, p) in captures.iter_mut().zip(&helper.parameters) {
                *slot = Slot::parameter(p);
            }
            inner.argument_copies(&mut captures)?;
            inner.result(f.span, &[])?
        } else {
            body.argument_copies(&mut captures)?;
            body.result(f.span, &drops)?
        }
    };

    // Decoder::call checks the ID and argument types. Require the original
    // bindings in declaration order, including captures before user inputs.
    let (target, args) = call(invocation, functions)?;
    if target.lowering.is_some()
        || target.name != *name
        || (target.is_const && record.closure_target().is_some())
        || target.return_type != f.return_type
        || target.parameters.len() != captures.len() + inputs.len()
        || args.len() != target.parameters.len()
        || target
            .parameters
            .iter()
            .zip(types.iter().chain(&params[1..]))
            .any(|(p, ty)| p.borrow.is_some() || p.ty != ty.ir())
        || args
            .iter()
            .zip(
                captures
                    .iter()
                    .copied()
                    .chain(inputs.iter().map(Slot::parameter)),
            )
            .any(|(arg, slot)| !slot.reads(arg))
    {
        return Err("invalid dispatch target or argument order");
    }
    for (i, (slot, p)) in captures.iter().zip(&target.parameters).enumerate() {
        if record.field_span(i + 1) != Some(&SourceRange::encode(p.span)?)
            || p.span.source_id() != slot.site.source_id()
            || p.span.start() != slot.site.start()
            || p.span.end() <= slot.site.end()
            || slot.site.end() - slot.site.start() != p.name.len()
        {
            return Err("invalid dispatch capture origin");
        }
    }
    Ok(())
}
