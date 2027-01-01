//! Starting at instruction zero, follow every possible successor. At a join,
//! retain only slots initialized on all incoming paths and require identical stacks.
use super::super::{VM_EXTENDED_IDS, VM_MULTI_FILE, VM_PROJECT_IDS, VM_UTF8};
use super::records::{self, Fact, Input};
use super::{
    Body, Helper, LEGACY_SLOTS, MAX_SLOTS, Op, Owners, Scalar, VM_NESTED, VM_WIDE, ValueType,
    VmImage, VmSaveError, validate_name,
};
use std::collections::{HashMap, HashSet, VecDeque};
mod capture;
mod constant_matches;
pub(super) use constant_matches::constant_match;
mod copies;
mod defaults;
mod dispatch;
mod display;
mod dynamic;
mod frozen;
mod logical;
mod loops;
mod manager;
mod strings;

pub(super) fn program(
    image: &VmImage,
    values: &[super::Values],
) -> Result<(Vec<records::Layout>, Option<u16>), VmSaveError> {
    if image.instruction_fields.named() != (image.vm_format_version < super::super::VM_ENUM_ARRAYS)
    {
        return Err("instruction fields do not match VM format".into());
    }
    let record_format =
        (super::super::VM_RECORDS..=super::super::VM_DEFAULTS).contains(&image.vm_format_version);
    if record_format
        && image.vm_format_version != records::formats(&image.records, image.displays_record()).1
    {
        return Err("record declarations or display do not match the VM format".into());
    }
    let wide_records = image.vm_format_version >= VM_WIDE && !image.records.is_empty();
    let mut references = super::generics::References::new(
        image.vm_format_version >= super::super::VM_GENERIC_FUNCTION_VALUES,
        &image.generic_origins,
        &image.records,
    )?;
    let sizes = records::validate(&image.records, record_format || wide_records, &references)?;
    let data_version = image.data_version(Some(&sizes), values)?;
    let data = match data_version {
        Some(super::super::VM_VALUE_SELECTION..) => data_version,
        // Verify the need for this capacity after restoring constant origins.
        _ if image.vm_format_version == super::super::VM_EXPANDED_IDS => {
            Some(super::super::VM_EXPANDED_IDS)
        }
        Some(VM_MULTI_FILE) if image.vm_format_version == VM_PROJECT_IDS => Some(VM_PROJECT_IDS),
        Some(VM_UTF8..=VM_EXTENDED_IDS) if image.vm_format_version == VM_EXTENDED_IDS => {
            Some(VM_EXTENDED_IDS)
        }
        original => original,
    };
    let large = image.vm_format_version == super::super::VM_LARGE;
    if (!large || data >= Some(super::super::VM_UTF8))
        && data
            != (image.vm_format_version >= super::super::VM_STATIC_DATA)
                .then_some(image.vm_format_version)
    {
        return Err("data or source table does not match VM format".into());
    }
    let (required, static_iteration) = image.operation_requirements();
    if image.vm_format_version < VM_NESTED && image.has_nested() {
        return Err("nested arrays require VM format 15".into());
    }
    if image.vm_format_version < required {
        return Err("operation requires a newer VM format".into());
    }
    let mut names = HashSet::new();
    if image.functions.len()
        > super::super::function_limit(super::ir_capacity(image.vm_format_version))
    {
        return Err("too many functions".into());
    }
    let mut ownership_lowered = false;
    for f in &image.functions {
        ownership_lowered |= f.helper == Some(Helper::Expression);
        validate_name(&f.name)?;
        if let Some(result) = f.result {
            result.check_record(&image.records)?;
        }
        if !names.insert(&f.name) {
            return Err("duplicate function name".into());
        }
        if f.parameter_count > f.body.slots.len()
            || f.body.slots[..f.parameter_count].iter().any(|s| s.mutable)
        {
            return Err("invalid parameter slots".into());
        }
        references.check_target(
            &image.records,
            &f.name,
            !f.is_const && f.helper.is_none(),
            f.result,
            f.body.slots[..f.parameter_count]
                .iter()
                .map(|p| (p.ty, p.borrowed)),
        )?;
    }
    references.check_declarations()?;
    let main = image.functions.iter().position(|f| f.name == "main");
    if let Some(id) = main {
        let f = &image.functions[id];
        if f.parameter_count != 0
            || f.result.is_some()
            || !image.entry.slots.is_empty()
            || image.entry.instructions.len() != 2
            || !matches!(image.entry.instructions[0].op,Op::Call{function,arguments:0} if function==id)
            || image.entry.instructions[0].origin.is_some()
            || !matches!(image.entry.instructions[1].op, Op::Halt)
        {
            return Err("invalid main entry".into());
        }
    }
    let owned =
        image.vm_format_version == 8 || records::has_array_fields(&image.records) || required >= 8;
    if owned {
        records::check_ownership(&image.records, &sizes)?;
    }
    let static_iteration = static_iteration
        && !records::has_array_fields(&image.records)
        && !image.operand_types().any(|ty| ty.contains_dynamic(&sizes));
    let storage = match (owned, static_iteration) {
        (false, _) => Storage::Plain,
        (true, true) => Storage::StaticIteration,
        (true, false) => Storage::Managed,
    };
    let rows: HashSet<_> = image
        .functions
        .iter()
        .filter(|f| f.helper == Some(Helper::Display))
        .flat_map(|f| &f.body.instructions)
        .filter_map(|step| match step.op {
            Op::Call { function, .. }
                if image
                    .functions
                    .get(function)
                    .is_some_and(|f| f.helper == Some(Helper::Display)) =>
            {
                Some(function)
            }
            _ => None,
        })
        .collect();
    let slot_limit = if image.vm_format_version >= VM_WIDE {
        MAX_SLOTS
    } else {
        LEGACY_SLOTS
    };
    let instruction_limit =
        2 * super::node_limit(image.vm_format_version).min(super::NESTED_NODES) + 2;
    let check_size = |b: &Body, function| {
        let slots = b.slots.len();
        let instructions = b.instructions.len();
        if slots > slot_limit || !(1..=instruction_limit).contains(&instructions) {
            return Err(VmSaveError::BodySize {
                function,
                slots,
                slot_limit,
                instructions,
                instruction_limit,
            });
        }
        Ok(())
    };
    let mut calls = vec![Vec::new(); image.functions.len()];
    let mut dispatch_origins = HashSet::new();
    let mut site = 0;
    for (id, f) in image.functions.iter().enumerate() {
        if f.helper.is_some() {
            calls[id] = f
                .body
                .instructions
                .iter()
                .filter_map(|step| match step.op {
                    Op::Call { function, .. } => Some(function),
                    _ => None,
                })
                .collect();
        }
        if matches!(
            f.helper,
            Some(Helper::MatchBinding | Helper::MatchSelect | Helper::IfValue)
        ) {
            if image.vm_format_version < super::super::VM_VARIANTS {
                return Err("match helper requires VM format 17".into());
            }
            check_match(f, image)?;
        } else if f.helper != Some(Helper::Equality) && f.name.starts_with("$equal") {
            return Err("unmarked equality helper".into());
        } else if f.helper.is_none() && f.name.starts_with("$if_value") {
            return Err("unmarked if expression helper".into());
        } else if f.helper != Some(Helper::StopCapture) && f.name.starts_with("$attempt") {
            return Err("unmarked VM stop capture helper".into());
        } else if f.helper != Some(Helper::Dispatch) && f.name.starts_with("$invoke_") {
            return Err("unmarked dispatch helper".into());
        } else if f.helper.is_none() && f.name.starts_with("$match_") {
            return Err("unmarked match helper".into());
        }
        super::super::owners::check_windows(
            f.helper,
            f.body.slots[..f.parameter_count]
                .iter()
                .map(|s| (s.name.as_str(), s.ty, s.borrowed)),
        )?;
        if owned || f.helper.is_some() {
            let types = f.body.slots[..f.parameter_count]
                .iter()
                .map(|s| s.ty)
                .collect::<Vec<_>>();
            Helper::check(id, &f.name, f.helper, f.result, &types, &sizes)?;
            if f.helper == Some(Helper::Dispatch) {
                if f.name != crate::generics::dispatch_name(site) {
                    return Err("unexpected invoke site number".into());
                }
                site += 1;
                let wrappers = dispatch::check(f, &types, image, ownership_lowered)?;
                dispatch_origins.insert(id);
                dispatch_origins.extend(wrappers);
            }
        }
        if f.helper == Some(Helper::SliceView) && capture::mode(f).is_none() {
            check_slice(f, image)?;
        }
        check_size(&f.body, Some(id))?;
    }
    // A nullary invocation can use a result helper declared earlier. Check its
    // capture sites before enforcing the source file for each instruction.
    let helpers = CheckedHelpers {
        references,
        rows,
        dispatch_origins,
        stop: image.stop_type()?,
    };
    let mut nodes = HashSet::new();
    for (id, f) in image.functions.iter().enumerate() {
        body(
            &f.body,
            Some(id),
            image,
            storage,
            &sizes,
            &mut nodes,
            &helpers,
        )?;
    }
    super::super::functions::check_helper_calls(&calls)?;
    check_size(&image.entry, None)?;
    body(
        &image.entry,
        None,
        image,
        storage,
        &sizes,
        &mut nodes,
        &helpers,
    )?;
    if required >= 13 {
        dynamic::check_captures(image)?;
    }
    Ok((sizes, data_version))
}

// Match the checked window and the forwarding call before following the CFG.
// Helper::check has already fixed the role of each parameter.
fn check_slice(f: &super::Procedure, image: &VmImage) -> Result<(), &'static str> {
    let n = f.parameter_count;
    let mut ops = f.body.instructions.iter().map(|s| &s.op);
    if !matches!(f.result, Some(ValueType::Dynamic { .. })) {
        for endpoint in [1, 0] {
            if !matches!((ops.next(), ops.next(), ops.next()),
                (Some(Op::Load(0)),Some(Op::I64(i)),Some(Op::Index(_))) if *i == endpoint)
            {
                return Err("invalid VM slice endpoint");
            }
        }
        if !matches!(
            ops.next(),
            Some(Op::Binary {
                operator: super::BinaryOp::Subtract,
                ..
            })
        ) || !(1..n).all(|i| matches!(ops.next(),Some(Op::Load(s)) if *s == i))
            || !matches!(
                (n, ops.next()),
                (2, Some(Op::IndexCheck)) | (3, Some(Op::RangeCheck))
            )
        {
            return Err("invalid VM slice check");
        }
    }
    if (0..n).all(|i| matches!(ops.next(),Some(Op::Load(s)) if *s == i))
        && let Some(Op::Call {
            function,
            arguments,
        }) = ops.next()
        && *arguments == n
        && image
            .functions
            .get(*function)
            .is_some_and(|callee| callee.helper == Some(Helper::Expression))
        && matches!(ops.next(), Some(Op::Store(s)) if *s == n)
        && matches!(ops.next(), Some(Op::Load(s)) if *s == n)
        && matches!(ops.next(), Some(Op::Return(true)))
        && ops.next().is_none()
    {
        return Ok(());
    }
    Err("invalid VM slice arguments or return")
}

fn check_match(f: &super::Procedure, image: &VmImage) -> Result<(), &'static str> {
    let binding = f.helper == Some(Helper::MatchBinding);
    let mut stores = 0;
    let mut returns = 0;
    let mut branches = 0;
    let mut temps = 0;
    let steps = &f.body.instructions;
    let returns_temp = |mut pc: usize, slot: usize| {
        // The VM omits the unreachable cleanup after a match return.
        if binding
            && image.vm_format_version >= super::super::VM_UTF8
            && matches!(steps.get(pc).map(|s| &s.op),Some(Op::Load(id)) if *id == f.parameter_count)
            && steps.get(pc + 1).is_some_and(|s| match s.op {
                Op::Release => true,
                Op::Call {
                    function,
                    arguments: 1,
                } => image
                    .functions
                    .get(function)
                    .is_some_and(|p| p.helper == Some(Helper::Release)),
                _ => false,
            })
        {
            pc += 2;
        }
        matches!(steps.get(pc).map(|s|&s.op), Some(Op::Load(id)) if *id == slot)
            && matches!(steps.get(pc + 1).map(|s| &s.op), Some(Op::Return(true)))
    };
    for (pc, s) in steps.iter().enumerate() {
        match s.op {
            Op::Store(i) if binding && i == f.parameter_count => stores += 1,
            Op::Store(i)
                if pc > 0
                    && matches!(steps[pc-1].op, Op::Call { function, .. }
                    if image.functions.get(function).is_some_and(|p|p.helper==Some(Helper::Expression)))
                    && returns_temp(pc + 1, i) =>
            {
                temps += 1
            }
            Op::Return(true) => returns += 1,
            Op::JumpIfFalse(_) if s.if_condition.is_some() => {
                if image.vm_format_version >= super::super::VM_VALUE_SELECTION {
                    let (_, site) = s.origin.as_ref().ok_or("missing selection site")?;
                    f.declaration
                        .check_selection(site, f.helper == Some(Helper::IfValue))?;
                }
                branches += 1;
            }
            Op::Print(_)
            | Op::Write { .. }
            | Op::Store(_)
            | Op::Assign(_)
            | Op::For(_)
            | Op::Break(_)
            | Op::Continue(_) => return Err("invalid match operation"),
            _ => {}
        }
    }
    let expected = if binding { (1, 1, 0) } else { (0, 2, 1) };
    if (stores, returns, branches) != expected
        || f.body.slots.len() != f.parameter_count + usize::from(binding) + temps
        || f.body.slots.iter().any(|s| s.mutable)
        || f.body.slots[..f.parameter_count]
            .iter()
            .any(|p| !p.name.starts_with("$capture"))
    {
        return Err("invalid VM match body");
    }
    Ok(())
}

// Slots are local to a function. The body check bounds every slot index
// before any shift, including parameters and verifier-generated facts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Initialized([u64; MAX_SLOTS.div_ceil(64)]);

impl Initialized {
    fn from_slots(slots: impl IntoIterator<Item = usize>) -> Self {
        let mut result = Self::default();
        for slot in slots {
            result.insert(slot);
        }
        result
    }

    fn insert(&mut self, slot: usize) {
        self.0[slot / 64] |= 1 << (slot % 64);
    }

    fn contains(&self, slot: usize) -> bool {
        self.0[slot / 64] & (1 << (slot % 64)) != 0
    }

    fn intersection(self, other: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] & other.0[i]))
    }
}

#[derive(Clone, Default)]
struct State {
    stack: Vec<(ValueType, Fact)>,
    temporary_values: HashMap<usize, Fact>,
    strings: Option<Owners>,
    // Program counters of the checked prefix. All indices stay below the RHS.
    checked: Vec<usize>,
    floor: usize,
    initialized: Initialized,
}

impl State {
    fn push(&mut self, ty: impl Into<ValueType>) {
        self.push_fact(ty, Fact::Unknown);
    }
    fn push_fact(&mut self, ty: impl Into<ValueType>, fact: Fact) {
        self.stack.push((ty.into(), fact));
    }
    fn take(&mut self, expected: impl Into<ValueType>) -> Result<Fact, &'static str> {
        if self.stack.len() > self.floor
            && let Some((ty, fact)) = self.stack.pop()
            && ty == expected.into()
        {
            return Ok(fact);
        }
        Err("VM operand type mismatch")
    }
    fn pop(&mut self, expected: impl Into<ValueType>) -> Result<(), &'static str> {
        if self.take(expected)? == Fact::Fill {
            return Err("generated record outside inactive storage");
        }
        Ok(())
    }
    // The last successor can take the working state. Keep only the live
    // stack entries: spare capacity would otherwise accumulate at every PC.
    fn finish_edge(
        mut self,
        to: usize,
        states: &mut [Option<State>],
        queue: &mut VecDeque<usize>,
    ) -> Result<(), &'static str> {
        let Some(dest @ None) = states.get_mut(to) else {
            return self.edge(to, states, queue);
        };
        self.stack.shrink_to_fit();
        self.checked.shrink_to_fit();
        if let Some(owners) = &mut self.strings {
            owners.trim_stack();
        }
        *dest = Some(self);
        queue.push_back(to);
        Ok(())
    }

    // At a fork we still need the working state for the next successor.
    // A previously visited destination only needs a merge, even at a fork.
    fn edge(
        &self,
        to: usize,
        states: &mut [Option<State>],
        queue: &mut VecDeque<usize>,
    ) -> Result<(), &'static str> {
        let dest = states.get_mut(to).ok_or("invalid VM successor")?;
        if let Some(old) = dest {
            if old.stack.len() != self.stack.len() || old.checked != self.checked {
                return Err("inconsistent stack at VM join");
            }
            let all = old.initialized.intersection(self.initialized);
            let mut changed = match (&mut old.strings, &self.strings) {
                (Some(first), Some(next)) => first.merge(next)?,
                _ => false,
            };
            // A literal is known only if every incoming path supplies it.
            for ((ty, fact), (next, value)) in old.stack.iter_mut().zip(&self.stack) {
                if ty != next || (*fact == Fact::Fill) != (*value == Fact::Fill) {
                    return Err("inconsistent stack at VM join");
                }
                if fact != value && *fact != Fact::Unknown {
                    *fact = Fact::Unknown;
                    changed = true;
                }
            }
            // A temporary must have the same proven value on every incoming path.
            for slot in old
                .temporary_values
                .keys()
                .chain(self.temporary_values.keys())
            {
                if all.contains(*slot)
                    && (old.temporary_values.get(slot) == Some(&Fact::Fill))
                        != (self.temporary_values.get(slot) == Some(&Fact::Fill))
                {
                    return Err("inconsistent inactive storage at VM join");
                }
            }
            let before = old.temporary_values.len();
            old.temporary_values
                .retain(|slot, fact| self.temporary_values.get(slot) == Some(fact));
            if old.initialized == all && !changed && before == old.temporary_values.len() {
                return Ok(());
            }
            old.initialized = all;
        } else {
            *dest = Some(self.clone());
        }
        queue.push_back(to);
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Storage {
    Plain,
    StaticIteration,
    Managed,
}

struct CheckedHelpers {
    references: super::generics::References,
    rows: HashSet<usize>,
    dispatch_origins: HashSet<usize>,
    stop: Option<usize>,
}

fn body(
    b: &Body,
    function_id: Option<usize>,
    image: &VmImage,
    storage: Storage,
    layouts: &[records::Layout],
    nodes: &mut HashSet<usize>,
    helpers: &CheckedHelpers,
) -> Result<(), &'static str> {
    let rows = &helpers.rows;
    let functions = &image.functions;
    let procedure = function_id
        .map(|id| functions.get(id).ok_or("unknown VM function"))
        .transpose()?;
    let steps = &b.instructions;
    let limit = super::node_limit(image.vm_format_version);
    for s in &b.slots {
        validate_name(&s.name)?;
        s.ty.check_record(&image.records)?;
        records::check_unpack(&image.records, &s.name, s.ty, s.mutable)?;
    }
    if steps.iter().any(|step| matches!(step.op, Op::IndexCheck)) {
        if image.vm_format_version < super::super::VM_SLICES {
            return Err("VM index check requires the slice instruction format");
        }
        if procedure
            .is_none_or(|f| f.helper != Some(Helper::SliceView) && capture::mode(f).is_none())
        {
            return Err("VM index check outside a slice or protected assignment");
        }
    }
    let display = procedure.filter(|f| f.helper == Some(Helper::Display));
    if display.is_some() && image.vm_format_version < 12 {
        return Err("array display requires VM format 12");
    }
    let nested = function_id.is_some_and(|id| rows.contains(&id));
    let parameter = display.map(|_| b.slots[0].ty);
    let record_display = if let Some(ValueType::Record { record }) = parameter {
        display::verify(image, record, steps, nested)?;
        true
    } else {
        false
    };
    let mut output = super::super::display::Sequence::new(parameter.filter(|_| !record_display))?;
    let mut logical = logical::inspect(steps, &image.records)?;
    let captures = capture::inspect(b, procedure, image, helpers.stop, &mut logical)?;
    let equality = procedure.is_some_and(|f| f.helper == Some(Helper::Equality));
    let params = procedure.map_or(0, |f| f.parameter_count);
    if b.slots[params..].iter().any(|s| s.borrowed) {
        return Err("borrow marker on a local slot");
    }
    let mut stores = HashSet::new();
    let mut branches = std::collections::HashMap::new();
    let parts = frozen::verify(b, image, nodes)?;
    let constant = |pc: usize| parts.get(pc).copied().flatten();
    let interior = strings::index_interiors(b, storage == Storage::Managed, image, procedure)?;
    for (pc, i) in steps.iter().enumerate() {
        if i.layout.named() != image.instruction_fields.named() {
            return Err("instruction does not match VM format");
        }
        match i.op {
            Op::MonotonicNs => {
                // The VM attributes the read to the caller of this wrapper.
                let Some((_, span)) = &i.origin else {
                    return Err("missing VM clock origin");
                };
                if span.standard_call(&image.imports, "std:time") != Some("__cerune_monotonic_ns") {
                    return Err("invalid VM clock origin");
                }
                if !procedure.is_some_and(|f| f.helper.is_none() && f.declaration.contains(span))
                    || !b.slots.is_empty()
                    || !matches!(steps.as_slice(), [_, ret] if matches!(ret.op, Op::Return(true)))
                {
                    return Err("invalid VM clock wrapper");
                }
            }
            Op::Flush if procedure.is_some_and(|f| f.helper.is_some()) => {
                return Err("unexpected flush in generated VM helper");
            }
            _ if record_display => {}
            Op::Write { ty, quoted } => output.write(ty, quoted)?,
            Op::Print(ty) => output.print(ty)?,
            Op::Call { function, .. } if rows.contains(&function) => {
                let p = functions[function]
                    .body
                    .slots
                    .first()
                    .ok_or("missing VM row parameter")?;
                output.row(p.ty)?;
            }
            Op::Call { function, .. }
                if display.is_some()
                    && functions.get(function).and_then(|f| f.helper)
                        != Some(Helper::Expression) =>
            {
                return Err("invalid call during VM display");
            }
            Op::Break(_) | Op::Continue(_) if display.is_some() => {
                return Err("unexpected transfer during VM display");
            }
            Op::Return(_) if display.is_some() && pc + 1 != steps.len() => {
                return Err("early return from VM display");
            }
            _ => {}
        }
        match i.op {
            Op::Jump(to)
            | Op::JumpIfFalse(to)
            | Op::CaptureCheck(to)
            | Op::For(to)
            | Op::Break(to)
            | Op::Continue(to)
                if !logical[pc].helper
                    && (logical.get(to).is_some_and(|s| s.parent.is_some())
                        || steps
                            .get(to)
                            .is_some_and(|s| matches!(s.op, Op::AndThen(_) | Op::OrElse(_)))) =>
            {
                return Err("jump into short circuit");
            }
            Op::Jump(to)
            | Op::JumpIfFalse(to)
            | Op::CaptureCheck(to)
            | Op::For(to)
            | Op::Break(to)
            | Op::Continue(to)
            | Op::AndThen(to)
            | Op::OrElse(to) => {
                if constant(to).is_some_and(|p| p.interior) {
                    return Err("jump into constant copy");
                }
                if interior.get(to) == Some(&true) {
                    return Err("jump into string index");
                }
            }
            _ => {}
        }
        match &i.origin {
            Some((id, range)) => {
                if matches!(i.op, Op::ConvertNumeric { .. }) && range.start == range.end {
                    return Err("empty numeric conversion source range");
                }
                if *id >= limit || matches!(i.op, Op::Halt) {
                    return Err("invalid VM origin");
                }
                // A structured branch can emit both jumps for one source statement.
                if !logical[pc].helper {
                    if let Op::Jump(to) = i.op {
                        let Some((test, false_edge, is_if)) = branches.remove(id) else {
                            return Err("unpaired VM jump");
                        };
                        if false_edge != pc + 1 || (is_if && to <= pc) || (!is_if && to >= test) {
                            return Err("invalid VM branch pair");
                        }
                    } else if !matches!(
                        i.op,
                        Op::SetElement(_) | Op::CheckPath { .. } | Op::SetPath { .. }
                    ) && !nodes.insert(*id)
                    {
                        return Err("duplicate VM node");
                    }
                }
                if let Op::JumpIfFalse(to) | Op::CaptureCheck(to) | Op::For(to) = i.op {
                    if to <= pc {
                        return Err("VM condition must jump forward");
                    }
                    let forward = i.if_condition.is_some() || matches!(i.op, Op::CaptureCheck(_));
                    branches.insert(*id, (pc, to, forward));
                }
            }
            None => match i.op {
                Op::Halt if procedure.is_none() && pc + 1 == steps.len() => {}
                Op::Return(false)
                    if procedure.is_some_and(|f| f.result.is_none()) && pc + 1 == steps.len() => {}
                Op::Call { function, .. }
                    if procedure.is_none()
                        && pc == 0
                        && functions.get(function).is_some_and(|f| f.name == "main") => {}
                _ => return Err("unexpected synthetic VM instruction"),
            },
        }
        if let Some(id) = i.if_condition {
            let Some(previous) = pc.checked_sub(1) else {
                return Err("invalid VM condition origin");
            };
            let result = logical[pc].result.unwrap_or(previous);
            let origin = captures
                .condition_origins
                .get(&result)
                .copied()
                .or_else(|| constant(result).and_then(|p| p.reference))
                .or_else(|| steps[result].origin.as_ref().map(|o| o.0));
            if !matches!(i.op, Op::JumpIfFalse(_)) || origin != Some(id) {
                return Err("invalid VM condition origin");
            }
        }
        if let Op::Borrow(slot) = i.op
            && b.slots.get(slot).is_some_and(|s| s.mutable)
        {
            return Err("mutable VM read binding");
        }
        if let Op::Store(slot) | Op::Borrow(slot) = i.op
            && (slot < params || !stores.insert(slot))
        {
            return Err("duplicate VM slot declaration");
        }
    }
    output.finish(nested)?;
    if procedure.is_none() && !matches!(steps.last().map(|s| &s.op), Some(Op::Halt)) {
        return Err("missing VM halt");
    }
    let mut states = vec![None; steps.len()];
    let mut queue = VecDeque::new();
    let mut copies = copies::inspect(b, &image.records, layouts)?;
    let initial = State {
        strings: if let Some(kind) = procedure.and_then(|p| p.helper).filter(|h| h.manager()) {
            manager::check(b, kind, functions, layouts, &image.records)?;
            None
        } else {
            if storage != Storage::Plain {
                dynamic::check(b, functions, &image.records, layouts, &mut copies)?;
            }
            if storage == Storage::Managed {
                Some(strings::initial(b, procedure, functions, layouts)?)
            } else {
                None
            }
        },
        stack: Vec::new(),
        temporary_values: HashMap::new(),
        checked: Vec::new(),
        floor: 0,
        initialized: Initialized::from_slots(0..params),
    };
    let loops = loops::inspect(steps, &logical, functions, equality, &copies.row_writes)?;
    initial.finish_edge(0, &mut states, &mut queue)?;
    while let Some(pc) = queue.pop_front() {
        let mut state = states[pc].clone().expect("enqueued state");
        // An RHS cannot consume operands belonging to the enclosing call or expression.
        state.floor = match logical[pc].parent {
            Some(test) => states[test]
                .as_ref()
                .ok_or("missing short circuit test")?
                .stack
                .len()
                .checked_sub(1)
                .ok_or("missing left operand")?,
            None => 0,
        };
        if loops[pc].empty_stack && !state.stack.is_empty() {
            return Err("nonempty stack at loop clause");
        }
        let op = &steps[pc].op;
        if !state.checked.is_empty() {
            state.floor = state.floor.max(state.checked.len());
            match *op {
                Op::Jump(_) if logical[pc].helper => (),
                Op::Store(_)
                | Op::Borrow(_)
                | Op::Retain
                | Op::Release
                | Op::Assign(_)
                | Op::IndexCheck
                | Op::RangeCheck
                | Op::Reserve(_)
                | Op::OpenSlot
                | Op::Initialize
                | Op::RetainArray
                | Op::FreeArray
                | Op::CheckElement(_)
                | Op::Jump(_)
                | Op::JumpIfFalse(_)
                | Op::CaptureCheck(_)
                | Op::Break(_)
                | Op::Continue(_)
                | Op::For(_)
                | Op::Print(_)
                | Op::Flush
                | Op::Write { .. }
                | Op::Return(_)
                | Op::Halt => return Err("statement inside array assignment"),
                _ => (),
            }
        }
        if let Some(owners) = &mut state.strings {
            if constant(pc).is_some() {
                // Ownership sees one static value at the end of the checked copy.
                if owners.awaiting_write() || owners.pending().is_some() {
                    return Err("constant interrupts a pending transfer");
                }
            } else if let Op::Store(slot) = *op
                && copies.seeds.contains_key(&pc)
            {
                owners.copy_seed(slot)?;
            } else if let Op::CheckElement(slot) = *op
                && copies.row_writes.contains(&(pc + 2))
            {
                owners.read(slot)?;
            } else if copies.row_writes.contains(&pc) {
                owners.initialize(true)?;
            } else if !matches!(op, Op::Assign(_) if pc>0 && copies.writes.contains_key(&(pc-1))) {
                strings::step(
                    owners,
                    &state.checked,
                    pc,
                    b,
                    functions,
                    layouts,
                    procedure.and_then(|p| p.result),
                )?;
            }
        }
        match *op {
            Op::Construct {
                record,
                has_base,
                ref fields,
            } => {
                let def = records::get(&image.records, record)?;
                let mut managed_fields = 0;
                let mut inputs = Vec::new();
                // The last initializer is on top. Restore evaluation order before checking the tag.
                for slot in fields.iter().rev() {
                    let generated = matches!(slot, super::FieldSlot::Generated { .. });
                    if generated && image.vm_format_version < super::super::VM_VARIANTS {
                        return Err("generated field requires VM format 17");
                    }
                    let id = slot.id();
                    let ty = def.field(id)?;
                    managed_fields += usize::from(ty.managed(layouts));
                    inputs.push(Input {
                        id,
                        generated,
                        default: matches!(slot, super::FieldSlot::Default { .. }),
                        fact: state.take(ty)?,
                    });
                }
                inputs.reverse();
                if def.is_function_value()
                    && let Some((_, range)) = &steps[pc].origin
                {
                    // A named function supplies a literal tag and scalar
                    // padding, or one load per field after ownership lowering.
                    let tag_site = pc
                        .checked_sub(fields.len())
                        .and_then(|i| steps[i].origin.as_ref())
                        .map(|(_, s)| s);
                    helpers
                        .references
                        .check_tag(record, range, tag_site, &inputs)?;
                }
                if has_base {
                    state.pop(ValueType::Record { record })?;
                }
                if let Some(transfers) = copies.writes.get(&pc) {
                    if inputs.iter().any(|f| f.fact == Fact::Fill) {
                        return Err("invalid fill in VM enum copy");
                    }
                    state
                        .strings
                        .as_mut()
                        .ok_or("missing VM enum owner")?
                        .copy_fields(transfers)?;
                    state.push(ValueType::Record { record });
                } else {
                    state.push_fact(
                        ValueType::Record { record },
                        if constant(pc).is_some() {
                            Fact::Unknown
                        } else {
                            let capture = if captures.constructors.contains(&pc) {
                                let (_, range) = steps[pc]
                                    .origin
                                    .as_ref()
                                    .ok_or("missing VM capture origin")?;
                                Some((
                                    image.records.as_slice(),
                                    record,
                                    helpers.stop.ok_or("missing VM stop type")?,
                                    range,
                                ))
                            } else {
                                None
                            };
                            def.check_fields(
                                has_base,
                                &inputs,
                                layouts[record].contains_dynamic,
                                capture,
                            )?
                        },
                    );
                    if let Some(owners) = &mut state.strings
                        && constant(pc).is_none()
                        && !layouts[record].managed_fields.is_empty()
                    {
                        if helpers.stop == Some(record) && captures.constructors.contains(&pc) {
                            owners.literal_stop()?;
                        } else {
                            owners.record(has_base, managed_fields)?;
                        }
                    }
                }
            }
            Op::Field { record, field } => {
                state.pop(ValueType::Record { record })?;
                let ty = records::get(&image.records, record)?.field(field)?;
                let fact = helpers.stop.map_or(Fact::Unknown, |stop| {
                    Fact::projection(&image.records, record, field, stop)
                });
                state.push_fact(ty, fact);
                if let Some(owners) = &mut state.strings
                    && !layouts[record].managed_fields.is_empty()
                {
                    if captures.result_fields.contains(&pc) {
                        owners.take_result(ty.managed(layouts))?;
                    } else {
                        owners.project(ty.managed(layouts))?;
                    }
                }
            }
            Op::MonotonicNs => state.push(Scalar::Integer(crate::types::IntegerType::U64)),
            Op::ArgumentCount => state.push(Scalar::I64),
            Op::FileRead(kind) => {
                state.pop(Scalar::I64)?;
                state.pop(Scalar::String)?;
                state.push(kind.ty()?);
            }
            Op::FileWriteNew(kind) => {
                state.pop(Scalar::I64)?;
                state.pop(kind.ty()?)?;
                state.pop(Scalar::String)?;
            }
            Op::ProcessTask { operation, outcome } => {
                // input_helper checks argument order. The restored standard
                // sources identify the first argument and the result type.
                if matches!(operation, crate::ir::image::process::Task::SessionStart) {
                    let limit = Scalar::Integer(crate::types::IntegerType::U64);
                    state.pop(limit)?;
                    state.pop(limit)?;
                }
                let param = b.slots.first().ok_or("missing task parameter")?;
                records::get(&image.records, outcome)?;
                state.pop(param.ty)?;
                state.push(ValueType::Record { record: outcome });
            }
            Op::ProcessRun { request, outcome } => {
                records::get(&image.records, request)?;
                records::get(&image.records, outcome)?;
                state.pop(ValueType::Record { record: request })?;
                state.push(ValueType::Record { record: outcome });
            }
            Op::ArgumentGet | Op::ReadLine => {
                state.pop(Scalar::I64)?;
                state.push(Scalar::String);
            }
            Op::DecodeUtf8 => {
                state.pop(Scalar::I64)?;
                state.pop(Scalar::I64)?;
                state.pop(super::super::byte_array()?)?;
                state.push(Scalar::String);
            }
            Op::Concat => {
                state.pop(Scalar::String)?;
                state.pop(Scalar::String)?;
                state.push(Scalar::String);
            }
            Op::Release | Op::Retain => {
                if state.stack.len() != 1 {
                    return Err("expected one string to manage");
                }
                state.pop(Scalar::String)?;
            }
            Op::BorrowFixed { slot, array } => {
                if !state.initialized.contains(slot)
                    || b.slots.get(slot).map(|s| s.ty) != Some(ValueType::Array(array))
                {
                    return Err("expected an initialized fixed array slot");
                }
                state.push(ValueType::Dynamic {
                    dynamic: array.element,
                });
            }
            Op::BorrowFixedField {
                slot,
                ref name,
                array,
                ref path,
            } => {
                let owner = b
                    .slots
                    .get(slot)
                    .filter(|s| state.initialized.contains(slot) && s.name == *name)
                    .ok_or("invalid VM fixed array field owner")?;
                path.check(&image.records, owner.ty, array)?;
                state.push(ValueType::Dynamic {
                    dynamic: array.element,
                });
            }
            Op::IndexCheck | Op::RangeCheck => {
                let operands = if matches!(op, Op::IndexCheck) { 2 } else { 3 };
                for _ in 0..operands {
                    state.pop(Scalar::I64)?;
                }
            }
            Op::Allocate(dynamic) => {
                let count = state.take(Scalar::I64)?;
                state.push_fact(ValueType::Dynamic { dynamic }, Fact::allocation(count));
            }
            Op::Initialize => {
                let [(ValueType::Dynamic { dynamic }, _), (element, _)] = state.stack.as_slice()
                else {
                    return Err("expected array and element");
                };
                if *element != ValueType::from(*dynamic) {
                    return Err("invalid VM element type");
                }
                state.stack.clear();
            }
            Op::Reserve(width) => {
                state.pop(Scalar::I64)?;
                let [(ValueType::Dynamic { dynamic }, _)] = state.stack.as_slice() else {
                    return Err("expected a dynamic array to reserve");
                };
                if width != dynamic.width(layouts)? {
                    return Err("wrong VM reservation element width");
                }
            }
            Op::OpenSlot => {
                if !matches!(state.stack.as_slice(), [(ValueType::Dynamic { .. }, _)]) {
                    return Err("expected a dynamic array for push");
                }
                state.stack.clear();
            }
            Op::DynamicLength(dynamic) => {
                state.pop(ValueType::Dynamic { dynamic })?;
                state.push_fact(Scalar::I64, Fact::ArrayLength);
            }
            Op::Capacity(dynamic) => {
                state.pop(ValueType::Dynamic { dynamic })?;
                state.push(Scalar::I64);
            }
            Op::DynamicIndex(dynamic) => {
                state.pop(Scalar::I64)?;
                state.pop(ValueType::Dynamic { dynamic })?;
                state.push(dynamic);
            }
            Op::RetainArray | Op::LastOwner | Op::FreeArray => {
                if !matches!(state.stack.as_slice(), [(ValueType::Dynamic { .. }, _)]) {
                    return Err("expected a single dynamic array");
                }
                state.stack.clear();
                if matches!(op, Op::LastOwner) {
                    state.push(Scalar::Bool);
                }
            }
            Op::Array(a) => {
                let mut zero = true;
                for _ in 0..a.length {
                    let fact = state.take(a.element)?;
                    if fact == Fact::Fill {
                        let Some(Op::Store(s)) = b.instructions.get(pc + 1).map(|step| &step.op)
                        else {
                            return Err("missing record seed temporary");
                        };
                        if !records::permits_record_seed(a, &image.records)
                            || !b
                                .slots
                                .get(*s)
                                .is_some_and(|v| !v.mutable && records::temporary(&v.name))
                        {
                            return Err("invalid record array seed");
                        }
                    }
                    zero &= fact == Fact::Literal(0);
                }
                state.push_fact(ValueType::Array(a), Fact::zero(zero));
            }
            Op::Length(a) => {
                state.pop(ValueType::Array(a))?;
                state.push(Scalar::I64);
            }
            Op::Index(a) => {
                state.pop(Scalar::I64)?;
                state.pop(ValueType::Array(a))?;
                state.push(a.element);
            }
            Op::CheckElement(s)
            | Op::SetElement(s)
            | Op::CheckPath { slot: s, .. }
            | Op::SetPath { slot: s, .. } => {
                let slot = b.slots.get(s).ok_or("invalid VM array slot")?;
                let depth = match *op {
                    Op::CheckPath { depth, .. } | Op::SetPath { depth, .. } => {
                        if depth < 2 {
                            return Err("invalid VM array depth");
                        }
                        depth
                    }
                    _ => 1,
                };
                let element = slot.ty.at_depth(depth)?;
                if !slot.mutable || !state.initialized.contains(s) {
                    return Err("expected initialized mutable VM array");
                }
                let (id, range) = steps[pc]
                    .origin
                    .as_ref()
                    .ok_or("missing array assignment origin")?;
                let checking = matches!(op, Op::CheckElement(_) | Op::CheckPath { .. });
                for &at in &state.checked {
                    let check = &steps[at];
                    if !matches!(check.op, Op::CheckElement(t) | Op::CheckPath { slot: t, .. } if t == s)
                        || !check.origin.as_ref().is_some_and(|(source, span)| {
                            source == id
                                && if checking {
                                    span.precedes(range)
                                } else {
                                    range.contains(span)
                                }
                        })
                    {
                        return Err("array assignment without matching check");
                    }
                }
                if checking {
                    if depth != state.checked.len() + 1
                        || state.stack.len() != depth
                        || state.stack.last().map(|v| v.0) != Some(Scalar::I64.into())
                    {
                        return Err("expected one array index");
                    }
                    state.checked.push(pc);
                } else {
                    if state.checked.len() != depth || state.stack.len() != depth + 1 {
                        return Err("array assignment without matching check");
                    }
                    state.pop(element)?;
                    state.floor = 0;
                    state.checked.clear();
                    for _ in 0..depth {
                        state.pop(Scalar::I64)?;
                    }
                }
            }
            Op::String(ref s) => state.push_fact(Scalar::String, Fact::string(s)),
            Op::ByteLength => {
                state.pop(Scalar::String)?;
                state.push(Scalar::I64);
            }
            Op::ByteAt => {
                state.pop(Scalar::I64)?;
                state.pop(Scalar::String)?;
                state.push(Scalar::I64);
            }
            Op::ConvertNumeric { from, to, mode } => {
                super::super::numeric::checked(from, to, mode)?;
                state.pop(from)?;
                state.push(to);
            }
            Op::ConvertInteger { from, to } => {
                from.integer()?;
                to.integer()?;
                state.pop(from)?;
                state.push(to);
            }
            Op::StringIndex => {
                state.pop(Scalar::I64)?;
                state.push(Scalar::Integer(crate::types::IntegerType::U8));
            }
            Op::StringEqual | Op::StringNotEqual => {
                state.pop(Scalar::String)?;
                state.pop(Scalar::String)?;
                state.push(Scalar::Bool);
            }
            Op::I64(n) => state.push_fact(Scalar::I64, Fact::integer(n.into())),
            Op::Integer(n) => {
                state.push_fact(Scalar::Integer(n.checked_type()?), Fact::integer(n.value))
            }
            Op::F32Bits(bits) => {
                let n = f32::from_bits(bits);
                if constant(pc).is_none() && (!n.is_finite() || n.is_sign_negative()) {
                    return Err("invalid VM float literal");
                }
                state.push_fact(Scalar::F32, Fact::zero(bits == 0));
            }
            Op::Negate(t) => {
                if !t.can_negate() {
                    return Err("invalid VM negation type");
                }
                state.pop(t)?;
                state.push(t);
            }
            Op::Less(t) => {
                if !t.is_number() {
                    return Err("invalid VM comparison type");
                }
                state.pop(t)?;
                state.pop(t)?;
                state.push(Scalar::Bool);
            }
            Op::Bool(b) => state.push_fact(Scalar::Bool, Fact::zero(!b && !logical[pc].helper)),
            Op::F64Bits(bits) => {
                let n = f64::from_bits(bits);
                if constant(pc).is_none() && (!n.is_finite() || n.is_sign_negative()) {
                    return Err("invalid VM float literal");
                }
                state.push_fact(Scalar::F64, Fact::zero(bits == 0));
            }
            Op::Load(s) | Op::Borrow(s) | Op::Store(s) | Op::Assign(s) => {
                let slot = b.slots.get(s).ok_or("invalid VM slot")?;
                if !matches!(op, Op::Store(_) | Op::Borrow(_)) && !state.initialized.contains(s) {
                    return Err("uninitialized VM slot");
                }
                if matches!(op, Op::Load(_)) {
                    let fact = state
                        .temporary_values
                        .get(&s)
                        .copied()
                        .unwrap_or(Fact::Unknown);
                    state.push_fact(slot.ty, fact);
                } else if !slot.mutable
                    && matches!(op, Op::Store(_) | Op::Borrow(_))
                    && image.vm_format_version >= super::super::VM_VARIANTS
                    && records::temporary(&slot.name)
                {
                    let fact = state.take(slot.ty)?;
                    state.temporary_values.insert(s, fact);
                    state.initialized.insert(s);
                } else {
                    if matches!(op, Op::Assign(_)) && !slot.mutable {
                        return Err("immutable VM slot");
                    }
                    state.pop(slot.ty)?;
                    state.initialized.insert(s);
                }
            }
            Op::Binary {
                operator: crate::ir::BinaryOp::Subtract,
                ty: Scalar::I64,
            } => {
                let right = state.take(Scalar::I64)?;
                let left = state.take(Scalar::I64)?;
                state.push_fact(Scalar::I64, Fact::difference(left, right));
            }
            Op::Binary { operator, ty } => {
                let result = ty.binary_result(operator)?;
                state.pop(ty)?;
                state.pop(ty)?;
                state.push(result);
            }
            Op::Not => {
                state.pop(Scalar::Bool)?;
                state.push(Scalar::Bool);
            }
            Op::BitNot(ty) => {
                ty.integer()?;
                state.pop(ty)?;
                state.push(ty);
            }
            Op::Add(ty) => {
                if !ty.is_number() {
                    return Err("invalid VM addition type");
                }
                state.pop(ty)?;
                state.pop(ty)?;
                state.push(ty);
            }
            Op::LessI64 => {
                state.pop(Scalar::I64)?;
                state.pop(Scalar::I64)?;
                state.push(Scalar::Bool);
            }
            Op::Flush => {
                if !state.stack.is_empty() {
                    return Err("flush inside VM expression");
                }
            }
            Op::Print(ty) | Op::Write { ty, .. } => state.pop(ty)?,
            Op::Call {
                function,
                arguments,
            } => {
                let f = functions.get(function).ok_or("unknown VM function")?;
                if f.parameter_count != arguments {
                    return Err("VM argument count mismatch");
                }
                for p in f.body.slots[..arguments].iter().rev() {
                    state.pop(p.ty)?;
                }
                if let Some(ty) = f.result {
                    state.push(ty);
                } else if logical[pc].parent.is_some() {
                    return Err("void call inside short circuit");
                } else if !state.checked.is_empty() {
                    return Err("void call inside array assignment");
                } else if loops[pc].clause {
                    return Err("void call inside loop clause");
                }
            }
            Op::Return(has_value) => {
                let f = procedure.ok_or("VM return outside function")?;
                if has_value != f.result.is_some() {
                    return Err("VM return type mismatch");
                }
                if let Some(ty) = f.result {
                    state.pop(ty)?;
                }
                if !state.stack.is_empty() {
                    return Err("nonempty VM return stack");
                }
                continue;
            }
            Op::Halt => {
                if procedure.is_some() || !state.stack.is_empty() {
                    return Err("invalid VM halt");
                }
                continue;
            }
            Op::Jump(to) | Op::Break(to) | Op::Continue(to) => {
                if matches!(op, Op::Break(_) | Op::Continue(_)) && !state.stack.is_empty() {
                    return Err("nonempty stack at loop transfer");
                }
                state.finish_edge(to, &mut states, &mut queue)?;
                continue;
            }
            Op::JumpIfFalse(to)
            | Op::CaptureCheck(to)
            | Op::For(to)
            | Op::AndThen(to)
            | Op::OrElse(to) => {
                state.pop(Scalar::Bool)?;
                if let Some(update) = loops[pc].update {
                    // Validate the update in the header scope even when all paths
                    // break or return. This edge exists only in the verifier.
                    state.edge(update, &mut states, &mut queue)?;
                }
                state.edge(to, &mut states, &mut queue)?;
            }
        }
        if constant(pc).is_some_and(|p| p.reference.is_some())
            && let Some(owners) = &mut state.strings
            && state
                .stack
                .last()
                .is_some_and(|(ty, _)| ty.managed(layouts))
        {
            owners.literal();
        }
        state.finish_edge(pc + 1, &mut states, &mut queue)?;
    }
    if states.iter().any(Option::is_none) {
        return Err("unreachable VM instruction");
    }
    let file = procedure.map_or(image.source_id, |f| f.declaration.file_id());
    let checked_dispatch = function_id.is_some_and(|id| helpers.dispatch_origins.contains(&id));
    defaults::check(b, &image.records, &states, &logical, file, checked_dispatch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialized_slots_match_the_four_word_model_for_every_pair() {
        assert_eq!(MAX_SLOTS, 256, "keep ImageSlots.lean in sync");
        let empty = Initialized::default();
        let full = Initialized::from_slots(0..MAX_SLOTS);
        for i in 0..MAX_SLOTS {
            assert!(!empty.contains(i));
            assert!(full.contains(i));
            let one = Initialized::from_slots([i, i]);
            let mut expected = [0u64; 4];
            expected[i / 64] = 1 << (i % 64);
            assert_eq!(one.0, expected);
            for j in 0..MAX_SLOTS {
                assert_eq!(one.contains(j), i == j, "wrote {i}, read {j}");
                let other = Initialized::from_slots([j]);
                let both = Initialized::from_slots([i, j]);
                assert!(both.contains(i) && both.contains(j));
                assert_eq!(one.intersection(other), if i == j { one } else { empty });
                assert_eq!(both.intersection(other), other);
            }
        }
    }

    #[test]
    fn final_edge_preserves_the_stack_and_checks_the_destination() {
        let mut states = vec![None; 2];
        let mut queue = VecDeque::new();
        let mut state = State {
            stack: Vec::with_capacity(64),
            checked: vec![7],
            strings: Some(Owners::default()),
            ..State::default()
        };
        state.push(Scalar::String);
        state.strings.as_mut().unwrap().literal();
        state.edge(0, &mut states, &mut queue).unwrap();
        state.push(Scalar::Bool);
        state.finish_edge(1, &mut states, &mut queue).unwrap();
        assert_eq!(queue.drain(..).collect::<Vec<_>>(), [0, 1]);

        let mut next = states[1].clone().unwrap();
        assert_eq!(next.checked, [7]);
        next.pop(Scalar::Bool).unwrap();
        next.clone()
            .finish_edge(0, &mut states, &mut queue)
            .unwrap();
        next.checked[0] = 8;
        assert_eq!(
            next.clone().finish_edge(0, &mut states, &mut queue),
            Err("inconsistent stack at VM join")
        );
        next.pop(Scalar::String).unwrap();
        next.strings.as_mut().unwrap().inspect().unwrap();
        assert_eq!(
            next.finish_edge(2, &mut states, &mut queue),
            Err("invalid VM successor")
        );
        assert!(queue.is_empty());
    }

    #[test]
    fn only_agreeing_immutable_values_survive_a_join() {
        let mut queue = VecDeque::new();
        let mut states = vec![None];
        let mut incoming = State {
            initialized: Initialized::from_slots([0, 1]),
            ..State::default()
        };
        incoming.temporary_values.insert(0, Fact::Literal(3));
        incoming.temporary_values.insert(1, Fact::Literal(5));
        incoming.edge(0, &mut states, &mut queue).unwrap();
        incoming.temporary_values.insert(0, Fact::Literal(4));
        incoming.edge(0, &mut states, &mut queue).unwrap();
        let values = &states[0].as_ref().unwrap().temporary_values;
        assert!(!values.contains_key(&0));
        assert!(values.get(&1) == Some(&Fact::Literal(5)));
        incoming.temporary_values.insert(0, Fact::Fill);
        assert!(incoming.edge(0, &mut states, &mut queue).is_err());
    }

    #[test]
    fn joining_paths_requires_the_same_operand_types_and_definite_initialization() {
        let mut queue = VecDeque::new();
        let mut states = vec![None];
        let mut incoming = State {
            strings: None,
            stack: vec![(Scalar::I64.into(), Fact::Unknown)],
            temporary_values: HashMap::new(),
            checked: Vec::new(),
            floor: 0,
            initialized: Initialized::from_slots([0, 1, 63, 64, 127, 128, 192, 255]),
        };
        incoming.edge(0, &mut states, &mut queue).unwrap();
        assert_eq!(queue.pop_front(), Some(0));
        incoming.initialized = Initialized::from_slots([1, 2, 64, 128, 191, 255]);
        incoming
            .clone()
            .finish_edge(0, &mut states, &mut queue)
            .unwrap();
        assert_eq!(
            states[0].as_ref().unwrap().initialized,
            Initialized::from_slots([1, 64, 128, 255])
        );
        assert_eq!(queue.pop_front(), Some(0));
        incoming.edge(0, &mut states, &mut queue).unwrap();
        assert!(queue.is_empty());
        incoming.stack[0].0 = Scalar::Bool.into();
        assert_eq!(
            incoming.edge(0, &mut states, &mut queue).unwrap_err(),
            "inconsistent stack at VM join"
        );
        incoming.stack.clear();
        assert!(incoming.edge(0, &mut states, &mut queue).is_err());
    }
}
