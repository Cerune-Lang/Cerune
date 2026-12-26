//! Check initialization before the general stack walk. Only validated
//! loop edges and enum copy branches may jump within a construction.
use super::super::{BinaryOp, Body, Helper, Op, Procedure, Scalar, VmImage};
use super::copies::Copies;
use std::collections::HashSet;

fn retains(op: &Op, functions: &[Procedure]) -> bool {
    match op {
        Op::Retain => true,
        Op::Call {
            function,
            arguments: 1,
        } => functions
            .get(*function)
            .is_some_and(|f| f.helper == Some(Helper::Retain)),
        _ => false,
    }
}

pub(super) fn check(
    b: &Body,
    functions: &[Procedure],
    copies: &Copies,
) -> Result<(), &'static str> {
    let mut writes = 0;
    let ops = b.instructions.iter().map(|s| &s.op).collect::<Vec<_>>();
    // Validate inner copies first. An outer loop may contain an entire
    // validated row construction, never an isolated jump or initialization.
    let mut ends = vec![None; ops.len()];
    for (pc, op) in ops.iter().enumerate().rev() {
        match op {
            Op::LastOwner | Op::RetainArray | Op::FreeArray => {
                return Err("array management outside manager");
            }
            Op::Initialize => writes += 1,
            Op::OpenSlot => writes -= 1,
            Op::Allocate(_) => {
                let (end, count) = allocation(b, &ops, pc, &ends, functions, copies)?;
                ends[pc] = Some(end);
                writes -= count;
            }
            _ => {}
        }
    }
    for (pc, op) in ops.iter().enumerate() {
        if matches!(op, Op::OpenSlot) {
            push(b, &ops, pc, &ends, functions, copies)?;
        }
    }
    if writes != 0 {
        return Err("unpaired VM array initialization");
    }
    Ok(())
}

fn allocation(
    b: &Body,
    ops: &[&Op],
    pc: usize,
    ends: &[Option<usize>],
    functions: &[Procedure],
    copies: &Copies,
) -> Result<(usize, i32), &'static str> {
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
    let mut allowed = vec![pc + 7, *exit - 1];
    item(body, *dst, pc + 8, ends, functions, copies, &mut allowed)?;
    let mut end = *exit;
    if append {
        let tail = &ops[end..];
        let last = tail
            .windows(3)
            .position(|ops| matches!(ops, [Op::Load(s), Op::Load(_), Op::Initialize] if s == dst))
            .map(|i| i + 2)
            .ok_or("missing VM append element")?;
        item(
            &tail[..=last],
            *dst,
            end,
            ends,
            functions,
            copies,
            &mut allowed,
        )?;
        end += last + 1;
    }
    reject_incoming(ops, start..end, &allowed)?;
    Ok((end, if append { 2 } else { 1 }))
}

// Match the entire push, including the copy (and string retain) made
// only when the length check succeeds. No jump may skip the check.
fn push(
    b: &Body,
    ops: &[&Op],
    pc: usize,
    ends: &[Option<usize>],
    functions: &[Procedure],
    copies: &Copies,
) -> Result<(), &'static str> {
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
    let guard = before
        .iter()
        .rposition(|op| matches!(op, Op::JumpIfFalse(to) if *to == pc + 4))
        .ok_or("missing VM push test")?;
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
    ] = &before[..=guard]
    else {
        return Err("missing VM push guard");
    };
    let mut allowed = Vec::new();
    let copy = &before[guard + 1..];
    // The enum temporary is mutable only during its exhaustive tag dispatch.
    let enum_copy = copies.seeds.get(&(guard + 4)) == Some(&before.len());
    let copied = match copy {
        [Op::Load(_), Op::Borrow(_), Op::Load(_), Op::Store(s), ..] if enum_copy => {
            initializer_steps(copy, guard + 1, ends, functions, copies, &mut allowed)?;
            s
        }
        [Op::Load(_), Op::Store(s)] => s,
        [Op::Load(_), Op::Store(s), Op::Load(t), op] if s == t && retains(op, functions) => s,
        [
            Op::Load(_),
            Op::Borrow(row),
            Op::Load(x),
            Op::DynamicLength(_),
            Op::I64(0),
            Op::Load(y),
            Op::DynamicLength(_),
            Op::RangeCheck,
            Op::Load(z),
            Op::DynamicLength(_),
            Op::I64(0),
            Op::Binary {
                operator: BinaryOp::Subtract,
                ty: Scalar::I64,
            },
            Op::Store(_),
            Op::Load(_),
            Op::Allocate(_),
            Op::Store(s),
            loop_body @ ..,
        ] if row == x && row == y && row == z => {
            let allocation = before.len() - loop_body.len() - 2;
            if ends[allocation] != Some(before.len()) {
                return Err("incomplete VM push row");
            }
            // Only the previously validated row copy may branch inside a push.
            row_branches(&before[allocation..], allocation, copies, &mut allowed);
            s
        }
        _ => return Err("invalid VM push copy"),
    };
    let span = |at: usize| b.instructions[at].origin.as_ref().map(|(_, range)| range);
    if a != array
        || c != array
        || dst != array
        || copied != item
        || test != flag
        || *end != pc + 4
        || b.slots.get(*test).is_none_or(|s| s.mutable)
        || b.slots.get(*item).is_none_or(|s| s.mutable != enum_copy)
        || b.instructions[prefix.len() + 7].if_condition.is_none()
        || (3..=7).any(|i| span(prefix.len() + i) != span(pc))
        || span(pc) != span(pc + 3)
    {
        return Err("mismatched VM push guard");
    }
    reject_incoming(ops, prefix.len() + 1..*end, &allowed)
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

// The row's own allocation check has already verified these edges.
fn row_branches(ops: &[&Op], start: usize, copies: &Copies, allowed: &mut Vec<usize>) {
    for (i, op) in ops.iter().enumerate() {
        let pc = start + i;
        if matches!(op, Op::For(_) | Op::Jump(_)) || copies.arm_ends.contains_key(&pc) {
            allowed.push(pc);
        }
    }
}

fn item(
    ops: &[&Op],
    target: usize,
    start: usize,
    ends: &[Option<usize>],
    functions: &[Procedure],
    copies: &Copies,
    allowed: &mut Vec<usize>,
) -> Result<(), &'static str> {
    let [steps @ .., Op::Load(dst), Op::Load(value), Op::Initialize] = ops else {
        return Err("missing VM array element");
    };
    if *dst != target
        || *value == target
        || steps
            .iter()
            .any(|op| matches!(op,Op::Load(s) if *s == target))
    {
        return Err("invalid VM element initializer");
    }
    initializer_steps(steps, start, ends, functions, copies, allowed)
}

fn initializer_steps(
    steps: &[&Op],
    start: usize,
    ends: &[Option<usize>],
    functions: &[Procedure],
    copies: &Copies,
    allowed: &mut Vec<usize>,
) -> Result<(), &'static str> {
    let mut i = 0;
    while i < steps.len() {
        match steps[i] {
            Op::Allocate(_) => {
                let end = ends[start + i].ok_or("missing VM row initializer")? - start;
                if end > steps.len() || i < 2 {
                    return Err("incomplete VM row initializer");
                }
                row_branches(&steps[i..end], start + i, copies, allowed);
                i = end;
            }
            // The verifier paired this comparison and jump with one generated
            // assignment. Its false edge must still land inside this element.
            Op::Binary {
                operator: BinaryOp::Equal,
                ty: Scalar::I64,
            } if copies
                .arm_ends
                .get(&(start + i + 1))
                .is_some_and(|&end| end <= start + steps.len()) =>
            {
                allowed.push(start + i + 1);
                i += 2;
            }
            Op::Assign(_) if i > 0 && copies.writes.contains_key(&(start + i - 1)) => i += 1,
            Op::Load(_)
            | Op::I64(_)
            | Op::Store(_)
            | Op::Borrow(_)
            | Op::Field { .. }
            | Op::Construct {
                has_base: false, ..
            }
            | Op::Index(_)
            | Op::DynamicIndex(_)
            | Op::DynamicLength(_)
            | Op::Length(_)
            | Op::RangeCheck
            | Op::Binary {
                operator: BinaryOp::Subtract,
                ty: Scalar::I64,
            }
            | Op::Add(Scalar::I64) => i += 1,
            op if retains(op, functions) => i += 1,
            _ => return Err("invalid VM element initializer"),
        }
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
