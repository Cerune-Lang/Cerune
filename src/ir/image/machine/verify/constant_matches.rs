//! Read only the instruction patterns emitted for a constant enum match.
//! The general VM verifier has checked stack types and constructor fields.
use super::super::{
    BinaryOp, Procedure, SourceRange, Step,
    constants::matches::{Arm, Part, guard_range},
};
use super::{Helper, Op, Scalar, logical, records::Record};

fn location(step: &Step) -> Option<&SourceRange> {
    Some(&step.origin.as_ref()?.1)
}

fn link(load: &Step, call: &Step) -> Option<(usize, SourceRange)> {
    let (
        Op::Load(0),
        Op::Call {
            function,
            arguments: 1,
        },
    ) = (&load.op, &call.op)
    else {
        return None;
    };
    Some((*function, location(call)?.clone()))
}

fn arm(steps: &[Step]) -> Option<Arm> {
    let (ret, value) = steps.split_last()?;
    if !matches!(ret.op, Op::Return(true)) {
        return None;
    }
    match value {
        [n] => literal(n).map(Arm::Number),
        [load, call] => link(load, call).map(Arm::Call),
        _ => None,
    }
}

fn literal(step: &Step) -> Option<i64> {
    let Op::I64(value) = step.op else { return None };
    Some(value)
}

pub(in crate::ir::image::machine) fn constant_match(
    f: &Procedure,
    records: &[Record],
    site: &SourceRange,
    root: &SourceRange,
) -> Option<Part> {
    if f.declaration != *site {
        return None;
    }
    let steps = f.body.instructions.as_slice();
    if !steps.iter().all(|step| {
        location(step).is_some_and(|range| match step.op {
            Op::Store(_) | Op::Return(_) | Op::JumpIfFalse(_) => range == site,
            _ => !range.is_empty() && root.contains(range),
        })
    }) {
        return None;
    }
    match (f.helper?, f.parameter_count) {
        (Helper::MatchBinding, 0) => {
            let at = steps
                .iter()
                .position(|step| matches!(step.op, Op::Construct { .. }))?;
            let (args, [construct, store, rest @ ..]) = steps.split_at(at) else {
                return None;
            };
            let Op::Construct {
                record,
                fields,
                has_base: false,
            } = &construct.op
            else {
                return None;
            };
            let constructor = location(construct)?;
            if !matches!(store.op, Op::Store(0))
                || args.len() != fields.len()
                || !args
                    .iter()
                    .all(|v| location(v).is_some_and(|r| constructor.contains(r)))
            {
                return None;
            }
            Some(Part::Input {
                record: *record,
                fields: fields
                    .iter()
                    .zip(args)
                    .map(|(f, v)| Some((f.id(), literal(v)?)))
                    .collect::<Option<_>>()?,
                first: arm(rest)?,
            })
        }
        (Helper::MatchBinding, 1) => {
            let [load, get, store, read, rest @ ..] = steps else {
                return None;
            };
            let (Op::Load(0), Op::Field { field, .. }, Op::Store(1)) =
                (&load.op, &get.op, &store.op)
            else {
                return None;
            };
            if location(load)? != location(get)? {
                return None;
            }
            let field = (*field, location(get)?.clone());
            match rest {
                [ret] if matches!(ret.op, Op::Return(true)) && location(read)? == site => {
                    let value = if matches!(read.op, Op::Load(1)) {
                        None
                    } else {
                        Some(literal(read)?)
                    };
                    Some(Part::Bound(field, value))
                }
                [rhs, test, ret]
                    if matches!(ret.op, Op::Return(true))
                        && matches!(read.op, Op::Load(1))
                        && location(test)? == site
                        && guard_range(site, location(read)?, location(rhs)?) =>
                {
                    let op = match test.op {
                        Op::LessI64 => BinaryOp::Less,
                        Op::Binary {
                            operator,
                            ty: Scalar::I64,
                        } => operator,
                        _ => return None,
                    };
                    Some(Part::Guard(field, op, literal(rhs)?))
                }
                _ => None,
            }
        }
        (Helper::MatchSelect, 1) => {
            let (0, _, tag) = logical::tag_test(steps.get(..4)?, records)? else {
                return None;
            };
            if location(&steps[0])? != site {
                return None;
            }
            let (guard, branch) = if let [test, load, call, jump, no, ..] = &steps[4..]
                && matches!(test.op, Op::AndThen(8))
                && matches!(jump.op, Op::Jump(9))
                && matches!(no.op, Op::Bool(false))
            {
                (Some(link(load, call)?), 9)
            } else {
                (None, 4)
            };
            let Op::JumpIfFalse(other) = steps.get(branch)?.op else {
                return None;
            };
            Some(Part::Choice {
                tag,
                guard,
                yes: arm(steps.get(branch + 1..other)?)?,
                no: arm(steps.get(other..)?)?,
            })
        }
        _ => None,
    }
}
