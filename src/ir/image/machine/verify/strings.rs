//! Follow string and array operands in lockstep with the existing typed stack verifier.
use super::super::{Body, Helper, Op, Owners, Procedure, Scalar, ValueType};
use super::records::Layout;
use crate::ir::image::process::Task;

pub(super) fn initial(
    b: &Body,
    function: Option<&Procedure>,
    functions: &[Procedure],
    layouts: &[Layout],
) -> Result<Owners, &'static str> {
    let mut state = Owners::default();
    if let Some(f) = function {
        for (i, slot) in b.slots[..f.parameter_count].iter().enumerate() {
            if slot.ty.managed(layouts) {
                state.parameter(i, slot.borrowed || f.helper.is_some_and(Helper::borrows));
            }
        }
        if f.helper == Some(Helper::Replace) {
            let ops = b.instructions.iter().map(|s| &s.op).collect::<Vec<_>>();
            let valid = match ops.as_slice() {
                [Op::Load(0), Op::Release, Op::Load(1), Op::Return(true)] => true,
                [
                    Op::Load(0),
                    Op::Call {
                        function,
                        arguments: 1,
                    },
                    Op::Load(1),
                    Op::Return(true),
                ] => functions
                    .get(*function)
                    .is_some_and(|f| f.helper == Some(Helper::Release)),
                _ => false,
            };
            if !valid {
                return Err("invalid VM replacement body");
            }
        }
    }
    Ok(state)
}

// A replacement re-reads exactly the indices just checked, in the same order.
// The verifier keeps each index on the operand stack until the final write.
fn old_element(b: &Body, checked: &[usize], pc: usize) -> Option<usize> {
    let first = *checked.first()?;
    let Op::CheckElement(base) = b.instructions[first].op else {
        return None;
    };
    let start = first + checked.len() * 2 - 1;
    if pc != start + checked.len() * 2 || !matches!(b.instructions[start].op,Op::Load(s) if s==base)
    {
        return None;
    }
    for (i, &at) in checked.iter().enumerate() {
        if at != first + 2 * i
            || at == 0
            || !matches!(
                (&b.instructions[at-1].op, &b.instructions[start+2 * i + 1].op, &b.instructions[start+2*i+2].op),
                (Op::Load(a), Op::Load(b), Op::Index(_) | Op::DynamicIndex(_)) if a == b
            )
        {
            return None;
        }
    }
    Some(base)
}

// A field of a temporary survives its parent only if lowering retains
// the field and releases that exact parent, with no intervening jump.
fn transfers_field(
    b: &Body,
    pc: usize,
    functions: &[Procedure],
    field: usize,
    parent: usize,
) -> bool {
    let mut ops = b.instructions[pc + 1..].iter().map(|step| &step.op);
    for (slot, kind) in [(field, Helper::Retain), (parent, Helper::Release)] {
        if !matches!(ops.next(), Some(Op::Load(id)) if *id == slot) {
            return false;
        }
        let Some(Op::Call {
            function,
            arguments: 1,
        }) = ops.next()
        else {
            return false;
        };
        if functions.get(*function).and_then(|f| f.helper) != Some(kind) {
            return false;
        }
    }
    true
}

pub(super) fn step(
    state: &mut Owners,
    checked: &[usize],
    pc: usize,
    b: &Body,
    functions: &[Procedure],
    layouts: &[Layout],
    result: Option<ValueType>,
) -> Result<(), &'static str> {
    let op = &b.instructions[pc].op;
    if state.awaiting_write() && !matches!(op, Op::SetElement(_) | Op::SetPath { .. }) {
        return Err("expected immediate write of replacement element");
    }
    if let Some(pending) = state.pending()
        && !matches!(op, Op::Load(s) if *s == pending)
        && !matches!(op, Op::Retain)
        && !matches!(op, Op::Call {function, ..} if functions.get(*function).is_some_and(|f| f.helper == Some(Helper::Retain)))
    {
        return Err("missing VM retain for string or array");
    }
    match *op {
        Op::BorrowFixed { slot, array } => {
            state.borrow_fixed(slot, ValueType::Array(array).managed(layouts))?
        }
        Op::BorrowFixedField { slot, .. } => {
            let owner = b.slots.get(slot).ok_or("unknown VM fixed field owner")?;
            state.borrow_fixed(slot, owner.ty.managed(layouts))?;
        }
        Op::String(_) => state.literal(),
        Op::Load(s) | Op::Borrow(s) | Op::Store(s) | Op::Assign(s) => {
            let slot = b.slots.get(s).ok_or("invalid VM slot")?;
            if slot.ty.managed(layouts) {
                if matches!(op, Op::Load(_)) {
                    state.read(s)?;
                } else {
                    let check_only = matches!(op, Op::Store(_))
                        && pc > 0
                        && matches!(
                            b.instructions[pc - 1].op,
                            Op::Index(_) | Op::DynamicIndex(_)
                        )
                        && !b
                            .instructions
                            .iter()
                            .any(|i| matches!(i.op, Op::Load(slot) if slot == s));
                    let transfer = pc > 0
                        && matches!(b.instructions[pc - 1].op, Op::Field { .. })
                        && state
                            .projected_owner()
                            .is_some_and(|parent| transfers_field(b, pc, functions, s, parent));
                    state.bind(
                        s,
                        matches!(op, Op::Borrow(_)) || check_only,
                        !transfer && slot.ty.contains_dynamic(layouts),
                    )?;
                }
            }
        }
        Op::ProcessTask { operation, .. } => match operation {
            Task::Start | Task::SessionStart => state.inspect()?,
            Task::Take | Task::WaitLine => state.construct(0)?,
            Task::Status | Task::Wait | Task::Cancel | Task::CloseStdin => {}
        },
        Op::ArgumentGet | Op::ReadLine => state.construct(0)?,
        Op::FileRead(_) | Op::ProcessRun { .. } => {
            state.inspect()?;
            state.construct(0)?;
        }
        Op::FileWriteNew(_) => {
            state.inspect()?;
            state.inspect()?;
        }
        Op::DecodeUtf8 => state.decode_utf8()?,
        Op::Concat => state.concat()?,
        Op::Release | Op::Retain => state.manage(matches!(op, Op::Retain))?,
        Op::StringEqual | Op::StringNotEqual => {
            state.inspect()?;
            state.inspect()?;
        }
        Op::Print(Scalar::String)
        | Op::Write {
            ty: Scalar::String, ..
        }
        | Op::ByteLength
        | Op::ByteAt => state.inspect()?,
        Op::Array(a) if a.element.managed(layouts) => state.construct(a.length)?,
        Op::Length(a) if a.element.managed(layouts) => state.inspect()?,
        Op::Allocate(_) => state.construct(0)?,
        Op::Initialize => {
            // The allocation check has proved the two immediate loads.
            let Op::Load(s) = b.instructions[pc - 1].op else {
                return Err("missing element");
            };
            state.initialize(b.slots[s].ty.managed(layouts))?;
        }
        Op::Reserve(_) => {
            let Some(Op::Assign(dst)) = b.instructions.get(pc + 1).map(|i| &i.op) else {
                return Err("missing VM assignment after reservation");
            };
            state.reserve(*dst)?;
        }
        Op::OpenSlot => state.open_slot()?,
        Op::DynamicLength(_) | Op::Capacity(_) => state.inspect()?,
        Op::DynamicIndex(t) if !t.managed(layouts) => state.inspect()?,
        Op::Index(super::super::Fixed { element: t, .. }) | Op::DynamicIndex(t)
            if t.managed(layouts) =>
        {
            if let Some(base) = old_element(b, checked, pc) {
                state.inspect()?;
                state.begin_update(base)?;
            } else {
                state.project(true)?;
            }
        }
        Op::SetElement(s) | Op::SetPath { slot: s, .. }
            if b.slots.get(s).is_some_and(|slot| slot.ty.managed(layouts)) =>
        {
            if b.slots[s].ty.at_depth(checked.len())?.managed(layouts) {
                state.end_update(s)?;
            } else {
                state.writable(s)?;
            }
        }

        Op::Call { function, .. } => {
            let f = functions.get(function).ok_or("unknown VM function")?;
            let borrowed = f.body.slots[..f.parameter_count]
                .iter()
                .filter(|s| s.ty.managed(layouts))
                .map(|s| s.borrowed);
            state.call(
                f.helper,
                borrowed,
                f.result.is_some_and(|t| t.managed(layouts)),
            )?;
        }
        Op::Return(_) | Op::Halt => state.finish(result.is_some_and(|t| t.managed(layouts)))?,
        _ => {}
    }
    Ok(())
}

// Check the full-array and borrowed-window forms emitted by byte_range.
// The typed stack checks the element and offset types independently.
fn decode_range(
    body: &Body,
    pc: usize,
    function: Option<&Procedure>,
) -> Result<usize, &'static str> {
    let Some(f) = function.filter(|f| f.helper == Some(Helper::Expression)) else {
        return Err("expected VM UTF-8 expression helper");
    };
    let count = match f.parameter_count {
        1 => 12,
        2 => 21,
        _ => return Err("invalid VM UTF-8 parameters"),
    };
    let first = pc.checked_sub(count).ok_or("incomplete VM UTF-8 range")?;
    let ops = body.instructions[first..pc]
        .iter()
        .map(|s| &s.op)
        .collect::<Vec<_>>();
    let [
        Op::Load(0),
        Op::Borrow(data),
        range @ ..,
        Op::Load(input),
        Op::Load(start),
        Op::Load(end),
    ] = ops.as_slice()
    else {
        return Err("invalid VM UTF-8 operands");
    };
    let valid = match range {
        [
            Op::I64(0),
            Op::Borrow(a),
            Op::Load(0),
            Op::Borrow(b),
            Op::Load(c),
            Op::DynamicLength(_),
            Op::Store(d),
        ] => a == start && b == c && d == end,
        pair if pair.len() == 16 => {
            let endpoint = |ops: &[&Op], index, result| {
                matches!(ops,[Op::Load(1),Op::Borrow(a),Op::I64(n),Op::Store(b),
                    Op::Load(c),Op::Load(d),Op::Index(array),Op::Borrow(slot)]
                    if a==c && b==d && *n==index && array.length==2 && *slot==result)
            };
            let (lo, hi) = pair.split_at(8);
            endpoint(lo, 0, *start) && endpoint(hi, 1, *end)
        }
        _ => false,
    };
    if data != input || !valid {
        return Err("invalid VM UTF-8 range");
    }
    Ok(first)
}

// std:env builds Argument::Value from the generated tag and the text
// retrieved at the caller's index. A swapped load would read argument zero.
fn argument_helper(body: &Body, function: Option<&Procedure>) -> bool {
    let Some(f) = function else {
        return false;
    };
    let [
        tag,
        save_tag,
        arg,
        borrow,
        index,
        get,
        store,
        load_tag,
        text,
        wrap,
        save,
        result,
        ret,
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    f.helper == Some(Helper::Expression)
        && f.parameter_count == 1
        && body.slots.len() == 5
        && body.slots.iter().all(|slot| !slot.mutable)
        && matches!(tag.op, Op::I64(0))
        && matches!(save_tag.op, Op::Store(1))
        && matches!(arg.op, Op::Load(0))
        && matches!(borrow.op, Op::Borrow(2))
        && matches!(index.op, Op::Load(2))
        && matches!(get.op, Op::ArgumentGet)
        && matches!(store.op, Op::Store(3))
        && matches!(load_tag.op, Op::Load(1))
        && matches!(text.op, Op::Load(3))
        && matches!(&wrap.op, Op::Construct { has_base: false, fields, .. } if fields.len() == 2)
        && matches!(save.op, Op::Store(4))
        && matches!(result.op, Op::Load(4))
        && matches!(ret.op, Op::Return(true))
}

// Each wrapper borrows parameters in order, then loads the borrows in
// the same order. In session.start the last two loads have the same type.
fn input_helper(body: &Body, f: &Procedure, pc: usize, n: usize) -> bool {
    let steps = &body.instructions;
    f.helper == Some(Helper::Expression)
        && f.parameter_count == n
        && body.slots.len() == 2 * n + 1
        && body.slots.iter().all(|slot| !slot.mutable)
        && pc == 3 * n
        && steps.len() == pc + 4
        && steps[pc]
            .origin
            .as_ref()
            .is_some_and(|(_, span)| *span == f.declaration)
        && (0..n).all(|i| {
            matches!(steps[2 * i].op, Op::Load(slot) if slot == i)
                && matches!(steps[2 * i + 1].op, Op::Borrow(slot) if slot == n + i)
                && matches!(steps[2 * n + i].op, Op::Load(slot) if slot == n + i)
        })
        && matches!(steps[pc + 1].op, Op::Store(slot) if slot == 2 * n)
        && matches!(steps[pc + 2].op, Op::Load(slot) if slot == 2 * n)
        && matches!(steps[pc + 3].op, Op::Return(true))
}

// Only the bundled wrappers may perform file I/O. Check both argument
// order and the cleanup after the operation, even for unused functions.
fn file_helper(body: &Body, f: &Procedure, image: &super::VmImage) -> bool {
    if body.slots.iter().any(|s| s.mutable) || body.instructions.len() > 15 {
        return false;
    }
    let ops = body.instructions.iter().map(|s| &s.op).collect::<Vec<_>>();
    match ops.as_slice() {
        [
            Op::Load(0),
            Op::Borrow(2),
            Op::Load(1),
            Op::Borrow(3),
            Op::Load(2),
            Op::Load(3),
            Op::FileRead(_),
            Op::Store(4),
            Op::Load(4),
            Op::Return(true),
        ] => {
            f.helper == Some(Helper::Expression)
                && f.parameter_count == 2
                && body.slots.len() == 5
                && body.instructions[6]
                    .origin
                    .as_ref()
                    .is_some_and(|(_, span)| *span == f.declaration)
        }
        [
            Op::Load(0),
            Op::Borrow(3),
            Op::Load(1),
            Op::Borrow(4),
            Op::Load(2),
            Op::Borrow(5),
            Op::Load(3),
            Op::Load(4),
            Op::Load(5),
            Op::FileWriteNew(_),
            Op::Load(1),
            cleanup,
            Op::Load(0),
            Op::Release,
            Op::Return(false),
        ] => {
            f.helper.is_none()
                && f.parameter_count == 3
                && body.slots.len() == 6
                && body.instructions[9]
                    .origin
                    .as_ref()
                    .is_some_and(|(_, span)| f.declaration.contains(span))
                && (matches!(cleanup, Op::Release)
                    || matches!(cleanup, Op::Call { function, arguments: 1 }
                        if image.functions.get(*function).is_some_and(|p| p.helper == Some(Helper::Release))))
        }
        _ => false,
    }
}

// Mark the interior of each lookup so a jump cannot bypass its checked
// conversion. A lowered temporary may survive the release of its input.
pub(super) fn index_interiors(
    body: &Body,
    owned: bool,
    image: &super::super::VmImage,
    function: Option<&Procedure>,
) -> Result<Vec<bool>, &'static str> {
    let steps = &body.instructions;
    let mut interior = vec![false; steps.len()];
    for (pc, s) in steps.iter().enumerate() {
        if matches!(s.op, Op::StringIndex) && !interior[pc] {
            return Err("missing string lookup");
        }
        if matches!(s.op, Op::ArgumentCount | Op::ArgumentGet) {
            let expected = if matches!(s.op, Op::ArgumentCount) {
                "__cerune_arg_count"
            } else {
                "__cerune_arg_get"
            };
            let call = s
                .origin
                .as_ref()
                .and_then(|(_, span)| span.standard_call(&image.imports, "std:env"));
            if call != Some(expected) {
                return Err("invalid VM argument origin");
            }
            if matches!(s.op, Op::ArgumentGet) && !argument_helper(body, function) {
                return Err("invalid VM argument lookup helper");
            }
            continue;
        }
        if let Op::FileRead(kind) | Op::FileWriteNew(kind) = s.op {
            let (module, expected) = kind.origin(matches!(s.op, Op::FileWriteNew(_)));
            let call = s
                .origin
                .as_ref()
                .and_then(|(_, span)| span.standard_call(&image.imports, module));
            if call != Some(expected) {
                return Err("invalid VM file origin");
            }
            if !function.is_some_and(|f| file_helper(body, f, image)) {
                return Err("invalid VM file helper");
            }
            continue;
        }
        let input = match s.op {
            Op::ReadLine => Some(("std:io", "__cerune_read_line_utf8", 1)),
            Op::ProcessRun { .. } => Some(("std:process::run", "__cerune_process_run", 1)),
            Op::ProcessTask { operation, .. } => Some((
                operation.module(),
                operation.intrinsic(),
                operation.operation().arity(),
            )),
            _ => None,
        };
        if let Some((module, expected, arity)) = input {
            let call = s
                .origin
                .as_ref()
                .and_then(|(_, span)| span.standard_call(&image.imports, module));
            if call != Some(expected) {
                return Err("invalid VM input or process origin");
            }
            if !function.is_some_and(|f| input_helper(body, f, pc, arity)) {
                return Err("invalid VM input or process helper");
            }
            continue;
        }
        if !matches!(s.op, Op::ByteAt | Op::DecodeUtf8) {
            continue;
        }
        if matches!(s.op, Op::DecodeUtf8) {
            let call = s
                .origin
                .as_ref()
                .and_then(|(_, span)| span.standard_call(&image.imports, "std:string"));
            if call != Some("__cerune_string_from_utf8_bytes") {
                return Err("invalid VM UTF-8 decoder origin");
            }
            let first = decode_range(body, pc, function)?;
            interior[first + 1..=pc].fill(true);
            continue;
        }
        if image.vm_format_version >= crate::ir::image::VM_UTF8
            && s.origin.as_ref().is_some_and(|(_, span)| {
                crate::ir::image::sources::BYTE_LOOKUP_MODULES
                    .iter()
                    .any(|module| {
                        span.standard_call(&image.imports, module)
                            == Some("__cerune_string_byte_at")
                    })
            })
        {
            continue;
        }
        let mut end = pc + 1;
        if owned && let Some(Op::Store(slot)) = steps.get(end).map(|i| &i.op) {
            if body.slots.get(*slot).is_none_or(|s| s.mutable)
                || steps
                    .iter()
                    .filter(|i| matches!(i.op, Op::Load(s) if s == *slot))
                    .count()
                    != 1
            {
                return Err("invalid VM byte temporary");
            }
            end += 1;
            while matches!(steps.get(end + 1).map(|i| &i.op), Some(Op::Release))
                && matches!(steps[end].op, Op::Load(_))
            {
                end += 2;
            }
            if !matches!(steps.get(end).map(|i| &i.op), Some(Op::Load(s)) if s == slot) {
                return Err("missing VM byte temporary");
            }
            end += 1;
        }
        let next = steps.get(end).ok_or("incomplete string index")?;
        if !matches!(next.op, Op::StringIndex)
            || s.origin.as_ref().map(|o| &o.1) != next.origin.as_ref().map(|o| &o.1)
        {
            return Err("invalid string index pair");
        }
        interior[pc + 1..=end].fill(true);
    }
    Ok(interior)
}
