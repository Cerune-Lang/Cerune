//! Match the saved VM instructions against the record declaration, including
//! the jump over each inactive variant and the outermost newline.
use super::super::{BinaryOp, Step};
use super::{
    Helper, Op, Scalar, ValueType, VmImage, logical,
    records::{self, Part},
};

// In ownership mode the display stores a borrowed value and immediately
// loads the same slot. This consumes verifier input only, never runtime steps.
fn operand<'a>(iter: &mut std::slice::Iter<'a, Step>) -> Option<&'a Op> {
    let op = &iter.next()?.op;
    if let [
        Step {
            op: Op::Borrow(temp),
            ..
        },
        Step {
            op: Op::Load(slot), ..
        },
        ..,
    ] = iter.as_slice()
        && temp == slot
    {
        iter.nth(1)?;
    }
    Some(op)
}

fn tag_helper(image: &VmImage, function: usize, record: usize, tag: usize) -> bool {
    let Some(f) = image.functions.get(function) else {
        return false;
    };
    if f.helper != Some(Helper::Expression)
        || f.parameter_count != 1
        || f.body.instructions.len() != 13
    {
        return false;
    }
    let ops: Vec<_> = f.body.instructions.iter().map(|i| &i.op).collect();
    matches!(
        ops.as_slice(),
        [
            Op::Load(0), Op::Borrow(a), Op::Load(base),
            Op::Field { record: r, field: 0 }, Op::Borrow(b),
            Op::I64(n), Op::Borrow(c),
            Op::Load(lhs), Op::Load(rhs),
            Op::Binary { operator: BinaryOp::Equal, ty: Scalar::I64 },
            Op::Store(d), Op::Load(ret), Op::Return(true)
        ] if *r == record && usize::try_from(*n) == Ok(tag)
            && a == base && b == lhs && c == rhs && d == ret
    )
}

pub(super) fn verify(
    image: &VmImage,
    record: usize,
    steps: &[Step],
    nested: bool,
) -> Result<(), &'static str> {
    let mut iter = steps.iter();
    let mut end = None;
    for part in records::get(&image.records, record)?.display_parts(nested) {
        let pc = steps.len() - iter.len();
        match part {
            Part::IfTag(tag) => {
                let count = match iter.as_slice() {
                    [
                        Step {
                            op: Op::Load(0), ..
                        },
                        Step {
                            op:
                                Op::Call {
                                    function,
                                    arguments: 1,
                                },
                            ..
                        },
                        ..,
                    ] if tag_helper(image, *function, record, tag) => 2,
                    test if test.len() >= 4
                        && logical::tag_test(&test[..4], &image.records)
                            == Some((0, record, tag)) =>
                    {
                        4
                    }
                    _ => return Err("invalid VM display tag test"),
                };
                let Some(Step {
                    op: Op::JumpIfFalse(to),
                    if_condition: Some(_),
                    ..
                }) = iter.nth(count)
                else {
                    return Err("missing VM display branch");
                };
                end = Some(*to);
            }
            Part::EndArm => {
                if end.take() != Some(pc) {
                    return Err("wrong VM display branch length");
                }
            }
            Part::Text(text) => {
                if !matches!(operand(&mut iter), Some(Op::String(t)) if *t == text)
                    || !matches!(
                        iter.next().map(|s| &s.op),
                        Some(Op::Write {
                            ty: Scalar::String,
                            quoted: false
                        })
                    )
                {
                    return Err("wrong VM display text");
                }
            }
            Part::Field(index, ty) => {
                if !matches!(operand(&mut iter), Some(Op::Load(0)))
                    || !matches!(operand(&mut iter), Some(Op::Field { record:r, field }) if *r == record && *field == index)
                {
                    return Err("wrong VM display field");
                }
                match (ty, iter.next().map(|s| &s.op)) {
                    (ValueType::Scalar(t), Some(Op::Write { ty, quoted }))
                        if t == *ty && *quoted == (t == Scalar::String) => {}
                    (
                        ValueType::Array(_) | ValueType::Dynamic { .. } | ValueType::Record { .. },
                        Some(Op::Call {
                            function,
                            arguments: 1,
                        }),
                    ) if image
                        .functions
                        .get(*function)
                        .is_some_and(|f| f.helper == Some(Helper::Display)) => {}
                    _ => return Err("wrong VM display operation"),
                }
            }
            Part::Newline => {
                if !matches!(operand(&mut iter), Some(Op::String(t)) if t.is_empty())
                    || !matches!(iter.next().map(|s| &s.op), Some(Op::Print(Scalar::String)))
                {
                    return Err("missing VM display newline");
                }
            }
            Part::Return => {
                if !matches!(iter.next().map(|s| &s.op), Some(Op::Return(false)))
                    || iter.next().is_some()
                {
                    return Err("invalid VM display return");
                }
            }
        }
    }
    Ok(())
}
