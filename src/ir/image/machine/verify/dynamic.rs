//! Check initialization before the general stack walk. Only the loop's
//! back edge and exit may target the interior of a construction.
use super::super::{Body, Op, Scalar};

pub(super) fn check(b: &Body) -> Result<(), &'static str> {
    let mut writes = 0;
    let ops = b.instructions.iter().map(|s| &s.op).collect::<Vec<_>>();
    for (pc, op) in ops.iter().enumerate() {
        match op {
            Op::LastOwner | Op::FreeArray => return Err("array cleanup outside manager"),
            Op::Initialize => writes += 1,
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
    for (at, op) in ops.iter().enumerate() {
        if let Op::Jump(to)
        | Op::JumpIfFalse(to)
        | Op::For(to)
        | Op::Break(to)
        | Op::Continue(to)
        | Op::AndThen(to)
        | Op::OrElse(to) = op
            && (start..end).contains(to)
            && at != pc + 7
            && at != *exit - 1
        {
            return Err("jump into VM array initialization");
        }
    }
    Ok(if append { 2 } else { 1 })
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
