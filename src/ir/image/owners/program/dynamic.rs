//! A freshly allocated array may only be written by its counted loop and,
//! for append, one final store. The array becomes readable after both.
use super::*;

pub(super) fn check(body: &[Statement]) -> Check {
    let mut allocations = 0;
    let mut writes = 0;
    crate::ir::visit_body(
        body,
        &mut |e| {
            if matches!(e.kind, E::ArrayAllocate { .. }) {
                allocations += 1;
            }
        },
        &mut |s| {
            if matches!(s.kind, S::ArrayInitialize { .. }) {
                writes += 1;
            }
        },
    );
    if allocations == 0 && writes == 0 {
        return Ok(());
    }
    for (i, s) in body.iter().enumerate() {
        let S::Binding {
            id,
            value: expr,
            mutable: false,
            borrowed: false,
            ..
        } = &s.kind
        else {
            continue;
        };
        let E::ArrayAllocate { length, .. } = &expr.kind else {
            continue;
        };
        let Some(S::Binding {
            id: count,
            value: size,
            mutable: false,
            borrowed: false,
            ..
        }) = i.checked_sub(1).map(|n| &body[n].kind)
        else {
            return Err("missing immutable array count");
        };
        let append = arithmetic(length, BinaryOp::Add, *count, 1);
        if append {
            if !matches!(size.kind, E::ArrayLength { .. } | E::Integer(0..)) {
                return Err("invalid append count");
            }
        } else if variable(length) != Some(count.0) {
            return Err("invalid allocation count");
        }
        let Some((cycle, tail)) = body[i + 1..].split_first() else {
            return Err("missing initialization loop");
        };
        let S::For {
            initializer,
            condition,
            body: items,
            update,
        } = &cycle.kind
        else {
            return Err("expected initialization loop");
        };
        let S::Binding {
            id: cursor,
            mutable: true,
            borrowed: false,
            value: zero,
            ..
        } = &initializer.kind
        else {
            return Err("missing initialization cursor");
        };
        if zero.kind != E::Integer(0)
            || !matches!(&condition.kind, E::Binary{left,op:BinaryOp::Less,right} if variable(left)==Some(cursor.0) && variable(right)==Some(count.0))
            || !cursor_step(update, *cursor, BinaryOp::Add)
        {
            return Err("initialization must cover the allocated length");
        }
        item(items, *id)?;
        allocations -= 1;
        writes -= 1;
        if append {
            let end = tail
                .iter()
                .position(|s| matches!(s.kind, S::ArrayInitialize { .. }))
                .ok_or("missing append element")?;
            item(&tail[..=end], *id)?;
            writes -= 1;
        }
    }
    if allocations != 0 || writes != 0 {
        return Err("unpaired array allocation or initialization");
    }
    Ok(())
}

fn item(body: &[Statement], target: BindingId) -> Check {
    let Some((last, steps)) = body.split_last() else {
        return Err("missing initialization");
    };
    if !matches!(&last.kind,S::ArrayInitialize{array,value} if variable(array)==Some(target.0) && variable(value).is_some())
        || steps.iter().any(|s| {
            !matches!(
                s.kind,
                S::Binding { .. } | S::StringManage { retain: true, .. }
            )
        })
    {
        return Err("invalid element initializer");
    }
    let mut reads = false;
    crate::ir::visit_body(
        steps,
        &mut |e| reads |= variable(e) == Some(target.0),
        &mut |_| {},
    );
    if reads {
        return Err("read of unfinished array");
    }
    Ok(())
}
