//! A deep copy starts with a temporary holding references to the source.
//! Prove that every active enum field or fixed row is replaced before use.
use super::*;

#[derive(Default)]
pub(super) struct Copies {
    pub seeds: HashSet<NodeId>,
    pub row_writes: HashSet<NodeId>,
    pub writes: HashMap<NodeId, Vec<bool>>,
}

impl Copies {
    pub fn inspect(
        program: &Program,
        records: &[records::Record],
        layouts: &[records::Layout],
        mut pending: HashSet<NodeId>,
    ) -> Check<Self> {
        let mut plan = Self::default();
        if !pending.is_empty() {
            for f in &program.function_definitions {
                plan.block(&f.body, records, layouts, &mut pending)?;
            }
            plan.block(&program.statements, records, layouts, &mut pending)?;
            if !pending.is_empty() {
                return Err("write outside a complete array or enum copy");
            }
        }
        Ok(plan)
    }

    fn block(
        &mut self,
        body: &[Statement],
        records: &[records::Record],
        layouts: &[records::Layout],
        pending: &mut HashSet<NodeId>,
    ) -> Check {
        for (i, s) in body.iter().enumerate() {
            match &s.kind {
                S::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    self.block(then_body, records, layouts, pending)?;
                    self.block(else_body, records, layouts, pending)?;
                }
                S::For { body: items, .. } => {
                    if let Some(S::Assignment { target, value }) = items.last().map(|s| &s.kind)
                        && !target.projections.is_empty()
                        && pending.contains(&value.id)
                    {
                        let (seed, prior) = body[..i]
                            .split_last()
                            .ok_or("missing fixed row copy source")?;
                        if let S::Binding { value, .. } = &seed.kind
                            && let E::FieldAccess { type_id, .. } = &value.kind
                            && let Some((fields, retains)) =
                                records::get(records, type_id.0)?.fixed_copy_prefix()
                        {
                            let start = prior
                                .len()
                                .checked_sub(1 + fields + retains)
                                .ok_or("missing fixed record copy source")?;
                            fixed_record(
                                &body[start..],
                                *type_id,
                                &records[type_id.0],
                                pending,
                                self,
                            )?;
                        } else {
                            fixed_source(prior, seed)?;
                            fixed_rows(seed, s, pending, self)?;
                        }
                    }
                    self.block(items, records, layouts, pending)?;
                }
                S::While { body, .. } => self.block(body, records, layouts, pending)?,
                S::Binding {
                    id: dst,
                    borrowed: false,
                    mutable: true,
                    ty: Type::Named(id),
                    value,
                    ..
                } if records[id.0].variants.is_some()
                    && layouts[id.0].contains_dynamic
                    && variable(value).is_some() =>
                {
                    let Some(S::Binding {
                        id: src,
                        borrowed: true,
                        mutable: false,
                        ..
                    }) = i.checked_sub(1).map(|at| &body[at].kind)
                    else {
                        return Err("missing enum copy source");
                    };
                    let def = &records[id.0];
                    let variants = def.variants.as_ref().ok_or("expected enum variants")?;
                    let arms = body[i + 1..]
                        .get(..variants.len())
                        .ok_or("incomplete enum copy")?;
                    if variable(value) != Some(src.0) {
                        return Err("wrong enum copy source");
                    }
                    self.seeds.insert(s.id);
                    for (tag, arm) in arms.iter().enumerate() {
                        let S::If {
                            condition,
                            then_body,
                            else_body,
                            ..
                        } = &arm.kind
                        else {
                            return Err("missing enum copy branch");
                        };
                        if !else_body.is_empty()
                            || records::tag_test(condition, records) != Some((*src, id.0, tag))
                        {
                            return Err("invalid enum copy tag");
                        }
                        let Some((last, prefix)) = then_body.split_last() else {
                            return Err("empty enum copy branch");
                        };
                        // Neither a partial copy nor the original alias may escape.
                        let mut read = false;
                        let mut escape = false;
                        crate::ir::visit_body(
                            prefix,
                            &mut |e| read |= variable(e) == Some(dst.0),
                            &mut |s| {
                                escape |= match &s.kind {
                                    S::Assignment { target, .. } => target.id == *dst,
                                    S::Return { .. } | S::Break | S::Continue => true,
                                    _ => false,
                                }
                            },
                        );
                        let S::Assignment { target, value } = &last.kind else {
                            return Err("missing enum copy write");
                        };
                        if read
                            || escape
                            || target.id != *dst
                            || !target.projections.is_empty()
                            || !pending.remove(&value.id)
                        {
                            return Err("invalid enum copy destination");
                        }
                        let E::Construct {
                            fields,
                            base: None,
                            type_id,
                            ..
                        } = &value.kind
                        else {
                            return Err("expected enum copy");
                        };
                        let mut source_fields = Vec::new();
                        for f in fields {
                            if !matches!(f.origin, crate::ir::FieldValueOrigin::Generated { .. }) {
                                return Err("expected generated enum copy");
                            }
                            let direct = match &f.value.kind {
                                E::FieldAccess {
                                    base,
                                    type_id: record,
                                    field_id,
                                    ..
                                } if variable(base) == Some(src.0)
                                    && record == id
                                    && *field_id == f.id =>
                                {
                                    true
                                }
                                E::Variable { id, .. } if id != dst => false,
                                _ => return Err("invalid enum copy operand"),
                            };
                            source_fields.push((f.id.0, direct));
                        }
                        if type_id != id {
                            return Err("wrong enum copy type");
                        }
                        self.writes.insert(
                            value.id,
                            def.copy_transfers(tag, &source_fields, &layouts[id.0])?,
                        );
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

// Every field comes from the same borrow. A row loop finishes before the
// next projection, and the constructor consumes those exact temporaries.
fn fixed_record(
    body: &[Statement],
    record: crate::ir::TypeId,
    definition: &records::Record,
    pending: &mut HashSet<NodeId>,
    plan: &mut Copies,
) -> Check {
    let (read, mut rest) = body.split_first().ok_or("missing fixed record copy")?;
    let (source, input) = binding(read, true)?;
    let span = read.span;
    if input.ty != Type::Named(record)
        || input.span != span
        || !matches!(&read.kind, S::Binding { name, .. } if records::temporary(name))
    {
        return Err("wrong fixed record copy source");
    }
    let mut values = Vec::new();
    for (index, ty) in definition.field_types().enumerate() {
        let (select, tail) = rest.split_first().ok_or("missing fixed record field")?;
        rest = tail;
        let S::Binding {
            id,
            value,
            name,
            mutable,
            borrowed: false,
            ..
        } = &select.kind
        else {
            return Err("missing fixed record field binding");
        };
        if !records::temporary(name)
            || *mutable != matches!(ty, ValueType::Array(_))
            || !matches!(&value.kind, E::FieldAccess { base, type_id, field_id, .. }
                if variable(base) == Some(source.0)
                    && *type_id == record && field_id.0 == index)
        {
            return Err("wrong fixed record field source");
        }
        match ty {
            ValueType::Array(_) => {
                let (cycle, tail) = rest.split_first().ok_or("missing fixed record row loop")?;
                fixed_rows(select, cycle, pending, plan)?;
                rest = tail;
            }
            ValueType::Scalar(Scalar::String) => {
                let (retain, tail) = rest.split_first().ok_or("missing fixed record retain")?;
                if !matches!(&retain.kind, S::StringManage { retain: true, value }
                        if variable(value) == Some(id.0))
                {
                    return Err("wrong fixed record string retain");
                }
                rest = tail;
            }
            _ => {}
        }
        values.push(*id);
    }
    let finish = rest.first().ok_or("missing fixed record constructor")?;
    let (_, result) = binding(finish, false)?;
    let E::Construct {
        type_id,
        base: None,
        fields,
        ..
    } = &result.kind
    else {
        return Err("missing fixed record constructor");
    };
    // All generated operations, including the allocation in each loop,
    // report the original record expression on failure.
    let mut expressions = true;
    let mut statements = true;
    crate::ir::visit_body(
        &body[1..=body.len() - rest.len()],
        &mut |e| expressions &= e.span == span,
        &mut |s| statements &= s.span == span,
    );
    if !expressions || !statements {
        return Err("inconsistent fixed record origin");
    }
    if *type_id != record
        || !matches!(&finish.kind, S::Binding { name, .. } if records::temporary(name))
        || fields.len() != values.len()
        || fields
            .iter()
            .zip(values)
            .enumerate()
            .any(|(index, (field, value))| {
                field.id.0 != index
                    || variable(&field.value) != Some(value.0)
                    || field.origin != (crate::ir::FieldValueOrigin::Generated { span })
            })
    {
        return Err("wrong fixed record constructor operands");
    }
    Ok(())
}

fn fixed_source(prior: &[Statement], seed: &Statement) -> Check {
    let S::Binding { value, .. } = &seed.kind else {
        return Err("missing fixed row copy source");
    };
    let source = match &value.kind {
        E::FieldAccess { base, .. } => variable(base),
        _ => variable(value),
    };
    // Earlier fields in a record may already have been fetched.
    let borrowed = prior
        .iter()
        .rev()
        .find(|s| !matches!(value.kind, E::FieldAccess { .. }) || !same_record_field(s, source));
    if !matches!(borrowed.map(|s| &s.kind),
        Some(S::Binding { id, borrowed: true, mutable: false, .. }) if Some(id.0) == source)
    {
        return Err("invalid fixed row copy source");
    }
    Ok(())
}

// Only the outer seed comes from a borrow. Each inner seed must be the
// current row of its parent and finish copying before the parent advances.
fn fixed_rows(
    seed: &Statement,
    cycle: &Statement,
    pending: &mut HashSet<NodeId>,
    plan: &mut Copies,
) -> Check {
    let S::Binding {
        id: dst,
        name,
        mutable: true,
        borrowed: false,
        ty: Type::Array { length, element },
        ..
    } = &seed.kind
    else {
        return Err("missing fixed row copy destination");
    };
    if !records::temporary(name) || seed.span != cycle.span {
        return Err("invalid fixed row copy source");
    }
    let S::For {
        initializer,
        condition,
        update,
        body,
    } = &cycle.kind
    else {
        return Err("missing fixed row copy loop");
    };
    let S::Binding {
        id: cursor,
        borrowed: false,
        mutable: true,
        value: zero,
        ..
    } = &initializer.kind
    else {
        return Err("invalid fixed row copy cursor");
    };
    if zero.kind != E::Integer(0)
        || !arithmetic(condition, BinaryOp::Less, *cursor, *length as i128)
        || !cursor_step(update, *cursor, BinaryOp::Add)
    {
        return Err("fixed row copy must cover the full length");
    }
    let (item, result, write) = match (element.as_ref(), body.as_slice()) {
        (Type::DynamicArray { .. }, [read, range, count, alloc, fill, write]) => {
            let (row, item) = binding(read, true)?;
            (item, row_copy(row, range, count, alloc, fill, None)?, write)
        }
        (Type::Array { .. }, [read, inner, write]) => {
            let S::Binding { id, value, ty, .. } = &read.kind else {
                return Err("missing nested fixed row");
            };
            if ty != element.as_ref() || read.span != cycle.span {
                return Err("invalid nested fixed row");
            }
            fixed_rows(read, inner, pending, plan)?;
            (value, *id, write)
        }
        _ => return Err("incomplete fixed row copy"),
    };
    if !matches!(&item.kind, E::Index { base, index }
        if variable(base) == Some(dst.0) && variable(index) == Some(cursor.0))
    {
        return Err("wrong fixed row read");
    }
    let S::Assignment { target, value } = &write.kind else {
        return Err("missing fixed row destination");
    };
    if target.id != *dst
        || variable(value) != Some(result.0)
        || !matches!(target.projections.as_slice(), [AssignmentProjection::Index { index, .. }]
            if variable(index) == Some(cursor.0) && index.span == cycle.span)
        || !pending.remove(&value.id)
    {
        return Err("wrong fixed row destination");
    }
    plan.seeds.insert(seed.id);
    plan.row_writes.insert(value.id);
    Ok(())
}

fn same_record_field(s: &Statement, src: Option<usize>) -> bool {
    matches!(&s.kind, S::Binding { value, borrowed: false, mutable: false, name, .. }
        if records::temporary(name)
            && matches!(&value.kind, E::FieldAccess { base, .. } if variable(base) == src))
}

fn binding(s: &Statement, borrow: bool) -> Check<(BindingId, &Expr)> {
    match &s.kind {
        S::Binding {
            id,
            value,
            mutable: false,
            borrowed,
            ..
        } if *borrowed == borrow => Ok((*id, value)),
        _ => Err("missing row copy binding"),
    }
}

// A successful push reads each field from the borrowed record, copies
// every array in full and constructs one new value before opening a slot.
pub(super) fn pushed_record(
    read: &Statement,
    steps: &[Statement],
    last: &Statement,
    frame: &Frame<'_>,
) -> Check<BindingId> {
    let (source, input) = binding(read, true)?;
    if variable(input).is_none() {
        return Err("invalid push record source");
    }
    copied_record(source, &input.ty, steps, last, frame, records::MAX_DEPTH)
}

// Each nested record borrows its own field, copies its arrays, then binds
// the completed constructor. Record validation bounds the nesting depth.
fn copied_record(
    source: BindingId,
    input: &Type,
    mut steps: &[Statement],
    last: &Statement,
    frame: &Frame<'_>,
    depth: usize,
) -> Check<BindingId> {
    let remaining = depth.checked_sub(1).ok_or("push record copy too deep")?;
    let (result, record) = binding(last, false)?;
    let E::Construct {
        type_id,
        base: None,
        fields,
        ..
    } = &record.kind
    else {
        return Err("missing push record");
    };
    if input != &record.ty {
        return Err("invalid push record source");
    }
    let mut copied_array = false;
    for (index, field) in fields.iter().enumerate() {
        let Some((select, rest)) = steps.split_first() else {
            return Err("missing push field");
        };
        steps = rest;
        let output = variable(&field.value).ok_or("wrong push field value")?;
        let borrowed = matches!(field.value.ty, Type::DynamicArray { .. } | Type::Named(_));
        let (id, projection) = binding(select, borrowed)?;
        if field.id.0 != index
            || projection.ty != field.value.ty
            || !matches!(field.origin, crate::ir::FieldValueOrigin::Generated { .. })
            || !matches!(&projection.kind, E::FieldAccess { type_id: ty, field_id, base, .. }
                if ty == type_id && *field_id == field.id && variable(base) == Some(source.0))
        {
            return Err("wrong push field source");
        }
        let copied = match &projection.ty {
            Type::DynamicArray { .. } => {
                let [range, count, alloc, cycle, rest @ ..] = steps else {
                    return Err("missing push field copy");
                };
                steps = rest;
                copied_array = true;
                row_copy(id, range, count, alloc, cycle, Some(frame))?
            }
            Type::Named(_) => {
                // Entry.value, for example, must use the Row built from that
                // very field. Consume exactly its copy before the next field.
                let end = steps
                    .iter()
                    .position(|s| matches!(&s.kind, S::Binding { id, .. } if id.0 == output))
                    .ok_or("missing nested push record")?;
                let copied = copied_record(
                    id,
                    &projection.ty,
                    &steps[..end],
                    &steps[end],
                    frame,
                    remaining,
                )?;
                steps = &steps[end + 1..];
                copied_array = true;
                copied
            }
            Type::String => {
                let Some((retain, rest)) = steps.split_first() else {
                    return Err("missing push field retain");
                };
                if !matches!(&retain.kind, S::StringManage { value, retain: true }
                    if variable(value) == Some(id.0))
                {
                    return Err("wrong push field retain");
                }
                steps = rest;
                id
            }
            Type::Integer(_) | Type::Bool | Type::F32 | Type::F64 => id,
            Type::Array { element, .. } if Element::from_ir(element)?.plain_values() => id,
            _ => return Err("unsupported push record field"),
        };
        if output != copied.0 {
            return Err("wrong push field value");
        }
    }
    if !steps.is_empty() || !copied_array {
        return Err("invalid push record copy");
    }
    Ok(result)
}

// Both fixed rows and successful pushes copy the full selected row.
// dynamic::sequences checks the counted loop and its destination.
pub(super) fn row_copy(
    row: BindingId,
    range: &Statement,
    count: &Statement,
    alloc: &Statement,
    fill: &Statement,
    pushed_field: Option<&Frame<'_>>,
) -> Check<BindingId> {
    let row_len =
        |e: &Expr| matches!(&e.kind, E::ArrayLength { value } if variable(value) == Some(row.0));
    let (size, n) = binding(count, false)?;
    let (result, allocation) = binding(alloc, false)?;
    if !matches!(&range.kind, S::ArrayRangeCheck { length, start, end }
        if row_len(length) && start.kind == E::Integer(0) && row_len(end))
        || !matches!(&n.kind, E::Binary { op: BinaryOp::Subtract, left, right }
            if row_len(left) && right.kind == E::Integer(0))
        || !matches!(&allocation.kind, E::ArrayAllocate { length, .. } if variable(length) == Some(size.0))
    {
        return Err("row copy must use the full row");
    }

    let S::For {
        initializer, body, ..
    } = &fill.kind
    else {
        return Err("missing row copy loop");
    };
    let S::Binding { id: cursor, .. } = &initializer.kind else {
        return Err("missing row cursor");
    };
    // The generated subscript evaluates row[cursor + 0] in these temporaries.
    let [base, index, zero, sum, read, copy @ .., write] = body.as_slice() else {
        return Err("missing row subscript");
    };
    let (base, input) = binding(base, true)?;
    let (left, i) = binding(index, true)?;
    let (right, offset) = binding(zero, true)?;
    let (at, add) = binding(sum, false)?;
    let (item, subscript) = binding(read, true)?;
    if variable(input) != Some(row.0)
        || variable(i) != Some(cursor.0)
        || offset.kind != E::Integer(0)
        || !matches!(&add.kind, E::Binary { op: BinaryOp::Add, left: a, right: b }
            if variable(a) == Some(left.0) && variable(b) == Some(right.0))
        || !matches!(&subscript.kind, E::Index { base: a, index: b }
            if variable(a) == Some(base.0) && variable(b) == Some(at.0))
    {
        return Err("wrong row subscript");
    }
    let scalar = matches!(
        subscript.ty,
        Type::Bool | Type::Integer(_) | Type::F32 | Type::F64 | Type::String
    );
    if scalar || pushed_field.is_some() {
        // A deeper copy starts with a borrow instead of a store. Check
        // support for the element type before interpreting those steps.
        let manager = match (&subscript.ty, pushed_field) {
            (Type::Named(id), Some(frame)) => {
                records::copied_row_needs_retain(frame.layouts, id.0)?.then_some(frame)
            }
            _ if scalar => None,
            _ => return Err("unsupported push record field"),
        };
        let [store, rest @ ..] = copy else {
            return Err("expected one row element copy");
        };
        let (out, source) = binding(store, false)?;
        let valid_retain = if let Some(frame) = manager {
            matches!(rest, [s] if frame.manages(s, true, Some(out.0)))
        } else if subscript.ty == Type::String {
            matches!(rest, [s] if matches!(&s.kind, S::StringManage { retain: true, value }
                if variable(value) == Some(out.0)))
        } else {
            rest.is_empty()
        };
        if !valid_retain
            || variable(source) != Some(item.0)
            || !matches!(&write.kind, S::ArrayInitialize { value, .. } if variable(value) == Some(out.0))
        {
            return Err("wrong row element value");
        }
        return Ok(result);
    }

    // Further copies may only inspect this element and their own temporaries.
    let mut locals = HashSet::from([item]);
    crate::ir::visit_body(copy, &mut |_| {}, &mut |s| {
        if let S::Binding { id, .. } = &s.kind {
            locals.insert(*id);
        }
    });
    if !copy_expressions(copy, |id| locals.contains(&id))
        || !matches!(&write.kind, S::ArrayInitialize { value, .. }
            if matches!(&value.kind, E::Variable { id, .. } if *id != item && locals.contains(id)))
    {
        return Err("unexpected input during row copy");
    }
    Ok(result)
}

// A copy initializer may inspect its input and create new storage. Arbitrary
// calls would let the initializer observe values before the copy is complete.
pub(super) fn copy_expressions(body: &[Statement], allow: impl Fn(BindingId) -> bool) -> bool {
    let mut valid = true;
    crate::ir::visit_body(
        body,
        &mut |e| {
            valid &= match &e.kind {
                E::Variable { id, .. } => allow(*id),
                E::Integer(_)
                | E::FieldAccess { .. }
                | E::Index { .. }
                | E::ArrayLength { .. }
                | E::ArrayAllocate { .. }
                | E::Construct { base: None, .. }
                | E::Binary {
                    op: BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Less | BinaryOp::Equal,
                    ..
                } => true,
                _ => false,
            };
        },
        &mut |_| {},
    );
    valid
}
