//! Match the saved VM instructions against the record declaration, including
//! the jump over each inactive variant and the outermost newline.
use super::super::Step;
use super::{
    Helper, Op, Scalar, ValueType, VmImage, logical,
    records::{self, Part},
};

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
                if logical::tag_test(
                    steps.get(pc..pc + 4).ok_or("missing tag check")?,
                    &image.records,
                ) != Some((0, record, tag))
                {
                    return Err("invalid VM display tag test");
                }
                let Some(Step {
                    op: Op::JumpIfFalse(to),
                    if_condition: Some(_),
                    ..
                }) = iter.nth(4)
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
                if !matches!(iter.next().map(|s| &s.op), Some(Op::String(t)) if *t == text)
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
                if !matches!(iter.next().map(|s| &s.op), Some(Op::Load(0)))
                    || !matches!(iter.next().map(|s| &s.op), Some(Op::Field { record:r, field }) if *r == record && *field == index)
                {
                    return Err("wrong VM display field");
                }
                match (ty, iter.next().map(|s| &s.op)) {
                    (ValueType::Scalar(t), Some(Op::Write { ty, quoted }))
                        if t == *ty && *quoted == (t == Scalar::String) => {}
                    (
                        ValueType::Array(_) | ValueType::Record { .. },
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
                if !matches!(iter.next().map(|s| &s.op), Some(Op::String(t)) if t.is_empty())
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
