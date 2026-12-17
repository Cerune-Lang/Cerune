//! Check initialization before the general stack walk. Only the loop's
//! back edge and exit may target the interior of a construction.
use super::super::{Body, Helper, Op, Scalar, VmImage};
use std::collections::HashSet;

pub(super) fn check(b: &Body) -> Result<(), &'static str> {
    let mut writes = 0;
    let ops = b.instructions.iter().map(|s| &s.op).collect::<Vec<_>>();
    for (pc, op) in ops.iter().enumerate() {
        match op {
            Op::LastOwner | Op::FreeArray => return Err("array cleanup outside manager"),
            Op::Initialize => writes += 1,
            Op::OpenSlot => {
                push(b, &ops, pc)?;
                writes -= 1;
            }
            Op::Allocate(_) => writes -= allocation(b, &ops, pc)?,
            _ => {}
        }
    }
    if writes != 0 {
        return Err("unpaired VM array initialization");
    }
    Ok(())
}

fn allocation(b: &Body, ops: &[&Op], pc: usize) -> Result<i32, &'static str> {
    let (start, count, append) = match &ops[..pc] {
        [.., Op::Store(a), Op::Load(c)] if a == c => (pc - 1, *c, false),
        [
            ..,
            Op::DynamicLength(_) | Op::I64(0..),
            Op::Store(a),
            Op::Load(c),
            Op::I64(1),
            Op::Add(Scalar::I64),
        ] if a == c => (pc - 3, *c, true),
        _ => return Err("invalid VM array count"),
    };
    let [
        Op::Store(dst),
        Op::I64(0),
        Op::Store(cursor),
        Op::Load(index),
        Op::Load(limit),
        Op::LessI64,
        Op::For(exit),
        ..,
    ] = &ops[pc + 1..]
    else {
        return Err("missing VM initialization loop");
    };
    if cursor != index
        || *limit != count
        || [count, *dst]
            .iter()
            .any(|s| b.slots.get(*s).is_none_or(|slot| slot.mutable))
    {
        return Err("invalid VM initialization limit");
    }
    let Some(
        [
            body @ ..,
            Op::Load(i),
            Op::I64(1),
            Op::Add(Scalar::I64),
            Op::Assign(j),
            Op::Jump(head),
        ],
    ) = ops.get(pc + 8..*exit)
    else {
        return Err("invalid VM initialization loop");
    };
    if i != cursor || j != cursor || *head != pc + 4 {
        return Err("invalid VM initialization step");
    }
    item(body, *dst)?;
    let mut end = *exit;
    if append {
        let tail = &ops[end..];
        let last = tail
            .iter()
            .position(|op| matches!(op, Op::Initialize))
            .ok_or("missing VM append element")?;
        item(&tail[..=last], *dst)?;
        end += last + 1;
    }
    reject_incoming(ops, start..end, &[pc + 7, *exit - 1])?;
    Ok(if append { 2 } else { 1 })
}

// Match the entire push, including the copy (and string retain) made
// only when the length check succeeds. No jump may skip the check.
fn push(b: &Body, ops: &[&Op], pc: usize) -> Result<(), &'static str> {
    let [
        Op::OpenSlot,
        Op::Load(dst),
        Op::Load(item),
        Op::Initialize,
        ..,
    ] = &ops[pc..]
    else {
        return Err("missing VM push initialization");
    };
    let [before @ .., Op::Load(array)] = &ops[..pc] else {
        return Err("missing VM push target");
    };
    let before = match before {
        [rest @ .., Op::Load(s), Op::Retain] if s == item => rest,
        _ => before,
    };
    let [
        prefix @ ..,
        Op::Load(a),
        Op::DynamicLength(_),
        Op::Load(c),
        Op::Capacity(_),
        Op::LessI64,
        Op::Store(test),
        Op::Load(flag),
        Op::JumpIfFalse(end),
        Op::Load(_),
        Op::Store(copied),
    ] = before
    else {
        return Err("missing VM push guard");
    };
    let span = |at: usize| b.instructions[at].origin.as_ref().map(|(_, range)| range);
    if a != array
        || c != array
        || dst != array
        || copied != item
        || test != flag
        || *end != pc + 4
        || b.slots.get(*test).is_none_or(|s| s.mutable)
        || b.slots.get(*item).is_none_or(|s| s.mutable)
        || b.instructions[prefix.len() + 7].if_condition.is_none()
        || (3..=7).any(|i| span(prefix.len() + i) != span(pc))
        || span(pc) != span(pc + 3)
    {
        return Err("mismatched VM push guard");
    }
    reject_incoming(ops, prefix.len() + 1..*end, &[])
}

fn reject_incoming(
    ops: &[&Op],
    interior: std::ops::Range<usize>,
    allowed: &[usize],
) -> Result<(), &'static str> {
    for (at, op) in ops.iter().enumerate() {
        if let Op::Jump(to)
        | Op::JumpIfFalse(to)
        | Op::For(to)
        | Op::Break(to)
        | Op::Continue(to)
        | Op::AndThen(to)
        | Op::OrElse(to) = op
            && interior.contains(to)
            && !allowed.contains(&at)
        {
            return Err("jump into VM array initialization");
        }
    }
    Ok(())
}

fn item(ops: &[&Op], target: usize) -> Result<(), &'static str> {
    let [steps @ .., Op::Load(dst), Op::Load(_), Op::Initialize] = ops else {
        return Err("missing VM array element");
    };
    if *dst != target
        || steps.iter().any(|op| match op {
            Op::Load(s) => *s == target,
            Op::I64(_)
            | Op::Store(_)
            | Op::Borrow(_)
            | Op::Index(_)
            | Op::DynamicIndex(_)
            | Op::Retain
            | Op::Add(Scalar::I64) => false,
            _ => true,
        })
    {
        return Err("invalid VM element initializer");
    }
    Ok(())
}

// Work back from the push to its borrow and through any expression helper
// captures. The stack walk has checked instruction operands and helper order.
pub(super) fn check_captures(image: &VmImage) -> Result<(), &'static str> {
    let mut required = vec![HashSet::<usize>::new(); image.functions.len()];
    let functions = image.functions.iter().enumerate();
    let captures = functions
        .clone()
        .rev()
        .filter(|(_, f)| f.helper == Some(Helper::Expression));
    let callers = functions.filter(|(_, f)| f.helper != Some(Helper::Expression));
    for current in captures.chain(callers).map(Some).chain([None]) {
        let body = current.map_or(&image.entry, |(_, f)| &f.body);
        let ops = body.instructions.iter().map(|i| &i.op).collect::<Vec<_>>();
        let mut writes = Vec::new();
        for (pc, op) in ops.iter().enumerate() {
            match op {
                Op::OpenSlot => {
                    let [.., Op::Load(alias)] = &ops[..pc] else {
                        return Err("missing VM push target");
                    };
                    let at = ops
                        .iter()
                        .position(|op| matches!(op, Op::Borrow(i) if i == alias))
                        .ok_or("missing VM push borrow")?;
                    let [.., Op::Load(src)] = &ops[..at] else {
                        return Err("missing VM push source");
                    };
                    reject_incoming(&ops, at..at + 1, &[])?;
                    writes.push(*src);
                }
                Op::Call {
                    function,
                    arguments,
                } if !required[*function].is_empty() => {
                    let start = pc.checked_sub(*arguments).ok_or("missing VM captures")?;
                    reject_incoming(&ops, start + 1..pc + 1, &[])?;
                    for (i, arg) in ops[start..pc].iter().enumerate() {
                        let Op::Load(src) = arg else {
                            return Err("expected captured variables for VM push");
                        };
                        if required[*function].contains(&i) {
                            writes.push(*src);
                        }
                    }
                }
                _ => {}
            }
        }
        for slot in writes {
            if body.slots[slot].mutable {
                continue;
            }
            let Some((id, _)) = current
                .filter(|(_, f)| f.helper == Some(Helper::Expression) && slot < f.parameter_count)
            else {
                return Err("VM push through immutable slot");
            };
            required[id].insert(slot);
        }
    }
    Ok(())
}
