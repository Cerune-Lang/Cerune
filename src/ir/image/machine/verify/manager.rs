//! Check every field or array element visited by a retain/release helper.
//! The typed verifier still checks all slots, stack entries, jumps and origins.
use super::super::{Body, Element, Helper, Op, Procedure, Scalar, ValueType};
use super::records::{Layout, Record};
use crate::ir::BinaryOp::{Greater, Subtract};

// The operand verifier checks the row type against the helper signature.
fn action(op: &Op, kind: Helper, functions: &[Procedure]) -> bool {
    match op {
        Op::Retain => kind == Helper::Retain,
        Op::Release => kind == Helper::Release,
        Op::Call {
            function,
            arguments: 1,
        } => functions
            .get(*function)
            .is_some_and(|f| f.helper == Some(kind)),
        _ => false,
    }
}

pub(super) fn check(
    b: &Body,
    kind: Helper,
    functions: &[Procedure],
    layouts: &[Layout],
    records: &[Record],
) -> Result<(), &'static str> {
    let ops = b.instructions.iter().map(|i| &i.op).collect::<Vec<_>>();
    if let ValueType::Record { record } = b.slots[0].ty {
        let [actions @ .., Op::Return(false)] = ops.as_slice() else {
            return Err("invalid VM record manager return");
        };
        if b.slots.len() != 1 {
            return Err("invalid VM record manager slots");
        }
        let layout = layouts.get(record).ok_or("unknown manager record")?;
        let def = &records[record];
        let check = |body: &[&Op], variant| {
            layout.check_visits(
                kind == Helper::Retain,
                variant,
                body.chunks(3).map(|step| match step {
                    [Op::Load(0), Op::Field { record: id, field }, visit]
                        if *id == record && action(visit, kind, functions) =>
                    {
                        Some(*field)
                    }
                    _ => None,
                }),
            )
        };
        let Some(names) = &def.variants else {
            return check(actions, None);
        };
        let mut pc = 0;
        for (tag, name) in names.iter().enumerate() {
            let Some(Op::JumpIfFalse(end)) = actions.get(pc + 4) else {
                return Err("missing VM enum manager branch");
            };
            if super::logical::tag_test(&b.instructions[pc..pc + 4], records)
                != Some((0, record, tag))
            {
                return Err("invalid VM enum manager tag");
            }
            let body = actions
                .get(pc + 5..*end)
                .ok_or("invalid VM enum manager jump")?;
            check(body, Some((def, name)))?;
            pc = *end;
        }
        if pc != actions.len() {
            return Err("unexpected VM enum manager instructions");
        }
        return Ok(());
    }
    if kind == Helper::Retain && matches!(b.slots[0].ty, ValueType::Dynamic { .. }) {
        return if b.slots.len() == 1
            && matches!(
                ops.as_slice(),
                [Op::Load(0), Op::RetainArray, Op::Return(false)]
            ) {
            Ok(())
        } else {
            Err("invalid VM array retain")
        };
    }
    if b.slots.len() != 2 {
        return Err("invalid manager slots");
    }
    if let ValueType::Dynamic { dynamic } = b.slots[0].ty {
        return dynamic_manager(&ops, dynamic, kind, functions, layouts);
    }
    let array = b.slots[0].ty.array()?;
    let n = array.length as i64;
    let valid = if kind == Helper::Retain {
        matches!(ops.as_slice(),[
            Op::I64(0), Op::Store(1),
            Op::Load(1), Op::I64(end), Op::LessI64, Op::For(15),
            Op::Load(0), Op::Load(1), Op::Index(a), visit,
            Op::Load(1), Op::I64(1), Op::Add(Scalar::I64), Op::Assign(1), Op::Jump(2),
            Op::Return(false),
        ] if *end == n && *a == array && action(visit, kind, functions))
    } else {
        matches!(ops.as_slice(),[
            Op::I64(start), Op::Store(1),
            Op::Load(1), Op::I64(0), Op::Binary {operator: Greater,ty:Scalar::I64}, Op::For(17),
            Op::Load(0), Op::Load(1), Op::I64(1), Op::Binary {operator:Subtract,ty:Scalar::I64},
            Op::Index(a), visit,
            Op::Load(1), Op::I64(1), Op::Binary {operator:Subtract,ty:Scalar::I64}, Op::Assign(1), Op::Jump(2),
            Op::Return(false),
        ] if *start == n && *a == array && action(visit, kind, functions))
    };
    if !valid {
        return Err("invalid VM array manager");
    }
    Ok(())
}

fn dynamic_manager(
    ops: &[&Op],
    element: Element,
    kind: Helper,
    functions: &[Procedure],
    layouts: &[Layout],
) -> Result<(), &'static str> {
    let [
        Op::Load(0),
        Op::LastOwner,
        Op::JumpIfFalse(end),
        Op::Load(0),
        Op::DynamicLength(t),
        Op::Store(1),
        Op::Load(1),
        Op::I64(0),
        Op::Binary {
            operator: Greater,
            ty: Scalar::I64,
        },
        Op::For(exit),
        item @ ..,
        Op::Load(1),
        Op::I64(1),
        Op::Binary {
            operator: Subtract,
            ty: Scalar::I64,
        },
        Op::Assign(1),
        Op::Jump(6),
        Op::Load(0),
        Op::FreeArray,
        Op::Return(false),
    ] = ops
    else {
        return Err("invalid VM array cleanup");
    };
    let valid_item = if element.managed(layouts) {
        matches!(
            item,
            [
                Op::Load(0),
                Op::Load(1),
                Op::I64(1),
                Op::Binary {
                    operator: Subtract,
                    ty: Scalar::I64
                },
                Op::DynamicIndex(t),
                visit
            ] if *t == element && action(visit, kind, functions)
        )
    } else {
        item.is_empty()
    };
    if kind != Helper::Release
        || *end != ops.len() - 1
        || *exit != ops.len() - 3
        || *t != element
        || !valid_item
    {
        return Err("invalid VM last owner cleanup");
    }
    Ok(())
}
