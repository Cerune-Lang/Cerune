//! Check the exact jump and constant emitted by bytecode lowering.
//! AND: test -> false, RHS, jump -> end, false, end
//! OR:  test -> RHS, true, jump -> end, RHS, end
use super::super::{Op, Step};

#[derive(Clone, Default)]
pub(super) struct Position {
    /// Innermost enclosing short-circuit test.
    pub parent: Option<usize>,
    /// Only the jump and constant can reuse the test's node ID.
    pub helper: bool,
    /// Jump carrying the full expression origin for a result arriving here.
    pub result: Option<usize>,
}

pub(super) fn inspect(steps: &[Step]) -> Result<Vec<Position>, &'static str> {
    let mut positions = vec![Position::default(); steps.len()];
    for (pc, step) in steps.iter().enumerate() {
        let (target, short_value) = match step.op {
            Op::AndThen(to) => (to, false),
            Op::OrElse(to) => (to, true),
            _ => continue,
        };
        if pc == 0 || target < pc + 3 || target >= steps.len() {
            return Err("invalid short circuit target");
        }
        let skip = target - 1;
        let Op::Jump(end) = steps[skip].op else {
            return Err("missing short circuit jump");
        };
        if end <= target || end >= steps.len() {
            return Err("invalid short circuit join");
        }
        let literal = match short_value {
            true if target == pc + 3 => pc + 1,
            false if end == target + 1 => target,
            _ => return Err("invalid short circuit arms"),
        };
        if !matches!(steps[literal].op, Op::Bool(b) if b == short_value)
            || steps[literal].origin != steps[skip].origin
        {
            return Err("invalid short circuit constant");
        }
        let (id, left) = step.origin.as_ref().ok_or("missing short circuit test")?;
        let (jump_id, full) = steps[skip]
            .origin
            .as_ref()
            .ok_or("missing short circuit origin")?;
        let producer = positions[pc].result.unwrap_or(pc - 1);
        if id != jump_id
            || !full.contains(left)
            || steps[producer].origin.as_ref().map(|o| &o.1) != Some(left)
        {
            return Err("invalid short circuit origin");
        }

        // A nested expression must fit wholly inside one arm of its parent.
        let parent = positions[pc].parent;
        for index in pc + 1..end {
            let child = &steps[index];
            let slot = &mut positions[index];
            let (_, range) = child
                .origin
                .as_ref()
                .ok_or("missing short circuit operand")?;
            if slot.parent != parent
                || slot.helper
                || !full.contains(range)
                || (index != literal && index != skip && !left.precedes(range))
                || matches!(
                    child.op,
                    Op::CheckElement(_)
                        | Op::CheckPath { .. }
                        | Op::SetPath { .. }
                        | Op::RangeCheck
                        | Op::Initialize
                        | Op::FreeArray
                        | Op::SetElement(_)
                        | Op::Store(_)
                        | Op::Assign(_)
                        | Op::Print(_)
                        | Op::Write { .. }
                        | Op::Retain
                        | Op::Release
                        | Op::Borrow(_)
                        | Op::Return(_)
                        | Op::Halt
                        | Op::For(_)
                        | Op::Break(_)
                        | Op::Continue(_)
                        | Op::JumpIfFalse(_)
                )
            {
                return Err("invalid instruction inside short circuit");
            }
            slot.parent = Some(pc);
        }
        positions[literal].helper = true;
        positions[skip].helper = true;
        // Nested ORs can finish at the same instruction. Keep the outer origin.
        positions[end].result.get_or_insert(skip);
    }
    Ok(positions)
}
