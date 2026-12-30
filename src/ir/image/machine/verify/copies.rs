//! Verify a generated deep copy before accepting a temporary alias.
//! Enum arms replace the whole slot. The array pass checks each row write.
use super::super::{FieldSlot, Step};
use super::{Body, HashMap, HashSet, Op, ValueType, logical, records};

#[derive(Default)]
pub(super) struct Copies {
    /// Temporary store PC and first instruction after the complete copy.
    pub seeds: HashMap<usize, usize>,
    /// Conditional jump PC and first instruction after its tag arm.
    pub arm_ends: HashMap<usize, usize>,
    pub writes: HashMap<usize, Vec<bool>>,
    /// SetElement PCs that install a fresh row over a borrowed placeholder.
    pub row_writes: HashSet<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Region {
    Outside,
    Linear,
    Dispatch,
    // The first constructor operand is a loop exit and identifies this arm.
    Payload(usize),
}

pub(super) fn inspect(
    b: &Body,
    records: &[records::Record],
    layouts: &[records::Layout],
) -> Result<Copies, &'static str> {
    let mut plan = Copies::default();
    if !records
        .iter()
        .zip(layouts)
        .any(|(r, l)| r.variants.is_some() && l.contains_dynamic)
    {
        return Ok(plan);
    }
    let steps = &b.instructions;
    let mut region = vec![Region::Outside; steps.len()];
    for (start, triple) in steps.windows(3).enumerate() {
        let (Op::Borrow(src), Op::Load(input), Op::Store(dst)) =
            (&triple[0].op, &triple[1].op, &triple[2].op)
        else {
            continue;
        };
        let Some(slot) = b.slots.get(*dst) else {
            continue;
        };
        let ValueType::Record { record } = slot.ty else {
            continue;
        };
        let def = records::get(records, record)?;
        if !slot.mutable || def.variants.is_none() || !layouts[record].contains_dynamic {
            continue;
        }
        if src != input
            || b.slots
                .get(*src)
                .is_none_or(|s| s.mutable || s.ty != slot.ty)
        {
            return Err("wrong VM enum copy source");
        }
        let variants = def.variants.as_ref().ok_or("expected enum variants")?;
        // We visit each outer copy before its children. A child must finish
        // inside one payload, before the parent reads its constructor operands.
        let limit = match region[start] {
            Region::Outside => steps.len(),
            Region::Payload(exit) => exit,
            Region::Linear | Region::Dispatch => return Err("overlapping VM enum copies"),
        };
        if start + 3 > limit {
            return Err("overlapping VM enum copies");
        }
        region[start + 1..start + 3].fill(Region::Linear);
        let mut test = start + 3;
        for tag in 0..variants.len() {
            let header = steps
                .get(test..test + 5)
                .ok_or("missing VM enum copy branch")?;
            let Op::JumpIfFalse(next) = header[4].op else {
                return Err("missing VM enum copy test");
            };
            if logical::tag_test(&header[..4], records) != Some((*src, record, tag))
                || next < test + 7
                || next > limit
            {
                return Err("invalid VM enum copy tag");
            }
            let Op::Construct {
                record: ty,
                has_base: false,
                ref fields,
            } = steps[next - 2].op
            else {
                return Err("missing VM enum copy constructor");
            };
            if ty != record || !matches!(steps[next-1].op,Op::Assign(out) if out==*dst) {
                return Err("wrong VM enum copy destination");
            }
            let mut payload = &steps[test + 5..next - 2];
            let mut operands = Vec::new();
            for field in fields.iter().rev() {
                let FieldSlot::Generated { generated: id } = *field else {
                    return Err("expected generated VM enum copy");
                };
                let direct = match pop(&mut payload)? {
                    Op::Field {
                        record: r,
                        field: f,
                    } if *r == record
                        && *f == id
                        && matches!(pop(&mut payload)?,Op::Load(s) if s==src) =>
                    {
                        true
                    }
                    Op::Load(s) if s != dst => false,
                    _ => return Err("invalid VM enum copy operand"),
                };
                operands.push((id, direct));
            }
            operands.reverse();
            plan.writes.insert(
                next - 2,
                def.copy_transfers(tag, &operands, &layouts[record])?,
            );
            if payload.iter().any(|s| match s.op {
                Op::Load(slot) | Op::Assign(slot) => slot == *dst,
                Op::Halt | Op::Return(_) | Op::Break(_) | Op::Continue(_) => true,
                _ => false,
            }) {
                return Err("incomplete VM enum copy");
            }
            region[test..next].fill(Region::Linear);
            region[test + 4] = Region::Dispatch;
            plan.arm_ends.insert(test + 4, next);
            let exit = test + 5 + payload.len();
            region[test + 5..=exit].fill(Region::Payload(exit));
            test = next;
        }
        plan.seeds.insert(start + 2, test);
    }
    for (pc, step) in steps.iter().enumerate() {
        let (Op::Jump(to)
        | Op::Break(to)
        | Op::Continue(to)
        | Op::For(to)
        | Op::JumpIfFalse(to)
        | Op::CaptureCheck(to)
        | Op::AndThen(to)
        | Op::OrElse(to)) = step.op
        else {
            continue;
        };
        if region[pc] != Region::Dispatch
            && (region[pc] == Region::Linear || region.get(to) != Some(&region[pc]))
        {
            return Err("jump across VM enum copy");
        }
    }
    Ok(plan)
}

fn pop<'a>(steps: &mut &'a [Step]) -> Result<&'a Op, &'static str> {
    let (last, rest) = steps.split_last().ok_or("missing VM enum copy operand")?;
    *steps = rest;
    Ok(&last.op)
}
