//! Check both the order of the element visits and the lifetime of the storage.
use super::*;

pub(super) fn check(
    f: &FunctionDefinition,
    retain: bool,
    functions: &[FunctionDefinition],
) -> Check {
    let p = &f.parameters[0];
    let [action, ret] = f.body.as_slice() else {
        return Err("invalid array manager");
    };
    if !matches!(ret.kind, S::Return { value: None }) {
        return Err("invalid manager return");
    }
    let (cycle, length, element) = match &p.ty {
        Type::Array { length, element } => (action, Some(*length), element.as_ref()),
        Type::DynamicArray { element } if !retain => {
            let S::If {
                condition,
                then_body,
                else_body,
            } = &action.kind
            else {
                return Err("missing last owner test");
            };
            let [cycle, free] = then_body.as_slice() else {
                return Err("invalid array cleanup");
            };
            if !else_body.is_empty()
                || !matches!(&condition.kind,E::ArrayReleaseOwner{value} if variable(value)==Some(p.id.0))
                || !matches!(&free.kind,S::ArrayFree{value} if variable(value)==Some(p.id.0))
            {
                return Err("array storage must be freed by the last owner");
            }
            (cycle, None, element.as_ref())
        }
        _ => return Err("invalid array manager type"),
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
    let n = length.unwrap_or(0) as i128;
    let (cmp, step, limit) = if retain {
        (BinaryOp::Less, BinaryOp::Add, n)
    } else {
        (BinaryOp::Greater, BinaryOp::Subtract, 0)
    };
    let valid_start = if length.is_some() {
        start.kind == E::Integer(if retain { 0 } else { n })
    } else {
        matches!(&start.kind,E::ArrayLength{value} if variable(value)==Some(p.id.0))
    };
    if !valid_start || !arithmetic(condition, cmp, *id, limit) || !cursor_step(update, *id, step) {
        return Err("invalid array manager traversal");
    }
    if !managed(element) && body.is_empty() {
        return Ok(());
    }
    let [item] = body.as_slice() else {
        return Err("invalid manager loop body");
    };
    let value = match &item.kind {
        S::StringManage {
            value,
            retain: action,
        } if *action == retain => value,
        // The checked call signature makes the child one dimension smaller.
        S::Call {
            function_id,
            arguments,
            ..
        } if functions[function_id.0].lowering == f.lowering && arguments.len() == 1 => {
            &arguments[0]
        }
        _ => return Err("expected element management"),
    };
    let E::Index { base, index } = &value.kind else {
        return Err("invalid element");
    };
    let cursor = if retain {
        variable(index) == Some(id.0)
    } else {
        arithmetic(index, BinaryOp::Subtract, *id, 1)
    };
    if variable(base) != Some(p.id.0) || !cursor {
        return Err("array manager must visit every element exactly once");
    }
    Ok(())
}
