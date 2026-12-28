//! Check both the order of the element visits and the lifetime of the storage.
use super::*;

pub(super) fn check(
    f: &FunctionDefinition,
    retain: bool,
    functions: &[FunctionDefinition],
    layouts: &[records::Layout],
    records: &[records::Record],
) -> Check {
    let p = &f.parameters[0];
    if let Type::Named(id) = p.ty {
        let Some((last, actions)) = f.body.split_last() else {
            return Err("empty record manager");
        };
        if !matches!(last.kind, S::Return { value: None }) {
            return Err("invalid record manager return");
        }
        let def = &records[id.0];
        let check = |body: &[Statement], variant| {
            layouts[id.0].check_visits(
                retain,
                variant,
                body.iter().map(|s| {
                    let value = visit(s, f, retain, functions).ok()?;
                    match &value.kind {
                        E::FieldAccess { base, field_id, .. } if variable(base) == Some(p.id.0) => {
                            Some(field_id.0)
                        }
                        _ => None,
                    }
                }),
            )
        };
        let Some(names) = &def.variants else {
            return check(actions, None);
        };
        if actions.len() != names.len() {
            return Err("expected one manager branch per variant");
        }
        for (tag, (s, name)) in actions.iter().zip(names).enumerate() {
            let S::If {
                condition,
                then_body,
                else_body,
                ..
            } = &s.kind
            else {
                return Err("expected a tag test in enum manager");
            };
            if !else_body.is_empty()
                || records::tag_test(condition, records) != Some((p.id, id.0, tag))
            {
                return Err("invalid enum manager tag");
            }
            check(then_body, Some((def, name)))?;
        }
        return Ok(());
    }
    let [action, ret] = f.body.as_slice() else {
        return Err("invalid array manager");
    };
    if !matches!(ret.kind, S::Return { value: None }) {
        return Err("invalid manager return");
    }
    let (cycle, length, element) = match &p.ty {
        Type::Array { length, element } => (action, Some(*length), element.as_ref()),
        Type::DynamicArray { .. } if retain => {
            return if matches!(&action.kind, S::ArrayRetain { value } if variable(value) == Some(p.id.0))
            {
                Ok(())
            } else {
                Err("invalid array retain")
            };
        }
        Type::DynamicArray { element } => {
            let S::If {
                condition,
                then_body,
                else_body,
                ..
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
    if !ValueType::from_ir(element)?.managed(layouts) && body.is_empty() {
        return Ok(());
    }
    let [item] = body.as_slice() else {
        return Err("invalid manager loop body");
    };
    let value = visit(item, f, retain, functions)?;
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

fn visit<'a>(
    item: &'a Statement,
    f: &FunctionDefinition,
    retain: bool,
    functions: &[FunctionDefinition],
) -> Check<&'a Expr> {
    let value = match &item.kind {
        S::StringManage {
            value,
            retain: action,
        } if *action == retain => value,
        // The typed call must visit a child with the same operation.
        S::Call {
            function_id,
            arguments,
            ..
        } if functions[function_id.0].lowering == f.lowering && arguments.len() == 1 => {
            &arguments[0]
        }
        _ => return Err("expected element management"),
    };
    Ok(value)
}
