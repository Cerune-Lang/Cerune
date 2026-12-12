//! Array reads in an attempt use the same index expression and source site as ordinary reads.
use super::*;

pub(super) fn integer_or_fixed_array(ty: &Type) -> bool {
    match ty {
        Type::Integer(_) => true,
        Type::Array { element, .. } => integer_or_fixed_array(element),
        _ => false,
    }
}

impl Lowerer {
    pub(super) fn protected_array(
        &mut self,
        mut array: Expr,
        capture: &Capture<'_>,
        body: &mut Vec<Statement>,
    ) -> Result<Expr, Diagnostic> {
        match &mut array.kind {
            ExprKind::Variable { .. } | ExprKind::Constant { .. } => {}
            ExprKind::Index { .. } => return self.protected_index(array, capture, body),
            ExprKind::Array(items) if integer_or_fixed_array(&array.ty) => {
                for item in items {
                    self.lower_statement_value(item, capture, body)?;
                    let slot = self.capture_operand(item.clone(), body);
                    *item = self.var(&slot, item.span);
                }
            }
            ExprKind::ArrayCopy { value, range: None } => {
                **value = self.protected_array((**value).clone(), capture, body)?;
            }
            _ => {
                return Err(Diagnostic::new(
                    "unsupported array expression in attempt",
                    array.span,
                ));
            }
        }
        Ok(array)
    }

    pub(super) fn protected_index(
        &mut self,
        mut read: Expr,
        capture: &Capture<'_>,
        body: &mut Vec<Statement>,
    ) -> Result<Expr, Diagnostic> {
        let ExprKind::Index { base, index } = read.kind else {
            unreachable!()
        };
        let span = read.span;
        let first_step = body.len();
        let base = self.protected_array(*base, capture, body)?;
        // Existing storage stays live through the read. A temporary such as array_copy
        // instead needs its own owner, including when the index returns an error.
        let borrowed = matches!(
            base.kind,
            ExprKind::Variable { .. } | ExprKind::Constant { .. } | ExprKind::Index { .. }
        );
        let source = self.bind_operand(base, borrowed, body);
        let index = self.protected_integer(*index, capture, body)?;
        let position = self.capture_operand(index, body);
        let subscript = self.var(&position, span);
        let zero = self.int(0, span);
        let negative = self.binary(Type::Bool, BinaryOp::Less, subscript, zero, span);
        let subscript = self.var(&position, span);
        let length = self.length(&source, span);
        let past_end = self.binary(Type::Bool, BinaryOp::GreaterEqual, subscript, length, span);
        let outside = self.expr(
            Type::Bool,
            ExprKind::Logical {
                op: LogicalOp::Or,
                left: Box::new(negative),
                right: Box::new(past_end),
            },
            span,
        );
        self.return_if_failure(
            outside,
            FailureCode::ArrayIndexOutOfBounds,
            (read.id, span),
            capture,
            body,
        )?;
        read.kind = ExprKind::Index {
            base: Box::new(self.var(&source, span)),
            index: Box::new(self.var(&position, span)),
        };
        // Ownership lowering releases locals when a branch ends. Finish the read
        // in that scope so the next operand can reuse the temporary's storage.
        if matches!(read.ty, Type::Integer(_))
            && body[first_step..].iter().any(|step| {
                matches!(
                    step.kind,
                    StatementKind::Binding {
                        borrowed: false,
                        ty: Type::DynamicArray { .. },
                        ..
                    }
                )
            })
        {
            let mut steps = body.split_off(first_step);
            let zero = self.expr(read.ty.clone(), ExprKind::Integer(0), span);
            let result = self.mutable_slot("$element", zero, body);
            steps.push(self.set_slot(&result, read));
            let condition = self.bool(true, span);
            body.push(self.stmt(
                StatementKind::If {
                    condition,
                    then_body: steps,
                    else_body: Vec::new(),
                },
                span,
            ));
            return Ok(self.var(&result, span));
        }
        Ok(read)
    }
}
