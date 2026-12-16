//! Follow string operands in lockstep with the existing typed stack verifier.
use super::super::{Body, Helper, Op, Owners, Procedure, Scalar, ValueType};

pub(super) fn initial(b: &Body, function: Option<&Procedure>) -> Result<Owners, &'static str> {
    let mut state = Owners::default();
    if b.slots
        .iter()
        .any(|s| matches!(s.ty, ValueType::Array(a) if a.element == Scalar::String))
    {
        return Err("string arrays require element ownership checks");
    }
    if let Some(f) = function {
        for (i, slot) in b.slots[..f.parameter_count].iter().enumerate() {
            if slot.ty == Scalar::String.into() {
                state.parameter(i, f.helper == Some(Helper::Expression));
            }
        }
        if f.helper == Some(Helper::Replace) {
            let ops = b.instructions.iter().map(|s| &s.op).collect::<Vec<_>>();
            if !matches!(
                ops.as_slice(),
                [Op::Load(0), Op::Release, Op::Load(1), Op::Return(true)]
            ) {
                return Err("invalid VM replacement body");
            }
        }
    }
    Ok(state)
}

pub(super) fn step(
    state: &mut Owners,
    op: &Op,
    b: &Body,
    functions: &[Procedure],
    helper: Option<usize>,
    result: Option<ValueType>,
) -> Result<(), &'static str> {
    if let Some(pending) = state.pending()
        && !matches!(op, Op::Load(s) if *s == pending)
        && !matches!(op, Op::Retain)
    {
        return Err("missing VM string retain");
    }
    match *op {
        Op::String(_) => state.literal(),
        Op::Load(s) | Op::Borrow(s) | Op::Store(s) | Op::Assign(s) => {
            let slot = b.slots.get(s).ok_or("invalid VM slot")?;
            if matches!(op, Op::Borrow(_)) && slot.mutable {
                return Err("mutable VM read binding");
            }
            if slot.ty == Scalar::String.into() {
                if matches!(op, Op::Load(_)) {
                    state.read(s)?;
                } else {
                    state.bind(s, matches!(op, Op::Borrow(_)))?;
                }
            }
        }
        Op::Concat => state.concat()?,
        Op::Release | Op::Retain => state.manage(matches!(op, Op::Retain))?,
        Op::StringEqual | Op::StringNotEqual => {
            state.inspect()?;
            state.inspect()?;
        }
        Op::Print(Scalar::String) | Op::ByteLength | Op::ByteAt => state.inspect()?,
        Op::Array(a) | Op::Index(a) | Op::Length(a) if a.element == Scalar::String => {
            return Err("unsupported string array operation");
        }
        Op::Call { function, .. } => {
            let f = functions.get(function).ok_or("unknown VM function")?;
            let count = f.body.slots[..f.parameter_count]
                .iter()
                .filter(|s| s.ty == Scalar::String.into())
                .count();
            state.call(
                helper,
                function,
                f.helper,
                count,
                f.result == Some(Scalar::String.into()),
            )?;
        }
        Op::Return(_) | Op::Halt => state.finish(result == Some(Scalar::String.into()))?,
        _ => {}
    }
    Ok(())
}

// Mark the interior of each lookup so a jump cannot bypass its checked
// conversion. A lowered temporary may survive the release of its input.
pub(super) fn index_interiors(body: &Body, owned: bool) -> Result<Vec<bool>, &'static str> {
    let steps = &body.instructions;
    let mut interior = vec![false; steps.len()];
    for (pc, s) in steps.iter().enumerate() {
        if matches!(s.op, Op::StringIndex) && !interior[pc] {
            return Err("missing string lookup");
        }
        if !matches!(s.op, Op::ByteAt) {
            continue;
        }
        let mut end = pc + 1;
        if owned && let Some(Op::Store(slot)) = steps.get(end).map(|i| &i.op) {
            if body.slots.get(*slot).is_none_or(|s| s.mutable)
                || steps
                    .iter()
                    .filter(|i| matches!(i.op, Op::Load(s) if s == *slot))
                    .count()
                    != 1
            {
                return Err("invalid VM byte temporary");
            }
            end += 1;
            while matches!(steps.get(end + 1).map(|i| &i.op), Some(Op::Release))
                && matches!(steps[end].op, Op::Load(_))
            {
                end += 2;
            }
            if !matches!(steps.get(end).map(|i| &i.op), Some(Op::Load(s)) if s == slot) {
                return Err("missing VM byte temporary");
            }
            end += 1;
        }
        let next = steps.get(end).ok_or("incomplete string index")?;
        if !matches!(next.op, Op::StringIndex)
            || s.origin.as_ref().map(|o| &o.1) != next.origin.as_ref().map(|o| &o.1)
        {
            return Err("invalid string index pair");
        }
        interior[pc + 1..=end].fill(true);
    }
    Ok(interior)
}
