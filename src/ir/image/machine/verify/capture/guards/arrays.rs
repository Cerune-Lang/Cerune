//! Match protected slice arithmetic and both paths of each assignment bracket.
use super::*;
use crate::runtime::FailureCode;

fn load(step: &Step, slot: usize) -> bool {
    matches!(step.op, Op::Load(i) if i==slot)
}

fn endpoint(steps: &[Step], index: i64) -> bool {
    matches!(steps, [base, value, op] if load(base,0) && matches!(value.op,Op::I64(n) if n==index)
        && matches!(op.op,Op::Index(a) if ValueType::Array(a).is_window()))
}

pub(super) fn slice(
    f: &Procedure,
    output: usize,
    stop: usize,
    logical: &mut [logical::Position],
    checked: &mut Checked,
) -> Result<(), &'static str> {
    let b = &f.body;
    let steps = &b.instructions;
    let n = f.parameter_count;
    let range = n == 4;
    let names: &[&str] = if range {
        &["$window", "$first", "$end", "$capture_failures"]
    } else {
        &["$window", "$index", "$capture_failures"]
    };
    if !matches!(n, 3 | 4)
        || b.slots.len() != 2 * n - 1
        || steps.len() < 32
        || !b.slots[..n]
            .iter()
            .map(|s| s.name.as_str())
            .eq(names.iter().copied())
        || !same(steps, &f.declaration)
        || !endpoint(&steps[..3], 1)
        || !endpoint(&steps[3..6], 0)
        || binary(&steps[6].op) != Some((BinaryOp::Subtract, Scalar::I64))
    {
        return Err("invalid protected VM slice length");
    }
    for i in 0..n - 1 {
        let store = 7 + 2 * i;
        if !matches!(steps[store].op,Op::Store(s) if s==n+i)
            || (i > 0 && !load(&steps[store - 1], i))
        {
            return Err("invalid protected VM slice operand");
        }
    }
    let start = 8 + 2 * (n - 2);
    let test = steps
        .iter()
        .position(|s| matches!(s.op, Op::CaptureCheck(_)))
        .ok_or("missing protected VM slice branch")?;
    let exit = test + if range { 13 } else { 11 };
    let check = exit + n - 1;
    if check + 1 >= steps.len()
        || test < start + 4
        || !load(&steps[start], n - 1)
        || !matches!(steps[start+1].op,Op::AndThen(to) if to==test-1)
        || !matches!(
            (&steps[check].op, range),
            (Op::RangeCheck, true) | (Op::IndexCheck, false)
        )
        || !(0..n - 1).all(|i| load(&steps[exit + i], n + i))
    {
        return Err("invalid protected VM slice check");
    }
    let length = operand(b, exit, Scalar::I64)?;
    let first = operand(b, exit + 1, Scalar::I64)?;
    let last = range
        .then(|| operand(b, exit + 2, Scalar::I64))
        .transpose()?;
    let (expected, code) = aggregates::slice_check(&length, &first, last.as_ref(), Span::empty(0));
    if predicate(steps, test - 2, &expected) != Some(start + 2) {
        return Err("invalid protected VM slice comparison");
    }
    let node = steps[check]
        .origin
        .as_ref()
        .ok_or("missing VM slice site")?
        .0;
    let guard = Guard {
        body: b,
        target: check,
        node,
        stop,
        output,
    };
    if guard.failure(test, code, checked)? != exit {
        return Err("invalid protected VM slice error");
    }
    for p in &mut logical[start..test] {
        p.default_before = None;
    }
    let offsets = check + 2;
    if !matches!(steps[check + 1].op, Op::I64(0))
        || steps.len() != offsets + (n - 2) * 5 + usize::from(range) + 8
    {
        return Err("invalid protected VM slice result");
    }
    for i in 0..n - 2 {
        let pc = offsets + i * 5;
        if !endpoint(&steps[pc..pc + 3], 0)
            || !load(&steps[pc + 3], i + 1)
            || binary(&steps[pc + 4].op) != Some((BinaryOp::Add, Scalar::I64))
        {
            return Err("invalid protected VM slice absolute offset");
        }
    }
    if range && !matches!(steps[steps.len()-9].op,Op::Array(a) if ValueType::Array(a).is_window()) {
        return Err("invalid protected VM slice window");
    }
    checked.interior.extend(1..steps.len());
    Ok(())
}

struct Bracket {
    source: Option<usize>,
    index: usize,
    ordinary: usize,
    next: usize,
}

pub(super) fn writes(
    body: &Body,
    flag: usize,
    output: usize,
    stop: usize,
    logical: &mut [logical::Position],
    checked: &mut Checked,
    verified: &mut HashSet<usize>,
) -> Result<(), &'static str> {
    let steps = &body.instructions;
    let mut pending = Vec::new();
    let mut branches = HashMap::new();
    for (pc, step) in steps.iter().enumerate() {
        if let Op::CaptureCheck(to) = step.op {
            branches.insert(to, pc);
        }
        if matches!(step.op, Op::IndexCheck) {
            let span = site(step)?;
            let node = step.origin.as_ref().ok_or("missing assignment bracket")?.0;
            let index_at = pc.checked_sub(1).ok_or("missing VM assignment index")?;
            let pos = operand(body, index_at, Scalar::I64)?;
            let length = pc.checked_sub(2).ok_or("missing VM assignment length")?;
            let (first, source, ty) = match steps[length].op {
                Op::DynamicLength(dynamic) if length > 0 => {
                    let Op::Load(slot) = steps[length - 1].op else {
                        return Err("missing assignment root");
                    };
                    (length - 1, Some(slot), ValueType::Dynamic { dynamic }.ir())
                }
                Op::I64(n) if n >= 0 => (
                    length,
                    None,
                    crate::ir::Type::Array {
                        element: Box::new(Scalar::I64.ir()),
                        length: usize::try_from(n).map_err(|_| "invalid VM assignment length")?,
                    },
                ),
                _ => return Err("invalid VM assignment length"),
            };
            let branch = *branches
                .get(&first)
                .ok_or("missing assignment mode branch")?;
            if branch < 2
                || first <= branch + 2
                || !load(&steps[branch - 1], flag)
                || !matches!(steps[branch-2].op,Op::Store(i) if i==pos.id.0)
                || !matches!(steps[first-1].op,Op::Jump(to) if to==pc+1)
                || !same(&steps[first - 1..=pc], span)
            {
                return Err("invalid VM assignment capture mode");
            }
            let test = (branch + 1..first)
                .find(|&i| matches!(steps[i].op, Op::CaptureCheck(_)))
                .ok_or("missing assignment guard")?;
            let base = Parameter {
                id: BindingId(source.unwrap_or(0)),
                name: String::new(),
                ty,
                span: Span::empty(0),
                borrow: None,
            };
            let (predicate_expr, _) = aggregates::index_check(&base, &pos, Span::empty(0));
            let guard = Guard {
                body,
                target: first - 1,
                node,
                stop,
                output,
            };
            if predicate(steps, test, &predicate_expr) != Some(branch + 1)
                || !same(&steps[branch - 1..=test], span)
                || guard.failure(test, FailureCode::ArrayIndexOutOfBounds, checked)? != first - 1
            {
                return Err("invalid VM assignment guard");
            }
            checked.checks.extend([branch, first - 1]);
            checked.interior.extend(branch..=pc);
            for p in &mut logical[branch..test] {
                p.default_before = None;
            }
            verified.insert(pc);
            pending.push(Bracket {
                source,
                index: pos.id.0,
                ordinary: pc,
                next: pc + 1,
            });
        }
        let (root, depth) = match step.op {
            Op::CheckElement(slot) => (slot, 1),
            Op::CheckPath { slot, depth } => (slot, depth),
            Op::SetElement(_) | Op::SetPath { .. } => {
                let depth = if let Op::SetPath { depth, .. } = step.op {
                    depth
                } else {
                    1
                };
                if depth != pending.len() {
                    return Err("VM assignment depth differs from checked path");
                }
                pending.clear();
                continue;
            }
            _ => continue,
        };
        let part = depth
            .checked_sub(1)
            .and_then(|i| pending.get(i))
            .ok_or("unchecked VM assignment")?;
        let ty = body
            .slots
            .get(root)
            .ok_or("invalid assignment root")?
            .ty
            .at_depth(depth - 1)?;
        if pc == 0
            || !load(&steps[pc - 1], part.index)
            || site(step)? != site(&steps[part.ordinary])?
            || !match ty {
                ValueType::Dynamic { .. } => part.source == Some(root),
                ValueType::Array(a) => {
                    part.source.is_none()
                        && matches!(steps[part.ordinary-2].op, Op::I64(n) if n==a.length as i64)
                }
                _ => false,
            }
        {
            return Err("write uses an unchecked VM index");
        }
        if depth < pending.len() {
            let row = part.next;
            let Some([base, index, read, borrow]) = steps.get(row..row + 4) else {
                return Err("missing checked VM row");
            };
            if !load(base, root)
                || !load(index, part.index)
                || !matches!(read.op, Op::Index(_) | Op::DynamicIndex(_))
                || !matches!(borrow.op,Op::Borrow(id) if body.slots.get(id).is_some_and(|s| s.name=="$operand" && !s.mutable))
                || !same(&steps[row..row + 4], site(step)?)
            {
                return Err("assignment reads another VM row");
            }
            verified.insert(row + 2);
        }
        verified.insert(pc);
    }
    if !pending.is_empty() {
        return Err("VM checks without an assignment");
    }
    Ok(())
}
