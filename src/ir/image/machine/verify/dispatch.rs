//! The dispatcher tests each tag in declaration order and returns from the
//! selected arm. The last candidate receives the remaining calls.
use super::super::{
    BinaryOp, Helper, Op, Procedure, Scalar, SourceRange, Step, ValueType, VmImage,
};
use super::records;
use crate::ir::image::owners;

type Check<T = ()> = Result<T, &'static str>;
const I64: ValueType = ValueType::Scalar(Scalar::I64);
const BOOL: ValueType = ValueType::Scalar(Scalar::Bool);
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
        // The general verifier also matches the condition ID to its producer.
        if step.if_condition.is_some() != matches!(step.op, Op::JumpIfFalse(_)) {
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

    fn loan(&mut self, ty: ValueType, site: &SourceRange) -> Check<usize> {
        let i = self.slot("$read", ty)?;
        if !matches!(self.next(site)?, Op::Borrow(slot) if *slot == i) {
            return Err("invalid VM dispatch loan");
        }
        Ok(i)
    }

    fn read(&mut self, ty: ValueType, site: &SourceRange) -> Check {
        let i = self.loan(ty, site)?;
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

    fn compare_tag(&mut self, record: usize, index: usize, owned: bool) -> Check {
        let site = &self.function.declaration;
        self.field(record, 0, site)?;
        let lhs = owned.then(|| self.loan(I64, site)).transpose()?;
        if !matches!(self.next(site)?, Op::I64(n) if usize::try_from(*n) == Ok(index)) {
            return Err("wrong VM dispatch tag");
        }
        if let Some(lhs) = lhs {
            let rhs = self.loan(I64, site)?;
            self.load(lhs, site)?;
            self.load(rhs, site)?;
        }
        if !matches!(
            self.next(site)?,
            Op::Binary {
                operator: BinaryOp::Equal,
                ty: Scalar::I64
            }
        ) {
            return Err("invalid VM dispatch comparison");
        }
        Ok(())
    }

    fn return_value(&mut self) -> Check {
        if !matches!(self.next(&self.function.declaration)?, Op::Return(true)) {
            return Err("invalid VM dispatch return");
        }
        Ok(())
    }

    fn end(self) -> Check {
        if !self.steps.is_empty() || self.slot != self.function.body.slots.len() {
            return Err("unexpected VM dispatch instructions or slots");
        }
        Ok(())
    }

    fn finish(mut self) -> Check {
        self.return_value()?;
        self.end()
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
        for (i, capture) in captures.iter().enumerate() {
            // A nullary result helper receives the captures as its parameters.
            let source = if args.is_empty() { i } else { capture.slot };
            code.load(source, capture.span)?;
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

struct Invocation<'a> {
    record: usize,
    matched: usize,
    args: &'a [ValueType],
    result: ValueType,
    owned: bool,
    strings: bool,
}

impl Invocation<'_> {
    fn branch(&self, code: &mut Code<'_>, index: usize) -> Check<usize> {
        let site = &code.function.declaration;
        code.load(self.matched, site)?;
        if self.owned {
            let (_, mut test) = code.expression(1, BOOL, site)?;
            let tag = ValueType::Record {
                record: self.record,
            };
            let source = test.slot("$owned", tag)?;
            test.load(source, site)?;
            test.read(tag, site)?;
            test.compare_tag(self.record, index, true)?;
            let value = test.store("$owned", BOOL, site)?;
            test.load(value, site)?;
            test.finish()?;
        } else {
            code.compare_tag(self.record, index, false)?;
        }
        match code.next(site)? {
            Op::JumpIfFalse(to) => Ok(*to),
            _ => Err("missing VM dispatch branch"),
        }
    }

    fn captures<'a>(
        &self,
        code: &mut Code<'a>,
        candidate: &owners::Candidate<'_>,
    ) -> Check<Vec<Capture<'a>>> {
        let definition = code
            .image
            .records
            .get(self.record)
            .ok_or("unknown VM dispatch tag")?;
        let tag = ValueType::Record {
            record: self.record,
        };
        let mut captures = Vec::with_capacity(candidate.types.len());
        for (i, &ty) in candidate.types.iter().enumerate() {
            let field_id = candidate.first_field + i;
            let span = code.origin()?;
            let field = definition
                .field_span(field_id)
                .ok_or("missing VM capture field")?;
            if span.is_empty()
                || span.start != field.start
                || span.end >= field.end
                || !field.contains(span)
            {
                return Err("invalid VM capture origin");
            }
            code.load(self.matched, span)?;
            if self.owned {
                let (_, mut helper) = code.expression(1, ty, span)?;
                let source = helper.slot("$owned", tag)?;
                helper.load(source, span)?;
                helper.read(tag, span)?;
                helper.field(self.record, field_id, span)?;
                let copy = helper.copy(ty, span)?;
                helper.load(copy, span)?;
                helper.finish()?;
            } else {
                code.field(self.record, field_id, span)?;
            }
            let slot = code.store(&format!("$capture_{i}"), ty, span)?;
            captures.push(Capture { ty, span, slot });
        }
        Ok(captures)
    }

    fn arm(&self, code: &mut Code<'_>, candidate: &owners::Candidate<'_>) -> Check<Option<usize>> {
        let site = &code.function.declaration;
        let captures = self.captures(code, candidate)?;
        let mut checked_wrapper = None;
        let target = if self.owned && self.args.is_empty() {
            for capture in &captures {
                code.load(capture.slot, capture.span)?;
            }
            let (id, mut helper) = code.expression(captures.len(), self.result, site)?;
            for capture in &captures {
                helper.slot("$owned", capture.ty)?;
            }
            let target = forward(&mut helper, &captures, self.args, true)?;
            let slot = helper.store("$owned", self.result, site)?;
            helper.load(slot, site)?;
            helper.finish()?;
            if !captures.is_empty() {
                checked_wrapper = Some(id);
            }
            target
        } else {
            forward(code, &captures, self.args, self.owned)?
        };
        if target.helper.is_some()
            || target.name != candidate.name
            || (target.is_const && records::closure_name(candidate.name))
            || target.result != Some(self.result)
            || target.parameter_count != captures.len() + self.args.len()
            || target
                .body
                .slots
                .iter()
                .zip(candidate.types.iter().chain(self.args))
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

        if self.owned {
            let output = code.store("$owned", self.result, site)?;
            if self.strings {
                // The arm owns its projected strings. Every arm also releases
                // both copies of the tag, even if this candidate took no strings.
                for capture in captures.iter().rev() {
                    if capture.ty == STRING {
                        code.load(capture.slot, capture.span)?;
                        if !matches!(code.next(capture.span)?, Op::Release) {
                            return Err("missing VM capture release");
                        }
                    }
                }
                code.manager(self.matched, Helper::Release, site)?;
                code.manager(0, Helper::Release, site)?;
            }
            code.load(output, site)?;
        }
        code.return_value()?;
        Ok(checked_wrapper)
    }
}

pub(super) fn check(
    f: &Procedure,
    params: &[ValueType],
    image: &VmImage,
    ownership_lowered: bool,
) -> Check<Vec<usize>> {
    let [tag @ ValueType::Record { record }, args @ ..] = params else {
        return Err("missing VM dispatch tag");
    };
    let result = f.result.ok_or("missing VM dispatch result")?;
    let candidates = owners::check_dispatch(params, f.result, &image.records)?;
    let strings = candidates.iter().any(|c| c.types.contains(&STRING));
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
    let call = Invocation {
        record: *record,
        matched,
        args,
        result,
        owned: ownership_lowered,
        strings,
    };
    let mut wrappers = Vec::new();
    for (index, candidate) in candidates.iter().enumerate() {
        let next = if index + 1 < candidates.len() {
            Some(call.branch(&mut code, index)?)
        } else {
            None
        };
        wrappers.extend(call.arm(&mut code, candidate)?);
        // A failed test skips the whole arm, including its return and cleanup.
        if next.is_some_and(|to| to != f.body.instructions.len() - code.steps.len()) {
            return Err("wrong VM dispatch branch target");
        }
    }
    code.end()?;
    Ok(wrappers)
}
