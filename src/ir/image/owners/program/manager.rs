//! A manager receives the entire array, visits every element once, then returns.
//! Checking the counter and index together prevents repeated or skipped releases.
use super::*;

fn arithmetic(e: &Expr, op: BinaryOp, slot: BindingId, n: i128) -> bool {
    matches!(&e.kind, E::Binary { op: actual, left, right }
        if *actual == op && variable(left) == Some(slot.0) && right.kind == E::Integer(n))
}

pub(super) fn fixed(f: &FunctionDefinition, retain: bool) -> Check {
    let param = &f.parameters[0];
    let Type::Array { length, .. } = param.ty else {
        return Err("expected a fixed array");
    };
    let [cycle, ret] = f.body.as_slice() else {
        return Err("invalid array manager");
    };
    let S::For {
        initializer,
        condition,
        update,
        body,
    } = &cycle.kind
    else {
        return Err("missing manager loop");
    };
    let S::Binding {
        id,
        mutable: true,
        borrowed: false,
        value: start,
        ..
    } = &initializer.kind
    else {
        return Err("invalid array cursor");
    };
    let S::Assignment {
        target,
        value: next,
    } = &update.kind
    else {
        return Err("invalid cursor update");
    };
    let [item] = body.as_slice() else {
        return Err("invalid manager loop body");
    };
    let S::StringManage {
        value,
        retain: action,
    } = &item.kind
    else {
        return Err("expected element management");
    };
    let E::Index { base, index } = &value.kind else {
        return Err("invalid element");
    };
    let n = length as i128;
    let (first, limit, cmp, step) = if retain {
        (0, n, BinaryOp::Less, BinaryOp::Add)
    } else {
        (n, 0, BinaryOp::Greater, BinaryOp::Subtract)
    };
    let cursor = if retain {
        variable(index) == Some(id.0)
    } else {
        arithmetic(index, BinaryOp::Subtract, *id, 1)
    };
    if !matches!(ret.kind, S::Return { value: None })
        || start.kind != E::Integer(first)
        || !arithmetic(condition, cmp, *id, limit)
        || target.id != *id
        || !arithmetic(next, step, *id, 1)
        || variable(base) != Some(param.id.0)
        || !cursor
        || *action != retain
    {
        return Err("array manager must visit every element exactly once");
    }
    Ok(())
}
