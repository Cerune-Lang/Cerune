//! Verify the tag tests and calls generated for each invoke, including
//! the order of equal-typed captures and the ownership of forwarded values.
use super::*;
use crate::ir::{BranchOrigin, LoweringKind};

type Check<T = ()> = Result<T, &'static str>;
type Invocation<'a> = (&'a FunctionDefinition, &'a [Expr]);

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
            if e.span == self.site && field_id.0 == index && self.reads(base))
    }
}

fn call<'a>(e: &'a Expr, functions: &'a [FunctionDefinition]) -> Check<Invocation<'a>> {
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
        field: Option<(usize, usize)>,
        expanded: bool,
        managed: bool,
    ) -> Check<Slot> {
        // Binding numbers restart in each arm. Field IDs continue across variants.
        let (bound, init) =
            self.binding(field.map_or(Binding::Match, |(i, _)| Binding::Capture(i)))?;
        let field = field.map(|(_, id)| id);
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
        self.copy_helper(init, source, field, managed)?;
        Ok(bound)
    }

    fn copy_helper(&self, init: &Expr, source: Slot, field: Option<usize>, managed: bool) -> Check {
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
        if !copy.reads(body.returned(init.span)?) {
            return Err("wrong dispatch projection result");
        }
        body.finish()
    }

    fn argument_copies(&mut self, inputs: &mut [Slot]) -> Check {
        for input in inputs {
            let read = self.read(*input)?;
            *input = self.copy(read, input.string)?;
        }
        Ok(())
    }

    fn release(&mut self, slots: &[Slot]) -> Check {
        for &slot in slots {
            self.manage(slot, false)?;
        }
        Ok(())
    }

    // A return cleans up all enclosing scopes. At lexical scope exit only
    // the slots declared in that block are released again.
    fn result(&mut self, site: Span, local: &[Slot], outer: &[Slot]) -> Check<&'a Expr> {
        let (result, value) = self.binding(Binding::Owned)?;
        self.release(local)?;
        self.release(outer)?;
        if !result.reads(self.returned(site)?) {
            return Err("wrong dispatch result");
        }
        self.release(local)?;
        Ok(value)
    }

    fn branch(&mut self, matched: Slot, index: usize, expanded: bool) -> Check<(Self, Self)> {
        let s = self.next()?;
        let StatementKind::If {
            branch: BranchOrigin::Condition,
            condition,
            then_body,
            else_body,
        } = &s.kind
        else {
            return Err("expected a dispatch branch");
        };
        let site = matched.site;
        if s.span != site || condition.span != site {
            return Err("invalid dispatch branch origin");
        }
        let literal = |e: &Expr| {
            e.span == site && matches!(e.kind, ExprKind::Integer(n) if n == index as i128)
        };
        // Both forms compare the tag on the left with this arm's number.
        let valid = if expanded {
            let helper = ownership_helper(condition, self.functions, &[matched])?;
            let mut test = Body::new(helper, self.functions);
            let record = test.read(Slot::parameter(&helper.parameters[0]))?;
            let (tag, field) = test.binding(Binding::Read)?;
            let (number, value) = test.binding(Binding::Read)?;
            let (left, right) = equality(test.result(site, &[], &[])?)?;
            test.finish()?;
            record.field(field, 0) && literal(value) && tag.reads(left) && number.reads(right)
        } else {
            let (left, right) = equality(condition)?;
            matched.field(left, 0) && literal(right)
        };
        if !valid {
            return Err("wrong dispatch tag or candidate number");
        }
        let block = |statements: &'a [Statement]| Self {
            statements: statements.iter(),
            functions: self.functions,
        };
        Ok((block(then_body), block(else_body)))
    }
}

fn equality(e: &Expr) -> Check<(&Expr, &Expr)> {
    match &e.kind {
        ExprKind::Binary {
            op: BinaryOp::Equal,
            left,
            right,
        } => Ok((left, right)),
        _ => Err("expected dispatch tag equality"),
    }
}

struct Dispatch<'a> {
    function: &'a FunctionDefinition,
    record: &'a records::Record,
    inputs: &'a [ValueType],
    matched: Slot,
    expanded: bool,
    outer: &'a [Slot],
}

impl Dispatch<'_> {
    fn invoke<'a>(&self, body: &mut Body<'a>, captures: &mut [Slot]) -> Check<Invocation<'a>> {
        let site = self.function.span;
        let local: Vec<_> = captures
            .iter()
            .rev()
            .copied()
            .filter(|s| self.expanded && s.string)
            .collect();

        // A void call prepares each captured argument independently, even
        // when there are no user arguments. Only the arm's own locals drop here.
        if self.function.return_type == ReturnType::Void {
            if self.expanded {
                for capture in captures {
                    let (copy, init) = body.binding(Binding::Owned)?;
                    body.copy_helper(init, *capture, None, capture.string)?;
                    *capture = copy;
                }
            }
            let statement = body.next()?;
            let StatementKind::Call {
                function_id,
                arguments,
                ..
            } = &statement.kind
            else {
                return Err("expected void dispatch call");
            };
            if statement.span != site {
                return Err("invalid void dispatch origin");
            }
            body.release(&local)?;
            let target = body
                .functions
                .get(function_id.0)
                .ok_or("unknown dispatch function")?;
            return Ok((target, arguments));
        }

        let invocation = if !self.expanded {
            body.returned(site)?
        } else if self.inputs.is_empty() {
            // With no forwarded argument, prepare_transfer wraps the whole
            // result. The helper borrows the captures, then copies them.
            let wrapper = body.result(site, &local, self.outer)?;
            let helper = ownership_helper(wrapper, body.functions, captures)?;
            let mut inner = Body::new(helper, body.functions);
            for (slot, p) in captures.iter_mut().zip(&helper.parameters) {
                *slot = Slot::parameter(p);
            }
            inner.argument_copies(captures)?;
            let result = inner.result(site, &[], &[])?;
            inner.finish()?;
            result
        } else {
            body.argument_copies(captures)?;
            body.result(site, &local, self.outer)?
        };
        call(invocation, body.functions)
    }

    fn arm(&self, body: &mut Body<'_>, candidate: &owners::Candidate<'_>) -> Check {
        let f = self.function;
        let inputs = &f.parameters[1..];
        let mut captures = Vec::with_capacity(candidate.types.len());
        for (i, &ty) in candidate.types.iter().enumerate() {
            let slot = body.project(
                self.matched,
                Some((i, candidate.first_field + i)),
                self.expanded,
                ty == ValueType::Scalar(Scalar::String),
            )?;
            if slot.site.start() >= slot.site.end() {
                return Err("missing capture origin");
            }
            captures.push(slot);
        }

        let (target, args) = self.invoke(body, &mut captures)?;

        // Decoder::call checks the ID and argument types. Require the original
        // bindings in declaration order, including captures before user inputs.
        if target.lowering.is_some()
            || target.name != candidate.name
            || (target.is_const && records::closure_name(candidate.name))
            || target.return_type != f.return_type
            || target.parameters.len() != captures.len() + inputs.len()
            || args.len() != target.parameters.len()
            || target
                .parameters
                .iter()
                .zip(
                    candidate.types.iter().map(|ty| (ty, false)).chain(
                        self.inputs
                            .iter()
                            .zip(inputs)
                            .map(|(ty, p)| (ty, p.borrow.is_some())),
                    ),
                )
                .any(|(p, (ty, borrowed))| p.borrow.is_some() != borrowed || p.ty != ty.ir())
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
            if self.record.field_span(candidate.first_field + i)
                != Some(&SourceRange::encode(p.span)?)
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
}

pub(super) fn check(
    f: &FunctionDefinition,
    functions: &[FunctionDefinition],
    records: &[records::Record],
    ownership_expanded: bool,
) -> Check {
    let Some(tag) = f.parameters.first() else {
        return Err("missing function tag");
    };
    let result = match &f.return_type {
        ReturnType::Value(ty) => Some(ValueType::from_ir(ty)?),
        ReturnType::Void => None,
    };
    if f.is_const
        || f.span.start() >= f.span.end()
        || f.parameters
            .iter()
            .any(|p| p.borrow.is_none() && !p.name.starts_with("$window_") && p.span != f.span)
    {
        return Err("invalid dispatch declaration");
    }
    let params = f
        .parameters
        .iter()
        .map(|p| ValueType::from_ir(&p.ty))
        .collect::<Check<Vec<_>>>()?;
    let ValueType::Record { record: id } = params[0] else {
        return Err("missing dispatch type");
    };
    let record = records.get(id).ok_or("missing dispatch type")?;
    let direct = f.direct_dispatch();
    let candidates = owners::check_dispatch(
        id,
        params[1..]
            .iter()
            .zip(&f.parameters[1..])
            .map(|(&ty, p)| (ty, p.borrow.is_some())),
        result,
        records,
        direct,
    )?;
    let (last, branches) = candidates
        .split_last()
        .ok_or("missing dispatch candidate")?;
    let managed = candidates
        .iter()
        .any(|c| c.types.contains(&ValueType::Scalar(Scalar::String)));
    let mut body = Body::new(f, functions);
    let tag = Slot::parameter(tag);
    let matched = if direct {
        tag
    } else {
        body.project(tag, None, ownership_expanded, managed)?
    };
    let shared = [matched, tag];
    let outer: &[Slot] = if ownership_expanded && managed {
        &shared
    } else {
        &[]
    };
    let dispatch = Dispatch {
        function: f,
        record,
        inputs: &params[1..],
        matched,
        expanded: ownership_expanded && !direct,
        outer,
    };

    // The final else covers the remaining tag. Only the outermost block
    // owns the matched value and the function parameter.
    let mut cleanup = outer;
    for (i, candidate) in branches.iter().enumerate() {
        let (mut selected, next) = body.branch(matched, i, ownership_expanded)?;
        dispatch.arm(&mut selected, candidate)?;
        selected.finish()?;
        body.release(cleanup)?;
        body.finish()?;
        body = next;
        cleanup = &[];
    }
    dispatch.arm(&mut body, last)?;
    body.release(cleanup)?;
    body.finish()
}
