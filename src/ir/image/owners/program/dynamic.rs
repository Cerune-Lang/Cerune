//! A freshly allocated array may only be written by its counted loop and,
//! for append, one final store. A push to existing storage needs its own
//! length check and exactly one write to the newly opened slot.
use super::*;

struct Remaining<'a> {
    allocations: i32,
    writes: i32,
    functions: &'a [FunctionDefinition],
    copies: &'a copies::Copies,
}

impl Remaining<'_> {
    fn retain(&self, s: &Statement) -> bool {
        match &s.kind {
            S::StringManage { retain: true, .. } => true,
            S::Call { function_id, .. } => {
                self.functions[function_id.0].lowering == Some(LoweringKind::OwnershipRetain)
            }
            _ => false,
        }
    }

    fn copy_arm(&self, body: &[Statement]) -> bool {
        let Some((last, prefix)) = body.split_last() else {
            return false;
        };
        let S::Assignment { value, .. } = &last.kind else {
            return false;
        };
        if !self.copies.writes.contains_key(&value.id) {
            return false;
        }
        // Bindings can contain arbitrary expressions in source programs. A
        // generated copy only reads fields and copies their array elements.
        let mut valid = true;
        crate::ir::visit_body(
            prefix,
            &mut |expr| {
                valid &= matches!(
                    expr.kind,
                    E::Variable { .. }
                        | E::Integer(_)
                        | E::FieldAccess { .. }
                        | E::Index { .. }
                        | E::ArrayLength { .. }
                        | E::ArrayAllocate { .. }
                        | E::Construct { base: None, .. }
                        | E::Binary {
                            op: BinaryOp::Add
                                | BinaryOp::Subtract
                                | BinaryOp::Less
                                | BinaryOp::Equal,
                            ..
                        }
                );
            },
            &mut |_| {},
        );
        valid && self.initializer_steps(prefix)
    }

    fn initializer_steps(&self, steps: &[Statement]) -> bool {
        steps.iter().enumerate().all(|(i, s)| match &s.kind {
            S::Binding { .. } | S::ArrayRangeCheck { .. } => true,
            S::For { .. } if i > 0 => {
                matches!(
                    &steps[i - 1].kind,
                    S::Binding { value, mutable: false, borrowed: false, .. }
                        if matches!(value.kind, E::ArrayAllocate { .. })
                )
            }
            // Copies::inspect verified all tags, the source and the destination.
            // Apply the same initializer rules to the active payload's copy.
            S::If {
                then_body,
                else_body,
                ..
            } if else_body.is_empty() => self.copy_arm(then_body),
            _ => self.retain(s),
        })
    }
}

pub(super) fn check(
    body: &[Statement],
    functions: &[FunctionDefinition],
    copies: &copies::Copies,
) -> Check {
    let mut allocations = 0;
    let mut writes = 0;
    let mut opens = 0;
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
            } else if matches!(s.kind, S::ArrayOpenSlot { .. }) {
                opens += 1;
            }
        },
    );
    if allocations == 0 && writes == 0 && opens == 0 {
        return Ok(());
    }
    let mut remaining = Remaining {
        allocations,
        writes: writes - opens,
        functions,
        copies,
    };
    if opens > 0 && guarded_pushes(body, &remaining)? != opens {
        return Err("array push without capacity check");
    }
    sequences(body, &mut remaining)?;
    if remaining.allocations != 0 || remaining.writes != 0 {
        return Err("unpaired array allocation or initialization");
    }
    Ok(())
}

fn sequences(body: &[Statement], remaining: &mut Remaining<'_>) -> Check {
    let mut covered = 0;
    for (i, s) in body.iter().enumerate() {
        if i < covered {
            continue;
        }
        // A local allocation and its initialization must belong to the same
        // block. Never pair a count or a store across two branches.
        match &s.kind {
            S::If {
                then_body,
                else_body,
                ..
            } => {
                sequences(then_body, remaining)?;
                sequences(else_body, remaining)?;
            }
            S::While { body, .. } | S::For { body, .. } => sequences(body, remaining)?,
            _ => {}
        }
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
        item(items, *id, remaining)?;
        // item already visited every nested allocation in this counted loop.
        covered = i + 2;
        remaining.allocations -= 1;
        remaining.writes -= 1;
        if append {
            let end = tail
                .iter()
                .position(|s| matches!(s.kind, S::ArrayInitialize { .. }))
                .ok_or("missing append element")?;
            item(&tail[..=end], *id, remaining)?;
            // The appended row may have its own allocation in this same block.
            covered = i + 3 + end;
            remaining.writes -= 1;
        }
    }
    Ok(())
}

fn item(body: &[Statement], target: BindingId, remaining: &mut Remaining<'_>) -> Check {
    let Some((last, steps)) = body.split_last() else {
        return Err("missing initialization");
    };
    if !matches!(&last.kind,S::ArrayInitialize{array,value} if variable(array)==Some(target.0) && variable(value).is_some())
        || !remaining.initializer_steps(steps)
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
    // A row must finish its own counted loop before transfer to the parent.
    sequences(steps, remaining)
}

// A push can occur inside a source loop or branch. Match the adjacent
// comparison and branch so no other call can consume the last free slot.
fn guarded_pushes(body: &[Statement], remaining: &Remaining<'_>) -> Check<i32> {
    let mut count = 0;
    for (i, stmt) in body.iter().enumerate() {
        match &stmt.kind {
            S::If {
                condition,
                then_body,
                else_body,
            } => {
                if let [copy @ .., open, init] = then_body.as_slice()
                    && let S::ArrayOpenSlot { value } = &open.kind
                {
                    let array = variable(value).ok_or("missing push target")?;
                    let Some(test) = i.checked_sub(1).map(|n| &body[n]) else {
                        return Err("missing capacity test");
                    };
                    if !else_body.is_empty()
                        || !guard(test, condition, array)
                        || test.span != stmt.span
                        || open.span != stmt.span
                        || init.span != stmt.span
                    {
                        return Err("invalid capacity test");
                    }
                    let copied = match copy {
                        [first, rest @ ..]
                            if rest.is_empty()
                                || (rest.len() == 1 && remaining.retain(&rest[0])) =>
                        {
                            let S::Binding {
                                id,
                                value,
                                mutable: false,
                                borrowed: false,
                                ..
                            } = &first.kind
                            else {
                                return Err("invalid push item");
                            };
                            if variable(value).is_none() {
                                return Err("invalid push copy");
                            }
                            *id
                        }
                        // Only the verified tag arms may follow a mutable enum seed.
                        [read, seed, arms @ ..]
                            if remaining.copies.seeds.contains(&seed.id)
                                && matches!(&read.kind, S::Binding { value, .. } if variable(value).is_some())
                                && arms.iter().all(|s| matches!(s.kind, S::If { .. }))
                                && remaining.initializer_steps(arms) =>
                        {
                            let S::Binding { id, .. } = &seed.kind else {
                                return Err("invalid push enum target");
                            };
                            *id
                        }
                        // A dynamic row is copied into its own storage only when
                        // the capacity test succeeds. Validate that entire copy.
                        [read, range, count, alloc, cycle]
                            if matches!(range.kind, S::ArrayRangeCheck { .. })
                                && matches!(count.kind, S::Binding { .. })
                                && matches!(cycle.kind, S::For { .. }) =>
                        {
                            let S::Binding {
                                value: src,
                                borrowed: true,
                                mutable: false,
                                ..
                            } = &read.kind
                            else {
                                return Err("invalid push row source");
                            };
                            let S::Binding {
                                id,
                                value,
                                borrowed: false,
                                mutable: false,
                                ..
                            } = &alloc.kind
                            else {
                                return Err("invalid push row target");
                            };
                            if variable(src).is_none()
                                || !matches!(value.kind, E::ArrayAllocate { .. })
                            {
                                return Err("invalid push row");
                            }
                            *id
                        }
                        _ => return Err("invalid push item"),
                    };
                    if !matches!(&init.kind, S::ArrayInitialize { array: dst, value }
                        if variable(dst) == Some(array) && variable(value) == Some(copied.0))
                    {
                        return Err("invalid push initialization");
                    }
                    count += 1;
                } else {
                    count += guarded_pushes(then_body, remaining)?;
                }
                count += guarded_pushes(else_body, remaining)?;
            }
            S::While { body, .. } | S::For { body, .. } => {
                count += guarded_pushes(body, remaining)?
            }
            _ => {}
        }
    }
    Ok(count)
}

fn guard(test: &Statement, condition: &Expr, target: usize) -> bool {
    let S::Binding {
        id,
        value,
        mutable: false,
        borrowed: false,
        ..
    } = &test.kind
    else {
        return false;
    };
    let E::Binary {
        left,
        op: BinaryOp::Less,
        right,
    } = &value.kind
    else {
        return false;
    };
    variable(condition) == Some(id.0)
        && condition.span == test.span
        && value.span == test.span
        && right.span == test.span
        && matches!(&left.kind, E::ArrayLength { value } if variable(value) == Some(target))
        && matches!(&right.kind, E::ArrayCapacity { value } if variable(value) == Some(target))
}

// Expression helpers receive the caller's storage. A push through a helper
// parameter requires a mutable variable at every call site. The ownership
// walk has already checked that helper calls go to higher function IDs.
pub(super) fn check_captures(program: &Program) -> Check {
    let functions = &program.function_definitions;
    let mut required = vec![HashSet::<usize>::new(); functions.len()];
    let expression =
        |f: &&FunctionDefinition| f.lowering == Some(LoweringKind::OwnershipExpression);
    let captures = functions.iter().rev().filter(expression);
    let callers = functions.iter().filter(|f| !expression(f));
    for current in captures.chain(callers).map(Some).chain([None]) {
        let body = current.map_or(&program.statements, |f| &f.body);
        let mut borrowed = HashMap::new();
        let mut mutable = HashSet::new();
        let mut opened = Vec::new();
        let mut writes = Vec::new();
        crate::ir::visit_body(
            body,
            &mut |e| {
                if let E::Call {
                    function_id,
                    arguments,
                    ..
                } = &e.kind
                {
                    for &i in &required[function_id.0] {
                        writes.push(arguments.get(i).and_then(variable));
                    }
                }
            },
            &mut |s| match &s.kind {
                S::Binding {
                    id, mutable: true, ..
                } => {
                    mutable.insert(id.0);
                }
                S::Binding {
                    id,
                    borrowed: true,
                    value,
                    ..
                } => {
                    borrowed.insert(id.0, variable(value));
                }
                S::ArrayOpenSlot { value } => opened.push(variable(value)),
                _ => {}
            },
        );
        for alias in opened {
            writes.push(alias.and_then(|id| borrowed.get(&id).copied().flatten()));
        }
        for id in writes {
            let id = id.ok_or("expected a variable for push")?;
            if mutable.contains(&id) {
                continue;
            }
            let Some(f) = current.filter(|f| f.lowering == Some(LoweringKind::OwnershipExpression))
            else {
                return Err("push through immutable binding");
            };
            let arg = f
                .parameters
                .iter()
                .position(|p| p.id.0 == id)
                .ok_or("push through immutable local")?;
            required[f.id.0].insert(arg);
        }
    }
    Ok(())
}
