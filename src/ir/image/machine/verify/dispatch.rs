//! A single candidate needs no branch. Verify each generated read, copy and
//! call against the capture declarations and the original invocation.
use super::super::{Helper, Op, Procedure, Scalar, SourceRange, Step, ValueType, VmImage};
use crate::ir::image::owners;

type Check<T = ()> = Result<T, &'static str>;
const STRING: ValueType = ValueType::Scalar(Scalar::String);

// Consume a generated procedure in slot and instruction order. A capture
// keeps its own source position even when read inside a different module.
struct Code<'a> {
    image: &'a VmImage,
    function: &'a Procedure,
    steps: &'a [Step],
    slot: usize,
}

impl<'a> Code<'a> {
    fn new(image: &'a VmImage, function: &'a Procedure) -> Check<Self> {
        if function.is_const
            || function.declaration.is_empty()
            || !function.body.constant_uses.is_empty()
            || function.body.slots.iter().any(|s| s.mutable || s.borrowed)
        {
            return Err("invalid VM dispatch helper");
        }
        Ok(Self {
            image,
            function,
            steps: &function.body.instructions,
            slot: 0,
        })
    }

    fn slot(&mut self, name: &str, ty: ValueType) -> Check<usize> {
        let i = self.slot;
        let local = self
            .function
            .body
            .slots
            .get(i)
            .ok_or("missing VM dispatch slot")?;
        let valid = match name {
            "$owned" | "$read" | "$match" => local
                .name
                .strip_prefix(name)
                .is_some_and(|n| n.parse::<usize>().is_ok_and(|i| i.to_string() == n)),
            _ => local.name == name,
        };
        if local.ty != ty || !valid {
            return Err("invalid VM dispatch slot");
        }
        self.slot += 1;
        Ok(i)
    }

    fn origin(&self) -> Check<&'a SourceRange> {
        self.steps
            .first()
            .and_then(|step| step.origin.as_ref())
            .map(|(_, span)| span)
            .ok_or("missing VM dispatch origin")
    }

    fn next(&mut self, site: &SourceRange) -> Check<&'a Op> {
        if self.origin()? != site {
            return Err("invalid VM dispatch origin");
        }
        let (step, rest) = self
            .steps
            .split_first()
            .ok_or("missing VM dispatch instruction")?;
        if step.if_condition.is_some() {
            return Err("unexpected VM dispatch condition");
        }
        self.steps = rest;
        Ok(&step.op)
    }

    fn load(&mut self, i: usize, site: &SourceRange) -> Check {
        match self.next(site)? {
            Op::Load(slot) if *slot == i => Ok(()),
            _ => Err("invalid VM dispatch load"),
        }
    }

    fn store(&mut self, name: &str, ty: ValueType, site: &SourceRange) -> Check<usize> {
        let i = self.slot(name, ty)?;
        match self.next(site)? {
            Op::Store(slot) if *slot == i => Ok(i),
            _ => Err("invalid VM dispatch binding"),
        }
    }

    fn read(&mut self, ty: ValueType, site: &SourceRange) -> Check {
        let i = self.slot("$read", ty)?;
        if !matches!(self.next(site)?, Op::Borrow(slot) if *slot == i) {
            return Err("invalid VM dispatch loan");
        }
        self.load(i, site)
    }

    fn field(&mut self, record: usize, field: usize, site: &SourceRange) -> Check {
        match self.next(site)? {
            Op::Field {
                record: r,
                field: i,
            } if *r == record && *i == field => Ok(()),
            _ => Err("invalid VM capture field"),
        }
    }

    fn call(&mut self, count: usize, site: &SourceRange) -> Check<(usize, &'a Procedure)> {
        match self.next(site)? {
            Op::Call {
                function,
                arguments,
            } if *arguments == count => self
                .image
                .functions
                .get(*function)
                .map(|target| (*function, target))
                .ok_or("unknown VM dispatch function"),
            _ => Err("invalid VM dispatch call"),
        }
    }

    fn expression(
        &mut self,
        count: usize,
        ty: ValueType,
        site: &SourceRange,
    ) -> Check<(usize, Self)> {
        let (id, helper) = self.call(count, site)?;
        if helper.helper != Some(Helper::Expression)
            || helper.declaration != *site
            || helper.parameter_count != count
            || helper.result != Some(ty)
        {
            return Err("invalid VM dispatch expression");
        }
        Ok((id, Self::new(self.image, helper)?))
    }

    // The general manager verifier checks the operations on the tag's fields.
    fn manager(&mut self, slot: usize, kind: Helper, site: &SourceRange) -> Check {
        self.load(slot, site)?;
        let (_, manager) = self.call(1, site)?;
        let ty = self
            .function
            .body
            .slots
            .get(slot)
            .ok_or("missing VM dispatch owner")?
            .ty;
        if manager.helper != Some(kind)
            || manager.parameter_count != 1
            || manager.result.is_some()
            || manager.body.slots.first().map(|s| s.ty) != Some(ty)
        {
            return Err("invalid VM dispatch manager");
        }
        Ok(())
    }

    fn copy(&mut self, ty: ValueType, site: &SourceRange) -> Check<usize> {
        self.read(ty, site)?;
        let result = self.store("$owned", ty, site)?;
        if ty == STRING {
            self.load(result, site)?;
            if !matches!(self.next(site)?, Op::Retain) {
                return Err("missing VM capture retain");
            }
        }
        Ok(result)
    }

    fn finish(mut self) -> Check {
        let site = &self.function.declaration;
        if !matches!(self.next(site)?, Op::Return(true))
            || !self.steps.is_empty()
            || self.slot != self.function.body.slots.len()
        {
            return Err("invalid VM dispatch return");
        }
        Ok(())
    }
}

struct Capture<'a> {
    ty: ValueType,
    span: &'a SourceRange,
    slot: usize,
}

// With owned arguments, the caller first makes one copy per capture. With
// zero explicit arguments this same sequence lives inside a result helper.
fn forward<'a>(
    code: &mut Code<'a>,
    captures: &[Capture<'_>],
    args: &[ValueType],
    copy: bool,
) -> Check<&'a Procedure> {
    let site = &code.function.declaration;
    let first = code.slot;
    if copy {
        for capture in captures {
            code.load(capture.slot, capture.span)?;
            code.copy(capture.ty, capture.span)?;
        }
    }
    for (i, capture) in captures.iter().enumerate() {
        // A borrowed read and its owned copy occupy consecutive slots.
        let slot = if copy {
            first + 2 * i + 1
        } else {
            capture.slot
        };
        code.load(slot, capture.span)?;
    }
    for i in 1..=args.len() {
        code.load(i, site)?;
    }
    let (_, target) = code.call(captures.len() + args.len(), site)?;
    Ok(target)
}

pub(super) fn check(
    f: &Procedure,
    params: &[ValueType],
    image: &VmImage,
    ownership_lowered: bool,
) -> Check<Option<usize>> {
    let [tag @ ValueType::Record { record }, args @ ..] = params else {
        return Err("missing VM dispatch tag");
    };
    let result = f.result.ok_or("missing VM dispatch result")?;
    let definition = image
        .records
        .get(*record)
        .ok_or("unknown VM dispatch tag")?;
    let Some([name]) = definition.variants.as_deref() else {
        return Err("expected a single VM dispatch target");
    };
    let types = owners::check_dispatch(params, f.result, &image.records, name)?;
    let strings = types.contains(&STRING);
    let site = &f.declaration;
    let mut code = Code::new(image, f)?;
    for (i, ty) in params.iter().enumerate() {
        code.slot(&format!("$arg_{i}"), *ty)?;
    }

    code.load(0, site)?;
    if ownership_lowered {
        let (_, mut helper) = code.expression(1, *tag, site)?;
        let source = helper.slot("$owned", *tag)?;
        helper.load(source, site)?;
        let copy = helper.copy(*tag, site)?;
        if strings {
            helper.manager(copy, Helper::Retain, site)?;
        }
        helper.load(copy, site)?;
        helper.finish()?;
    }
    let matched = code.store("$match", *tag, site)?;
    let mut captures = Vec::with_capacity(types.len());
    for (i, &ty) in types.iter().enumerate() {
        let span = code.origin()?;
        let field = definition
            .field_span(i + 1)
            .ok_or("missing VM capture field")?;
        if span.is_empty()
            || span.start != field.start
            || span.end >= field.end
            || !field.contains(span)
        {
            return Err("invalid VM capture origin");
        }
        code.load(matched, span)?;
        if ownership_lowered {
            let (_, mut helper) = code.expression(1, ty, span)?;
            let source = helper.slot("$owned", *tag)?;
            helper.load(source, span)?;
            helper.read(*tag, span)?;
            helper.field(*record, i + 1, span)?;
            let copy = helper.copy(ty, span)?;
            helper.load(copy, span)?;
            helper.finish()?;
        } else {
            code.field(*record, i + 1, span)?;
        }
        let slot = code.store(&format!("$capture_{i}"), ty, span)?;
        captures.push(Capture { ty, span, slot });
    }

    let mut checked_wrapper = None;
    let target = if ownership_lowered && args.is_empty() {
        for capture in &captures {
            code.load(capture.slot, capture.span)?;
        }
        let (id, mut helper) = code.expression(captures.len(), result, site)?;
        for capture in &mut captures {
            capture.slot = helper.slot("$owned", capture.ty)?;
        }
        let target = forward(&mut helper, &captures, args, true)?;
        let slot = helper.store("$owned", result, site)?;
        helper.load(slot, site)?;
        helper.finish()?;
        if !captures.is_empty() {
            checked_wrapper = Some(id);
        }
        target
    } else {
        forward(&mut code, &captures, args, ownership_lowered)?
    };
    if target.helper.is_some()
        || target.name != *name
        || (target.is_const && definition.closure_target().is_some())
        || target.result != f.result
        || target.parameter_count != captures.len() + args.len()
        || target
            .body
            .slots
            .iter()
            .zip(types.iter().chain(args))
            .any(|(slot, ty)| slot.borrowed || slot.ty != *ty)
        || target
            .body
            .slots
            .iter()
            .zip(&captures)
            .any(|(slot, c)| slot.name.len() != (c.span.end - c.span.start) as usize)
    {
        return Err("invalid VM dispatch target");
    }

    if ownership_lowered {
        let output = code.store("$owned", result, site)?;
        if strings {
            // Captures are dropped in reverse order before the tag and parameter.
            for (i, capture) in captures.iter().enumerate().rev() {
                if capture.ty == STRING {
                    code.load(matched + 1 + i, capture.span)?;
                    if !matches!(code.next(capture.span)?, Op::Release) {
                        return Err("missing VM capture release");
                    }
                }
            }
            code.manager(matched, Helper::Release, site)?;
            code.manager(0, Helper::Release, site)?;
        }
        code.load(output, site)?;
    }
    code.finish()?;
    Ok(checked_wrapper)
}
