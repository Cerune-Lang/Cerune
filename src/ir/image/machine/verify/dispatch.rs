//! A single named candidate needs no branch. Its generated helper reads the
//! function value, then forwards every argument in the original order.
use super::super::{Helper, Op, Procedure, ValueType, VmImage};
use crate::ir::image::owners;

fn operations(f: &Procedure, count: usize) -> Result<Vec<&Op>, &'static str> {
    let steps = &f.body.instructions;
    if steps.len() != count
        || f.is_const
        || f.declaration.is_empty()
        || !f.body.constant_uses.is_empty()
        || f.body.slots.iter().any(|s| s.mutable || s.borrowed)
        || steps.iter().any(|step| {
            step.if_condition.is_some()
                || step.origin.as_ref().map(|(_, span)| span) != Some(&f.declaration)
        })
    {
        return Err("invalid VM dispatch helper");
    }
    Ok(steps.iter().map(|step| &step.op).collect())
}

fn numbered(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|n| n.parse::<usize>().is_ok_and(|i| i.to_string() == n))
}

// The tag is copied through the expression helper at this invocation site.
// Its only read is a loan of parameter zero.
fn check_tag(copy: &Procedure, dispatch: &Procedure, tag: ValueType) -> Result<(), &'static str> {
    let [arg, read, result] = copy.body.slots.as_slice() else {
        return Err("invalid VM dispatch tag slots");
    };
    if copy.helper != Some(Helper::Expression)
        || copy.declaration != dispatch.declaration
        || copy.parameter_count != 1
        || copy.result != Some(tag)
        || !copy.body.slots.iter().all(|s| s.ty == tag)
        || !numbered(&arg.name, "$owned")
        || !numbered(&read.name, "$read")
        || !numbered(&result.name, "$owned")
        || !matches!(
            operations(copy, 6)?.as_slice(),
            [
                Op::Load(0),
                Op::Borrow(1),
                Op::Load(1),
                Op::Store(2),
                Op::Load(2),
                Op::Return(true)
            ]
        )
    {
        return Err("invalid VM dispatch tag copy");
    }
    Ok(())
}

// With no argument to transfer, ownership lowering wraps the whole call.
// Check this extra helper before following its only call to the named target.
fn nullary_target(wrapper: &Procedure, dispatch: &Procedure) -> Result<usize, &'static str> {
    let [slot] = wrapper.body.slots.as_slice() else {
        return Err("invalid VM dispatch result slot");
    };
    if wrapper.helper != Some(Helper::Expression)
        || wrapper.declaration != dispatch.declaration
        || wrapper.parameter_count != 0
        || wrapper.result != dispatch.result
        || Some(slot.ty) != dispatch.result
        || !numbered(&slot.name, "$owned")
    {
        return Err("invalid VM dispatch result helper");
    }
    match operations(wrapper, 4)?.as_slice() {
        [
            Op::Call {
                function,
                arguments: 0,
            },
            Op::Store(0),
            Op::Load(0),
            Op::Return(true),
        ] => Ok(*function),
        _ => Err("invalid VM dispatch result forwarding"),
    }
}

pub(super) fn check(
    f: &Procedure,
    params: &[ValueType],
    image: &VmImage,
    ownership_lowered: bool,
) -> Result<(), &'static str> {
    let [tag, args @ ..] = params else {
        return Err("missing VM dispatch tag");
    };
    let (parameters, locals) = f.body.slots.split_at(params.len());
    let [matched, result @ ..] = locals else {
        return Err("invalid VM dispatch slots");
    };
    if parameters
        .iter()
        .enumerate()
        .any(|(i, s)| s.name != format!("$arg_{i}"))
        || !numbered(&matched.name, "$match")
        || matched.ty != *tag
    {
        return Err("invalid VM dispatch bindings");
    }
    let get = |id: usize| {
        image
            .functions
            .get(id)
            .ok_or("unknown VM dispatch function")
    };

    // The ownership pass expands every dispatcher in the program. It adds a
    // tag copy and saves the result in the slot following the matched tag.
    let ops = operations(f, args.len() + if ownership_lowered { 7 } else { 4 })?;
    let [Op::Load(0), body @ .., Op::Return(true)] = ops.as_slice() else {
        return Err("invalid VM dispatch body");
    };
    let forwarded = match (result, body) {
        ([], [Op::Store(m), call @ ..]) if !ownership_lowered && *m == params.len() => call,
        (
            [slot],
            [
                Op::Call {
                    function: copy,
                    arguments: 1,
                },
                Op::Store(m),
                call @ ..,
                Op::Store(write),
                Op::Load(read),
            ],
        ) if ownership_lowered
            && *m == params.len()
            && *write == params.len() + 1
            && read == write
            && numbered(&slot.name, "$owned")
            && Some(slot.ty) == f.result =>
        {
            check_tag(get(*copy)?, f, *tag)?;
            call
        }
        _ => return Err("invalid VM dispatch temporaries"),
    };
    let [
        loads @ ..,
        Op::Call {
            function,
            arguments,
        },
    ] = forwarded
    else {
        return Err("invalid VM dispatch call");
    };
    if *arguments != args.len()
        || loads.len() != args.len()
        || loads
            .iter()
            .enumerate()
            .any(|(i, op)| !matches!(op, Op::Load(s) if *s == i + 1))
    {
        return Err("invalid VM dispatch argument order");
    }

    // The ordinary stack and ownership checks still run for each call.
    // Only the user function consumes a frame from the configured call limit.
    let mut target = get(*function)?;
    if ownership_lowered && args.is_empty() {
        target = get(nullary_target(target, f)?)?;
    }
    if target.helper.is_some()
        || target.name.starts_with('$')
        || target.name == "main"
        || target.result != f.result
        || target.parameter_count != args.len()
        || target
            .body
            .slots
            .iter()
            .zip(args)
            .any(|(slot, ty)| slot.borrowed || slot.ty != *ty)
    {
        return Err("invalid VM dispatch target");
    }
    owners::check_dispatch(params, f.result, &image.records, &target.name)
}
