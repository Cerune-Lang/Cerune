//! A conversion can branch around the finite checks or loop while removing
//! trailing zeros. Match each expression and both destinations of each branch.
use super::*;
use crate::types::NumericType;
use std::ops::Range;

// Logical expressions have their own jumps. Find the instruction that consumes
// the expression, then verify every operand back to the previous statement.
fn after(steps: &[Step], start: usize, expr: &Expr) -> Result<usize, &'static str> {
    (start..steps.len())
        .find(|&i| {
            matches!(
                steps[i].op,
                Op::CaptureCheck(_) | Op::JumpIfFalse(_) | Op::Store(_) | Op::Assign(_)
            )
        })
        .filter(|&end| predicate(steps, end, expr) == Some(start))
        .ok_or("invalid VM precision expression")
}

impl Guard<'_> {
    pub(super) fn precision(
        &self,
        pc: usize,
        input: &Parameter,
        to: Scalar,
        checked: &mut Checked,
        verified: &mut HashSet<usize>,
    ) -> Result<Range<usize>, &'static str> {
        use crate::runtime::FailureCode::*;
        use aggregates::PrecisionChecks::*;

        let steps = &self.body.instructions[..self.target - 1];
        // The first failure tests NaN before storing the bias, or an odd
        // significand after storing the input. Widening has no temporary.
        let scratch = |store: usize, name: &str| {
            let Op::Store(slot) = steps[store].op else {
                return Err("missing VM precision temporary");
            };
            if !self.body.slots.get(slot).is_some_and(|s| {
                s.name == name && s.mutable && !s.borrowed && s.ty.ir() == input.ty
            }) {
                return Err("invalid VM precision temporary");
            }
            Ok(BindingId(slot))
        };
        let store = |i: &usize| matches!(steps[*i].op, Op::Store(_));
        let (slot, declaration) = match input.ty {
            crate::ir::Type::F64 => {
                let at = (pc..steps.len()).find(store).ok_or("missing VM bias")?;
                (scratch(at, "$bias")?, at)
            }
            crate::ir::Type::Integer(_) => {
                let at = (0..pc).rev().find(store).ok_or("missing VM significand")?;
                (scratch(at, "$significand")?, at)
            }
            _ => (BindingId(0), 0),
        };
        let to = match to {
            Scalar::F32 => NumericType::F32,
            Scalar::F64 => NumericType::F64,
            _ => return Err("invalid VM precision target"),
        };
        let expressions = aggregates::precision_checks(input, to, slot, Span::empty(0))
            .ok_or("invalid VM precision conversion")?;
        match expressions {
            Widen { nan } => {
                let start = predicate(steps, pc, &nan).ok_or("invalid VM NaN check")?;
                let end = self.failure(pc, ConversionNaN, checked)?;
                Ok(start..end)
            }
            Narrow {
                nan,
                infinite,
                outside,
                scaled,
                subnormal,
                fixed,
                inexact,
            } => {
                let start = predicate(steps, pc, &nan).ok_or("invalid VM NaN check")?;
                let next = self.failure(pc, ConversionNaN, checked)?;
                let test = after(steps, next, &infinite)?;
                let finite = test + 2;
                let range = after(steps, finite, &outside)?;
                let scale = self.failure(range, ConversionOutOfRange, checked)?;
                if after(steps, scale, &scaled)? != declaration {
                    return Err("invalid VM bias initializer");
                }
                let small = after(steps, declaration + 1, &subnormal)?;
                let assign = after(steps, small + 1, &fixed)?;
                let check = after(steps, assign + 1, &inexact)?;
                let end = self.failure(check, ConversionInexact, checked)?;
                if !matches!(steps[test].op, Op::CaptureCheck(to) if to == finite)
                    || !matches!(steps[test + 1].op, Op::Jump(to) if to == end)
                    || !matches!(steps[small].op, Op::CaptureCheck(to) if to == assign + 1)
                    || !matches!(steps[assign].op, Op::Assign(i) if i == slot.0)
                {
                    return Err("invalid VM precision branch or bias assignment");
                }
                checked.checks.extend([test, test + 1, small]);
                Ok(start..end)
            }
            Integer {
                original,
                large,
                odd,
                half,
            } => {
                let start = predicate(steps, declaration, &original)
                    .ok_or("invalid VM significand initializer")?;
                let head = declaration + 1;
                let test = after(steps, head, &large)?;
                if predicate(steps, pc, &odd) != Some(test + 1) {
                    return Err("invalid VM significand remainder check");
                }
                let update = self.failure(pc, ConversionInexact, checked)?;
                let assign = after(steps, update, &half)?;
                let end = assign + 2;
                if !matches!(steps[test].op, Op::JumpIfFalse(to) if to == end)
                    || steps[test].if_condition.is_some()
                    || !matches!(steps[assign].op, Op::Assign(i) if i == slot.0)
                    || !matches!(steps.get(assign + 1).map(|s| &s.op), Some(Op::Jump(to)) if *to == head)
                {
                    return Err("invalid VM significand loop");
                }
                // The two matched expressions compute a remainder and a quotient
                // with divisor two. Neither needs its own arithmetic guard.
                verified.extend(test + 1..pc);
                verified.extend(update..assign);
                checked.checks.extend([test, assign + 1]);
                Ok(start..end)
            }
        }
    }
}
