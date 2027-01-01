//! Check the lifetime of strings and arrays independently of their current
//! reference count. One owner is responsible for one release or transfer.
//! IR uses binding IDs here and bytecode uses local slot numbers.
use super::*;
use crate::ir::LoweringKind;
mod program;
pub(super) use program::verify;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Helper {
    Expression,
    Dispatch,
    StopCapture,
    MatchBinding,
    MatchSelect,
    IfValue,
    SliceView,
    Display,
    Equality,
    Replace,
    Retain,
    Release,
}

impl Helper {
    pub fn borrows(self) -> bool {
        matches!(
            self,
            Self::Equality
                | Self::StopCapture
                | Self::Display
                | Self::Expression
                | Self::MatchBinding
                | Self::MatchSelect
                | Self::IfValue
                | Self::SliceView
        )
    }

    pub fn manager(self) -> bool {
        matches!(self, Self::Retain | Self::Release)
    }

    pub fn encode(kind: Option<LoweringKind>) -> Result<Option<Self>, &'static str> {
        Ok(match kind {
            None => None,
            Some(LoweringKind::AggregateDisplay) => Some(Self::Display),
            Some(LoweringKind::MatchBinding) => Some(Self::MatchBinding),
            Some(LoweringKind::MatchSelect) => Some(Self::MatchSelect),
            Some(LoweringKind::IfValue) => Some(Self::IfValue),
            Some(LoweringKind::OwnershipExpression) => Some(Self::Expression),
            Some(LoweringKind::OwnershipReplace) => Some(Self::Replace),
            Some(LoweringKind::OwnershipRetain) => Some(Self::Retain),
            Some(LoweringKind::OwnershipRelease) => Some(Self::Release),
            Some(LoweringKind::SliceView) => Some(Self::SliceView),
            Some(LoweringKind::FunctionDispatch) => Some(Self::Dispatch),
            Some(LoweringKind::StopCapture) => Some(Self::StopCapture),
            Some(LoweringKind::AggregateEquality) => Some(Self::Equality),
        })
    }

    pub fn kind(self) -> LoweringKind {
        match self {
            Self::Dispatch => LoweringKind::FunctionDispatch,
            Self::StopCapture => LoweringKind::StopCapture,
            Self::SliceView => LoweringKind::SliceView,
            Self::Equality => LoweringKind::AggregateEquality,
            Self::Display => LoweringKind::AggregateDisplay,
            Self::MatchBinding => LoweringKind::MatchBinding,
            Self::MatchSelect => LoweringKind::MatchSelect,
            Self::IfValue => LoweringKind::IfValue,
            Self::Expression => LoweringKind::OwnershipExpression,
            Self::Replace => LoweringKind::OwnershipReplace,
            Self::Retain => LoweringKind::OwnershipRetain,
            Self::Release => LoweringKind::OwnershipRelease,
        }
    }

    pub fn check(
        id: usize,
        name: &str,
        helper: Option<Self>,
        result: Option<ValueType>,
        params: &[ValueType],
        layouts: &[records::Layout],
    ) -> Result<(), &'static str> {
        let Some(kind) = helper else {
            // Concrete source functions still count towards the call limit.
            // Both readers require a matching declaration in generic_origins.
            return if name.starts_with('$')
                && !name.starts_with(generics::FUNCTION_PREFIX)
                && !records::closure_name(name)
            {
                Err("unmarked helper")
            } else {
                Ok(())
            };
        };
        if kind == Self::StopCapture {
            if !matches!(result, Some(ValueType::Record { .. })) || name != format!("$attempt{id}")
            {
                return Err("invalid attempt signature");
            }
            return Ok(());
        }
        if kind == Self::Dispatch {
            return dispatch_record(params).map(|_| ());
        }
        let branch = match kind {
            Self::MatchBinding => Some("$match_bind"),
            Self::MatchSelect => Some("$match_select"),
            Self::IfValue => Some("$if_value"),
            _ => None,
        };
        if let Some(prefix) = branch {
            if result.is_none() || name != format!("{prefix}{id}") {
                return Err("invalid match signature");
            }
            return Ok(());
        }
        if kind == Self::SliceView {
            let int = ValueType::Scalar(Scalar::I64);
            let operation = match (params, result) {
                ([w, i], Some(r)) if w.is_window() && *i == int && r == int => "index",
                ([w, a, b], Some(r)) if w.is_window() && *a == int && *b == int && r == *w => {
                    "range"
                }
                ([w, i, ValueType::Scalar(Scalar::Bool)], Some(ValueType::Record { .. }))
                    if w.is_window() && *i == int =>
                {
                    "index"
                }
                ([w, a, b, ValueType::Scalar(Scalar::Bool)], Some(ValueType::Record { .. }))
                    if w.is_window() && *a == int && *b == int =>
                {
                    "range"
                }
                ([a @ ValueType::Dynamic { .. }, w], Some(r)) if w.is_window() && r == *a => "copy",
                _ => return Err("invalid slice signature"),
            };
            return if name == format!("$slice_{operation}_{id}") {
                Ok(())
            } else {
                Err("invalid slice helper name")
            };
        }
        if kind == Self::Equality {
            if name != format!("$equal{id}")
                || result != Some(Scalar::Bool.into())
                || !matches!(params, [left, right] if left == right && !matches!(left, ValueType::Scalar(_)))
            {
                return Err("invalid aggregate equality signature");
            }
            return Ok(());
        }
        if kind == Self::Display {
            if name != format!("$display{id}")
                || result.is_some()
                || !matches!(params, [ty] if ty.element().is_ok() || matches!(ty,ValueType::Record{..}))
            {
                return Err("invalid aggregate display signature");
            }
            return Ok(());
        }
        if name != format!("$ownership{id}") {
            return Err("invalid ownership name");
        }
        match (kind, params, result) {
            (Self::Expression, _, Some(_)) => Ok(()),
            (Self::Replace, [old, new], Some(result))
                if old == new && *new == result && result.managed(layouts) =>
            {
                Ok(())
            }
            (Self::Retain | Self::Release, [ty], None)
                if ty.managed(layouts) && *ty != Scalar::String.into() =>
            {
                Ok(())
            }
            _ => Err("invalid ownership signature"),
        }
    }
}

fn dispatch_record(params: &[ValueType]) -> Result<usize, &'static str> {
    let [ValueType::Record { record }, ..] = params else {
        return Err("expected a function value as the first dispatch parameter");
    };
    Ok(*record)
}

pub(super) struct Candidate<'a> {
    pub(super) name: &'a str,
    pub(super) first_field: usize,
    pub(super) types: Vec<ValueType>,
}

// A source slice has one element type. Its second parameter carries the
// bounds at run time and contributes no extra input to the function type.
pub(super) fn check_signature(
    id: usize,
    mut params: impl Iterator<Item = (ValueType, bool)>,
    result: Option<ValueType>,
    records: &[records::Record],
) -> Result<&records::Record, &'static str> {
    use crate::generics::CallableMode;

    let named = |i: usize| records.get(i).ok_or("missing dispatch type");
    let tag = named(id)?;
    if !tag.is_function_value() {
        return Err("missing function value candidates");
    }

    // Repeated type IDs can refer to a long record name. Bound the expanded
    // signature by the saved name before building it.
    let mut remaining = tag.name().len();
    let mut type_name = |ty: ValueType| {
        let part: &str = match ty {
            ValueType::Scalar(s) => s.into(),
            ValueType::Record { record } => named(record)?.name(),
            _ => return Err("unsupported type in function value"),
        };
        if part.starts_with("$fn_") {
            return Err("unexpected nested function value");
        }
        remaining = remaining
            .checked_sub(part.len())
            .ok_or("invalid function value signature")?;
        Ok(part)
    };
    let output = result.map(&mut type_name).transpose()?;
    let mut inputs = Vec::new();
    while let Some((ty, borrowed)) = params.next() {
        let (item, mode, dimensions) = match (ty, borrowed) {
            (ValueType::Dynamic { dynamic }, true) => {
                if !matches!(params.next(), Some((window, false)) if window.is_window()) {
                    return Err("missing function value slice bounds");
                }
                (
                    dynamic.item(),
                    CallableMode::BorrowSlice,
                    dynamic.dimensions(),
                )
            }
            (ValueType::Record { .. }, true) => (ty, CallableMode::BorrowRecord, Vec::new()),
            (_, true) => return Err("invalid borrowed function value input"),
            (_, false) => (ty, CallableMode::Value, Vec::new()),
        };
        inputs.push(crate::generics::CallableInput {
            name: type_name(item)?.to_owned(),
            mode,
            dimensions,
        });
    }
    if tag.name() != crate::generics::signature_name(&inputs, output) {
        return Err("invalid function value signature");
    }
    Ok(tag)
}

// The target receives the captured fields first, then the invoke arguments.
pub(super) fn check_dispatch(
    id: usize,
    inputs: impl Iterator<Item = (ValueType, bool)>,
    result: Option<ValueType>,
    records: &[records::Record],
    direct: bool,
) -> Result<Vec<Candidate<'_>>, &'static str> {
    let tag = check_signature(id, inputs, result, records)?;
    let candidates = tag
        .candidate_fields()
        .map(|(name, fields)| {
            let first_field = fields.start;
            let types = fields.map(|id| tag.field(id)).collect::<Result<_, _>>()?;
            Ok(Candidate {
                name,
                first_field,
                types,
            })
        })
        .collect::<Result<Vec<_>, &'static str>>()?;
    if direct && !matches!(candidates.as_slice(), [only] if only.types.is_empty()) {
        return Err("direct dispatch requires one target without captures");
    }
    Ok(candidates)
}

// Only a borrowed slice travels with a half-open window. A borrowed record
// occupies one parameter. Both readers also check its source declaration.
pub(super) fn check_windows<'a>(
    helper: Option<Helper>,
    parameters: impl IntoIterator<Item = (&'a str, ValueType, bool)>,
) -> Result<(), &'static str> {
    let mut need_window = false;
    let mut argument = 0;
    for (name, ty, borrowed) in parameters {
        let slice = matches!(ty, ValueType::Dynamic { .. });
        if name.starts_with("$window_") != need_window
            || (need_window && !ty.is_window())
            || (borrowed
                && (!matches!(helper, None | Some(Helper::Dispatch))
                    || !(slice || matches!(ty, ValueType::Record { .. }))))
        {
            return Err("invalid borrowed slice parameter");
        }
        if helper == Some(Helper::Dispatch) {
            if need_window {
                if !name
                    .strip_prefix("$window_")
                    .is_some_and(|n| n.parse::<usize>().is_ok_and(|id| id.to_string() == n))
                {
                    return Err("invalid dispatch slice window");
                }
            } else {
                if name != format!("$arg_{argument}") || (argument == 0 && borrowed) {
                    return Err("invalid dispatch parameter");
                }
                argument += 1;
            }
        }
        need_window = borrowed && slice;
    }
    if need_window {
        return Err("missing slice window");
    }
    Ok(())
}

impl ValueType {
    pub(super) fn is_window(self) -> bool {
        matches!(self, Self::Array(a) if a.length == 2 && Self::from(a.element) == Self::Scalar(Scalar::I64))
    }

    pub(super) fn managed(self, layouts: &[records::Layout]) -> bool {
        match self {
            Self::Dynamic { .. } => true,
            Self::Scalar(t) => t == Scalar::String,
            Self::Record { record } => layouts
                .get(record)
                .is_some_and(|l| !l.managed_fields.is_empty()),
            Self::Array(a) => a.element.managed(layouts),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operand {
    Literal,
    Local(usize),
    // Field access and indexing borrow from the same root.
    Element(usize),
    // A base copy may borrow from several owners until its immediate retain.
    Copy,
    Opening(usize),
    Replacing(usize),
    Replaced(usize),
    // A concatenation, allocation or call can produce one owned result.
    Fresh,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Owners {
    owned: HashSet<usize>,
    // A loan points directly at its owner. None denotes a literal or a
    // parameter whose caller keeps the storage alive for this entire call.
    loans: HashMap<usize, Option<usize>>,
    stack: Vec<Operand>,
    pending: Option<usize>,
}

impl Owners {
    pub(super) fn trim_stack(&mut self) {
        self.stack.shrink_to_fit();
    }

    pub fn parameter(&mut self, slot: usize, borrowed: bool) {
        if borrowed {
            self.loans.insert(slot, None);
        } else {
            self.owned.insert(slot);
        }
    }

    pub fn literal(&mut self) {
        self.stack.push(Operand::Literal);
    }

    pub fn borrow_fixed(&mut self, slot: usize, managed: bool) -> Result<(), &'static str> {
        if managed {
            self.read(slot)?;
            self.project(true)
        } else {
            // The fixed local lives in the caller, without a heap owner.
            self.literal();
            Ok(())
        }
    }

    pub fn read(&mut self, slot: usize) -> Result<(), &'static str> {
        if !self.owned.contains(&slot) && !self.loans.contains_key(&slot) {
            return Err("read of expired string or array");
        }
        self.stack.push(Operand::Local(slot));
        Ok(())
    }

    fn pop(&mut self) -> Result<Operand, &'static str> {
        self.stack.pop().ok_or("missing string or array operand")
    }

    pub fn inspect(&mut self) -> Result<(), &'static str> {
        match self.pop()? {
            Operand::Literal | Operand::Local(_) | Operand::Element(_) => Ok(()),
            _ => Err("discarded owned value"),
        }
    }

    // Only the byte array is managed. Decode borrows it and returns a new string.
    pub fn decode_utf8(&mut self) -> Result<(), &'static str> {
        self.inspect()?;
        self.stack.push(Operand::Fresh);
        Ok(())
    }

    // A verified Stop constructor consumes one static string literal. Its
    // four location fields are integers. The resulting record transfers as
    // a single value, exactly as one built from a retained string would.
    pub fn literal_stop(&mut self) -> Result<(), &'static str> {
        if self.stack.as_slice() != [Operand::Literal] {
            return Err("expected a single literal Stop code");
        }
        self.stack.clear();
        self.construct(0)
    }

    pub fn record(&mut self, base: bool, fields: usize) -> Result<(), &'static str> {
        if !base {
            return self.construct(fields);
        }
        // A base copy leaves both the original and the overrides live.
        for _ in 0..=fields {
            self.inspect()?;
        }
        if !self.stack.is_empty() {
            return Err("expected a standalone record copy");
        }
        self.stack.push(Operand::Copy);
        Ok(())
    }

    // The verified tag arms or counted row loop replace each borrowed
    // placeholder exactly once before the new owner is used.
    pub fn copy_seed(&mut self, slot: usize) -> Result<(), &'static str> {
        self.inspect()?;
        self.construct(0)?;
        self.bind(slot, false, true)
    }

    pub fn copy_fields(&mut self, transfers: &[bool]) -> Result<(), &'static str> {
        for &active in transfers.iter().rev() {
            if active {
                self.transfer()?;
            } else if !matches!(self.pop()?, Operand::Element(_)) {
                return Err("expected inactive field from enum copy source");
            }
        }
        if !self.stack.is_empty() {
            return Err("unexpected operand during enum copy");
        }
        Ok(())
    }

    pub fn construct(&mut self, count: usize) -> Result<(), &'static str> {
        for _ in 0..count {
            self.transfer()?;
        }
        self.stack.push(Operand::Fresh);
        Ok(())
    }

    // Reallocation consumes the old storage. The result must go straight
    // back into the same mutable binding and old loans expire here.
    pub fn reserve(&mut self, dst: usize) -> Result<(), &'static str> {
        if self.pop()? != Operand::Local(dst) {
            return Err("reservation must replace its source");
        }
        self.writable(dst)?;
        self.consume(dst)?;
        self.stack.push(Operand::Fresh);
        Ok(())
    }

    pub fn open_slot(&mut self) -> Result<(), &'static str> {
        let Operand::Local(slot) = self.pop()? else {
            return Err("missing array for push");
        };
        if !self.stack.is_empty() || !self.loans.contains_key(&slot) {
            return Err("push needs a live array borrow");
        }
        self.stack.push(Operand::Opening(slot));
        Ok(())
    }

    pub fn initialize(&mut self, managed: bool) -> Result<(), &'static str> {
        if managed {
            self.transfer()?;
        }
        let Operand::Local(array) = self.pop()? else {
            return Err("missing array under construction");
        };
        if self.stack == [Operand::Opening(array)] {
            self.stack.clear();
            return Ok(());
        }
        self.writable(array)
    }

    pub fn writable(&self, slot: usize) -> Result<(), &'static str> {
        if self.owned.contains(&slot) && self.stack.is_empty() {
            Ok(())
        } else {
            Err("missing owner for array update")
        }
    }

    // Checked attempts own only the Stop. A successful read consumes
    // the static empty code. Forwarding Err transfers the entire Stop.
    pub fn take_result(&mut self, error: bool) -> Result<(), &'static str> {
        self.transfer()?;
        if error {
            self.stack.push(Operand::Fresh);
        }
        Ok(())
    }

    pub fn project(&mut self, managed: bool) -> Result<(), &'static str> {
        if !managed {
            return self.inspect();
        }
        let (Operand::Local(base) | Operand::Element(base)) = self.pop()? else {
            return Err("missing parent binding");
        };
        self.stack.push(Operand::Element(base));
        Ok(())
    }

    pub fn begin_update(&mut self, base: usize) -> Result<(), &'static str> {
        self.writable(base)?;
        self.stack.push(Operand::Replacing(base));
        Ok(())
    }

    pub fn awaiting_write(&self) -> bool {
        matches!(self.stack.last(), Some(Operand::Replaced(_)))
    }

    pub fn end_update(&mut self, base: usize) -> Result<(), &'static str> {
        if self.pop()? != Operand::Replaced(base) || !self.stack.is_empty() {
            return Err("array update needs replacement of the checked element");
        }
        // A previously borrowed element may have been the one released.
        self.loans.retain(|_, root| *root != Some(base));
        Ok(())
    }

    pub fn concat(&mut self) -> Result<(), &'static str> {
        self.inspect()?;
        self.inspect()?;
        self.stack.push(Operand::Fresh);
        Ok(())
    }

    // A temporary such as make_plan().cases can transfer its field if
    // the next two operations retain that field and release its parent.
    // A borrowed parameter cannot give up its caller's ownership.
    pub fn projected_owner(&self) -> Option<usize> {
        match self.stack.as_slice() {
            [Operand::Element(parent)] if self.owned.contains(parent) => Some(*parent),
            _ => None,
        }
    }

    pub fn bind(
        &mut self,
        slot: usize,
        borrowed: bool,
        contains_dynamic: bool,
    ) -> Result<(), &'static str> {
        let operand = self.pop()?;
        if !self.stack.is_empty() || self.owned.contains(&slot) || self.pending.is_some() {
            return Err("overwrite of live string or array");
        }
        self.loans.remove(&slot);
        let owner = match operand {
            Operand::Fresh if borrowed => return Err("borrow of unbound allocation"),
            Operand::Fresh => {
                self.owned.insert(slot);
                return Ok(());
            }
            Operand::Copy if borrowed => return Err("record copy needs a retain"),
            Operand::Copy => None,
            // A base update retains its rebuilt record. Reading an existing
            // array or field needs a borrow or a fresh deep copy.
            Operand::Local(_) | Operand::Element(_) | Operand::Literal
                if !borrowed && contains_dynamic =>
            {
                return Err("shallow copy of dynamic storage");
            }
            Operand::Literal => None,
            Operand::Local(s) | Operand::Element(s) if self.owned.contains(&s) => Some(s),
            Operand::Local(s) | Operand::Element(s) => *self.loans.get(&s).ok_or("invalid loan")?,
            _ => return Err("unfinished array replacement"),
        };
        self.loans.insert(slot, owner);
        if !borrowed {
            self.pending = Some(slot);
        }
        Ok(())
    }

    pub fn pending(&self) -> Option<usize> {
        self.pending
    }

    pub fn manage(&mut self, retain: bool) -> Result<(), &'static str> {
        let Operand::Local(slot) = self.pop()? else {
            return Err("expected a local string or array");
        };
        if !self.stack.is_empty() {
            return Err("unfinished string or array expression");
        }
        if retain {
            if self.pending.take() != Some(slot) || self.loans.remove(&slot).is_none() {
                return Err("unexpected retain");
            }
            self.owned.insert(slot);
            Ok(())
        } else {
            self.consume(slot)
        }
    }

    fn has_expired_operand(&self) -> bool {
        self.stack.iter().any(|arg| match arg {
            Operand::Opening(s) | Operand::Local(s) | Operand::Element(s) => {
                !self.owned.contains(s) && !self.loans.contains_key(s)
            }
            Operand::Replacing(s) | Operand::Replaced(s) => !self.owned.contains(s),
            Operand::Copy => true, // No input may expire before the copy is bound.
            Operand::Literal | Operand::Fresh => false,
        })
    }

    fn consume(&mut self, slot: usize) -> Result<(), &'static str> {
        if !self.owned.remove(&slot) {
            return Err("transfer or release without ownership");
        }
        self.loans.retain(|_, root| *root != Some(slot));
        // Earlier arguments can still be waiting for the enclosing call.
        if self.has_expired_operand() {
            return Err("argument expired during evaluation");
        }
        Ok(())
    }

    fn transfer(&mut self) -> Result<(), &'static str> {
        match self.pop()? {
            Operand::Local(slot) => self.consume(slot),
            Operand::Fresh => Ok(()),
            _ => Err("unretained value transfer"),
        }
    }

    pub fn call(
        &mut self,
        helper: Option<Helper>,
        borrowed_args: impl DoubleEndedIterator<Item = bool>,
        result: bool,
    ) -> Result<(), &'static str> {
        // The two manager bodies are verified separately and cannot recurse.
        if let Some(h) = helper
            && h.manager()
        {
            return self.manage(h == Helper::Retain);
        }
        if helper == Some(Helper::Replace)
            && self.stack.len() == 2
            && let Operand::Replacing(slot) = self.stack[0]
        {
            self.transfer()?;
            self.stack[0] = Operand::Replaced(slot);
            return Ok(());
        }
        // A later argument can borrow an earlier one. Keep those loans live
        // until we have checked every transfer, even after popping them.
        let mut loans = Vec::new();
        for borrowed in borrowed_args.rev() {
            if borrowed || helper.is_some_and(Helper::borrows) {
                if borrowed && let Some(Operand::Local(s) | Operand::Element(s)) = self.stack.last()
                {
                    loans.push(*s);
                }
                self.inspect()?;
            } else {
                self.transfer()?;
            }
        }
        if loans
            .iter()
            .any(|s| !self.owned.contains(s) && !self.loans.contains_key(s))
        {
            return Err("argument expired during transfer");
        }
        if result {
            self.stack.push(Operand::Fresh);
        }
        Ok(())
    }

    pub fn finish(&mut self, returns_managed: bool) -> Result<(), &'static str> {
        if returns_managed {
            self.transfer()?;
        }
        if !self.owned.is_empty() || !self.stack.is_empty() || self.pending.is_some() {
            return Err("unreleased string or array at exit");
        }
        Ok(())
    }

    // Every incoming path owes exactly the same releases. Keep a loan only
    // if every path still points to the same owner.
    pub fn merge(&mut self, other: &Self) -> Result<bool, &'static str> {
        if self.owned != other.owned || self.stack != other.stack || self.pending != other.pending {
            return Err("inconsistent ownership at join");
        }
        let before = self.loans.len();
        self.loans
            .retain(|slot, root| other.loans.get(slot) == Some(root));
        if self.has_expired_operand() {
            return Err("expired string or array at join");
        }
        Ok(before != self.loans.len())
    }
}
