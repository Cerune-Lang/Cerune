//! Follow string and array operands in lockstep with the existing typed stack verifier.
use super::super::{Body, Helper, Op, Owners, Procedure, Scalar, ValueType};
use super::records::Layout;

pub(super) fn initial(
    b: &Body,
    function: Option<&Procedure>,
    functions: &[Procedure],
    layouts: &[Layout],
) -> Result<Owners, &'static str> {
    let mut state = Owners::default();
    if let Some(f) = function {
        for (i, slot) in b.slots[..f.parameter_count].iter().enumerate() {
            if slot.ty.managed(layouts) {
                state.parameter(i, slot.borrowed || f.helper.is_some_and(Helper::borrows));
            }
        }
        if f.helper == Some(Helper::Replace) {
            let ops = b.instructions.iter().map(|s| &s.op).collect::<Vec<_>>();
            let valid = match ops.as_slice() {
                [Op::Load(0), Op::Release, Op::Load(1), Op::Return(true)] => true,
                [
                    Op::Load(0),
                    Op::Call {
                        function,
                        arguments: 1,
                    },
                    Op::Load(1),
                    Op::Return(true),
                ] => functions
                    .get(*function)
                    .is_some_and(|f| f.helper == Some(Helper::Release)),
                _ => false,
            };
            if !valid {
                return Err("invalid VM replacement body");
            }
        }
    }
    Ok(state)
}

// A replacement re-reads exactly the indices just checked, in the same order.
// The verifier keeps each index on the operand stack until the final write.
fn old_element(b: &Body, checked: &[usize], pc: usize) -> Option<usize> {
    let first = *checked.first()?;
    let Op::CheckElement(base) = b.instructions[first].op else {
        return None;
    };
    let start = first + checked.len() * 2 - 1;
    if pc != start + checked.len() * 2 || !matches!(b.instructions[start].op,Op::Load(s) if s==base)
    {
        return None;
    }
    for (i, &at) in checked.iter().enumerate() {
        if at != first + 2 * i
            || at == 0
            || !matches!(
                (&b.instructions[at-1].op, &b.instructions[start+2*i+1].op, &b.instructions[start+2*i+2].op),
                (Op::Load(a), Op::Load(b), Op::Index(_) | Op::DynamicIndex(_)) if a == b
            )
        {
            return None;
        }
    }
    Some(base)
}

pub(super) fn step(
    state: &mut Owners,
    checked: &[usize],
    pc: usize,
    b: &Body,
    functions: &[Procedure],
    layouts: &[Layout],
    result: Option<ValueType>,
) -> Result<(), &'static str> {
    let op = &b.instructions[pc].op;
    if state.awaiting_write() && !matches!(op, Op::SetElement(_) | Op::SetPath { .. }) {
        return Err("expected immediate write of replacement element");
    }
    if let Some(pending) = state.pending()
        && !matches!(op, Op::Load(s) if *s == pending)
        && !matches!(op, Op::Retain)
        && !matches!(op, Op::Call {function, ..} if functions.get(*function).is_some_and(|f| f.helper == Some(Helper::Retain)))
    {
        return Err("missing VM retain for string or array");
    }
    match *op {
        Op::BorrowFixed { slot, array } => {
            state.borrow_fixed(slot, ValueType::Array(array).managed(layouts))?
        }
        Op::String(_) => state.literal(),
        Op::Load(s) | Op::Borrow(s) | Op::Store(s) | Op::Assign(s) => {
            let slot = b.slots.get(s).ok_or("invalid VM slot")?;
            if matches!(op, Op::Borrow(_)) && slot.mutable {
                return Err("mutable VM read binding");
            }
            if slot.ty.managed(layouts) {
                if matches!(op, Op::Load(_)) {
                    state.read(s)?;
                } else {
                    let check_only = matches!(op, Op::Store(_))
                        && pc > 0
                        && matches!(
                            b.instructions[pc - 1].op,
                            Op::Index(_) | Op::DynamicIndex(_)
                        )
                        && !b
                            .instructions
                            .iter()
                            .any(|i| matches!(i.op, Op::Load(slot) if slot == s));
                    state.bind(
                        s,
                        matches!(op, Op::Borrow(_)) || check_only,
                        slot.ty.contains_dynamic(layouts),
                    )?;
                }
            }
        }
        Op::Concat => state.concat()?,
        Op::Release | Op::Retain => state.manage(matches!(op, Op::Retain))?,
        Op::StringEqual | Op::StringNotEqual => {
            state.inspect()?;
            state.inspect()?;
        }
        Op::Print(Scalar::String)
        | Op::Write {
            ty: Scalar::String, ..
        }
        | Op::ByteLength
        | Op::ByteAt => state.inspect()?,
        Op::Array(a) if a.element.managed(layouts) => state.construct(a.length)?,
        Op::Length(a) if a.element.managed(layouts) => state.inspect()?,
        Op::Allocate(_) => state.construct(0)?,
        Op::Initialize => {
            // The allocation check has proved the two immediate loads.
            let Op::Load(s) = b.instructions[pc - 1].op else {
                return Err("missing element");
            };
            state.initialize(b.slots[s].ty.managed(layouts))?;
        }
        Op::Reserve(_) => {
            let Some(Op::Assign(dst)) = b.instructions.get(pc + 1).map(|i| &i.op) else {
                return Err("missing VM assignment after reservation");
            };
            state.reserve(*dst)?;
        }
        Op::OpenSlot => state.open_slot()?,
        Op::DynamicLength(_) | Op::Capacity(_) => state.inspect()?,
        Op::DynamicIndex(t) if !t.managed(layouts) => state.inspect()?,
        Op::Index(super::super::Fixed { element: t, .. }) | Op::DynamicIndex(t)
            if t.managed(layouts) =>
        {
            if let Some(base) = old_element(b, checked, pc) {
                state.inspect()?;
                state.begin_update(base)?;
            } else {
                state.project(true)?;
            }
        }
        Op::SetElement(s) | Op::SetPath { slot: s, .. }
            if b.slots.get(s).is_some_and(|slot| slot.ty.managed(layouts)) =>
        {
            if b.slots[s].ty.at_depth(checked.len())?.managed(layouts) {
                state.end_update(s)?;
            } else {
                state.writable(s)?;
            }
        }

        Op::Call { function, .. } => {
            let f = functions.get(function).ok_or("unknown VM function")?;
            let borrowed = f.body.slots[..f.parameter_count]
                .iter()
                .filter(|s| s.ty.managed(layouts))
                .map(|s| s.borrowed);
            state.call(
                f.helper,
                borrowed,
                f.result.is_some_and(|t| t.managed(layouts)),
            )?;
        }
        Op::Return(_) | Op::Halt => state.finish(result.is_some_and(|t| t.managed(layouts)))?,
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
