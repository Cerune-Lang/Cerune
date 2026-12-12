//! Lower a protected expression to guarded arithmetic and ordinary Result constructors.
use super::*;
use crate::{
    diagnostic::Diagnostic,
    runtime::{FailureCode, RuntimeFailure},
};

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
                    match self.capture_expression(arguments[0].clone(), template, e.span) {
                        Ok(kind) => e.kind = kind,
                        Err(error) => result = Err(error),
                    }
                }
            },
            &mut |_| {},
        );
        result
    }

    fn capture_expression(
        &mut self,
        mut value: Expr,
        template: &Expr,
        span: Span,
    ) -> Result<ExprKind, Diagnostic> {
        if !matches!(value.ty, Type::Integer(_)) {
            return Err(Diagnostic::new(
                "attempt currently requires an integer expression",
                value.span,
            ));
        }
        let (parameters, captures) = self.capture_parameters(&mut value, None);
        let arguments = captures.iter().map(|p| self.var(p, p.span)).collect();
        let mut body = Vec::new();
        let value = self.protected_integer(value, template, &mut body)?;
        let success = self.capture_result(template, Ok(value))?;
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

    fn protected_integer(
        &mut self,
        mut value: Expr,
        template: &Expr,
        body: &mut Vec<Statement>,
    ) -> Result<Expr, Diagnostic> {
        let span = value.span;
        let site = (value.id, span);
        let Type::Integer(ty) = value.ty else {
            return Err(Diagnostic::new(
                "expected an integer operand in attempt",
                span,
            ));
        };
        match value.kind {
            ExprKind::Variable { .. } | ExprKind::Integer(_) | ExprKind::Constant { .. } => {
                return Ok(value);
            }
            ExprKind::Unary {
                op: UnaryOp::Negate,
                value: child,
            } => {
                let child = self.protected_integer(*child, template, body)?;
                let operand = self.capture_operand(child, body);
                let min = self.equals_integer(&operand, ty.minimum(), span);
                self.return_if_failure(min, FailureCode::IntegerOverflow, site, template, body)?;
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
                let left = self.protected_integer(*left, template, body)?;
                let a = self.capture_operand(left, body);
                let right = self.protected_integer(*right, template, body)?;
                let b = self.capture_operand(right, body);
                let zero = self.equals_integer(&b, 0, span);
                let code = if op == BinaryOp::Divide {
                    FailureCode::DivisionByZero
                } else {
                    FailureCode::RemainderByZero
                };
                self.return_if_failure(zero, code, site, template, body)?;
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
                        template,
                        body,
                    )?;
                }
                value.kind = ExprKind::Binary {
                    op,
                    left: Box::new(self.var(&a, span)),
                    right: Box::new(self.var(&b, span)),
                };
            }
            _ => {
                return Err(Diagnostic::new(
                    "attempt currently supports integer values, negation, division and remainder",
                    span,
                ));
            }
        }
        Ok(value)
    }

    fn capture_operand(&mut self, value: Expr, body: &mut Vec<Statement>) -> Parameter {
        let span = value.span;
        let p = self.param("$operand", value.ty.clone(), span);
        body.push(self.stmt(
            StatementKind::Binding {
                borrowed: false,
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

    fn equals_integer(&mut self, p: &Parameter, n: i128, span: Span) -> Expr {
        let value = self.var(p, span);
        let literal = self.expr(p.ty.clone(), ExprKind::Integer(n), span);
        self.binary(Type::Bool, BinaryOp::Equal, value, literal, span)
    }

    fn return_if_failure(
        &mut self,
        condition: Expr,
        code: FailureCode,
        site: (NodeId, Span),
        template: &Expr,
        body: &mut Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        let (node_id, span) = site;
        let error = self.capture_result(
            template,
            Err(RuntimeFailure {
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
        outcome: Result<Expr, RuntimeFailure>,
    ) -> Result<Expr, Diagnostic> {
        let span = match &outcome {
            Ok(value) => value.span,
            Err(failure) => failure.span,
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
        match outcome {
            Ok(value) => ok.value = value,
            Err(failure) => {
                ok.value.kind = ExprKind::Integer(0);
                tag.value.kind = ExprKind::Integer(1);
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
