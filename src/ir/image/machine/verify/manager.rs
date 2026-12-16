//! Only these loops may retain or release an element through an array parameter.
//! The typed verifier still checks all slots, stack entries, jumps and origins.
use super::super::{Body, Helper, Op, Scalar, ValueType};
use crate::ir::BinaryOp::{Greater, Subtract};

pub(super) fn check(b: &Body, kind: Helper) -> Result<(), &'static str> {
    let ops = b.instructions.iter().map(|i| &i.op).collect::<Vec<_>>();
    if b.slots.len() != 2 {
        return Err("invalid manager slots");
    }
    if let ValueType::Dynamic { dynamic } = b.slots[0].ty {
        return dynamic_manager(&ops, dynamic, kind);
    }
    let array = b.slots[0].ty.array()?;
    let n = array.length as i64;
    let valid = if kind == Helper::Retain {
        matches!(ops.as_slice(),[
            Op::I64(0), Op::Store(1),
            Op::Load(1), Op::I64(end), Op::LessI64, Op::For(15),
            Op::Load(0), Op::Load(1), Op::Index(a), Op::Retain,
            Op::Load(1), Op::I64(1), Op::Add(Scalar::I64), Op::Assign(1), Op::Jump(2),
            Op::Return(false),
        ] if *end == n && *a == array)
    } else {
        matches!(ops.as_slice(),[
            Op::I64(start), Op::Store(1),
            Op::Load(1), Op::I64(0), Op::Binary {operator: Greater,ty:Scalar::I64}, Op::For(17),
            Op::Load(0), Op::Load(1), Op::I64(1), Op::Binary {operator:Subtract,ty:Scalar::I64},
            Op::Index(a), Op::Release,
            Op::Load(1), Op::I64(1), Op::Binary {operator:Subtract,ty:Scalar::I64}, Op::Assign(1), Op::Jump(2),
            Op::Return(false),
        ] if *start == n && *a == array)
    };
    if !valid {
        return Err("invalid VM array manager");
    }
    Ok(())
}

fn dynamic_manager(ops: &[&Op], element: Scalar, kind: Helper) -> Result<(), &'static str> {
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
    let valid_item = if element == Scalar::String {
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
                Op::DynamicIndex(Scalar::String),
                Op::Release
            ]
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
