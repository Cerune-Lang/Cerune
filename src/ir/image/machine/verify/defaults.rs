//! Field defaults use the field's source. A verified dispatch and its nullary
//! result helper can read captures at sites in the closure's source file.
//! All other instructions use the current function's source file.
use super::super::{Body, FieldSlot};
use super::{Op, State, logical, records};

pub(super) fn check(
    body: &Body,
    records: &[records::Record],
    states: &[Option<State>],
    logical: &[logical::Position],
    file: usize,
    checked_dispatch: bool,
) -> Result<(), &'static str> {
    // Constructors are emitted after their operands. Inner defaults have
    // therefore already been checked when an outer constructor consumes them.
    let steps = &body.instructions;
    let mut owner = vec![None; steps.len()];
    for (pc, step) in steps.iter().enumerate() {
        let Op::Construct { record, fields, .. } = &step.op else {
            continue;
        };
        let def = records::get(records, *record)?;
        if !fields.iter().any(|s| def.default_span(s.id()).is_some()) {
            continue;
        }
        let mut end = pc;
        let mut depth = states[pc]
            .as_ref()
            .ok_or("unreachable constructor")?
            .stack
            .len();
        for field in fields.iter().rev() {
            depth = depth.checked_sub(1).ok_or("missing VM field operand")?;
            // Find the start of this operand, skipping the internal paths
            // of a short circuit that also start at this stack depth.
            let start = (0..end)
                .rev()
                .find(|&i| {
                    logical[i].parent == logical[pc].parent
                        && states[i].as_ref().is_some_and(|s| s.stack.len() == depth)
                })
                .ok_or("missing VM field expression")?;
            let root = logical[end].result.unwrap_or(end - 1);
            let origin = steps[root]
                .origin
                .as_ref()
                .ok_or("missing VM field origin")?;
            let FieldSlot::Default { default } = field else {
                if matches!(field, FieldSlot::Explicit(_))
                    && !step
                        .origin
                        .as_ref()
                        .is_some_and(|(_, range)| range.contains(&origin.1))
                {
                    return Err("explicit VM field outside constructor");
                }
                end = start;
                continue;
            };
            let span = def
                .default_span(*default)
                .ok_or("unknown VM field default")?;
            if root < start || &origin.1 != span {
                return Err("wrong VM field default expression");
            }
            for i in start..end {
                if owner[i].is_some() {
                    continue;
                }
                if !steps[i]
                    .origin
                    .as_ref()
                    .is_some_and(|(_, origin)| span.contains(origin))
                {
                    return Err("VM operand outside field default");
                }
                owner[i] = Some(pc);
            }
            end = start;
        }
    }
    if owner.iter().any(Option::is_some) {
        temporaries(body, states, &mut owner)?;
    }
    for (pc, step) in steps.iter().enumerate() {
        if !checked_dispatch
            && owner[pc].is_none()
            && step
                .origin
                .as_ref()
                .is_some_and(|(_, s)| s.file_id() != file)
        {
            return Err("VM instruction outside function source");
        }
        if let Some(end) = logical[pc].default_before
            && owner[pc].is_none_or(|constructor| constructor >= end)
        {
            return Err("invalid short circuit operand position");
        }
    }
    Ok(())
}

// A field default may arrive through a chain of immutable loads. Walk
// backwards from proven default operands through their unique stores. A
// store takes the result of one expression starting with an empty stack.
fn temporaries(
    body: &Body,
    states: &[Option<State>],
    owner: &mut [Option<usize>],
) -> Result<(), &'static str> {
    let steps = &body.instructions;
    let origin = |i: usize| steps[i].origin.as_ref().map(|(_, s)| s);
    let mut stores = vec![None; body.slots.len()];
    for (i, step) in steps.iter().enumerate() {
        if let Op::Store(s) | Op::Borrow(s) = step.op {
            let slot = &body.slots[s];
            if !slot.mutable && records::temporary(&slot.name) {
                stores[s] = Some(i);
            }
        }
    }
    for i in (0..steps.len()).rev() {
        let (Some(constructor), Op::Load(s), Some(span)) = (owner[i], &steps[i].op, origin(i))
        else {
            continue;
        };
        let store = stores[*s].ok_or("field default reads a local slot")?;
        if store >= i || origin(store) != Some(span) {
            return Err("invalid VM default temporary");
        }
        let start = (0..store)
            .rev()
            .find(|&j| states[j].as_ref().is_some_and(|s| s.stack.is_empty()))
            .ok_or("missing VM default temporary value")?;
        for (step, slot) in steps[start..=store].iter().zip(&mut owner[start..=store]) {
            if slot.is_none() {
                if !step.origin.as_ref().is_some_and(|(_, s)| span.contains(s)) {
                    return Err("VM instruction outside default temporary");
                }
                *slot = Some(constructor);
            }
        }
    }
    // Release the exact string used in a checked temporary.
    for (i, pair) in steps.windows(2).enumerate() {
        if let (Op::Load(s), Op::Release | Op::Retain) = (&pair[0].op, &pair[1].op)
            && let Some(store) = stores[*s]
            && owner[store].is_some()
            && origin(store) == origin(i)
            && origin(i) == origin(i + 1)
        {
            owner[i] = owner[store];
            owner[i + 1] = owner[store];
        }
    }
    Ok(())
}
