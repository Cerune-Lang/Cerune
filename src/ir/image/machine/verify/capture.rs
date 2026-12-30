//! The VM keeps generated stop checks separate from source branch events.
//! Only constructors reached through a checked return may set an active field.
use super::super::{
    Body, FieldSlot, Helper, Op, Procedure, Scalar, SourceRange, Step, ValueType, VmImage,
};
use super::{HashMap, HashSet, logical};
use crate::ir::image::attempt;
mod guards;

fn mode(f: &Procedure) -> Option<usize> {
    let i = f.parameter_count.checked_sub(1)?;
    let name = if f.helper == Some(Helper::StopCapture) {
        "$capture"
    } else {
        "$capture_failures"
    };
    (f.body.slots.get(i)?.name == name).then_some(i)
}

fn result(f: &Procedure) -> Result<usize, &'static str> {
    match f.result {
        Some(ValueType::Record { record }) => Ok(record),
        _ => Err("missing VM attempt result"),
    }
}

fn site(step: &Step) -> Result<&SourceRange, &'static str> {
    step.origin
        .as_ref()
        .map(|o| &o.1)
        .filter(|s| !s.is_empty())
        .ok_or("missing VM attempt site")
}
fn same(steps: &[Step], span: &SourceRange) -> bool {
    steps.iter().all(|s| site(s) == Ok(span))
}
fn generated(step: &Step, ty: usize, count: usize) -> bool {
    matches!(&step.op, Op::Construct {record,has_base:false,fields} if *record==ty &&
        fields.len()==count && fields.iter().enumerate().all(|(i,f)| matches!(f,FieldSlot::Generated{generated} if *generated==i)))
}

#[derive(Default)]
pub(super) struct Checked {
    // Branches whose exact destinations have been verified, including precision loops.
    checks: HashSet<usize>,
    // No unrelated branch may bypass part of a check or call adaptation.
    interior: HashSet<usize>,
    returns: HashSet<usize>,
    pub(super) constructors: HashSet<usize>,
    // A source condition can be a call. The VM reads the Ok payload
    // after checking the tag, but the branch still names that call.
    pub(super) condition_origins: HashMap<usize, usize>,
}

pub(super) fn inspect(
    body: &Body,
    procedure: Option<&Procedure>,
    image: &VmImage,
    stop: Option<usize>,
    logical: &mut [logical::Position],
) -> Result<Checked, &'static str> {
    let steps = &body.instructions;
    let helper = procedure.is_some_and(|f| f.helper == Some(Helper::StopCapture));
    let flag = procedure.and_then(mode);
    let active = helper || flag.is_some();
    let Some(stop) = stop else {
        if active || steps.iter().any(|s| matches!(s.op, Op::CaptureCheck(_))) {
            return Err("VM stop capture requires format 64");
        }
        return Ok(Checked::default());
    };
    let mut checked = Checked::default();
    let output = if let Some(f) = procedure.filter(|_| active) {
        let output = result(f)?;
        if f.is_const
            || f.declaration.is_empty()
            || !attempt::result(&image.records, output, stop)
            || flag.is_some_and(|i| {
                body.slots[i].ty != ValueType::Scalar(Scalar::Bool) || body.slots[i].borrowed
            })
        {
            return Err("invalid VM attempt parameters or result");
        }
        if helper {
            let mut names = HashSet::new();
            for slot in &body.slots[..flag.unwrap_or(f.parameter_count)] {
                let digits = slot
                    .name
                    .strip_prefix("$capture")
                    .ok_or("invalid VM attempt capture")?;
                if !digits
                    .parse::<usize>()
                    .is_ok_and(|n| n.to_string() == digits && names.insert(n))
                {
                    return Err("invalid VM attempt capture number");
                }
            }
            success(steps, f, output, stop, &mut checked)?;
        }
        guards::inspect(body, flag, output, stop, logical, &mut checked)?;
        Some(output)
    } else {
        None
    };

    for (pc, step) in steps.iter().enumerate() {
        call(body, image, pc, flag, output, &mut checked)?;
        if active
            && matches!(
                step.op,
                Op::JumpIfFalse(_) | Op::CaptureCheck(_) | Op::For(_)
            )
        {
            let producer = logical[pc]
                .result
                .or_else(|| pc.checked_sub(1))
                .ok_or("missing protected condition")?;
            if site(&steps[producer])? != site(step)? {
                return Err("invalid VM protected condition span");
            }
        }
        match step.op {
            Op::Store(id) if active && body.slots.get(id).is_some_and(|s| s.name == "$choice") => {
                choice(body, pc, id)?;
            }
            Op::CaptureCheck(to) if !checked.checks.contains(&pc) => {
                if !active || !decision(body, pc, to) {
                    return Err("unexpected VM stop check");
                }
            }
            Op::JumpIfFalse(to) if active && decision(body, pc, to) => {
                return Err("unexpected source branch at VM stop check");
            }
            Op::Return(_) if active && !checked.returns.contains(&pc) => {
                return Err("unexpected VM protected return");
            }
            _ => {}
        }
    }
    for (pc, step) in steps.iter().enumerate() {
        if checked.checks.contains(&pc) {
            continue;
        }
        let target = match step.op {
            Op::Jump(to) if !logical[pc].helper => to,
            Op::CaptureCheck(to) => to,
            Op::JumpIfFalse(to) | Op::For(to) | Op::Break(to) | Op::Continue(to) => to,
            _ => continue,
        };
        if checked.interior.contains(&target) {
            return Err("jump into a VM stop check");
        }
    }
    Ok(checked)
}

fn check_captures(f: &Procedure, args: &[Step]) -> Result<(), &'static str> {
    // capture_parameters records each variable at its first occurrence. VM
    // locals have fresh slot numbers, so compare the use sites in source order.
    let count = mode(f).unwrap_or(f.parameter_count);
    if count == 0 {
        return Ok(());
    }
    let mut seen = HashSet::new();
    for step in &f.body.instructions {
        if let Op::Load(i) = step.op
            && i < count
            && seen.insert(i)
        {
            if site(step)? != site(&args[i])? {
                return Err("VM capture does not match its first use");
            }
            if seen.len() == count {
                break;
            }
        }
    }
    if seen.len() != count {
        return Err("unused VM attempt capture");
    }
    Ok(())
}

fn call(
    body: &Body,
    image: &VmImage,
    pc: usize,
    flag: Option<usize>,
    output: Option<usize>,
    checked: &mut Checked,
) -> Result<(), &'static str> {
    let steps = &body.instructions;
    let step = &steps[pc];
    if let Op::Call {
        function,
        arguments,
    } = step.op
    {
        let callee = image.functions.get(function).ok_or("unknown VM callee")?;
        if callee.helper == Some(Helper::StopCapture) {
            let start = pc.checked_sub(arguments).ok_or("missing VM captures")?;
            let args = &steps[start..pc];
            let mut captured = HashSet::new();
            if arguments != callee.parameter_count
                || site(step)? != &callee.declaration
                || !args.iter().all(|s| {
                    matches!(s.op, Op::Load(i) if captured.insert(i))
                        && site(s).is_ok_and(|span| callee.declaration.contains(span))
                })
            {
                return Err("invalid VM attempt call site");
            }
            check_captures(callee, args)?;
            checked.interior.extend(start + 1..=pc);
            if mode(callee).is_some() {
                if !matches!(args.last().map(|s|&s.op),Some(Op::Load(i)) if Some(*i)==flag)
                    || !matches!(steps.get(pc + 1).map(|s| &s.op), Some(Op::Return(true)))
                {
                    return Err("invalid VM attempt return mode");
                }
                checked.returns.insert(pc + 1);
            } else if output.is_some() {
                return Err("missing VM attempt return mode");
            }
        } else if mode(callee).is_some() {
            let Some([last, call]) = pc.checked_sub(1).and_then(|i| steps.get(i..=pc)) else {
                return Err("missing VM capture mode");
            };
            let record = result(callee)?;
            if site(last)? != site(call)? {
                return Err("invalid VM capture mode origin");
            }
            if let Some(output) = output {
                if !match flag {
                    Some(i) => matches!(last.op, Op::Load(j) if j==i),
                    None => matches!(last.op, Op::Bool(true)),
                } {
                    return Err("invalid VM protected call mode");
                }
                let start = pc
                    .checked_sub(arguments)
                    .filter(|i| *i < pc)
                    .ok_or("missing VM protected arguments")?;
                let mut previous = None;
                for arg in &steps[start..pc - 1] {
                    let Op::Load(i) = arg.op else {
                        return Err("missing VM argument load");
                    };
                    if site(arg)? != site(step)?
                        || previous.is_some_and(|j| j >= i)
                        || !body
                            .slots
                            .get(i)
                            .is_some_and(|s| !s.mutable && s.name == "$operand")
                    {
                        return Err("invalid protected argument order or origin");
                    }
                    previous = Some(i);
                }
                checked.interior.extend(start + 1..=pc);
                forward(body, pc, record, output, image, checked)?;
            } else if !matches!(last.op, Op::Bool(false))
                || !steps.get(pc + 1).is_some_and(|s| {
                    matches!(s.op,Op::Field{record:r,field:1} if r==record) && site(s) == site(step)
                })
            {
                return Err("invalid VM ordinary call mode");
            } else {
                checked.interior.extend([pc, pc + 1]);
            }
        } else if output.is_some() {
            return Err("unprotected VM call in attempt");
        }
    }
    Ok(())
}

fn success(
    steps: &[Step],
    f: &Procedure,
    output: usize,
    stop: usize,
    checked: &mut Checked,
) -> Result<(), &'static str> {
    let [.., code, _, _, _, _, empty, ok, ret] = steps else {
        return Err("incomplete VM attempt success");
    };
    let n = steps.len();
    if !matches!(code.op,Op::String(ref text) if text.is_empty())
        || !generated(empty, stop, 5)
        || !generated(ok, output, 3)
        || !matches!(ret.op, Op::Return(true))
        || site(ret)? != &f.declaration
        || !same(&steps[n - 8..n - 1], site(ok)?)
        || !f.declaration.contains(site(ok)?)
    {
        return Err("invalid VM attempt success");
    }
    checked.constructors.extend([n - 3, n - 2]);
    checked.returns.insert(n - 1);
    Ok(())
}

// The callee returns a Result. Inspect its tag before any later operand.
// A different success type requires rebuilding Err with the original Stop.
fn forward(
    body: &Body,
    pc: usize,
    input: usize,
    output: usize,
    image: &VmImage,
    checked: &mut Checked,
) -> Result<(), &'static str> {
    let steps = &body.instructions;
    let span = site(&steps[pc])?;
    let test = pc + 6;
    let end = test + if input == output { 3 } else { 7 };
    let Some(window) = steps.get(pc + 1..end) else {
        return Err("incomplete VM error propagation");
    };
    let Op::Store(slot) = window[0].op else {
        return Err("missing VM protected call result");
    };
    if !body
        .slots
        .get(slot)
        .is_some_and(|s| s.name == "$operand" && !s.mutable)
        || !same(window, span)
        || logical::tag_test(&window[1..5], &image.records) != Some((slot, input, 1))
        || !matches!(steps[test].op,Op::CaptureCheck(to) if to==end)
        || !matches!(steps[end - 1].op, Op::Return(true))
    {
        return Err("invalid VM protected call test");
    }
    if input != output {
        if !matches!(steps[test + 1].op, Op::I64(1))
            || !matches!(steps[test+4].op,Op::Field{record,field:2} if record==input)
            || !generated(&steps[test + 5], output, 3)
        {
            return Err("invalid VM forwarded stop");
        }
        checked.constructors.insert(test + 5);
    }
    let load = if input == output { test + 1 } else { test + 3 };
    if !matches!(steps[load].op,Op::Load(i) if i==slot) {
        return Err("invalid VM forwarded result");
    }
    let relative = steps[end..]
        .windows(2)
        .position(|p| {
            matches!(p[0].op,Op::Load(i) if i==slot)
                && matches!(p[1].op,Op::Field{record,field:1} if record==input)
                && same(p, span)
        })
        .ok_or("invalid VM protected call payload")?;
    let (call, _) = steps[pc]
        .origin
        .as_ref()
        .ok_or("missing VM protected call")?;
    checked.condition_origins.insert(end + relative + 1, *call);
    checked.checks.insert(test);
    checked.interior.extend(pc + 1..end);
    checked.returns.insert(end - 1);
    Ok(())
}

// After any checks for the condition, an if expression initializes its
// result slot. Both arms have to store their answer in that same slot.
fn choice(body: &Body, pc: usize, id: usize) -> Result<(), &'static str> {
    let steps = &body.instructions;
    let slot = body.slots.get(id).ok_or("missing VM choice slot")?;
    let span = site(&steps[pc])?;
    let zero = pc.checked_sub(1).ok_or("missing VM choice initializer")?;
    if !slot.mutable
        || slot.borrowed
        || site(&steps[zero])? != span
        || !matches!(
            &steps[zero].op,
            Op::Bool(false)
                | Op::I64(0)
                | Op::F32Bits(0)
                | Op::F64Bits(0)
                | Op::Integer(crate::ir::image::Integer { value: 0, .. })
        )
    {
        return Err("invalid VM choice initializer");
    }

    // A second slot declaration cannot appear inside the condition.
    let (branch, test) = steps
        .iter()
        .enumerate()
        .skip(pc + 1)
        .take_while(|(_, s)| !matches!(s.op, Op::Store(_)))
        .find(|(_, s)| s.if_condition.is_some())
        .ok_or("missing VM choice condition")?;
    let Op::JumpIfFalse(other) = test.op else {
        return Err("invalid VM choice condition");
    };
    span.check_selection(site(test)?, true)?;
    if other < branch + 3 || other >= steps.len() {
        return Err("invalid VM choice arm");
    }
    let jump = &steps[other - 1];
    let Op::Jump(join) = jump.op else {
        return Err("missing VM choice join");
    };
    if join <= other
        || join >= steps.len()
        || site(jump)? != span
        || ![other - 2, join - 1].into_iter().all(|i| {
            matches!(steps[i].op, Op::Assign(dest) if dest == id)
                && site(&steps[i]).is_ok_and(|s| span.contains(s) && site(&steps[i - 1]) == Ok(s))
        })
    {
        return Err("invalid VM choice assignment");
    }
    Ok(())
}

fn decision(body: &Body, pc: usize, to: usize) -> bool {
    let steps = &body.instructions;
    if to <= pc + 1 || to >= steps.len() {
        return false;
    }
    // A loop test with a protected prefix exits through a generated break.
    if to == pc + 2
        && matches!(steps[pc+1].op,Op::Jump(end) if end==to+1)
        && matches!(steps[to].op, Op::Break(_))
        && site(&steps[to]) == site(&steps[pc])
    {
        return true;
    }
    if pc < 2 {
        return false;
    }
    let Op::Load(slot) = steps[pc - 1].op else {
        return false;
    };
    if !body
        .slots
        .get(slot)
        .is_some_and(|s| s.name == "$decision" && s.mutable)
    {
        return false;
    }
    if let Op::For(exit) = steps[pc - 2].op {
        // A for update runs after the first iteration, including on continue.
        return exit <= steps.len()
            && exit > to + 2
            && matches!(steps[exit-2].op,Op::Assign(s) if s==slot)
            && matches!(steps[exit - 3].op, Op::Bool(true))
            && matches!(steps[to - 1].op, Op::Assign(_))
            && steps[..pc - 2].windows(2).any(|w| {
                matches!(w[0].op, Op::Bool(false)) && matches!(w[1].op,Op::Store(s) if s==slot)
            });
    }
    // && evaluates its RHS on true and || on false.
    let join = if let Op::Jump(end) = steps[pc + 1].op {
        if to != pc + 2 {
            return false;
        }
        end
    } else {
        to
    };
    join > pc + 2
        && join < steps.len()
        && matches!(steps[pc-2].op,Op::Store(s) if s==slot)
        && matches!(steps[join-1].op,Op::Assign(s) if s==slot)
        && (matches!(steps[join].op,Op::Load(s) if s==slot)
            || (matches!(steps[join].op, Op::I64(0))
                && matches!(steps.get(join+1).map(|s|&s.op),Some(Op::Load(i)) if *i==slot)))
}
