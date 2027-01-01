//! Check initialization before the general stack walk. Only validated
//! loop edges and enum copy branches may jump within a construction.
use super::super::{BinaryOp, Body, FieldSlot, Helper, Op, Procedure, Scalar, VmImage};
use super::copies::Copies;
use super::{ValueType, records};
use std::collections::HashSet;

fn retains(op: &Op, functions: &[Procedure]) -> bool {
    match op {
        Op::Retain => true,
        Op::Call {
            function,
            arguments: 1,
        } => functions
            .get(*function)
            .is_some_and(|f| f.helper == Some(Helper::Retain)),
        _ => false,
    }
}

pub(super) fn check(
    b: &Body,
    functions: &[Procedure],
    records: &[records::Record],
    layouts: &[records::Layout],
    copies: &mut Copies,
) -> Result<(), &'static str> {
    let mut writes = 0;
    let ops = b.instructions.iter().map(|s| &s.op).collect::<Vec<_>>();
    // Validate inner copies first. An outer loop may contain an entire
    // validated row construction, never an isolated jump or initialization.
    let mut ends = vec![None; ops.len()];
    for (pc, op) in ops.iter().enumerate().rev() {
        match op {
            Op::LastOwner | Op::RetainArray | Op::FreeArray => {
                return Err("array management outside manager");
            }
            Op::Initialize => writes += 1,
            Op::OpenSlot => writes -= 1,
            Op::Allocate(_) => {
                let (end, count) = allocation(b, &ops, pc, &ends, functions, copies)?;
                ends[pc] = Some(end);
                writes -= count;
            }
            _ => {}
        }
    }
    for (pc, op) in ops.iter().enumerate() {
        if matches!(op, Op::OpenSlot) {
            push(b, &ops, pc, &ends, functions, layouts, copies)?;
        } else if matches!(op, Op::Store(_)) {
            fixed_rows(b, &ops, pc, &ends, records, copies)?;
        }
    }
    if writes != 0 {
        return Err("unpaired VM array initialization");
    }
    Ok(())
}

fn allocation(
    b: &Body,
    ops: &[&Op],
    pc: usize,
    ends: &[Option<usize>],
    functions: &[Procedure],
    copies: &Copies,
) -> Result<(usize, i32), &'static str> {
    // An empty array has no initialization loop. Forbid jumps that could
    // replace the literal zero on the stack or skip the allocation.
    if let [.., Op::I64(0)] = &ops[..pc]
        && let Some(Op::Store(dst)) = ops.get(pc + 1)
        && b.slots.get(*dst).is_some_and(|slot| !slot.mutable)
    {
        reject_incoming(ops, pc..pc + 2, &[])?;
        return Ok((pc + 2, 0));
    }
    let (start, count, append) = match &ops[..pc] {
        [.., Op::Store(a), Op::Load(c)] if a == c => (pc - 1, *c, false),
        [
            ..,
            Op::DynamicLength(_) | Op::I64(0..),
            Op::Store(a),
            Op::Load(c),
            Op::I64(1),
            Op::Add(Scalar::I64),
        ] if a == c => (pc - 3, *c, true),
        // The slice length must use both operands of the preceding check,
        // in reverse order. Protect the check itself from incoming jumps.
        [
            prefix @ ..,
            Op::DynamicLength(_) | Op::I64(0..),
            Op::Load(start),
            Op::Load(end),
            Op::RangeCheck,
            Op::Load(hi),
            Op::Load(lo),
            Op::Binary {
                operator: BinaryOp::Subtract,
                ty: Scalar::I64,
            },
            Op::Store(a),
            Op::Load(c),
            Op::I64(1),
            Op::Add(Scalar::I64),
        ] if a == c && hi == end && lo == start => (prefix.len(), *c, true),
        _ => return Err("invalid VM array count"),
    };
    let [
        Op::Store(dst),
        Op::I64(0),
        Op::Store(cursor),
        Op::Load(index),
        Op::Load(limit),
        Op::LessI64,
        Op::For(exit),
        ..,
    ] = &ops[pc + 1..]
    else {
        return Err("missing VM initialization loop");
    };
    if cursor != index
        || *limit != count
        || [count, *dst]
            .iter()
            .any(|s| b.slots.get(*s).is_none_or(|slot| slot.mutable))
    {
        return Err("invalid VM initialization limit");
    }
    let Some(
        [
            body @ ..,
            Op::Load(i),
            Op::I64(1),
            Op::Add(Scalar::I64),
            Op::Assign(j),
            Op::Jump(head),
        ],
    ) = ops.get(pc + 8..*exit)
    else {
        return Err("invalid VM initialization loop");
    };
    if i != cursor || j != cursor || *head != pc + 4 {
        return Err("invalid VM initialization step");
    }
    let mut allowed = vec![pc + 7, *exit - 1];
    item(body, *dst, pc + 8, ends, functions, copies, &mut allowed)?;
    let mut end = *exit;
    if append {
        let tail = &ops[end..];
        let last = tail
            .windows(3)
            .position(|ops| matches!(ops, [Op::Load(s), Op::Load(_), Op::Initialize] if s == dst))
            .map(|i| i + 2)
            .ok_or("missing VM append element")?;
        item(
            &tail[..=last],
            *dst,
            end,
            ends,
            functions,
            copies,
            &mut allowed,
        )?;
        end += last + 1;
    }
    reject_incoming(ops, start..end, &allowed)?;
    Ok((end, if append { 2 } else { 1 }))
}

// Copy the whole borrowed row, with start = 0 and end = its own length.
// The allocation pass already checked the counted loop and its element writes.
fn row_copy(
    copy: &[&Op],
    end: usize,
    ends: &[Option<usize>],
    copies: &Copies,
    allowed: &mut Vec<usize>,
    push: Option<&RecordPush<'_>>,
) -> Result<usize, &'static str> {
    let [
        Op::Borrow(row),
        Op::Load(x),
        Op::DynamicLength(_),
        Op::I64(0),
        Op::Load(y),
        Op::DynamicLength(_),
        Op::RangeCheck,
        Op::Load(z),
        Op::DynamicLength(_),
        Op::I64(0),
        Op::Binary {
            operator: BinaryOp::Subtract,
            ty: Scalar::I64,
        },
        Op::Store(count),
        Op::Load(limit),
        Op::Allocate(_),
        Op::Store(output),
        body @ ..,
    ] = copy
    else {
        return Err("missing VM row copy");
    };
    let allocation = end - body.len() - 2;
    if row != x || row != y || row != z || count != limit || ends[allocation] != Some(end) {
        return Err("incomplete VM row copy");
    }
    // The checked loop has six instructions for initialization and the
    // condition after Store(output), then its body, then the five-step update.
    let [_, Op::Store(cursor), _, _, _, _, item @ .., _, _, _, _, _] = body else {
        return Err("incomplete VM row loop");
    };
    row_element(item, *row, *cursor, push)?;
    row_branches(body, allocation + 2, copies, allowed);
    Ok(*output)
}

// The lowered subscript is row[cursor + 0]. Check both the evaluation
// temporaries and their uses: the length and cursor have the same type.
fn row_element(
    item: &[&Op],
    row: usize,
    cursor: usize,
    push: Option<&RecordPush<'_>>,
) -> Result<(), &'static str> {
    let [
        Op::Load(base),
        Op::Borrow(source),
        Op::Load(index),
        Op::Borrow(left),
        Op::I64(0),
        Op::Borrow(right),
        Op::Load(a),
        Op::Load(b),
        Op::Add(Scalar::I64),
        Op::Store(offset),
        Op::Load(input),
        Op::Load(at),
        Op::DynamicIndex(ty),
        Op::Borrow(element),
        Op::Load(read),
        copy @ ..,
        Op::Load(_),
        Op::Load(value),
        Op::Initialize,
    ] = item
    else {
        return Err("missing VM row subscript");
    };
    if *base != row
        || *index != cursor
        || source != input
        || left != a
        || right != b
        || offset != at
        || element != read
        || push.is_some_and(|p| p.temporary(row) != Some(ValueType::Dynamic { dynamic: *ty }))
    {
        return Err("invalid VM row subscript");
    }

    if let ValueType::Scalar(s) = ValueType::from(*ty) {
        return match copy {
            [Op::Store(out), Op::Load(same), Op::Retain]
                if s == Scalar::String && out == value && same == out =>
            {
                Ok(())
            }
            [Op::Store(out)] if s != Scalar::String && out == value => Ok(()),
            _ => Err("wrong VM scalar row value"),
        };
    }

    // A record without dynamic arrays is copied as one value. The manager
    // verifier checks the fields visited by its retain helper, including enums.
    if let Some(push) = push {
        let ty = ValueType::from(*ty);
        let ValueType::Record { record } = ty else {
            return Err("unsupported VM push row element");
        };
        if push.temporary(*element) != Some(ty) || push.temporary(*value) != Some(ty) {
            return Err("invalid VM push row record");
        }
        let managed = records::copied_row_needs_retain(push.layouts, record)?;
        return match copy {
            [Op::Store(out), Op::Load(same), call @ Op::Call { .. }]
                if managed && out == value && same == out && retains(call, push.functions) =>
            {
                Ok(())
            }
            [Op::Store(out)] if !managed && out == value => Ok(()),
            _ => Err("wrong VM push row record copy"),
        };
    }

    // Once the element has been selected, only its own copy temporaries
    // may be read. This rules out the partial destination and unrelated rows.
    let mut locals = HashSet::new();
    for op in copy {
        match op {
            Op::Store(s) | Op::Borrow(s) => {
                locals.insert(*s);
            }
            Op::Load(s) | Op::Assign(s) if !locals.contains(s) => {
                return Err("external slot in VM row copy");
            }
            _ => {}
        }
    }
    if !locals.contains(value) {
        return Err("wrong VM copied element");
    }
    Ok(())
}

// A record may copy earlier fields first. Trace only consecutive projections
// of the same borrowed record. The typed stack verifies each field's type.
fn fixed_source(b: &Body, prefix: &[&Op], array: ValueType) -> Result<usize, &'static str> {
    let (before, src, ty) = match prefix {
        [before @ .., Op::Load(src)] => (before, src, array),
        [before @ .., Op::Load(src), Op::Field { record, .. }] => {
            let mut rest = before;
            while let [
                prev @ ..,
                Op::Load(s),
                Op::Field { record: r, .. },
                Op::Store(out),
            ] = rest
            {
                if s != src
                    || r != record
                    || b.slots
                        .get(*out)
                        .is_none_or(|v| v.mutable || !records::temporary(&v.name))
                {
                    return Err("invalid VM field before row copy");
                }
                rest = prev;
            }
            (rest, src, ValueType::Record { record: *record })
        }
        _ => return Err("missing VM fixed row source"),
    };
    let [prior @ .., Op::Borrow(input)] = before else {
        return Err("missing VM fixed row borrow");
    };
    if input != src || b.slots.get(*src).is_none_or(|v| v.mutable || v.ty != ty) {
        return Err("wrong VM fixed row source");
    }
    Ok(prior.len())
}

// A shallow seed contains borrowed rows until this exact loop replaces
// each position once. The only read of the seed must select the current row.
fn fixed_rows(
    b: &Body,
    ops: &[&Op],
    seed: usize,
    ends: &[Option<usize>],
    records: &[records::Record],
    copies: &mut Copies,
) -> Result<(), &'static str> {
    let Op::Store(dst) = ops[seed] else {
        return Ok(());
    };
    let Some(slot) = b.slots.get(*dst) else {
        return Ok(());
    };
    let ValueType::Array(array) = slot.ty else {
        return Ok(());
    };
    if !slot.mutable
        || !records::temporary(&slot.name)
        || !array.element.dynamic_row()
        || copies.seeds.contains_key(&seed)
    {
        return Ok(());
    }
    if let [.., Op::Load(_), Op::Field { record, .. }] = &ops[..seed]
        && let Some((fields, retains)) = records::get(records, *record)?.fixed_copy_prefix()
    {
        // Borrow, three instructions per projection, two per string retain.
        let start = seed
            .checked_sub(3 + fields * 3 + retains * 2)
            .ok_or("missing VM fixed record copy source")?;
        return fixed_record(b, ops, start, *record, &records[*record], ends, copies);
    }
    let start = fixed_source(b, &ops[..seed], slot.ty)?;
    let mut allowed = Vec::new();
    let exit = fixed_loop(b, ops, seed, ends, copies, &mut allowed)?;
    reject_incoming(ops, start..exit, &allowed)
}

// A single record borrow supplies all fields. Check both projection order
// and the constructor loads even when two fields have identical row types.
fn fixed_record(
    b: &Body,
    ops: &[&Op],
    start: usize,
    record: usize,
    definition: &records::Record,
    ends: &[Option<usize>],
    copies: &mut Copies,
) -> Result<(), &'static str> {
    let Op::Borrow(src) = ops[start] else {
        return Err("missing VM fixed record borrow");
    };
    let ty = ValueType::Record { record };
    let temporary = |slot: usize, expected: ValueType, mutable: bool| {
        b.slots.get(slot).is_some_and(|s| {
            s.ty == expected && s.mutable == mutable && records::temporary(&s.name)
        })
    };
    if !temporary(*src, ty, false) {
        return Err("wrong VM fixed record source");
    }
    let mut next = start + 1;
    let mut operands = Vec::new();
    let mut allowed = Vec::new();
    for (index, field_ty) in definition.field_types().enumerate() {
        let [
            Op::Load(base),
            Op::Field {
                record: owner,
                field,
            },
            Op::Store(slot),
            ..,
        ] = &ops[next..]
        else {
            return Err("missing VM fixed record field");
        };
        if base != src
            || *owner != record
            || *field != index
            || !temporary(*slot, field_ty, matches!(field_ty, ValueType::Array(_)))
        {
            return Err("wrong VM fixed record field source");
        }
        next += 3;
        match field_ty {
            ValueType::Array(_) => {
                next = fixed_loop(b, ops, next - 1, ends, copies, &mut allowed)?;
            }
            ValueType::Scalar(Scalar::String) => {
                if !matches!(&ops[next..], [Op::Load(s), Op::Retain, ..] if s == slot) {
                    return Err("missing VM fixed record string retain");
                }
                next += 2;
            }
            _ => {}
        }
        operands.push(*slot);
    }
    for expected in &operands {
        if !matches!(ops.get(next), Some(Op::Load(s)) if s == expected) {
            return Err("wrong VM fixed record operand");
        }
        next += 1;
    }
    let [
        Op::Construct {
            record: owner,
            has_base: false,
            fields,
        },
        Op::Store(dst),
        ..,
    ] = &ops[next..]
    else {
        return Err("missing VM fixed record constructor");
    };
    if *owner != record
        || fields.len() != operands.len()
        || !temporary(*dst, ty, false)
        || fields.iter().enumerate().any(
            |(i, field)| !matches!(field, FieldSlot::Generated { generated } if *generated == i),
        )
    {
        return Err("invalid VM fixed record constructor");
    }
    let end = next + 2;
    let span = |pc: usize| b.instructions[pc].origin.as_ref().map(|(_, range)| range);
    if span(start).is_none() || (start..end).any(|pc| span(pc) != span(start)) {
        return Err("inconsistent VM fixed record origin");
    }
    reject_incoming(ops, start..end, &allowed)
}

// Each nested loop drops one fixed dimension. Only its parent can enter
// it, and its first instruction after the loop must write back that row.
fn fixed_loop(
    b: &Body,
    ops: &[&Op],
    seed: usize,
    ends: &[Option<usize>],
    copies: &mut Copies,
    allowed: &mut Vec<usize>,
) -> Result<usize, &'static str> {
    let [Op::Store(dst), tail @ ..] = &ops[seed..] else {
        return Err("missing VM fixed row destination");
    };
    let ValueType::Array(array) = b.slots[*dst].ty else {
        return Err("invalid VM fixed row type");
    };
    let [
        Op::I64(0),
        Op::Store(cursor),
        Op::Load(index),
        Op::I64(length),
        Op::LessI64,
        Op::For(exit),
        Op::Load(base),
        Op::Load(at),
        Op::Index(ty),
        rest @ ..,
    ] = tail
    else {
        return Err("missing VM fixed row loop");
    };
    let row_start = ops.len() - rest.len();
    let Some(
        [
            copy @ ..,
            Op::Load(position),
            Op::CheckElement(check),
            Op::Load(value),
            Op::SetElement(target),
            Op::Load(i),
            Op::I64(1),
            Op::Add(Scalar::I64),
            Op::Assign(j),
            Op::Jump(head),
        ],
    ) = ops.get(row_start..*exit)
    else {
        return Err("missing VM fixed row write");
    };
    let span = |pc: usize| b.instructions[pc].origin.as_ref().map(|(_, range)| range);
    let end = row_start + copy.len();
    if span(seed) != span(seed + 6)
        || span(end) != span(seed)
        || *length != array.length as i64
        || *ty != array
        || [index, at, position, i, j].iter().any(|&s| s != cursor)
        || base != dst
        || check != dst
        || target != dst
        || *head != seed + 3
    {
        return Err("invalid VM fixed row loop");
    }
    allowed.extend([seed + 6, *exit - 1]);
    let element = ValueType::from(array.element);
    match element {
        ValueType::Dynamic { .. } => {
            if row_copy(copy, end, ends, copies, allowed, None)? != *value {
                return Err("wrong VM row replacement");
            }
        }
        ValueType::Array(_) => {
            let [Op::Store(child), ..] = copy else {
                return Err("missing nested VM fixed row");
            };
            if child != value
                || span(row_start) != span(seed)
                || b.slots
                    .get(*child)
                    .is_none_or(|s| !s.mutable || !records::temporary(&s.name) || s.ty != element)
                || fixed_loop(b, ops, row_start, ends, copies, allowed)? != end
            {
                return Err("invalid nested VM fixed row");
            }
        }
        _ => return Err("wrong VM row type"),
    }
    copies.seeds.insert(seed, *exit);
    copies.row_writes.insert(end + 3);
    Ok(*exit)
}

struct RecordPush<'a> {
    body: &'a Body,
    functions: &'a [Procedure],
    layouts: &'a [records::Layout],
}

impl RecordPush<'_> {
    fn temporary(&self, id: usize) -> Option<ValueType> {
        self.body
            .slots
            .get(id)
            .filter(|s| !s.mutable && records::temporary(&s.name))
            .map(|s| s.ty)
    }
}

// The compiler borrows one product and copies its fields in declaration
// order. Each constructor operand must load that field's completed copy.
fn push_record(
    push: &RecordPush<'_>,
    copy: &[&Op],
    end: usize,
    ends: &[Option<usize>],
    copies: &Copies,
    allowed: &mut Vec<usize>,
    depth_left: usize,
) -> Result<usize, &'static str> {
    let next_depth = depth_left
        .checked_sub(1)
        .ok_or("VM push record is too deep")?;
    let [
        Op::Borrow(src),
        body @ ..,
        Op::Construct {
            record,
            has_base: false,
            fields,
        },
        Op::Store(output),
    ] = copy
    else {
        return Err("missing VM push record copy");
    };
    let ty = ValueType::Record { record: *record };
    if push.temporary(*src) != Some(ty) || push.temporary(*output) != Some(ty) {
        return Err("invalid VM push record slots");
    }
    let (mut steps, operands) = body.split_at(
        body.len()
            .checked_sub(fields.len())
            .ok_or("missing VM push record operands")?,
    );
    // The operand loads immediately precede Construct and Store.
    let fields_end = end - operands.len() - 2;
    let mut has_row = false;
    for (i, (field, load)) in fields.iter().zip(operands).enumerate() {
        let [
            Op::Load(source),
            Op::Field {
                record: owner,
                field: index,
            },
            rest @ ..,
        ] = steps
        else {
            return Err("missing VM push field");
        };
        if !matches!(field, FieldSlot::Generated { generated } if *generated == i)
            || source != src
            || owner != record
            || *index != i
        {
            return Err("wrong VM push field");
        }
        let value = match rest {
            [Op::Store(slot), tail @ ..] => {
                steps = match push.temporary(*slot) {
                    Some(ValueType::Scalar(Scalar::String)) => match tail {
                        [Op::Load(s), Op::Retain, more @ ..] if s == slot => more,
                        _ => return Err("missing VM push string retain"),
                    },
                    Some(ValueType::Scalar(_)) => tail,
                    Some(ValueType::Array(a)) if a.element.plain_values() => tail,
                    _ => return Err("invalid VM push field value"),
                };
                *slot
            }
            [Op::Borrow(row), ..]
                if matches!(push.temporary(*row), Some(ValueType::Dynamic { .. })) =>
            {
                let start = fields_end - rest.len();
                let count = rest
                    .iter()
                    .position(|op| matches!(op, Op::Allocate(_)))
                    .and_then(|offset| ends[start + offset])
                    .and_then(|exit| exit.checked_sub(start))
                    .ok_or("missing VM push row allocation")?;
                let (block, tail) = rest
                    .split_at_checked(count)
                    .ok_or("incomplete VM push row")?;
                let out = row_copy(block, start + count, ends, copies, allowed, Some(push))?;
                if push.temporary(out) != push.temporary(*row) {
                    return Err("wrong VM push row type");
                }
                steps = tail;
                has_row = true;
                out
            }
            [Op::Borrow(inner), ..] => {
                let Some(ValueType::Record { record: child }) = push.temporary(*inner) else {
                    return Err("invalid VM push field copy");
                };
                // A record cannot contain itself by value. The first constructor
                // of this type must finish this field before its next sibling.
                let count = rest
                    .iter()
                    .position(|op| matches!(op, Op::Construct { record, .. } if *record == child))
                    .ok_or("missing nested VM push constructor")?
                    + 2;
                let (nested, tail) = rest
                    .split_at_checked(count)
                    .ok_or("incomplete nested VM push record")?;
                let out = push_record(
                    push,
                    nested,
                    fields_end - tail.len(),
                    ends,
                    copies,
                    allowed,
                    next_depth,
                )?;
                steps = tail;
                has_row = true;
                out
            }
            _ => return Err("invalid VM push field copy"),
        };
        if !matches!(load, Op::Load(s) if *s == value) {
            return Err("wrong VM push constructor operand");
        }
    }
    if !steps.is_empty() || !has_row {
        return Err("invalid VM push record body");
    }
    Ok(*output)
}

// Match the entire push, including the copy (and string retain) made
// only when the length check succeeds. No jump may skip the check.
fn push(
    b: &Body,
    ops: &[&Op],
    pc: usize,
    ends: &[Option<usize>],
    functions: &[Procedure],
    layouts: &[records::Layout],
    copies: &Copies,
) -> Result<(), &'static str> {
    let [
        Op::OpenSlot,
        Op::Load(dst),
        Op::Load(item),
        Op::Initialize,
        ..,
    ] = &ops[pc..]
    else {
        return Err("missing VM push initialization");
    };
    let [before @ .., Op::Load(array)] = &ops[..pc] else {
        return Err("missing VM push target");
    };
    let guard = before
        .iter()
        .rposition(|op| matches!(op, Op::JumpIfFalse(to) if *to == pc + 4))
        .ok_or("missing VM push test")?;
    let [
        prefix @ ..,
        Op::Load(a),
        Op::DynamicLength(_),
        Op::Load(c),
        Op::Capacity(_),
        Op::LessI64,
        Op::Store(test),
        Op::Load(flag),
        Op::JumpIfFalse(end),
    ] = &before[..=guard]
    else {
        return Err("missing VM push guard");
    };
    let mut allowed = Vec::new();
    let copy = &before[guard + 1..];
    // The enum temporary is mutable only during its exhaustive tag dispatch.
    let enum_copy = copies.seeds.get(&(guard + 4)) == Some(&before.len());
    let copied = match copy {
        [Op::Load(_), Op::Borrow(_), Op::Load(_), Op::Store(s), ..] if enum_copy => {
            initializer_steps(copy, guard + 1, ends, functions, copies, &mut allowed)?;
            *s
        }
        [Op::Load(_), Op::Store(s)] => *s,
        [Op::Load(_), Op::Store(s), Op::Load(t), op] if s == t && retains(op, functions) => *s,
        [
            Op::Load(input),
            ..,
            Op::Construct { record, .. },
            Op::Store(_),
        ] => {
            let ty = ValueType::Record { record: *record };
            if b.slots.get(*input).is_none_or(|s| s.mutable || s.ty != ty) {
                return Err("invalid VM push record source");
            }
            push_record(
                &RecordPush {
                    body: b,
                    functions,
                    layouts,
                },
                &copy[1..],
                before.len(),
                ends,
                copies,
                &mut allowed,
                records::MAX_DEPTH,
            )?
        }
        [Op::Load(_), row @ ..] => row_copy(row, before.len(), ends, copies, &mut allowed, None)?,
        _ => return Err("invalid VM push copy"),
    };
    let span = |at: usize| b.instructions[at].origin.as_ref().map(|(_, range)| range);
    if a != array
        || c != array
        || dst != array
        || copied != *item
        || test != flag
        || *end != pc + 4
        || b.slots.get(*test).is_none_or(|s| s.mutable)
        || b.slots.get(*item).is_none_or(|s| s.mutable != enum_copy)
        || b.instructions[prefix.len() + 7].if_condition.is_none()
        || (3..=7).any(|i| span(prefix.len() + i) != span(pc))
        || span(pc) != span(pc + 3)
    {
        return Err("mismatched VM push guard");
    }
    reject_incoming(ops, prefix.len() + 1..*end, &allowed)
}

fn reject_incoming(
    ops: &[&Op],
    interior: std::ops::Range<usize>,
    allowed: &[usize],
) -> Result<(), &'static str> {
    for (at, op) in ops.iter().enumerate() {
        if let Op::Jump(to)
        | Op::JumpIfFalse(to)
        | Op::CaptureCheck(to)
        | Op::For(to)
        | Op::Break(to)
        | Op::Continue(to)
        | Op::AndThen(to)
        | Op::OrElse(to) = op
            && interior.contains(to)
            && !allowed.contains(&at)
        {
            return Err("jump into VM array initialization");
        }
    }
    Ok(())
}

// The row's own allocation check has already verified these edges.
fn row_branches(ops: &[&Op], start: usize, copies: &Copies, allowed: &mut Vec<usize>) {
    for (i, op) in ops.iter().enumerate() {
        let pc = start + i;
        if matches!(op, Op::For(_) | Op::Jump(_)) || copies.arm_ends.contains_key(&pc) {
            allowed.push(pc);
        }
    }
}

fn item(
    ops: &[&Op],
    target: usize,
    start: usize,
    ends: &[Option<usize>],
    functions: &[Procedure],
    copies: &Copies,
    allowed: &mut Vec<usize>,
) -> Result<(), &'static str> {
    let [steps @ .., Op::Load(dst), Op::Load(value), Op::Initialize] = ops else {
        return Err("missing VM array element");
    };
    if *dst != target
        || *value == target
        || steps
            .iter()
            .any(|op| matches!(op,Op::Load(s) if *s == target))
    {
        return Err("invalid VM element initializer");
    }
    initializer_steps(steps, start, ends, functions, copies, allowed)
}

fn initializer_steps(
    steps: &[&Op],
    start: usize,
    ends: &[Option<usize>],
    functions: &[Procedure],
    copies: &Copies,
    allowed: &mut Vec<usize>,
) -> Result<(), &'static str> {
    let mut i = 0;
    while i < steps.len() {
        match steps[i] {
            Op::Allocate(_) => {
                let end = ends[start + i].ok_or("missing VM row initializer")? - start;
                if end > steps.len() || i < 2 {
                    return Err("incomplete VM row initializer");
                }
                row_branches(&steps[i..end], start + i, copies, allowed);
                i = end;
            }
            // The verifier paired this comparison and jump with one generated
            // assignment. Its false edge must still land inside this element.
            Op::Binary {
                operator: BinaryOp::Equal,
                ty: Scalar::I64,
            } if copies
                .arm_ends
                .get(&(start + i + 1))
                .is_some_and(|&end| end <= start + steps.len()) =>
            {
                allowed.push(start + i + 1);
                i += 2;
            }
            Op::Assign(_) if i > 0 && copies.writes.contains_key(&(start + i - 1)) => i += 1,
            Op::Load(_)
            | Op::I64(_)
            | Op::Store(_)
            | Op::Borrow(_)
            | Op::Field { .. }
            | Op::Construct {
                has_base: false, ..
            }
            | Op::Index(_)
            | Op::DynamicIndex(_)
            | Op::DynamicLength(_)
            | Op::Length(_)
            | Op::RangeCheck
            | Op::Binary {
                operator: BinaryOp::Subtract,
                ty: Scalar::I64,
            }
            | Op::Add(Scalar::I64) => i += 1,
            op if retains(op, functions) => i += 1,
            _ => return Err("invalid VM element initializer"),
        }
    }
    Ok(())
}

// Work back from the push to its borrow and through any expression helper
// captures. The stack walk has checked instruction operands and helper order.
pub(super) fn check_captures(image: &VmImage) -> Result<(), &'static str> {
    let mut required = vec![HashSet::<usize>::new(); image.functions.len()];
    let functions = image.functions.iter().enumerate();
    let captures = functions
        .clone()
        .rev()
        .filter(|(_, f)| f.helper == Some(Helper::Expression));
    let callers = functions.filter(|(_, f)| f.helper != Some(Helper::Expression));
    for current in captures.chain(callers).map(Some).chain([None]) {
        let body = current.map_or(&image.entry, |(_, f)| &f.body);
        let ops = body.instructions.iter().map(|i| &i.op).collect::<Vec<_>>();
        let mut writes = Vec::new();
        for (pc, op) in ops.iter().enumerate() {
            match op {
                Op::OpenSlot => {
                    let [.., Op::Load(alias)] = &ops[..pc] else {
                        return Err("missing VM push target");
                    };
                    let at = ops
                        .iter()
                        .position(|op| matches!(op, Op::Borrow(i) if i == alias))
                        .ok_or("missing VM push borrow")?;
                    let [.., Op::Load(src)] = &ops[..at] else {
                        return Err("missing VM push source");
                    };
                    reject_incoming(&ops, at..at + 1, &[])?;
                    writes.push(*src);
                }
                Op::Call {
                    function,
                    arguments,
                } if !required[*function].is_empty() => {
                    let start = pc.checked_sub(*arguments).ok_or("missing VM captures")?;
                    reject_incoming(&ops, start + 1..pc + 1, &[])?;
                    for (i, arg) in ops[start..pc].iter().enumerate() {
                        let Op::Load(src) = arg else {
                            return Err("expected captured variables for VM push");
                        };
                        if required[*function].contains(&i) {
                            writes.push(*src);
                        }
                    }
                }
                _ => {}
            }
        }
        for slot in writes {
            if body.slots[slot].mutable {
                continue;
            }
            let Some((id, _)) = current
                .filter(|(_, f)| f.helper == Some(Helper::Expression) && slot < f.parameter_count)
            else {
                return Err("VM push through immutable slot");
            };
            required[id].insert(slot);
        }
    }
    Ok(())
}
