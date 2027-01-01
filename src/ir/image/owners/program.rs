//! Walk typed IR directly. The executor never needs bytecode to load an image.
use super::*;
use crate::source::ConversionSyntax;
mod copies;
mod dynamic;
mod manager;
use crate::ir::{
    AssignmentProjection, ExprKind as E, FunctionDefinition, ReturnType, StatementKind as S,
};

type Check<T = ()> = Result<T, &'static str>;

pub(in crate::ir::image) fn verify(
    program: &Program,
    static_iteration: bool,
    layouts: &[records::Layout],
    records: &[records::Record],
    sources: Option<&SourceMap>,
    pending: HashSet<NodeId>,
    captures: &attempt::Checked,
) -> Check {
    let functions = &program.function_definitions;
    let mut reads = HashMap::new();
    let mut push = false;
    let mut index_checks = 0;
    crate::ir::visit_program(
        program,
        &mut |expr| {
            if let Some(id) = variable(expr) {
                *reads.entry(id).or_insert(0usize) += 1;
            }
        },
        &mut |s| match s.kind {
            S::ArrayOpenSlot { .. } => push = true,
            S::ArrayIndexCheck { .. } if !captures.index_checks.contains(&s.id) => {
                index_checks += 1
            }
            _ => (),
        },
    );
    let copies = copies::Copies::inspect(program, records, layouts, pending)?;
    let frame = Frame {
        static_iteration,
        captures,
        copies: &copies,
        function: None,
        sources,
        reads: &reads,
        functions,
        layouts,
    };
    for f in functions {
        let frame = Frame {
            function: Some(f),
            ..frame
        };
        let helper = Helper::encode(f.lowering)?;
        let types = f
            .parameters
            .iter()
            .map(|p| ValueType::from_ir(&p.ty))
            .collect::<Check<Vec<_>>>()?;
        let result = match &f.return_type {
            ReturnType::Void => None,
            ReturnType::Value(ty) => Some(ValueType::from_ir(ty)?),
        };
        Helper::check(f.id.0, &f.name, helper, result, &types, layouts)?;
        check_windows(
            helper,
            f.parameters
                .iter()
                .zip(types)
                .map(|(p, ty)| (p.name.as_str(), ty, p.borrow.is_some())),
        )?;
        if helper == Some(Helper::SliceView)
            && f.parameters
                .last()
                .is_none_or(|p| p.name != "$capture_failures")
        {
            check_slice(f, functions)?;
            if matches!(f.body[0].kind, S::ArrayIndexCheck { .. }) {
                index_checks -= 1;
            }
        }
        if let Some(kind) = helper
            && kind.manager()
        {
            manager::check(f, kind == Helper::Retain, functions, layouts, records)?;
            continue;
        }
        dynamic::check(&f.body, functions, &copies)?;
        if helper == Some(Helper::Replace) {
            let [release, ret] = f.body.as_slice() else {
                return Err("invalid replacement body");
            };
            let old = Some(f.parameters[0].id.0);
            let drops_old = match &release.kind {
                S::StringManage {
                    retain: false,
                    value,
                } => variable(value) == old,
                S::Call {
                    function_id,
                    arguments,
                    ..
                } => {
                    functions[function_id.0].lowering == Some(LoweringKind::OwnershipRelease)
                        && matches!(arguments.as_slice(), [value] if variable(value) == old)
                }
                _ => false,
            };
            if !drops_old
                || !matches!(&ret.kind, S::Return { value: Some(value) } if variable(value) == Some(f.parameters[1].id.0))
            {
                return Err("invalid replacement operands");
            }
        }
        let mut state = Owners::default();
        for p in &f.parameters {
            if frame.managed(&p.ty) {
                state.parameter(
                    p.id.0,
                    p.borrow.is_some() || helper.is_some_and(Helper::borrows),
                );
            }
        }
        if frame.block(&mut state, &f.body, None)? {
            state.finish(false)?;
        }
    }
    let mut state = Owners::default();
    if index_checks != 0 {
        return Err("slice index check outside its helper");
    }
    dynamic::check(&program.statements, functions, &copies)?;
    frame.block(&mut state, &program.statements, None)?;
    state.finish(false)?;
    if push {
        dynamic::check_captures(program)?;
    }
    Ok(())
}

// Only the checked helper can turn a relative index or range into absolute
// positions. The copy helper receives an already selected window.
fn check_slice(f: &FunctionDefinition, functions: &[FunctionDefinition]) -> Check {
    let params = &f.parameters;
    let window = params[0].id.0; // Helper::check validated the signature.
    let endpoint = |e: &Expr, n| {
        matches!(&e.kind, E::Index {base,index}
        if variable(base)==Some(window) && matches!(index.kind,E::Integer(i) if i==n))
    };
    let length = |e: &Expr| {
        matches!(&e.kind, E::Binary {op: BinaryOp::Subtract, left, right}
        if endpoint(left,1) && endpoint(right,0))
    };
    let body = match (&f.return_type, f.body.split_first()) {
        (ReturnType::Value(Type::DynamicArray { .. }), _) => &f.body[..],
        (ReturnType::Value(Type::Array { .. }), Some((s, tail)))
            if matches!(&s.kind, S::ArrayRangeCheck { length: len, start, end }
                if length(len) && variable(start)==Some(params[1].id.0) && variable(end)==Some(params[2].id.0)) =>
        {
            tail
        }
        (ReturnType::Value(Type::Integer(_)), Some((s, tail)))
            if matches!(&s.kind, S::ArrayIndexCheck {length: len,index}
                if length(len) && variable(index)==Some(params[1].id.0)) =>
        {
            tail
        }
        _ => return Err("invalid slice check"),
    };
    let [binding, ret] = body else {
        return Err("invalid slice body");
    };
    if let S::Binding {
        id,
        value,
        mutable: false,
        borrowed: false,
        ..
    } = &binding.kind
        && let E::Call {
            function_id,
            arguments,
            ..
        } = &value.kind
        && functions[function_id.0].lowering == Some(LoweringKind::OwnershipExpression)
        && arguments
            .iter()
            .map(variable)
            .eq(params.iter().map(|p| Some(p.id.0)))
        && matches!(&ret.kind, S::Return {value:Some(result)} if variable(result)==Some(id.0))
    {
        return Ok(());
    }
    Err("invalid slice arguments or return")
}

fn variable(e: &Expr) -> Option<usize> {
    match e.kind {
        E::Variable { id, .. } => Some(id.0),
        _ => None,
    }
}

fn arithmetic(e: &Expr, op: BinaryOp, slot: BindingId, n: i128) -> bool {
    matches!(&e.kind, E::Binary { op: actual, left, right }
        if *actual == op && variable(left) == Some(slot.0) && right.kind == E::Integer(n))
}

fn cursor_step(s: &Statement, cursor: BindingId, op: BinaryOp) -> bool {
    matches!(&s.kind,S::Assignment{target,value}
        if target.id==cursor && target.projections.is_empty() && arithmetic(value,op,cursor,1))
}

// std:env wraps the single owned string in Argument::Value. The index and
// the generated variant tag are both i64, so a type check cannot detect a swap.
fn argument_helper(f: &FunctionDefinition, index: &Expr, result: BindingId) -> bool {
    let ([param], [tag, read, _, wrap, ret]) = (f.parameters.as_slice(), f.body.as_slice()) else {
        return false;
    };
    let S::Binding {
        id: tag_id,
        mutable: false,
        value: tag_value,
        ..
    } = &tag.kind
    else {
        return false;
    };
    let S::Binding {
        id: wrapped,
        mutable: false,
        borrowed: false,
        value,
        ..
    } = &wrap.kind
    else {
        return false;
    };
    let E::Construct {
        base: None, fields, ..
    } = &value.kind
    else {
        return false;
    };
    f.lowering == Some(LoweringKind::OwnershipExpression)
        && tag_value.kind == E::Integer(0)
        && matches!(&read.kind, S::Binding { id, mutable: false, borrowed: true, value, .. }
            if variable(value) == Some(param.id.0) && variable(index) == Some(id.0))
        && matches!(fields.as_slice(), [tag, text]
            if variable(&tag.value) == Some(tag_id.0) && variable(&text.value) == Some(result.0))
        && matches!(&ret.kind, S::Return { value: Some(v) } if variable(v) == Some(wrapped.0))
}

// File names and contents can both be strings. Both session limits are u64.
// Check the producer of every argument, even when their types match.
fn ordered_arguments<'a>(
    f: &FunctionDefinition,
    args: impl ExactSizeIterator<Item = &'a Expr>,
) -> bool {
    f.parameters.len() == args.len()
        && f.body.len() >= args.len()
        && f.parameters
            .iter()
            .zip(&f.body)
            .zip(args)
            .all(|((p, s), arg)| {
                matches!(&s.kind, S::Binding { id, mutable: false, borrowed: true, value, .. }
                if variable(value) == Some(p.id.0) && variable(arg) == Some(id.0))
            })
}

fn inputs(kind: &E) -> Option<&[Expr]> {
    match kind {
        E::ReadLine { max_bytes } => Some(std::slice::from_ref(max_bytes)),
        E::ProcessRun { request } => Some(std::slice::from_ref(request)),
        E::Task { arguments, .. } => Some(arguments),
        _ => None,
    }
}

// Ownership lowering names each input before decoding. Both offsets have
// type i64. Check their producers too, so a swapped pair cannot be loaded.
fn decode_range(
    f: &FunctionDefinition,
    prior: &[Statement],
    bytes: &Expr,
    start: &Expr,
    end: &Expr,
) -> Option<()> {
    if f.lowering != Some(LoweringKind::OwnershipExpression) {
        return None;
    }
    fn bound(s: &Statement) -> Option<(usize, &Expr)> {
        if let S::Binding {
            id,
            mutable: false,
            value,
            ..
        } = &s.kind
        {
            return Some((id.0, value));
        }
        None
    }
    let read = |s: &Statement, arg: &Expr, source: usize| {
        bound(s).is_some_and(|(id, v)| variable(arg) == Some(id) && variable(v) == Some(source))
    };
    match f.parameters.as_slice() {
        [p] => {
            let [.., array, zero, copy, len] = prior else {
                return None;
            };
            let (first, from) = bound(zero)?;
            let (last, to) = bound(len)?;
            let E::ArrayLength { value } = &to.kind else {
                return None;
            };
            (read(array, bytes, p.id.0)
                && read(copy, value, p.id.0)
                && from.kind == E::Integer(0)
                && variable(start) == Some(first)
                && variable(end) == Some(last))
            .then_some(())
        }
        [p, window] => {
            let [.., array, left, zero, first, right, one, last] = prior else {
                return None;
            };
            let endpoint = |base, n, result, arg, expected| {
                let (id, v) = bound(result)?;
                let E::Index { base: view, index } = &v.kind else {
                    return None;
                };
                let (at, literal) = bound(n)?;
                (read(base, view, window.id.0)
                    && variable(index) == Some(at)
                    && literal.kind == E::Integer(expected)
                    && variable(arg) == Some(id))
                .then_some(())
            };
            read(array, bytes, p.id.0).then_some(())?;
            endpoint(left, zero, first, start, 0)?;
            endpoint(right, one, last, end, 1)
        }
        _ => None,
    }
}

struct Frame<'a> {
    static_iteration: bool,
    captures: &'a attempt::Checked,
    copies: &'a copies::Copies,
    function: Option<&'a FunctionDefinition>,
    sources: Option<&'a SourceMap>,
    layouts: &'a [records::Layout],
    reads: &'a HashMap<usize, usize>,
    functions: &'a [FunctionDefinition],
}

impl Frame<'_> {
    fn managed(&self, ty: &Type) -> bool {
        !self.static_iteration && ValueType::from_ir(ty).is_ok_and(|t| t.managed(self.layouts))
    }

    fn call(&self, state: &mut Owners, id: usize, args: &[Expr]) -> Check {
        let f = &self.functions[id]; // The decoder already checked arity and types.
        for arg in args {
            self.expr(state, arg)?;
        }
        state.call(
            Helper::encode(f.lowering)?,
            f.parameters
                .iter()
                .filter(|p| self.managed(&p.ty))
                .map(|p| p.borrow.is_some()),
            matches!(&f.return_type, ReturnType::Value(t) if self.managed(t)),
        )
    }

    fn bundled_lookup(&self, e: &Expr) -> bool {
        self.sources
            .is_some_and(|map| sources::bundled_lookup(map, e.span))
    }

    fn expr(&self, state: &mut Owners, e: &Expr) -> Check {
        match &e.kind {
            E::Construct { base, fields, .. } => {
                if let Some(base) = base {
                    self.expr(state, base)?;
                }
                for field in fields {
                    self.expr(state, &field.value)?;
                }
                if self.managed(&e.ty) {
                    let count = fields.iter().filter(|f| self.managed(&f.value.ty)).count();
                    if self.captures.literal_stops.contains(&e.id) {
                        state.literal_stop()?;
                    } else {
                        state.record(base.is_some(), count)?;
                    }
                }
            }
            E::FieldAccess { base, .. } | E::Index { base, .. } => {
                self.expr(state, base)?;
                if let E::Index { index, .. } = &e.kind {
                    self.expr(state, index)?;
                }
                if self.managed(&base.ty) {
                    if self.captures.result_fields.contains(&e.id) {
                        state.take_result(self.managed(&e.ty))?;
                    } else {
                        state.project(self.managed(&e.ty))?;
                    }
                }
            }
            E::BorrowFixed {
                id, length, path, ..
            } => {
                let owner = match path.first() {
                    Some(first) => ValueType::Record {
                        record: first.type_id.0,
                    },
                    None => ValueType::Array(Fixed::new(
                        ValueType::from_ir(&e.ty)?.element()?,
                        *length,
                    )?),
                };
                state.borrow_fixed(id.0, owner.managed(self.layouts))?;
            }
            // A checked constant holds only static literals, even when an
            // initializer used concat. Ownership lowering borrows the whole
            // value and retains it only when the caller takes a copy.
            E::String(_) | E::Constant { .. } => {
                if self.managed(&e.ty) {
                    state.literal();
                }
            }
            E::Variable { id, .. } if self.managed(&e.ty) => state.read(id.0)?,
            E::Variable { .. }
            | E::Boolean(_)
            | E::Integer(_)
            | E::Float { .. }
            | E::MonotonicNs
            | E::ArgumentCount => {}
            E::Call {
                function_id,
                arguments,
                ..
            } => self.call(state, function_id.0, arguments)?,
            E::StringConcat { left, right } => {
                self.expr(state, left)?;
                self.expr(state, right)?;
                state.concat()?;
            }
            E::StringByteAt { .. } if self.bundled_lookup(e) => self.lookup(state, e)?,
            E::StringByteLength { value } => {
                self.expr(state, value)?;
                if !self.static_iteration {
                    state.inspect()?;
                }
            }
            E::ConvertInteger {
                syntax: ConversionSyntax::StringIndex,
                value,
                ..
            } if matches!(value.kind, E::StringByteAt { .. }) => self.lookup(state, value)?,
            E::ArrayAllocate { length, .. } => {
                self.expr(state, length)?;
                state.construct(0)?;
            }
            E::Array(items) => {
                for item in items {
                    self.expr(state, item)?;
                }
                if self.managed(&e.ty) {
                    state.construct(items.len())?;
                }
            }
            E::ArrayLength { value } | E::ArrayCapacity { value } => {
                self.expr(state, value)?;
                if self.managed(&value.ty) {
                    state.inspect()?;
                }
            }
            E::ConvertInteger {
                value,
                syntax: ConversionSyntax::Explicit | ConversionSyntax::Compact,
                ..
            }
            | E::ConvertNumeric { value, .. }
            | E::Unary { value, .. } => self.expr(state, value)?,
            E::Binary { left, right, .. } => {
                self.expr(state, left)?;
                self.expr(state, right)?;
                if !self.static_iteration && left.ty == Type::String {
                    state.inspect()?;
                    state.inspect()?;
                }
            }
            E::Logical { left, right, .. } => {
                self.expr(state, left)?;
                let mut branch = state.clone();
                self.expr(&mut branch, right)?;
                state.merge(&branch)?;
            }
            _ => return Err("unsupported expression in ownership check"),
        }
        Ok(())
    }

    fn lookup(&self, state: &mut Owners, expr: &Expr) -> Check {
        let E::StringByteAt { value, index } = &expr.kind else {
            return Err("missing string byte lookup");
        };
        self.expr(state, value)?;
        self.expr(state, index)?;
        if !self.static_iteration {
            state.inspect()?;
        }
        Ok(())
    }

    fn manages(&self, s: &Statement, retain: bool, slot: Option<usize>) -> bool {
        let matches_slot = |v: &Expr| variable(v).is_some_and(|id| slot.is_none_or(|s| id == s));
        match &s.kind {
            S::StringManage {
                retain: action,
                value,
            } => *action == retain && matches_slot(value),
            S::Call {
                function_id,
                arguments,
                ..
            } => {
                let kind = if retain {
                    LoweringKind::OwnershipRetain
                } else {
                    LoweringKind::OwnershipRelease
                };
                self.functions[function_id.0].lowering == Some(kind)
                    && matches!(arguments.as_slice(), [v] if matches_slot(v))
            }
            _ => false,
        }
    }

    fn update(
        &self,
        state: &mut Owners,
        base: usize,
        path: &[AssignmentProjection],
        rhs: &Expr,
    ) -> Check {
        let E::Call {
            function_id,
            arguments,
            ..
        } = &rhs.kind
        else {
            return Err("missing element replacement");
        };
        let [old, new] = arguments.as_slice() else {
            return Err("invalid replacement operands");
        };
        let mut array = old;
        for part in path.iter().rev() {
            let (AssignmentProjection::Index { index, .. }
            | AssignmentProjection::DynamicIndex { index, .. }) = part;
            let E::Index {
                base: parent,
                index: previous,
            } = &array.kind
            else {
                return Err("missing old element");
            };
            if variable(index).is_none() || variable(index) != variable(previous) {
                return Err("replacement must release the checked array element");
            }
            array = parent;
        }
        if self.functions[function_id.0].lowering != Some(LoweringKind::OwnershipReplace)
            || variable(array) != Some(base)
        {
            return Err("replacement must release the checked array element");
        }
        state.begin_update(base)?;
        self.expr(state, new)?;
        state.call(Some(Helper::Replace), [false; 2].into_iter(), true)?;
        state.end_update(base)
    }

    fn iteration(
        &self,
        state: &mut Owners,
        condition: &Expr,
        body: &[Statement],
        update: Option<&Statement>,
    ) -> Check {
        let mut iteration = state.clone();
        self.expr(&mut iteration, condition)?;
        // The condition may be false on the first visit. Each branch keeps
        // only loans that still point at the same owner on every incoming path.
        let mut edges = LoopEdges {
            next: iteration.clone(),
            exit: iteration.clone(),
        };
        if self.block(&mut iteration, body, Some(&mut edges))? {
            edges.next.merge(&iteration)?;
        }
        if let Some(update) = update {
            self.block(&mut edges.next, std::slice::from_ref(update), None)?;
        }
        let mut header = state.clone();
        if header.merge(&edges.next)? && state.reads_expired(&header, condition, body, update) {
            return Err("borrowed value expired in loop");
        }
        header.merge(&edges.exit)?;
        *state = header;
        Ok(())
    }

    // False means control left this block via return, break or continue.
    fn block(
        &self,
        state: &mut Owners,
        body: &[Statement],
        mut edges: Option<&mut LoopEdges>,
    ) -> Check<bool> {
        let mut live = true;
        let mut lookup = None;
        for (pc, s) in body.iter().enumerate() {
            // A negative lookup is an internal sentinel. Its only consumer is
            // the checked conversion, possibly after releasing the input text.
            if lookup.is_some() && !matches!(s.kind, S::StringManage { retain: false, .. }) {
                let S::Binding {
                    value,
                    mutable: false,
                    borrowed: false,
                    ..
                } = &s.kind
                else {
                    return Err("missing byte check");
                };
                let E::ConvertInteger {
                    syntax: ConversionSyntax::StringIndex,
                    value: raw,
                    ..
                } = &value.kind
                else {
                    return Err("invalid byte check");
                };
                if lookup.take()
                    != Some((variable(raw).ok_or("expected byte temporary")?, value.span))
                {
                    return Err("mismatched byte check");
                }
                continue;
            }
            // Lowering appends lexical cleanup even after a terminating statement.
            // The bytecode writer omits this unreachable suffix.
            if !live {
                if self.manages(s, false, None) {
                    continue;
                }
                return Err("unexpected statement after transfer");
            }
            if let Some(slot) = state.pending()
                && !self.manages(s, true, Some(slot))
            {
                return Err("missing retain for string or array");
            }
            match &s.kind {
                S::Binding {
                    id,
                    borrowed,
                    mutable,
                    value,
                    ..
                } => {
                    if self.copies.seeds.contains(&s.id) {
                        self.expr(state, value)?;
                        state.copy_seed(id.0)?;
                        continue;
                    }
                    if matches!(value.kind, E::StringByteAt { .. }) && !self.bundled_lookup(value) {
                        if *borrowed || *mutable || self.reads.get(&id.0) != Some(&1) {
                            return Err("invalid byte temporary");
                        }
                        self.lookup(state, value)?;
                        lookup = Some((id.0, value.span));
                        continue;
                    }
                    if let E::ArgumentGet { index } = &value.kind {
                        if *borrowed
                            || *mutable
                            || !self
                                .function
                                .is_some_and(|f| argument_helper(f, index, *id))
                        {
                            return Err("invalid argument lookup helper");
                        }
                        state.construct(0)?;
                    } else if let E::FileReadText { name, max_bytes }
                    | E::FileReadBytes { name, max_bytes } = &value.kind
                    {
                        if *borrowed || *mutable || !self.function.is_some_and(|f| {
                            f.lowering == Some(LoweringKind::OwnershipExpression)
                                && f.span == value.span
                                && ordered_arguments(f, [name.as_ref(), max_bytes.as_ref()].into_iter())
                                && matches!(f.body.as_slice(), [_, _, read, ret] if read.id == s.id
                                    && matches!(&ret.kind, S::Return { value: Some(v) } if variable(v) == Some(id.0)))
                        }) {
                            return Err("invalid file read helper");
                        }
                        self.expr(state, name)?;
                        state.inspect()?;
                        state.construct(0)?;
                    } else if let Some(args) = inputs(&value.kind) {
                        if *borrowed
                            || *mutable
                            || !self.function.is_some_and(|f| {
                                f.lowering == Some(LoweringKind::OwnershipExpression)
                                    && f.span == value.span
                                    && ordered_arguments(f, args.iter())
                                    && matches!(&f.body[args.len()..], [call, ret] if call.id == s.id
                                        && matches!(&ret.kind, S::Return { value: Some(v) } if variable(v) == Some(id.0)))
                            })
                        {
                            return Err("invalid input or process helper");
                        }
                        for input in args {
                            if self.managed(&input.ty) {
                                self.expr(state, input)?;
                                state.inspect()?;
                            }
                        }
                        if self.managed(&value.ty) {
                            state.construct(0)?;
                        }
                    } else if let E::StringFromUtf8Bytes { bytes, start, end } = &value.kind {
                        self.function
                            .and_then(|f| decode_range(f, &body[..pc], bytes, start, end))
                            .ok_or("invalid UTF-8 range")?;
                        self.expr(state, bytes)?;
                        state.decode_utf8()?;
                    } else {
                        self.expr(state, value)?;
                    }
                    if self.managed(&value.ty) {
                        // A read used solely for a bounds check before assignment
                        // has no consumer. An escaping element needs a retain.
                        let check_only = matches!(value.kind, E::Index { .. })
                            && !self.reads.contains_key(&id.0);
                        let transfer = matches!(value.kind, E::FieldAccess { .. })
                            && state.projected_owner().is_some_and(|parent| {
                                matches!(&body[pc + 1..], [retain, release, ..]
                                    if self.manages(retain, true, Some(id.0))
                                        && self.manages(release, false, Some(parent)))
                            });
                        state.bind(
                            id.0,
                            *borrowed || check_only,
                            !transfer
                                && ValueType::from_ir(&value.ty)?.contains_dynamic(self.layouts),
                        )?;
                    }
                }
                S::ArrayIndexCheck { length, index } => {
                    self.expr(state, length)?;
                    self.expr(state, index)?;
                }
                S::ArrayRangeCheck { length, start, end } => {
                    for e in [length, start, end] {
                        self.expr(state, e)?;
                    }
                }
                S::ArrayOpenSlot { value } => {
                    self.expr(state, value)?;
                    state.open_slot()?;
                }
                S::ArrayInitialize { array, value } => {
                    self.expr(state, array)?;
                    self.expr(state, value)?;
                    state.initialize(self.managed(&value.ty))?;
                }
                S::Assignment { target, value } => {
                    if self.copies.row_writes.contains(&value.id) {
                        // The original row still belongs to the source. Transfer only
                        // the new allocation, without releasing the borrowed row.
                        state.read(target.id.0)?;
                        self.expr(state, value)?;
                        state.initialize(true)?;
                        continue;
                    }
                    if let Some(transfers) = self.copies.writes.get(&value.id) {
                        let E::Construct { fields, .. } = &value.kind else {
                            return Err("missing enum copy");
                        };
                        for field in fields {
                            self.expr(state, &field.value)?;
                        }
                        state.copy_fields(transfers)?;
                        continue;
                    }
                    if let E::ArrayReserve { array, total, .. } = &value.kind {
                        if !target.projections.is_empty() {
                            return Err("reservation requires a whole array");
                        }
                        self.expr(state, array)?;
                        self.expr(state, total)?;
                        state.reserve(target.id.0)?;
                        state.bind(target.id.0, false, true)?;
                        continue;
                    }
                    for part in &target.projections {
                        let (AssignmentProjection::Index { index, .. }
                        | AssignmentProjection::DynamicIndex { index, .. }) = part;
                        self.expr(state, index)?;
                    }
                    if !target.projections.is_empty() && self.managed(&value.ty) {
                        self.update(state, target.id.0, &target.projections, value)?;
                    } else {
                        self.expr(state, value)?;
                        if self.managed(&value.ty) {
                            state.bind(
                                target.id.0,
                                false,
                                ValueType::from_ir(&value.ty)?.contains_dynamic(self.layouts),
                            )?;
                        } else if self.managed(&target.root_ty) {
                            state.writable(target.id.0)?;
                        }
                    }
                }
                S::StringManage { retain, value } => {
                    state.read(variable(value).ok_or("expected a string variable")?)?;
                    state.manage(*retain)?;
                }
                S::FileWriteNew {
                    name,
                    text: data,
                    max_bytes,
                }
                | S::FileWriteBytesNew {
                    name,
                    bytes: data,
                    max_bytes,
                } => {
                    if !self.function.is_some_and(|f| {
                        f.lowering.is_none()
                            && f.span.source_id() == s.span.source_id()
                            && f.span.start() <= s.span.start() && s.span.end() <= f.span.end()
                            && ordered_arguments(f, [name, data, max_bytes].into_iter())
                            && matches!(f.body.as_slice(), [_, _, _, write, release_data, release_name]
                                if write.id == s.id
                                && self.manages(release_data, false, Some(f.parameters[1].id.0))
                                && self.manages(release_name, false, Some(f.parameters[0].id.0)))
                    }) {
                        return Err("invalid file write helper");
                    }
                    self.expr(state, name)?;
                    self.expr(state, data)?;
                    state.inspect()?;
                    state.inspect()?;
                }
                S::Flush => {}
                S::Print { value } | S::Write { value, .. } => {
                    self.expr(state, value)?;
                    if !self.static_iteration && value.ty == Type::String {
                        state.inspect()?;
                    }
                }
                S::Call {
                    function_id,
                    arguments,
                    ..
                } => self.call(state, function_id.0, arguments)?,
                S::Return { value } => {
                    if let Some(e) = value {
                        self.expr(state, e)?;
                    }
                    state.finish(value.as_ref().is_some_and(|v| self.managed(&v.ty)))?;
                    live = false;
                }
                S::If {
                    condition,
                    then_body,
                    else_body,
                    ..
                } => {
                    self.expr(state, condition)?;
                    let mut other = state.clone();
                    let yes = self.block(state, then_body, edges.as_deref_mut())?;
                    let no = self.block(&mut other, else_body, edges.as_deref_mut())?;
                    if !yes {
                        *state = other;
                    } else if no {
                        state.merge(&other)?;
                    }
                    live = yes || no;
                }
                S::While { condition, body } => self.iteration(state, condition, body, None)?,
                S::For {
                    initializer,
                    condition,
                    body,
                    update,
                } => {
                    self.block(state, std::slice::from_ref(initializer.as_ref()), None)?;
                    self.iteration(state, condition, body, Some(update))?;
                }
                S::Break | S::Continue => {
                    let edges = edges.as_deref_mut().ok_or("missing loop ownership state")?;
                    if matches!(s.kind, S::Break) {
                        edges.exit.merge(state)?;
                    } else {
                        edges.next.merge(state)?;
                    }
                    live = false;
                }
                _ => return Err("unsupported statement in ownership check"),
            }
        }
        if lookup.is_some() {
            return Err("unchecked byte temporary");
        }
        if state.pending().is_some() {
            return Err("missing retain for string or array");
        }
        Ok(live)
    }
}

struct LoopEdges {
    next: Owners,
    exit: Owners,
}

impl Owners {
    // A read of array_len(a) can leave an unused loan at the loop header.
    // When the body replaces a, check whether another iteration could read
    // that loan. This visits syntax once, without replaying nested loops.
    fn reads_expired(
        &self,
        header: &Self,
        condition: &Expr,
        body: &[Statement],
        update: Option<&Statement>,
    ) -> bool {
        let expired = |id| self.loans.contains_key(&id) && !header.loans.contains_key(&id);
        let mut read = false;
        let mut inspect = |e: &Expr| {
            if let E::Variable { id, .. } | E::BorrowFixed { id, .. } = e.kind {
                read |= expired(id.0);
            }
        };
        let mut written = false;
        let mut target = |s: &Statement| {
            if let S::Assignment { target, .. } = &s.kind {
                written |= expired(target.id.0);
            }
        };
        crate::ir::input::visit_expr(condition, &mut inspect);
        crate::ir::visit_body(body, &mut inspect, &mut target);
        if let Some(update) = update {
            crate::ir::visit_body(std::slice::from_ref(update), &mut inspect, &mut target);
        }
        read || written
    }
}
