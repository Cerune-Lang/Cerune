//! A protected call uses the original function and call site. Its hidden flag selects
//! whether checked arithmetic returns Err or issues the ordinary runtime stop.
use super::*;
use std::collections::{HashMap, HashSet, VecDeque};

pub(super) struct CallPlan {
    pub(super) template: Expr,
    mode: Parameter,
}
pub(super) type ProtectedCalls = HashMap<FunctionId, CallPlan>;

fn scalar_name(ty: &Type) -> &'static str {
    match ty {
        Type::Bool => "bool",
        _ => builder::numeric_type(ty).name(),
    }
}

impl Lowerer {
    pub(super) fn plan_protected_calls(
        &mut self,
        program: &mut Program,
        templates: &HashMap<FunctionId, Expr>,
    ) -> Result<ProtectedCalls, Diagnostic> {
        let mut queue = VecDeque::new();
        let mut seen = HashSet::new();
        let mut discover = |e: &mut Expr, queue: &mut VecDeque<FunctionId>| {
            if let ExprKind::Call { function_id, .. } = e.kind
                && seen.insert(function_id)
            {
                queue.push_back(function_id);
            }
        };
        visit_program(
            program,
            &mut |e| {
                if let ExprKind::Call {
                    function_id,
                    arguments,
                    ..
                } = &mut e.kind
                    && templates.contains_key(function_id)
                {
                    for arg in arguments {
                        visit_expr(arg, &mut |e| discover(e, &mut queue));
                    }
                }
            },
            &mut |_| {},
        );

        let first = templates.iter().min_by_key(|(id, _)| id.0).unwrap().1;
        let mut shapes = HashMap::new();
        for (id, template) in templates {
            let ty = &program.function_definitions[id.0].parameters[0].ty;
            shapes.insert(scalar_name(ty), template.clone());
        }
        let mut calls = HashMap::new();
        while let Some(id) = queue.pop_front() {
            let f = &mut program.function_definitions[id.0];
            if f.external.is_some() {
                return Err(Diagnostic::new(
                    "attempt requires a Cerune function body",
                    f.span,
                ));
            }
            let slice = f.lowering == Some(LoweringKind::SliceView);
            let (ty, shape) = match &f.return_type {
                ReturnType::Value(ty @ (Type::Bool | Type::Integer(_) | Type::F32 | Type::F64)) => {
                    (ty, scalar_name(ty))
                }
                // The range helper returns the two absolute endpoints after checking them.
                ReturnType::Value(ty @ Type::Array { .. }) if slice => (ty, "slice_window"),
                _ => {
                    return Err(Diagnostic::new(
                        "a protected callee must return a number or boolean",
                        f.span,
                    ));
                }
            };
            if (f.lowering.is_some() && !slice)
                || f.parameters.iter().any(|p| !arrays::scalar_or_fixed_array(&p.ty)
                    && !matches!(&p.ty, Type::DynamicArray { element } if p.borrow.is_some() && arrays::scalar_or_fixed_array(element)))
            {
                return Err(Diagnostic::new(
                    "a protected callee accepts numbers, booleans, fixed arrays and borrowed slices of these types",
                    f.span,
                ));
            }
            visit_body(&mut f.body, &mut |e| discover(e, &mut queue), &mut |_| {});
            let template = shapes
                .entry(shape)
                .or_insert_with(|| {
                    // A nested argument can return a different scalar type even when
                    // the source only names Result for the outer call.
                    let mut t = first.clone();
                    let ExprKind::Construct {
                        type_id,
                        type_name,
                        fields,
                        ..
                    } = &mut t.kind
                    else {
                        unreachable!()
                    };
                    let mut d = self.types[type_id.0].clone();
                    d.id = TypeId(self.types.len());
                    d.name = format!("$protected_result_{shape}");
                    d.generic_origin = None;
                    // Every internal result constructor supplies all three fields.
                    for field in &mut d.fields {
                        field.default = None;
                    }
                    d.fields[1].ty = ty.clone();
                    fields[1].value.ty = ty.clone();
                    *type_id = d.id;
                    type_name.clone_from(&d.name);
                    t.ty = Type::Named(d.id);
                    self.types.push(d.clone());
                    program.type_definitions.push(d);
                    t
                })
                .clone();
            let mode = self.param("$capture_failures", Type::Bool, f.span);
            calls.insert(id, CallPlan { template, mode });
        }
        Ok(calls)
    }

    pub(super) fn lower_protected_calls(
        &mut self,
        program: &mut Program,
        calls: &ProtectedCalls,
    ) -> Result<(), Diagnostic> {
        if calls.is_empty() {
            return Ok(());
        }
        let mut bodies = Vec::new();
        for f in &mut program.function_definitions {
            let Some(plan) = calls.get(&f.id) else {
                continue;
            };
            let mut body = std::mem::take(&mut f.body);
            let capture = Capture {
                template: &plan.template,
                calls,
                mode: Some(&plan.mode),
            };
            if f.lowering == Some(LoweringKind::SliceView) {
                self.protect_slice_view(&mut body, &capture)?;
            } else {
                self.lower_protected_body(&mut body, &capture)?;
            }
            f.parameters.push(plan.mode.clone());
            f.return_type = ReturnType::Value(plan.template.ty.clone());
            bodies.push((f.id, body));
        }

        // Adapt ordinary callers only. The protected function bodies above already
        // pass the active flag and propagate Err before evaluating the next operand.
        visit_program(
            program,
            &mut |e| {
                if let ExprKind::Call {
                    function_id,
                    arguments,
                    ..
                } = &mut e.kind
                    && let Some(plan) = calls.get(function_id)
                {
                    arguments.push(self.bool(false, e.span));
                    e.ty = plan.template.ty.clone();
                    let Type::Named(id) = e.ty else {
                        unreachable!()
                    };
                    let ok = self.types[id.0].fields[1].clone();
                    *e = self.field(e.clone(), id, &ok, e.span);
                }
            },
            &mut |_| {},
        );
        for (id, body) in bodies {
            program.function_definitions[id.0].body = body;
        }
        Ok(())
    }

    fn lower_protected_body(
        &mut self,
        body: &mut Vec<Statement>,
        capture: &Capture<'_>,
    ) -> Result<(), Diagnostic> {
        use StatementKind as S;
        for mut statement in std::mem::take(body) {
            match &mut statement.kind {
                S::Return { value: Some(value) } => {
                    let kind = self.capture_expression(
                        value.clone(),
                        capture.template,
                        value.span,
                        capture.calls,
                        capture.mode,
                    )?;
                    *value = self.expr(capture.template.ty.clone(), kind, value.span);
                }
                S::Binding { value, .. } | S::Print { value } => {
                    self.lower_statement_value(value, capture, body)?;
                }
                S::Assignment { target, value } => {
                    if !target.projections.is_empty() {
                        self.protected_target(target, statement.span, capture, body)?;
                    }
                    self.lower_statement_value(value, capture, body)?;
                }
                S::If {
                    branch,
                    condition,
                    then_body,
                    else_body,
                } => {
                    *branch = BranchOrigin::Protected(condition.id);
                    self.lower_statement_value(condition, capture, body)?;
                    self.lower_protected_body(then_body, capture)?;
                    self.lower_protected_body(else_body, capture)?;
                }
                S::While {
                    condition,
                    body: nested,
                } => {
                    self.lower_protected_body(nested, capture)?;
                    self.lower_loop_test(condition, nested, capture, Vec::new())?;
                }
                S::For {
                    initializer,
                    condition,
                    update,
                    body: nested,
                } => {
                    self.lower_header_value(initializer, capture, body)?;
                    let prefix = self.lower_for_update(update, capture, body)?;
                    self.lower_protected_body(nested, capture)?;
                    self.lower_loop_test(condition, nested, capture, prefix)?;
                }
                S::ArrayRangeCheck { .. } => {
                    self.guard_slice_check(&mut statement, capture, body)?;
                }
                S::Flush | S::Break | S::Continue => {}
                _ => {
                    return Err(Diagnostic::new(
                        "unsupported statement in a function called by attempt",
                        statement.span,
                    ));
                }
            }
            body.push(statement);
        }
        Ok(())
    }

    pub(super) fn unpack_call(
        &mut self,
        outcome: &Parameter,
        capture: &Capture<'_>,
        span: Span,
        body: &mut Vec<Statement>,
    ) -> Result<Expr, Diagnostic> {
        let Type::Named(id) = outcome.ty else {
            unreachable!()
        };
        let [tag, ok, error] = self.types[id.0].fields.as_slice() else {
            return Err(Diagnostic::new("invalid protected call result", span));
        };
        let (tag, ok, error) = (tag.clone(), ok.clone(), error.clone());
        let result = self.var(outcome, span);
        let actual_tag = self.field(result, id, &tag, span);
        let err_tag = self.int(1, span);
        let failed = self.binary(Type::Bool, BinaryOp::Equal, actual_tag, err_tag, span);
        let result = self.var(outcome, span);
        let forwarded = if capture.template.ty == outcome.ty {
            result
        } else {
            let stop = self.field(result, id, &error, span);
            self.capture_result(capture.template, CapturedValue::Forward(stop))?
        };
        let ret = self.ret(forwarded, span);
        body.push(self.stmt(
            StatementKind::If {
                branch: BranchOrigin::Check,
                condition: failed,
                then_body: vec![ret],
                else_body: vec![],
            },
            span,
        ));
        let result = self.var(outcome, span);
        Ok(self.field(result, id, &ok, span))
    }
}
