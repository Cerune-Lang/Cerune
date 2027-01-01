//! Compare generated checks with the operand slots used by the
//! protected instruction. The saved instructions still perform every check.
use super::super::super::{BinaryOp, IntegerType};
use super::*;
use crate::{
    ir::{BindingId, Expr, ExprKind, LogicalOp, Parameter, aggregates},
    source::Span,
};

mod arrays;
mod precision;

fn binary(op: &Op) -> Option<(BinaryOp, Scalar)> {
    Some(match *op {
        Op::Add(ty) => (BinaryOp::Add, ty),
        Op::LessI64 => (BinaryOp::Less, Scalar::I64),
        Op::Less(ty) => (BinaryOp::Less, ty),
        Op::Binary { operator, ty } => (operator, ty),
        _ => return None,
    })
}

fn arithmetic(op: &Op) -> bool {
    use BinaryOp::*;
    matches!(
        op,
        Op::Index(_) | Op::DynamicIndex(_) | Op::Negate(Scalar::Integer(_))
    ) || matches!(op, Op::ConvertNumeric { from, to, mode }
            if attempt::conversion_needs_check(*from, *to, *mode))
        || matches!(op, Op::ConvertInteger{from:Scalar::Integer(a),to:Scalar::Integer(b)}
            if a.minimum() < b.minimum() || a.maximum() > b.maximum())
        || matches!(
            binary(op),
            Some((
                Add | Subtract | Multiply | Divide | Remainder | ShiftLeft | ShiftRight,
                Scalar::Integer(_)
            ))
        )
}

// Read one generated expression backwards from the branch consuming it.
// Recursion follows only the predicates built by the compiler.
fn predicate(steps: &[Step], end: usize, expr: &Expr) -> Option<usize> {
    let pc = end.checked_sub(1)?;
    match &expr.kind {
        ExprKind::Variable { id, .. } if matches!(steps[pc].op,Op::Load(i) if i==id.0) => Some(pc),
        ExprKind::ArrayLength { value }
            if matches!(steps[pc].op,
            Op::DynamicLength(dynamic) if (ValueType::Dynamic { dynamic }).ir() == value.ty) =>
        {
            predicate(steps, pc, value)
        }
        ExprKind::Integer(value) => match steps[pc].op {
            Op::I64(n) if i128::from(n) == *value && expr.ty == Scalar::I64.ir() => Some(pc),
            Op::Integer(n) if n.value == *value && n.ty.ir() == expr.ty => Some(pc),
            _ => None,
        },
        ExprKind::Float { text } => match steps[pc].op {
            Op::F32Bits(n)
                if expr.ty == Scalar::F32.ir() && n == text.parse::<f32>().ok()?.to_bits() =>
            {
                Some(pc)
            }
            Op::F64Bits(n)
                if expr.ty == Scalar::F64.ir() && n == text.parse::<f64>().ok()?.to_bits() =>
            {
                Some(pc)
            }
            _ => None,
        },
        ExprKind::Unary {
            op: crate::ir::UnaryOp::Negate,
            value,
        } if matches!(steps[pc].op, Op::Negate(ty) if ty.ir() == expr.ty) => {
            predicate(steps, pc, value)
        }
        ExprKind::ConvertNumeric {
            from,
            to,
            mode,
            value,
            ..
        } if matches!(steps[pc].op, Op::ConvertNumeric { from: a, to: b, mode: m }
                if a == Scalar::from(*from) && b == Scalar::from(*to) && m == *mode) =>
        {
            predicate(steps, pc, value)
        }
        ExprKind::Binary { op, left, right }
            if binary(&steps[pc].op) == Some((*op, Scalar::from_ir(&left.ty).ok()?)) =>
        {
            predicate(steps, predicate(steps, pc, right)?, left)
        }
        ExprKind::Logical {
            op: LogicalOp::And,
            left,
            right,
        } => {
            let test = predicate(steps, pc.checked_sub(1)?, right)?.checked_sub(1)?;
            if !matches!(steps[test].op,Op::AndThen(to) if to==pc) {
                return None;
            }
            predicate(steps, test, left)
        }
        ExprKind::Logical {
            op: LogicalOp::Or,
            left,
            right,
        } => {
            let first = predicate(steps, end, right)?;
            let test = first.checked_sub(3)?;
            if !matches!(steps[test].op,Op::OrElse(to) if to==first)
                || !matches!(steps[first-1].op,Op::Jump(to) if to==end)
            {
                return None;
            }
            predicate(steps, test, left)
        }
        _ => None,
    }
}

fn operand(body: &Body, pc: usize, ty: impl Into<ValueType>) -> Result<Parameter, &'static str> {
    let ty = ty.into();
    let Op::Load(slot) = body.instructions[pc].op else {
        return Err("missing VM checked operand");
    };
    if !body
        .slots
        .get(slot)
        .is_some_and(|s| s.name == "$operand" && s.ty == ty && !s.mutable)
    {
        return Err("invalid VM checked operand");
    }
    Ok(Parameter {
        borrow: None,
        id: BindingId(slot),
        name: String::new(),
        ty: ty.ir(),
        span: Span::empty(0),
    })
}

// Reject other operations that could raise a recoverable stop if a check were removed.
fn unsupported(op: &Op) -> bool {
    matches!(
        *op,
        Op::StringIndex
            | Op::IndexCheck
            | Op::RangeCheck
            | Op::CheckElement(_)
            | Op::CheckPath { .. }
    )
}

struct Guard<'a> {
    body: &'a Body,
    target: usize,
    node: usize,
    stop: usize,
    output: usize,
}

impl Guard<'_> {
    // On failure return Err(Stop), otherwise branch to the next instruction.
    // The record verifier also checks the zero payload and Stop's source range.
    fn failure(
        &self,
        test: usize,
        reason: crate::runtime::FailureCode,
        checked: &mut Checked,
    ) -> Result<usize, &'static str> {
        let steps = &self.body.instructions;
        let begin = cleanup(steps, test + 1, checked)?;
        let offset = if matches!(steps.get(begin+3).map(|s| &s.op), Some(Op::Array(a)) if ValueType::Array(*a).is_window())
        {
            2
        } else {
            0
        };
        let tag = begin + offset;
        let end = tag + 10;
        if end > self.target
            || !matches!(steps[test].op,Op::CaptureCheck(to) if to==end)
            || !matches!(steps[begin].op, Op::I64(1))
            || !matches!(&steps[tag+2].op,Op::String(s) if s==reason.name())
            || !matches!(steps[tag+3].op,Op::Integer(i) if i.ty==Scalar::Integer(IntegerType::U64)&&i.value==self.node as i128)
            || !generated(&steps[tag + 7], self.stop, 5)
            || !generated(&steps[tag + 8], self.output, 3)
            || !matches!(steps[tag + 9].op, Op::Return(true))
            || !same(&steps[begin..end], site(&steps[test])?)
        {
            return Err("invalid VM stop return");
        }
        checked.checks.insert(test);
        checked.constructors.extend([tag + 7, tag + 8]);
        checked.returns.insert(tag + 9);
        Ok(end)
    }
}

fn conversion_mode(
    steps: &[Step],
    mut start: usize,
    flag: usize,
    checked: &mut Checked,
) -> Result<(usize, usize), &'static str> {
    start = start.checked_sub(2).ok_or("missing VM conversion mode")?;
    let Op::CaptureCheck(to) = steps[start + 1].op else {
        return Err("missing VM conversion mode branch");
    };
    if !matches!(steps[start].op, Op::Load(i) if i == flag) {
        return Err("invalid VM conversion mode");
    }
    checked.checks.insert(start + 1);
    Ok((start, to))
}

fn check_gap(steps: &[Step]) -> Result<(), &'static str> {
    if steps.iter().any(|s| {
        matches!(
            s.op,
            Op::Call { .. }
                | Op::Jump(_)
                | Op::JumpIfFalse(_)
                | Op::CaptureCheck(_)
                | Op::AndThen(_)
                | Op::OrElse(_)
                | Op::For(_)
                | Op::Break(_)
                | Op::Continue(_)
                | Op::Return(_)
                | Op::Print(_)
                | Op::Write { .. }
                | Op::Flush
                | Op::Assign(_)
        )
    }) {
        return Err("control transfer between VM check and operation");
    }
    Ok(())
}

pub(super) fn inspect(
    body: &Body,
    procedure: &Procedure,
    mode: Option<usize>,
    output: usize,
    stop: usize,
    logical: &mut [logical::Position],
    checked: &mut Checked,
) -> Result<(), &'static str> {
    let steps = &body.instructions;
    if procedure.helper == Some(Helper::SliceView) {
        return arrays::slice(procedure, output, stop, logical, checked);
    }
    let mut verified = HashSet::new();
    if let Some(flag) = mode
        && steps.iter().any(|s| matches!(s.op, Op::IndexCheck))
    {
        arrays::writes(body, flag, output, stop, logical, checked, &mut verified)?;
    }
    if steps
        .iter()
        .enumerate()
        .any(|(pc, s)| unsupported(&s.op) && !verified.contains(&pc))
    {
        return Err("unsupported protected VM operation");
    }
    let operations: HashMap<_, _> = steps
        .iter()
        .enumerate()
        .filter_map(|(i, s)| arithmetic(&s.op).then_some((s.origin.as_ref()?.0, i)))
        .collect();
    for (pc, step) in steps.iter().enumerate() {
        if !matches!(step.op, Op::CaptureCheck(_)) || checked.checks.contains(&pc) {
            continue;
        }
        // A failed read on the right side of a write releases the local
        // array before constructing Err. Guard::failure verifies that return.
        let begin = cleanup_end(steps, pc + 1, checked)?;
        let Some([code, node]) = steps.get(begin + 2..begin + 4) else {
            continue;
        };
        let Op::String(_) = code.op else { continue };
        let Op::Integer(n) = node.op else {
            return Err("missing VM stop node");
        };
        let node = usize::try_from(n.value).map_err(|_| "invalid VM stop node")?;
        let target = operations
            .get(&node)
            .copied()
            .filter(|&i| i >= begin + 10)
            .ok_or("missing VM guarded instruction")?;
        let span = site(&steps[target])?;
        let guard = Guard {
            body,
            target,
            node,
            stop,
            output,
        };
        if let Op::ConvertNumeric {
            from,
            to: to @ (Scalar::F32 | Scalar::F64),
            mode: crate::types::ConversionMode::Exact,
        } = steps[target].op
        {
            let first = target - 1;
            let x = operand(body, first, from)?;
            let mut group = guard.precision(pc, &x, to, checked, &mut verified)?;
            if let Some(flag) = mode {
                let (start, exit) = conversion_mode(steps, group.start, flag, checked)?;
                if exit != group.end {
                    return Err("invalid VM conversion guard exit");
                }
                group.start = start;
            }
            if group.end > first
                || !same(&steps[group.clone()], span)
                || !same(&steps[first..target], span)
                || !verified.insert(target)
            {
                return Err("invalid VM precision check origin");
            }
            checked.interior.extend(group.start + 1..=target);
            for position in &mut logical[group.clone()] {
                position.default_before = None;
            }
            check_gap(&steps[group.end..first])?;
            continue;
        }
        let (first, checks) = match &steps[target].op {
            Op::ConvertInteger {
                from,
                to: Scalar::Integer(to),
            } => {
                let x = operand(body, target - 1, *from)?;
                (
                    target - 1,
                    aggregates::integer_conversion_checks(&x, *to, Span::empty(0)),
                )
            }
            Op::Index(_) | Op::DynamicIndex(_) => {
                let ty = match steps[target].op {
                    Op::Index(array) => ValueType::Array(array),
                    Op::DynamicIndex(dynamic) => ValueType::Dynamic { dynamic },
                    _ => unreachable!(),
                };
                let base = operand(body, target - 2, ty)?;
                let index = operand(body, target - 1, Scalar::I64)?;
                if base.id.0 >= index.id.0 {
                    return Err("invalid protected VM index operands");
                }
                (
                    target - 2,
                    vec![aggregates::index_check(&base, &index, Span::empty(0))],
                )
            }
            Op::ConvertNumeric {
                from: from @ (Scalar::F32 | Scalar::F64),
                to: Scalar::Integer(to),
                mode,
            } => {
                let x = operand(body, target - 1, *from)?;
                (
                    target - 1,
                    aggregates::float_integer_checks(&x, *to, *mode, Span::empty(0)),
                )
            }
            Op::Negate(ty) => {
                let x = operand(body, target - 1, *ty)?;
                let check = aggregates::negation_check(&x, Span::empty(0))
                    .ok_or("invalid VM guarded negation")?;
                (target - 1, vec![check])
            }
            op => {
                let (op, ty) = binary(op).ok_or("unexpected VM guarded instruction")?;
                let a = operand(body, target - 2, ty)?;
                let b = operand(body, target - 1, ty)?;
                if a.id.0 >= b.id.0 {
                    return Err("invalid VM arithmetic operand order");
                }
                (
                    target - 2,
                    aggregates::integer_checks(op, &a, &b, Span::empty(0)),
                )
            }
        };
        if !same(&steps[first..target], span) || !verified.insert(target) {
            return Err("invalid VM arithmetic operand origin");
        }
        let grouped = matches!(steps[target].op, Op::ConvertNumeric { .. });
        let mut group_exit = None;
        let mut previous = None;
        let mut test = pc;
        for (condition, reason) in checks {
            if let Some(end) = previous {
                test = (end..target)
                    .find(|&i| matches!(steps[i].op, Op::CaptureCheck(_)))
                    .ok_or("missing VM arithmetic check")?;
            }
            let end = guard.failure(test, reason, checked)?;
            if end > first {
                return Err("invalid VM stop return");
            }
            let mut start = predicate(
                steps,
                test.checked_sub(if mode.is_some() && !grouped { 2 } else { 0 })
                    .ok_or("missing VM stop mode")?,
                &condition,
            )
            .ok_or("invalid VM arithmetic guard")?;
            if let Some(flag) = mode
                && grouped
                && previous.is_none()
            {
                let (begin, exit) = conversion_mode(steps, start, flag, checked)?;
                start = begin;
                group_exit = Some(exit);
            } else if let Some(flag) = mode
                && !grouped
            {
                start = start.checked_sub(2).ok_or("missing VM stop mode")?;
                if !matches!(steps[start].op,Op::Load(i) if i==flag)
                    || !matches!(steps[start+1].op,Op::AndThen(to) if to==test-1)
                {
                    return Err("invalid VM arithmetic guard mode");
                }
            }
            // The condition identifies the operation. failure() checks the
            // matching Stop and the release at the array declaration site.
            if previous.is_some_and(|end| start != end) || !same(&steps[start..=test], span) {
                return Err("invalid VM guard order or origin");
            }
            if previous.is_none() {
                checked.interior.extend(start + 1..=target);
            }
            // A generated check uses the same source span on both sides of
            // each short circuit. Its matched operands cannot be field defaults.
            for (i, p) in logical.iter_mut().enumerate().take(test).skip(start) {
                p.default_before = None;
                verified.insert(i);
            }
            previous = Some(end);
        }
        let last = previous.ok_or("missing VM arithmetic check")?;
        if group_exit.is_some_and(|to| to != last) {
            return Err("invalid VM conversion guard exit");
        }
        check_gap(&steps[last..first])?;
    }
    if steps
        .iter()
        .enumerate()
        .any(|(i, s)| arithmetic(&s.op) && !verified.contains(&i))
    {
        return Err("missing VM arithmetic guard");
    }
    Ok(())
}
