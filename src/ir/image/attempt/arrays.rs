//! A checked window carries two absolute offsets. Assignment checks carry
//! the row and column slots all the way to the write.
use super::functions::SourceRange;
use super::*;
use crate::ir::{AssignmentProjection, AssignmentTarget};

pub(super) fn slice(f: &FunctionDefinition, flag: BindingId) -> Check {
    let span = f.span;
    let [window, inputs @ .., _] = f.parameters.as_slice() else {
        return Err("missing protected slice arguments");
    };
    let range = match inputs {
        [i] if i.name == "$index" => false,
        [a, b] if a.name == "$first" && b.name == "$end" => true,
        _ => return Err("invalid protected slice arguments"),
    };
    let [bindings @ .., test, check, ret] = f.body.as_slice() else {
        return Err("missing protected slice check");
    };
    if window.name != "$window"
        || bindings.len() != inputs.len() + 1
        || f.body.iter().any(|s| s.span != span)
        || f.parameters
            .iter()
            .any(|p| p.span != span || p.borrow.is_some())
    {
        return Err("invalid protected slice origins");
    }
    let endpoint = |e: &Expr, i| {
        matches!(&e.kind, E::Index { base, index }
        if read(base) == Some(window.id) && matches!(index.kind, E::Integer(n) if n==i)
        && e.span == span && base.span == span && index.span == span)
    };
    let mut slots = Vec::new();
    for (i, s) in bindings.iter().enumerate() {
        let S::Binding {
            id,
            name,
            value,
            mutable: false,
            borrowed: false,
            ..
        } = &s.kind
        else {
            return Err("invalid protected slice operand");
        };
        let valid = if i == 0 {
            matches!(&value.kind, E::Binary { op: BinaryOp::Subtract, left, right }
                if endpoint(left, 1) && endpoint(right, 0))
        } else {
            read(value) == Some(inputs[i - 1].id)
        };
        if name != "$operand" || value.span != span || !valid {
            return Err("invalid protected slice length or offset");
        }
        slots.push(*id);
    }
    let (length, start, end) = match &check.kind {
        S::ArrayRangeCheck { length, start, end } if range => (length, start, Some(end)),
        S::ArrayIndexCheck { length, index } if !range => (length, index, None),
        _ => return Err("invalid protected slice operation"),
    };
    if ![length, start]
        .into_iter()
        .chain(end)
        .map(|v| (read(v), v.span))
        .eq(slots.iter().map(|&id| (Some(id), span)))
    {
        return Err("protected slice check uses another operand");
    }
    let (mut predicate, code) = aggregates::slice_check(
        &parameter(length)?,
        &parameter(start)?,
        end.map(parameter).transpose()?.as_ref(),
        span,
    );
    guard_at(test, Some(flag), &mut predicate, code, check.id, span)?;
    success(f)?;
    let S::Return { value: Some(value) } = &ret.kind else {
        return Err("missing slice result");
    };
    let ok = &generated(value, 3)?[1].value;
    let offsets = match &ok.kind {
        E::Array(pair) if range && pair.len() == 2 => &pair[..],
        _ if !range => std::slice::from_ref(ok),
        _ => return Err("invalid protected slice result"),
    };
    if !offsets.iter().zip(inputs).all(|(offset, p)| matches!(&offset.kind,
        E::Binary { op: BinaryOp::Add, left, right }
            if offset.span == span && endpoint(left, 0) && read(right) == Some(p.id) && right.span == span))
    {
        return Err("invalid protected slice absolute offset");
    }
    Ok(())
}

// The mode branch checks the bracket in both modes. Only the protected arm
// can return Err. Its Stop identifies the ordinary check in the other arm.
pub(super) fn writes(
    body: &[Statement],
    flag: Option<BindingId>,
) -> Result<HashSet<NodeId>, &'static str> {
    let mut covered = HashSet::new();
    let mut pending = Vec::new();
    for (pc, stmt) in body.iter().enumerate() {
        match &stmt.kind {
            S::If {
                branch: BranchOrigin::Check,
                condition,
                then_body,
                else_body,
            } if flag.is_some() && read(condition) == flag && !else_body.is_empty() => {
                let ([guard], [check]) = (then_body.as_slice(), else_body.as_slice()) else {
                    return Err("invalid assignment check arms");
                };
                let S::ArrayIndexCheck { index, .. } = &check.kind else {
                    return Err("missing ordinary assignment check");
                };
                let position = parameter(index)?;
                let Some(S::Binding {
                    id,
                    mutable: false,
                    borrowed: false,
                    value,
                    ..
                }) = pc.checked_sub(1).map(|i| &body[i].kind)
                else {
                    return Err("missing checked assignment index");
                };
                if *id != position.id
                    || condition.span != stmt.span
                    || check.span != stmt.span
                    || index.span != stmt.span
                    || !SourceRange::encode(stmt.span)?.contains(&SourceRange::encode(value.span)?)
                {
                    return Err("invalid assignment index origin");
                }
                pending.push((pc, guard, check, position));
                covered.insert(stmt.id);
                covered.insert(check.id);
            }
            S::Assignment { target, .. } if !target.projections.is_empty() => {
                verify_path(body, target, &pending, &mut covered)?;
                pending.clear();
            }
            _ => {}
        }
    }
    if !pending.is_empty() {
        return Err("assignment check without a write");
    }
    Ok(covered)
}

fn verify_path(
    body: &[Statement],
    target: &AssignmentTarget,
    pending: &[(usize, &Statement, &Statement, Parameter)],
    covered: &mut HashSet<NodeId>,
) -> Check {
    if pending.len() != target.projections.len() {
        return Err("missing protected assignment check");
    }
    let mut source = Parameter {
        id: target.id,
        name: target.name.clone(),
        ty: target.root_ty.clone(),
        borrow: None,
        span: pending[0].2.span,
    };
    for (i, (projection, &(pc, test, check, ref position))) in
        target.projections.iter().zip(pending).enumerate()
    {
        let (AssignmentProjection::Index {
            index,
            span,
            element,
            ..
        }
        | AssignmentProjection::DynamicIndex {
            index,
            span,
            element,
        }) = projection;
        let S::ArrayIndexCheck { length, .. } = &check.kind else {
            return Err("missing ordinary assignment index");
        };
        let valid_length = match source.ty {
            Type::Array { length: n, .. } => matches!(length.kind, E::Integer(k) if k == n as i128),
            Type::DynamicArray { .. } => {
                matches!(&length.kind, E::ArrayLength {value} if read(value)==Some(source.id) && value.span == *span)
            }
            _ => false,
        };
        if check.span != *span
            || length.span != *span
            || !valid_length
            || read(index) != Some(position.id)
        {
            return Err("write does not use its checked array and index");
        }
        let (mut predicate, code) = aggregates::index_check(&source, position, *span);
        guard_at(test, None, &mut predicate, code, check.id, *span)?;
        if i + 1 < pending.len() {
            let Some(Statement {
                kind:
                    S::Binding {
                        id,
                        name,
                        mutable: false,
                        borrowed: true,
                        value,
                        ..
                    },
                id: step,
                span: at,
            }) = body.get(pc + 1)
            else {
                return Err("missing checked assignment row");
            };
            if *at != *span
                || value.span != *span
                || name != "$operand"
                || !matches!(&value.kind,E::Index {base, index} if read(base)==Some(source.id) && read(index)==Some(position.id)
                    && base.span == *span && index.span == *span)
            {
                return Err("assignment reads a different row");
            }
            covered.insert(*step);
            source = Parameter {
                id: *id,
                name: name.clone(),
                ty: element.clone(),
                borrow: None,
                span: *span,
            };
        }
    }
    Ok(())
}
