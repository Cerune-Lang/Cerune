//! Lower a protected expression to guarded arithmetic and ordinary Result constructors.
use super::*;
use crate::{
    diagnostic::Diagnostic,
    runtime::{FailureCode, RuntimeFailure},
};

mod arrays;
mod calls;
mod conditions;
mod conversions;
use calls::ProtectedCalls;

struct Capture<'a> {
    template: &'a Expr,
    calls: &'a ProtectedCalls,
    mode: Option<&'a Parameter>,
}

enum CapturedValue {
    Success(Expr),
    Failure(RuntimeFailure),
    Forward(Expr),
}

fn numeric_zero(ty: &Type) -> ExprKind {
    match ty {
        Type::Integer(_) => ExprKind::Integer(0),
        Type::F32 | Type::F64 => ExprKind::Float { text: "0.0".into() },
        _ => unreachable!("attempt requires a numeric result"),
    }
}

impl Lowerer {
    pub(super) fn lower_attempts(&mut self, program: &mut Program) -> Result<(), Diagnostic> {
        let mut templates = std::collections::HashMap::new();
        for function in &program.function_definitions {
            if function
                .generic_origin
                .as_ref()
                .is_some_and(|g| g.template == crate::modules::RUNTIME_ATTEMPT)
            {
                let [
                    Statement {
                        kind:
                            StatementKind::Return {
                                value: Some(template),
                            },
                        ..
                    },
                ] = function.body.as_slice()
                else {
                    return Err(Diagnostic::new(
                        "invalid std:runtime result constructor",
                        function.span,
                    ));
                };
                templates.insert(function.id, template.clone());
            }
        }
        if templates.is_empty() {
            return Ok(());
        }
        let calls = self.plan_protected_calls(program, &templates)?;
        let mut result = Ok(());
        visit_program(
            program,
            &mut |e| {
                if result.is_ok()
                    && let ExprKind::Call {
                        function_id,
                        arguments,
                        ..
                    } = &e.kind
                    && let Some(template) = templates.get(function_id)
                {
                    match self.capture_expression(
                        arguments[0].clone(),
                        template,
                        e.span,
                        &calls,
                        None,
                    ) {
                        Ok(kind) => e.kind = kind,
                        Err(error) => result = Err(error),
                    }
                }
            },
            &mut |_| {},
        );
        result?;
        self.lower_protected_calls(program, &calls)
    }

    fn capture_expression(
        &mut self,
        mut value: Expr,
        template: &Expr,
        span: Span,
        calls: &ProtectedCalls,
        mode: Option<&Parameter>,
    ) -> Result<ExprKind, Diagnostic> {
        if !matches!(value.ty, Type::Integer(_) | Type::F32 | Type::F64) {
            return Err(Diagnostic::new(
                "attempt currently requires an integer or floating-point expression",
                value.span,
            ));
        }
        let (mut parameters, captures) = self.capture_parameters(&mut value, None);
        let mut arguments: Vec<_> = captures.iter().map(|p| self.var(p, p.span)).collect();
        let local_mode = mode.map(|flag| {
            let local = self.param("$capture", Type::Bool, span);
            parameters.push(local.clone());
            arguments.push(self.var(flag, span));
            local
        });
        let capture = Capture {
            template,
            calls,
            mode: local_mode.as_ref(),
        };
        let mut body = Vec::new();
        let value = self.protected_number(value, &capture, &mut body)?;
        let success = self.capture_result(template, CapturedValue::Success(value))?;
        body.push(self.ret(success, span));
        let id = FunctionId(self.base + self.functions.len());
        let name = format!("$attempt{}", id.0);
        self.functions.push(FunctionDefinition {
            lowering: Some(LoweringKind::StopCapture),
            generic_origin: None,
            id,
            name: name.clone(),
            parameters,
            return_type: ReturnType::Value(template.ty.clone()),
            body,
            span,
        });
        Ok(ExprKind::Call {
            function_id: id,
            function_name: name,
            arguments,
        })
    }

    fn protected_number(
        &mut self,
        mut value: Expr,
        capture: &Capture<'_>,
        body: &mut Vec<Statement>,
    ) -> Result<Expr, Diagnostic> {
        let span = value.span;
        let site = (value.id, span);
        let integer = match value.ty {
            Type::Integer(ty) => Some(ty),
            Type::F32 | Type::F64 => None,
            _ => {
                return Err(Diagnostic::new(
                    "expected a numeric operand in attempt",
                    span,
                ));
            }
        };
        match value.kind {
            ExprKind::Variable { .. }
            | ExprKind::Integer(_)
            | ExprKind::Float { .. }
            | ExprKind::Constant { .. } => {
                return Ok(value);
            }
            ExprKind::Index { .. } => return self.protected_index(value, capture, body),
            ExprKind::ArrayLength { value: array } => {
                let array = self.protected_array(*array, capture, body)?;
                value.kind = ExprKind::ArrayLength {
                    value: Box::new(array),
                };
            }
            ExprKind::ConvertNumeric {
                mode,
                from,
                to,
                syntax,
                value: child,
            } => {
                let child = self.protected_number(*child, capture, body)?;
                let operand = self.capture_operand(child, body);
                self.guard_conversion(&operand, (from, to, mode), site, capture, body)?;
                value.kind = ExprKind::ConvertNumeric {
                    mode,
                    from,
                    to,
                    syntax,
                    value: Box::new(self.var(&operand, span)),
                };
            }
            ExprKind::ConvertInteger {
                value: child,
                from,
                to,
                syntax,
            } => {
                let child = self.protected_number(*child, capture, body)?;
                let operand = self.capture_operand(child, body);
                // Compare in the original type. Only bounds inside its range can be crossed.
                for (op, limit, required) in [
                    (BinaryOp::Less, to.minimum(), from.minimum() < to.minimum()),
                    (
                        BinaryOp::Greater,
                        to.maximum(),
                        from.maximum() > to.maximum(),
                    ),
                ] {
                    if required {
                        let outside = self.compare_integer(&operand, op, limit, span);
                        self.return_if_failure(
                            outside,
                            FailureCode::IntegerConversionOutOfRange,
                            site,
                            capture,
                            body,
                        )?;
                    }
                }
                value.kind = ExprKind::ConvertInteger {
                    value: Box::new(self.var(&operand, span)),
                    from,
                    to,
                    syntax,
                };
            }
            ExprKind::Unary {
                op: UnaryOp::Negate,
                value: child,
            } => {
                let child = self.protected_number(*child, capture, body)?;
                let operand = self.capture_operand(child, body);
                if let Some(ty) = integer {
                    let min = self.equals_integer(&operand, ty.minimum(), span);
                    self.return_if_failure(min, FailureCode::IntegerOverflow, site, capture, body)?;
                }
                value.kind = ExprKind::Unary {
                    op: UnaryOp::Negate,
                    value: Box::new(self.var(&operand, span)),
                };
            }
            ExprKind::Binary {
                op: op @ (BinaryOp::Divide | BinaryOp::Remainder),
                left,
                right,
            } => {
                let left = self.protected_number(*left, capture, body)?;
                let a = self.capture_operand(left, body);
                let right = self.protected_number(*right, capture, body)?;
                let b = self.capture_operand(right, body);
                if let Some(ty) = integer {
                    let zero = self.equals_integer(&b, 0, span);
                    let code = if op == BinaryOp::Divide {
                        FailureCode::DivisionByZero
                    } else {
                        FailureCode::RemainderByZero
                    };
                    self.return_if_failure(zero, code, site, capture, body)?;
                    if op == BinaryOp::Divide && ty.is_signed() {
                        let min = self.equals_integer(&a, ty.minimum(), span);
                        let minus_one = self.equals_integer(&b, -1, span);
                        let overflow = self.expr(
                            Type::Bool,
                            ExprKind::Logical {
                                op: LogicalOp::And,
                                left: Box::new(min),
                                right: Box::new(minus_one),
                            },
                            span,
                        );
                        self.return_if_failure(
                            overflow,
                            FailureCode::DivisionOverflow,
                            site,
                            capture,
                            body,
                        )?;
                    }
                }
                value.kind = ExprKind::Binary {
                    op,
                    left: Box::new(self.var(&a, span)),
                    right: Box::new(self.var(&b, span)),
                };
            }
            ExprKind::Call {
                function_id,
                function_name,
                arguments,
            } => {
                let call = capture
                    .calls
                    .get(&function_id)
                    .ok_or_else(|| Diagnostic::new("missing protected callee", span))?;
                let mut values = Vec::with_capacity(arguments.len() + 1);
                for arg in arguments {
                    let evaluated = if matches!(arg.ty, Type::Array { .. }) {
                        self.protected_array(arg, capture, body)?
                    } else {
                        self.protected_number(arg, capture, body)?
                    };
                    let slot = self.capture_operand(evaluated, body);
                    values.push(self.var(&slot, span));
                }
                values.push(match capture.mode {
                    Some(flag) => self.var(flag, span),
                    None => self.bool(true, span),
                });
                value.ty = call.template.ty.clone();
                value.kind = ExprKind::Call {
                    function_id,
                    function_name,
                    arguments: values,
                };
                let outcome = self.capture_operand(value, body);
                return self.unpack_call(&outcome, capture, span, body);
            }
            _ => {
                return Err(Diagnostic::new(
                    "attempt currently supports numbers, calls, array reads, numeric conversions, negation, division and remainder",
                    span,
                ));
            }
        }
        Ok(value)
    }

    fn capture_operand(&mut self, value: Expr, body: &mut Vec<Statement>) -> Parameter {
        self.bind_operand(value, false, body)
    }

    fn bind_operand(
        &mut self,
        value: Expr,
        borrowed: bool,
        body: &mut Vec<Statement>,
    ) -> Parameter {
        let span = value.span;
        let p = self.param("$operand", value.ty.clone(), span);
        body.push(self.stmt(
            StatementKind::Binding {
                borrowed,
                id: p.id,
                mutable: false,
                name: p.name.clone(),
                ty: p.ty.clone(),
                value,
            },
            span,
        ));
        p
    }

    fn compare_integer(&mut self, input: &Parameter, op: BinaryOp, n: i128, span: Span) -> Expr {
        let x = self.var(input, span);
        let y = self.expr(input.ty.clone(), ExprKind::Integer(n), span);
        self.binary(Type::Bool, op, x, y, span)
    }

    fn equals_integer(&mut self, p: &Parameter, n: i128, span: Span) -> Expr {
        self.compare_integer(p, BinaryOp::Equal, n, span)
    }

    fn return_if_failure(
        &mut self,
        condition: Expr,
        code: FailureCode,
        site: (NodeId, Span),
        capture: &Capture<'_>,
        body: &mut Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        let (node_id, span) = site;
        let condition = if let Some(flag) = capture.mode {
            let active = self.var(flag, span);
            self.expr(
                Type::Bool,
                ExprKind::Logical {
                    op: LogicalOp::And,
                    left: Box::new(active),
                    right: Box::new(condition),
                },
                span,
            )
        } else {
            condition
        };
        let error = self.capture_result(
            capture.template,
            CapturedValue::Failure(RuntimeFailure {
                code,
                node_id,
                span,
            }),
        )?;
        let ret = self.ret(error, span);
        body.push(self.stmt(
            StatementKind::If {
                condition,
                then_body: vec![ret],
                else_body: vec![],
            },
            span,
        ));
        Ok(())
    }

    fn capture_result(
        &mut self,
        template: &Expr,
        outcome: CapturedValue,
    ) -> Result<Expr, Diagnostic> {
        let span = match &outcome {
            CapturedValue::Success(value) | CapturedValue::Forward(value) => value.span,
            CapturedValue::Failure(failure) => failure.span,
        };
        let mut result = template.clone();
        visit_expr(&mut result, &mut |e| {
            e.id = NodeId(self.node);
            self.node += 1;
            e.span = span;
            if let ExprKind::Construct { fields, .. } = &mut e.kind {
                for f in fields {
                    f.origin = FieldValueOrigin::Generated { span };
                }
            }
        });
        let ExprKind::Construct { fields, .. } = &mut result.kind else {
            return Err(Diagnostic::new("invalid std:runtime Result", span));
        };
        let [tag, ok, err] = fields.as_mut_slice() else {
            return Err(Diagnostic::new("invalid std:runtime Result fields", span));
        };
        if (tag.name.as_str(), ok.name.as_str(), err.name.as_str())
            != ("$tag", "$Ok$value", "$Err$error")
        {
            return Err(Diagnostic::new(
                "expected Result::Ok(value) and Result::Err(error)",
                span,
            ));
        }
        if !matches!(outcome, CapturedValue::Success(_)) {
            ok.value.kind = numeric_zero(&ok.value.ty);
            tag.value.kind = ExprKind::Integer(1);
        }
        match outcome {
            CapturedValue::Success(value) => ok.value = value,
            CapturedValue::Forward(stop) => {
                err.value = stop;
            }
            CapturedValue::Failure(failure) => {
                let ExprKind::Construct { fields, .. } = &mut err.value.kind else {
                    return Err(Diagnostic::new("invalid std:runtime Stop", span));
                };
                for f in fields {
                    f.value.kind = match f.name.as_str() {
                        "code" => ExprKind::String(failure.code.name().into()),
                        "node_id" => ExprKind::Integer(failure.node_id.0 as i128),
                        "source_id" => ExprKind::Integer(span.source_id().index() as i128),
                        "byte_start" => ExprKind::Integer(span.start() as i128),
                        "byte_end" => ExprKind::Integer(span.end() as i128),
                        _ => return Err(Diagnostic::new("unknown std:runtime Stop field", span)),
                    };
                }
            }
        }
        Ok(result)
    }
}
