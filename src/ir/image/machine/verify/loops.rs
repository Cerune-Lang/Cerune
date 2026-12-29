//! Recover each loop's condition and update from the instruction origins.
//! A continue must start that exact expression, even inside nested loops.
use super::super::{Op, Procedure, Step};
use super::{HashSet, logical};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Targets {
    next: usize,
    exit: usize,
}

// Array equality exits on a length or element mismatch. The matching path
// jumps over "return false" to the initializer or update at the same span.
// Ownership lowering can bind the result of a generated expression first.
fn comparison_branch(before_return: &[Step], functions: &[Procedure]) -> bool {
    let branch = match before_return {
        [.., branch, value] if matches!(value.op, Op::Bool(false)) => branch,
        [.., branch, call, store, load]
            if matches!(call.op, Op::Call { function, .. }
                if functions.get(function).is_some_and(|f| f.helper == Some(super::Helper::Expression)))
                && matches!((&store.op, &load.op), (Op::Store(a), Op::Load(b)) if a == b) =>
        {
            branch
        }
        _ => return false,
    };
    branch.if_condition.is_some()
        && matches!(branch.op, Op::JumpIfFalse(to) if to == before_return.len() + 1)
}

// Lowering emits all operands immediately before the test or assignment.
// Include the whole expression, including the branches of && and ||.
fn expression_start(
    steps: &[Step],
    logical: &[logical::Position],
    functions: &[Procedure],
    end: usize,
    equality: bool,
    row_writes: &HashSet<usize>,
) -> Result<usize, &'static str> {
    let (_, span) = steps[end]
        .origin
        .as_ref()
        .ok_or("missing loop clause origin")?;
    let mut start = end;
    while start > 0
        && steps[start - 1]
            .origin
            .as_ref()
            .is_some_and(|(_, s)| span.contains(s))
    {
        // A for-in expansion uses the same header span for the length,
        // cursor initialization, test and update. A declaration ends the
        // preceding statement even when its origin lies inside that span.
        // A borrowed range also checks its bounds immediately before the
        // cursor initializer. The clause must start with an empty stack.
        // The append count can point at the source argument inside the
        // call. Only the validated array loop uses this shorter span.
        let copy_test = end == start + 3
            && start >= 4
            && matches!(steps[end].op, Op::For(_))
            && matches!(steps[start - 4].op, Op::Allocate(_));
        // The last-owner branch starts the loop. Numeric arrays have
        // no per-element cleanup, so the update immediately follows For.
        let cleanup = matches!(steps.get(1).map(|s| &s.op), Some(Op::LastOwner))
            && matches!(steps[start - 1].op, Op::JumpIfFalse(_) | Op::For(_));
        // A row display or cleanup is a complete statement, even if it
        // shares the loop's span. Value-returning calls remain operands.
        let void_call = matches!(steps[start-1].op, Op::Call {function,..}
            if functions.get(function).is_some_and(|f| f.result.is_none()));
        let range_checked = matches!(steps[end].op, Op::Store(_))
            && matches!(steps[start - 1].op, Op::RangeCheck)
            && steps[start - 1]
                .origin
                .as_ref()
                .is_some_and(|(_, range)| range == span);
        let after_mismatch = equality
            && matches!(steps[end].op, Op::Store(_) | Op::Assign(_))
            && matches!(steps[start - 1].op, Op::Return(true))
            && comparison_branch(&steps[..start - 1], functions);
        let previous_statement = after_mismatch
            || range_checked
            || row_writes.contains(&(start - 1))
            || matches!(
                steps[start - 1].op,
                Op::Store(_) | Op::Retain | Op::Release | Op::Initialize | Op::Write { .. }
            );
        if start < end
            && (void_call
                || copy_test
                || cleanup
                || previous_statement
                    && steps[start..end]
                        .iter()
                        .all(|s| s.origin.as_ref().is_some_and(|(_, range)| range == span)))
        {
            break;
        }
        start -= 1;
        match steps[start].op {
            Op::Jump(_) if logical[start].helper => {}
            Op::Jump(_)
            | Op::JumpIfFalse(_)
            | Op::CaptureCheck(_)
            | Op::For(_)
            | Op::Break(_)
            | Op::Continue(_)
            | Op::CheckElement(_)
            | Op::CheckPath { .. }
            | Op::SetPath { .. }
            | Op::RangeCheck
            | Op::Initialize
            | Op::RetainArray
            | Op::FreeArray
            | Op::SetElement(_)
            | Op::Store(_)
            | Op::Assign(_)
            | Op::Print(_)
            | Op::Flush
            | Op::Write { .. }
            | Op::Retain
            | Op::Release
            | Op::Borrow(_)
            | Op::Return(_)
            | Op::Halt => return Err("statement inside loop clause"),
            _ => {}
        }
    }
    if start == end || logical[start].parent.is_some() {
        return Err("missing loop operand");
    }
    Ok(start)
}

#[derive(Clone, Default)]
pub(super) struct Position {
    pub update: Option<usize>,
    pub empty_stack: bool,
    pub clause: bool,
}

pub(super) fn inspect(
    steps: &[Step],
    logical: &[logical::Position],
    functions: &[Procedure],
    equality: bool,
    row_writes: &HashSet<usize>,
) -> Result<Vec<Position>, &'static str> {
    let mut positions = vec![Position::default(); steps.len()];
    if !steps.iter().any(|s| {
        matches!(s.op, Op::For(_) | Op::Break(_) | Op::Continue(_))
            // A conditional jump without an if origin must form a while loop,
            // including in bodies that have no explicit loop transfers.
            || matches!(s.op, Op::JumpIfFalse(_)) && s.if_condition.is_none()
    }) {
        return Ok(positions);
    }
    let mut owners: Vec<Option<Targets>> = vec![None; steps.len()];
    for (test, step) in steps.iter().enumerate() {
        let exit = match step.op {
            Op::For(to) => to,
            Op::JumpIfFalse(to) if step.if_condition.is_none() => to,
            _ => continue,
        };
        if exit <= test + 1 || exit >= steps.len() {
            return Err("invalid loop exit");
        }
        let head = expression_start(steps, logical, functions, test, equality, row_writes)?;
        let last = &steps[exit - 1];
        let back = matches!(last.op, Op::Jump(_));
        if back
            && (!matches!(last.op, Op::Jump(to) if to == head)
                || last.origin.as_ref().map(|o| o.0) != step.origin.as_ref().map(|o| o.0))
        {
            return Err("invalid loop back edge");
        }
        positions[head].empty_stack = true;
        for slot in &mut positions[head..test] {
            slot.clause = true;
        }
        let mut start = head;
        let mut body_end = exit - usize::from(back);
        let mut next = head;
        if matches!(step.op, Op::For(_)) {
            if !back
                || head == 0
                || exit < test + 4
                || !matches!(steps[head - 1].op, Op::Store(_) | Op::Assign(_))
                || !matches!(steps[exit - 2].op, Op::Assign(_))
            {
                return Err("invalid for clauses");
            }
            start = expression_start(steps, logical, functions, head - 1, equality, row_writes)?;
            let update =
                expression_start(steps, logical, functions, exit - 2, equality, row_writes)?;
            if update <= test {
                return Err("invalid for update");
            }
            if let Op::Store(slot) = steps[head - 1].op
                && steps[exit..]
                    .iter()
                    .any(|s| matches!(s.op, Op::Load(i) | Op::Assign(i) | Op::CheckElement(i) | Op::SetElement(i) | Op::CheckPath {slot:i,..} | Op::SetPath {slot:i,..} if i == slot))
            {
                return Err("for binding out of scope");
            }
            positions[start].empty_stack = true;
            positions[update].empty_stack = true;
            positions[test].update = Some(update);
            for slot in &mut positions[start..head - 1] {
                slot.clause = true;
            }
            for slot in &mut positions[update..exit - 2] {
                slot.clause = true;
            }
            next = update;
            body_end = update;
        } else if !back && !matches!(last.op, Op::Break(_) | Op::Continue(_) | Op::Return(_)) {
            return Err("missing while back edge");
        }
        // Tests occur in outer-to-inner order. Only nested bodies replace an owner.
        let body = test + 1..body_end;
        let whole = start..exit;
        if owners[whole.clone()]
            .iter()
            .any(|owner| *owner != owners[test])
        {
            return Err("overlapping loop bodies");
        }
        owners[body.clone()].fill(Some(Targets { next, exit }));
        for (pc, other) in steps.iter().enumerate() {
            let to = match other.op {
                Op::Jump(to) if !logical[pc].helper => to,
                Op::JumpIfFalse(to) | Op::CaptureCheck(to) | Op::For(to) => to,
                _ => continue,
            };
            if (!whole.contains(&pc) && start < to && to < exit)
                || (body.contains(&pc) && !(body.start..=body.end).contains(&to))
            {
                return Err("jump crosses loop body");
            }
        }
    }
    for (pc, step) in steps.iter().enumerate() {
        match step.op {
            Op::Break(to) if owners[pc].is_none_or(|t| t.exit != to) => {
                return Err("invalid break target");
            }
            Op::Continue(to) if owners[pc].is_none_or(|t| t.next != to) => {
                return Err("invalid continue target");
            }
            _ => {}
        }
    }
    Ok(positions)
}
