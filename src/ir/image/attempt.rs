//! Validate the standard runtime records and the origin of protected branches.
use super::*;
use crate::ir::{BranchOrigin, LoweringKind, ReturnType, TypeDefinition};
use crate::source::SourceKind;

mod arrays;
mod precision;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Origin {
    Check,
    Protected(u32),
}
impl Origin {
    pub(super) fn encode(origin: BranchOrigin) -> Result<Option<Self>, &'static str> {
        Ok(match origin {
            BranchOrigin::Condition => None,
            BranchOrigin::Check => Some(Self::Check),
            BranchOrigin::Protected(id) => Some(Self::Protected(
                id.0.try_into().map_err(|_| "condition ID exceeds u32")?,
            )),
        })
    }
    pub(super) fn decode(
        origin: Option<Self>,
        captures_stops: bool,
    ) -> Result<BranchOrigin, &'static str> {
        match origin {
            None => Ok(BranchOrigin::Condition),
            Some(_) if !captures_stops => Err("protected branch requires IR format 71"),
            Some(Self::Check) => Ok(BranchOrigin::Check),
            Some(Self::Protected(id)) => Ok(BranchOrigin::Protected(NodeId(id as usize))),
        }
    }
}

pub(super) fn check_types(
    defs: &[TypeDefinition],
    sources: &SourceMap,
) -> Result<usize, &'static str> {
    let module = |name: &str| {
        sources.files().find_map(|file| {
            matches!(file.kind(),SourceKind::Standard {identifier,..} if identifier == name)
                .then_some(file.id())
        })
    };
    let runtime = module("std:runtime").ok_or("missing std:runtime source")?;
    let result = module("std:result").ok_or("missing std:result source")?;
    let stop_name = crate::modules::qualified_name(runtime, "Stop");
    let stop = defs
        .iter()
        .find(|d| d.span.source_id() == runtime && d.name == stop_name)
        .ok_or("missing std:runtime Stop")?;
    let u = Type::Integer(IntegerType::U64);
    if stop.variants.is_some()
        || !stop.fields.iter().map(|f| (f.name.as_str(), &f.ty)).eq([
            ("code", &Type::String),
            ("node_id", &u),
            ("source_id", &u),
            ("byte_start", &u),
            ("byte_end", &u),
        ])
    {
        return Err("invalid std:runtime Stop fields");
    }
    // Check the source used to qualify the result name as well as the layout.
    // A user record may also have an Err variant that contains a Stop.
    for d in defs {
        if d.fields
            .get(2)
            .is_some_and(|f| f.name == "$Err$error" && f.ty == Type::Named(stop.id))
            && (d.name.starts_with("$protected_result_")
                || d.name
                    .strip_prefix("$enum_")
                    .and_then(|s| s.split_once('_'))
                    .is_some_and(|(_, n)| {
                        n == crate::modules::qualified_name(d.span.source_id(), "Result")
                    }))
            && d.span.source_id() != result
        {
            return Err("invalid std:result source");
        }
    }
    Ok(stop.id.0)
}

pub(super) fn result(records: &[records::Record], id: usize, stop: usize) -> bool {
    records.get(id).is_some_and(|d| d.is_stop_result(stop))
}

use crate::ir::{
    ExprKind as E, FunctionDefinition, Parameter, StatementKind as S, aggregates, input,
};

type Check = Result<(), &'static str>;

pub(super) fn conversion_needs_check(
    from: Scalar,
    to: Scalar,
    mode: crate::types::ConversionMode,
) -> bool {
    if from == to || mode.saturates() {
        return false;
    }
    match (from, to) {
        (Scalar::Integer(t), Scalar::F32) => u32::from(t.bit_width()) > f32::MANTISSA_DIGITS,
        (Scalar::Integer(t), Scalar::F64) => u32::from(t.bit_width()) > f64::MANTISSA_DIGITS,
        _ => true,
    }
}

fn flag(f: &FunctionDefinition) -> Option<&Parameter> {
    let name = if f.lowering == Some(LoweringKind::StopCapture) {
        "$capture"
    } else {
        "$capture_failures"
    };
    f.parameters.last().filter(|p| p.name == name)
}

fn read(e: &Expr) -> Option<BindingId> {
    if let E::Variable { id, .. } = e.kind {
        Some(id)
    } else {
        None
    }
}

fn field(e: &Expr, index: usize) -> Option<BindingId> {
    match &e.kind {
        E::FieldAccess { base, field_id, .. } if field_id.0 == index => read(base),
        _ => None,
    }
}

fn parameter(e: &Expr) -> Result<Parameter, &'static str> {
    if let E::Variable { id, name } = &e.kind
        && name == "$operand"
    {
        Ok(Parameter {
            borrow: None,
            id: *id,
            name: name.clone(),
            ty: e.ty.clone(),
            span: e.span,
        })
    } else {
        Err("missing checked arithmetic operand")
    }
}

// The only calls allowed before an early return release the local arrays.
// The ownership pass verifies a single release for every live owner.
fn return_tail(body: &[Statement]) -> &[Statement] {
    let first = body
        .iter()
        .take_while(|s| matches!(s.kind, S::Call { .. }))
        .count();
    &body[first..]
}

// A protected call must forward its own error before reading the success value.
fn forward(test: &Statement, id: BindingId, span: Span) -> Check {
    let S::If {
        branch: BranchOrigin::Check,
        condition,
        then_body,
        else_body,
    } = &test.kind
    else {
        return Err("missing protected call check");
    };
    let E::Binary {
        op: BinaryOp::Equal,
        left,
        right,
    } = &condition.kind
    else {
        return Err("invalid protected call tag test");
    };
    if test.span != span
        || condition.span != span
        || left.span != span
        || right.span != span
        || field(left, 0) != Some(id)
        || !matches!(right.kind, E::Integer(1))
        || !else_body.is_empty()
    {
        return Err("invalid protected call tag");
    }
    let [
        Statement {
            kind: S::Return { value: Some(value) },
            ..
        },
    ] = return_tail(then_body)
    else {
        return Err("missing protected return");
    };
    if value.span != span || return_tail(then_body)[0].span != span {
        return Err("invalid forwarded stop location");
    }
    if read(value) == Some(id) {
        return Ok(());
    }
    if let E::Construct { .. } = &value.kind
        && let [tag, _, err] = generated(value, 3)?
        && matches!(tag.value.kind, E::Integer(1))
        && field(&err.value, 2) == Some(id)
    {
        return Ok(());
    }
    Err("expected the failed call's Stop")
}

fn same_expression(actual: &Expr, expected: &mut Expr) -> Check {
    // Only the generated IDs can differ. Operands, constants, order, widths,
    // short-circuiting and the source span come from the arithmetic operation.
    let mut got = actual.clone();
    for predicate in [&mut got, &mut *expected] {
        aggregates::visit_expr(predicate, &mut |e| e.id = NodeId(0));
    }
    if got != *expected {
        return Err("unexpected arithmetic guard");
    }
    Ok(())
}

fn guard(
    stmt: &Statement,
    mode: Option<BindingId>,
    expected: &mut Expr,
    code: crate::runtime::FailureCode,
    site: &Expr,
) -> Check {
    guard_at(stmt, mode, expected, code, site.id, site.span)
}

fn guard_at(
    stmt: &Statement,
    mode: Option<BindingId>,
    expected: &mut Expr,
    code: crate::runtime::FailureCode,
    node_id: NodeId,
    at: Span,
) -> Check {
    let S::If {
        branch: BranchOrigin::Check,
        condition,
        then_body,
        else_body,
    } = &stmt.kind
    else {
        return Err("invalid attempt check");
    };
    if stmt.span != at || condition.span != at || !else_body.is_empty() {
        return Err("unexpected attempt check position");
    }
    let condition = match mode {
        None => condition,
        Some(id) => match &condition.kind {
            E::Logical {
                op: LogicalOp::And,
                left,
                right,
            } if read(left) == Some(id) => right,
            _ => return Err("unexpected attempt mode"),
        },
    };
    same_expression(condition, expected)?;
    let [
        Statement {
            kind: S::Return { value: Some(value) },
            span,
            ..
        },
    ] = return_tail(then_body)
    else {
        return Err("missing failure return");
    };
    let [tag, ok, err] = generated(value, 3)? else {
        return Err("invalid failure result");
    };
    let fields = generated(&err.value, 5)?;
    let [name, node, _, _, _] = fields else {
        return Err("missing Stop fields");
    };
    if *span != at
        || value.span != at
        || tag.value.span != at
        || ok.value.span != at
        || err.value.span != at
        || fields.iter().any(|f| f.value.span != at)
        || !matches!(tag.value.kind, E::Integer(1))
        || !matches!(&name.value.kind,E::String(s) if records::failure_code(s)==Some(code))
        || !matches!(node.value.kind,E::Integer(n) if n==node_id.0 as i128)
    {
        return Err("Stop does not match the guarded operation");
    }
    Ok(())
}

// The loader checks layout and inactive values while decoding records. Here
// tie their generated fields to the expression that produced the Result.
fn generated(e: &Expr, count: usize) -> Result<&[crate::ir::FieldValue], &'static str> {
    if let E::Construct {
        base: None, fields, ..
    } = &e.kind
        && fields.len() == count
        && fields.iter().enumerate().all(|(i, f)| {
            f.id.0 == i
                && matches!(f.origin,crate::ir::FieldValueOrigin::Generated{span} if span==e.span)
        })
    {
        return Ok(fields);
    }
    Err("invalid generated attempt fields")
}

fn success(f: &FunctionDefinition) -> Result<NodeId, &'static str> {
    let Some(Statement {
        kind: S::Return { value: Some(value) },
        span,
        ..
    }) = f.body.last()
    else {
        return Err("missing attempt success");
    };
    let [tag, _, err] = generated(value, 3)? else {
        return Err("invalid success fields");
    };
    let empty = generated(&err.value, 5)?;
    if *span != f.span
        || value.span.source_id() != f.span.source_id()
        || value.span.start() < f.span.start()
        || value.span.end() > f.span.end()
        || !matches!(tag.value.kind, E::Integer(0))
        || tag.value.span != value.span
        || err.value.span != value.span
        || !empty.iter().all(|field| field.value.span == value.span)
    {
        return Err("invalid attempt success");
    }
    Ok(value.id)
}

// An if expression reserves the result slot after preparing its condition.
// Keep the pending checks for the condition until the next statement.
fn choice_initializer(statement: &Statement, next: Option<&Statement>) -> Check {
    let S::Binding {
        id,
        value,
        mutable: true,
        borrowed: false,
        ..
    } = &statement.kind
    else {
        return Err("invalid attempt choice slot");
    };
    let zero = match &value.kind {
        E::Integer(0) | E::Boolean(false) => true,
        E::Float { text } => text == "0.0",
        _ => false,
    };
    let Some(Statement {
        kind:
            S::If {
                condition,
                then_body,
                else_body,
                ..
            },
        span,
        ..
    }) = next
    else {
        return Err("missing attempt choice branch");
    };
    let assigns = |arm: &[Statement]| {
        matches!(arm.last(), Some(Statement {
            kind: S::Assignment { target, value }, span, ..
        }) if target.id == *id && target.projections.is_empty() && *span == value.span)
    };
    if !zero
        || statement.span != *span
        || value.span != *span
        || condition.span.source_id() != span.source_id()
        || condition.span.start() < span.start()
        || condition.span.end() > span.end()
        || !assigns(then_body)
        || !assigns(else_body)
    {
        return Err("invalid attempt choice initializer or assignment");
    }
    Ok(())
}

struct Context<'a> {
    functions: &'a [FunctionDefinition],
    protected: bool,
    success: Option<NodeId>,
    mode: Option<BindingId>,
}

impl Context<'_> {
    fn calls(&self, body: &[Statement], result_fields: &mut HashSet<NodeId>) -> Check {
        // A source call uses Ok.value directly in ordinary mode. A protected
        // caller instead binds the Result, then tests the tag in block().
        let mut pending = HashSet::new();
        let mut adapted = HashSet::new();
        let mut bound = HashSet::new();
        let mut projections = Vec::new();
        let mut status = Ok(());
        let mut releases = true;
        crate::ir::visit_body(
            body,
            &mut |e| {
                if let E::FieldAccess { base, field_id, .. } = &e.kind {
                    if self.protected && matches!(field_id.0, 1 | 2) {
                        if let Some(id) = read(base) {
                            projections.push((id, e.id));
                        }
                    } else if !self.protected
                        && field_id.0 == 1
                        && base.span == e.span
                        && pending.remove(&base.id)
                    {
                        result_fields.insert(e.id);
                    }
                }
                if let E::Call {
                    function_id,
                    arguments,
                    ..
                } = &e.kind
                    && status.is_ok()
                {
                    let target = &self.functions[function_id.0];
                    status = self.call(e, target, arguments);
                    if flag(target).is_some() {
                        pending.insert(e.id);
                    }
                }
            },
            &mut |stmt| {
                if self.protected {
                    match &stmt.kind {
                        S::Call {
                            function_id,
                            arguments,
                            ..
                        } => {
                            releases &= self.functions[function_id.0].lowering
                                == Some(LoweringKind::OwnershipRelease)
                                && matches!(arguments.as_slice(), [a] if matches!(a.ty, Type::DynamicArray { .. }) && read(a).is_some());
                        }
                        S::Binding {
                            id,
                            name,
                            mutable: false,
                            borrowed: false,
                            value,
                            ..
                        } if name == "$operand"
                            || (name.starts_with("$owned")
                                && matches!(value.kind, E::Call { function_id, .. }
                                    if self.functions[function_id.0].lowering == Some(LoweringKind::StopCapture))) =>
                        {
                            adapted.insert(value.id);
                            if name == "$operand"
                                && matches!(value.kind, E::Call { function_id, .. }
                                if flag(&self.functions[function_id.0]).is_some())
                            {
                                bound.insert(*id);
                            }
                        }
                        S::Return { value: Some(e) } => {
                            adapted.insert(e.id);
                        }
                        _ => {}
                    }
                }
            },
        );
        status?;
        if !releases {
            return Err("unexpected call in protected block");
        }
        if !pending.is_subset(&adapted) {
            return Err("missing attempt result adaptation");
        }
        // A protected call binds a Result, then selects its success value
        // or forwards its Stop. Only these projections transfer ownership.
        result_fields.extend(
            projections
                .into_iter()
                .filter_map(|(id, field)| bound.contains(&id).then_some(field)),
        );
        Ok(())
    }

    fn call(&self, e: &Expr, target: &FunctionDefinition, args: &[Expr]) -> Check {
        let helper = target.lowering == Some(LoweringKind::StopCapture);
        let has_flag = flag(target).is_some();
        if helper {
            if has_flag != self.mode.is_some() || target.span != e.span || self.success.is_some() {
                return Err("invalid attempt helper call");
            }
            // Captures follow first use in the expression, which can differ
            // from the order in which the source variables were declared.
            let mut seen = HashSet::new();
            for (param, arg) in target.parameters.iter().zip(args) {
                let expected = match &arg.kind {
                    E::Variable { id, .. }
                        if param.name == "$capture" && Some(*id) == self.mode =>
                    {
                        param.name.clone()
                    }
                    E::Variable { id, .. } => format!("$capture{}", id.0),
                    E::BorrowFixed { id, path, .. } if path.is_empty() => {
                        format!("$capture_view{}", id.0)
                    }
                    _ => return Err("expected an attempt capture"),
                };
                if param.span != arg.span
                    || !seen.insert(expected.clone())
                    || param.name != expected
                {
                    return Err("invalid attempt capture reference");
                }
            }
        } else if self.protected && target.lowering == Some(LoweringKind::OwnershipExpression) {
            let mut previous = None;
            let mut effects = false;
            crate::ir::visit_body(
                &target.body,
                &mut |e| effects |= matches!(e.kind, E::Call { .. }),
                &mut |_| {},
            );
            let ordered = args.iter().zip(&target.parameters).all(|(arg, param)| {
                read(arg).is_some_and(|id| previous.replace(id.0).is_none_or(|last| last < id.0))
                    && arg.span == param.span
            });
            let copy = target.body.iter().all(|s| {
                matches!(
                    s.kind,
                    S::Binding { .. }
                        | S::ArrayRangeCheck { .. }
                        | S::For { .. }
                        | S::Return { .. }
                )
            }) && target.body.iter().any(|s| {
                matches!(&s.kind, S::Binding { value, .. }
                    if matches!(value.kind, E::ArrayAllocate { .. }))
            });
            if self.mode.is_none()
                || !matches!(e.ty, Type::DynamicArray { .. })
                || target.span != e.span
                || effects
                || !copy
                || !ordered
            {
                return Err("invalid protected array copy");
            }
        } else if self.protected {
            let Some((_, values)) = args.split_last().filter(|_| has_flag) else {
                return Err("unprotected call in attempt");
            };
            let mut prev = None;
            for (arg, p) in values.iter().zip(&target.parameters) {
                if p.borrow.is_some() {
                    if read(arg).is_none()
                        || !functions::SourceRange::encode(e.span)?
                            .contains(&functions::SourceRange::encode(arg.span)?)
                    {
                        return Err("invalid protected slice backing");
                    }
                    continue;
                }
                let operand = parameter(arg)?;
                if prev.is_some_and(|i| i >= operand.id.0) || arg.span != e.span {
                    return Err("invalid protected argument order or origin");
                }
                prev = Some(operand.id.0);
            }
        }
        if has_flag
            && !args.last().is_some_and(|arg| {
                arg.span == e.span
                    && match self.mode {
                        Some(id) => read(arg) == Some(id),
                        None => matches!(arg.kind,E::Boolean(v) if v==self.protected),
                    }
            })
        {
            return Err("invalid failure capture mode");
        }
        Ok(())
    }

    fn arithmetic(&self, e: &Expr, guards: &mut std::collections::VecDeque<&Statement>) -> Check {
        if !self.protected {
            return Ok(());
        }
        let mut status = Ok(());
        input::visit_expr(e, &mut |value| {
            if status.is_ok() {
                status = self.operation(value, guards);
            }
        });
        status
    }

    fn operation(
        &self,
        value: &Expr,
        guards: &mut std::collections::VecDeque<&Statement>,
    ) -> Check {
        let mut verify = |mut check: Expr, code| {
            guard(
                guards.pop_front().ok_or("missing arithmetic check")?,
                self.mode,
                &mut check,
                code,
                value,
            )
        };
        match &value.kind {
            E::Binary { op, left, right } if matches!(value.ty, Type::Integer(_)) => {
                let a = parameter(left)?;
                let b = parameter(right)?;
                if a.id.0 >= b.id.0 || a.span != value.span || b.span != value.span {
                    return Err("invalid checked operand order or origin");
                }
                for (check, code) in aggregates::integer_checks(*op, &a, &b, value.span) {
                    verify(check, code)?;
                }
            }
            E::Unary {
                op: crate::ir::UnaryOp::Negate,
                value: child,
            } if matches!(value.ty, Type::Integer(_)) => {
                let a = parameter(child)?;
                if a.span != value.span {
                    return Err("invalid negated operand origin");
                }
                if let Some((check, code)) = aggregates::negation_check(&a, value.span) {
                    verify(check, code)?;
                }
            }
            E::ConvertInteger {
                to, value: child, ..
            } => {
                let a = parameter(child)?;
                if a.span != value.span {
                    return Err("invalid converted operand origin");
                }
                for (check, code) in aggregates::integer_conversion_checks(&a, *to, value.span) {
                    verify(check, code)?;
                }
            }
            E::ConvertNumeric {
                from,
                to,
                mode,
                value: child,
                ..
            } if conversion_needs_check((*from).into(), (*to).into(), *mode) => {
                let operand = parameter(child)?;
                if operand.span != value.span {
                    return Err("invalid float conversion operand origin");
                }
                precision::check(value, &operand, *to, *mode, self.mode, guards)?;
            }
            E::Variable { name, .. } if matches!(name.as_str(), "$bias" | "$significand") => {
                return Err("conversion temporary used outside its checks");
            }
            E::Index { base, index } => {
                let array = parameter(base)?;
                let position = parameter(index)?;
                if array.id.0 >= position.id.0
                    || array.span != value.span
                    || position.span != value.span
                {
                    return Err("invalid protected index operands");
                }
                let (check, code) = aggregates::index_check(&array, &position, value.span);
                verify(check, code)?;
            }
            E::StringByteAt { .. } => return Err("unsupported protected string index"),
            _ => {}
        }
        Ok(())
    }

    fn block(&self, body: &[Statement]) -> Check {
        let mut guards = std::collections::VecDeque::new();
        let mut sites = HashMap::new();
        let covered = if self.protected {
            arrays::writes(body, self.mode)?
        } else {
            HashSet::new()
        };
        let mut steps = body.iter();
        while let Some(statement) = steps.next() {
            if covered.contains(&statement.id) {
                if !guards.is_empty() {
                    return Err("unexpected check before assignment");
                }
                continue;
            }
            match &statement.kind {
                S::If {
                    branch,
                    condition,
                    then_body,
                    else_body,
                } => {
                    match branch {
                        BranchOrigin::Condition if !self.protected => {}
                        BranchOrigin::Protected(id) if self.protected => {
                            let expected = field(condition, 1)
                                .and_then(|k| sites.get(&k))
                                .copied()
                                .unwrap_or(condition.id);
                            if *id != expected {
                                return Err("invalid protected condition node");
                            }
                        }
                        BranchOrigin::Check if self.protected => {
                            if self.mode.is_some() && read(condition) == self.mode {
                                guards.push_back(statement);
                                continue;
                            }
                            // Narrowing tests the range and precision only for finite inputs.
                            let finite = then_body.is_empty()
                                && else_body.len() == 4
                                && matches!(
                                    condition.kind,
                                    E::Binary {
                                        op: BinaryOp::NotEqual,
                                        ..
                                    }
                                );
                            if finite
                                || matches!(
                                    return_tail(then_body),
                                    [Statement {
                                        kind: S::Return { .. },
                                        ..
                                    }]
                                )
                            {
                                guards.push_back(statement);
                                continue;
                            }
                            let internal = matches!(&condition.kind,E::Variable{name,..} if name=="$decision")
                                || (then_body.is_empty()
                                    && matches!(
                                        else_body.as_slice(),
                                        [Statement { kind: S::Break, .. }]
                                    ));
                            if !internal {
                                return Err("unknown internal attempt check");
                            }
                        }
                        _ => return Err("branch origin does not match its function"),
                    }
                    self.arithmetic(condition, &mut guards)?;
                    self.block(then_body)?;
                    self.block(else_body)?;
                }
                S::Binding {
                    id,
                    value,
                    name,
                    mutable,
                    ..
                } => {
                    if self.protected
                        && name.starts_with("$owned")
                        && let E::Call { function_id, .. } = value.kind
                        && self.functions[function_id.0].lowering == Some(LoweringKind::StopCapture)
                    {
                        let tail = steps.as_slice();
                        let [ret, ..] = return_tail(tail) else {
                            return Err("missing protected array return");
                        };
                        if *mutable
                            || name != &format!("$owned{}", id.0)
                            || statement.span != value.span
                            || tail.len() == return_tail(tail).len()
                            || !matches!(&ret.kind, S::Return { value:Some(expr) } if read(expr)==Some(*id) && expr.span == value.span)
                            || !guards.is_empty()
                        {
                            return Err("invalid protected array return");
                        }
                        steps.nth(tail.len() - return_tail(tail).len());
                        continue;
                    }
                    if self.protected && name == "$choice" {
                        choice_initializer(statement, steps.as_slice().first())?;
                        continue;
                    }
                    // The conversion checks the whole loop, including the remainder test and update.
                    if self.protected && name == "$significand" {
                        let test = steps.next().ok_or("missing significand loop")?;
                        if !matches!(test.kind, S::While { .. }) {
                            return Err("invalid significand loop");
                        }
                        guards.extend([statement, test]);
                        continue;
                    }
                    if self.protected && name == "$bias" {
                        return Err("unexpected conversion bias");
                    }
                    if self.protected && name == "$operand" && *mutable {
                        return Err("mutable attempt operand");
                    }
                    self.arithmetic(value, &mut guards)?;
                    if self.protected
                        && name == "$operand"
                        && let E::Call { function_id, .. } = &value.kind
                        && flag(&self.functions[function_id.0]).is_some()
                    {
                        let test = steps.next().ok_or("missing protected call test")?;
                        forward(test, *id, value.span)?;
                        sites.insert(*id, value.id);
                    }
                    // An update with its own checks adds this flag between the
                    // initializer's guards and the for statement.
                    if name == "$decision" && matches!(value.kind, E::Boolean(false)) {
                        continue;
                    }
                }
                S::For {
                    initializer,
                    condition,
                    update,
                    body,
                } => {
                    let (S::Binding { value, .. } | S::Assignment { value, .. }) =
                        &initializer.kind
                    else {
                        return Err("invalid protected initializer");
                    };
                    self.arithmetic(value, &mut guards)?;
                    self.arithmetic(condition, &mut guards)?;
                    self.block(std::slice::from_ref(update))?;
                    self.block(body)?;
                }
                S::While { condition, body } => {
                    self.arithmetic(condition, &mut guards)?;
                    self.block(body)?;
                }
                S::Return { value: Some(value) } if self.protected => {
                    let valid = match self.success {
                        Some(id) => id == value.id,
                        None => matches!(value.kind,E::Call{function_id,..}
                            if self.functions[function_id.0].lowering == Some(LoweringKind::StopCapture)),
                    };
                    if !valid {
                        return Err("unexpected attempt return");
                    }
                    self.arithmetic(value, &mut guards)?;
                }
                S::Call { .. } if self.protected => {
                    return Err("release outside a protected return");
                }
                S::ArrayIndexCheck { .. } | S::ArrayRangeCheck { .. } if self.protected => {
                    return Err("unsupported protected array check");
                }
                S::Assignment { target, .. }
                    if self.protected
                        && matches!(target.name.as_str(), "$bias" | "$significand") =>
                {
                    return Err("unexpected conversion temporary update");
                }
                S::Print { value }
                | S::Return { value: Some(value) }
                | S::Assignment { value, .. } => self.arithmetic(value, &mut guards)?,
                _ => {}
            }
            if !guards.is_empty() {
                return Err("unused attempt check");
            }
        }
        if !guards.is_empty() {
            return Err("orphaned attempt check");
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Checked {
    pub literal_stops: HashSet<NodeId>,
    pub result_fields: HashSet<NodeId>,
    pub index_checks: HashSet<NodeId>,
}

pub(super) fn check(
    program: &Program,
    records: &[records::Record],
    stop: usize,
) -> Result<Checked, &'static str> {
    let mut checked = Checked::default();
    let functions = &program.function_definitions;
    let entry = Context {
        functions,
        protected: false,
        success: None,
        mode: None,
    };
    entry.calls(&program.statements, &mut checked.result_fields)?;
    entry.block(&program.statements)?;
    for f in functions {
        let mode = flag(f);
        let helper = f.lowering == Some(LoweringKind::StopCapture);
        let protected = mode.is_some() || helper;
        if protected
            && (f.is_const
                || f.span.start() == f.span.end()
                || (helper
                    && f.parameters
                        .iter()
                        .take(f.parameters.len() - usize::from(mode.is_some()))
                        .any(|p| {
                            p.borrow.is_some()
                                || !p
                                    .name
                                    .strip_prefix("$capture_view")
                                    .filter(|_| matches!(p.ty, Type::DynamicArray { .. }))
                                    .or_else(|| p.name.strip_prefix("$capture"))
                                    .is_some_and(|n| {
                                        n.parse::<usize>().is_ok_and(|i| i.to_string() == n)
                                    })
                        }))
                || mode
                    .is_some_and(|p| p.ty != Type::Bool || p.borrow.is_some() || p.span != f.span)
                || !matches!(&f.return_type,ReturnType::Value(Type::Named(id)) if result(records,id.0,stop)))
        {
            return Err("invalid attempt signature");
        }
        let cx = Context {
            functions,
            protected,
            success: if helper { Some(success(f)?) } else { None },
            mode: mode.map(|p| p.id),
        };
        cx.calls(&f.body, &mut checked.result_fields)?;
        if f.lowering == Some(LoweringKind::SliceView)
            && let Some(flag) = mode
        {
            arrays::slice(f, flag.id)?;
        } else {
            cx.block(&f.body)?;
        }
        if protected {
            crate::ir::visit_body(&f.body, &mut |_| {}, &mut |s| {
                if matches!(s.kind, S::ArrayIndexCheck { .. }) {
                    checked.index_checks.insert(s.id);
                }
                if let S::Return {
                    value: Some(result),
                } = &s.kind
                    && let Ok([_, _, error]) = generated(result, 3)
                    && error.value.ty == Type::Named(crate::ir::TypeId(stop))
                    && let Ok([code, ..]) = generated(&error.value, 5)
                    && matches!(code.value.kind, E::String(_))
                {
                    checked.literal_stops.insert(error.value.id);
                }
            });
        }
    }
    Ok(checked)
}
