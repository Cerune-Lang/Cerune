//! Evaluate array subscripts once and report the first invalid access.
use super::*;

// The image readers rebuild the predicate from the operands of the saved access.
pub(in crate::ir) fn index_check(
    array: &Parameter,
    index: &Parameter,
    span: Span,
) -> (Expr, FailureCode) {
    (
        Lowerer::default().index_outside(array, index, span),
        FailureCode::ArrayIndexOutOfBounds,
    )
}

pub(in crate::ir) fn slice_check(
    length: &Parameter,
    start: &Parameter,
    end: Option<&Parameter>,
    span: Span,
) -> (Expr, FailureCode) {
    Lowerer::default().slice_outside(length, start, end, span)
}

pub(super) fn named_backing(mut source: &Expr) -> bool {
    while let ExprKind::FieldAccess { base, .. } = &source.kind {
        source = base;
    }
    matches!(
        source.kind,
        ExprKind::Variable { .. } | ExprKind::BorrowFixed { .. }
    )
}

pub(super) fn scalar_or_fixed_array(ty: &Type) -> bool {
    match ty {
        Type::Bool | Type::Integer(_) | Type::F32 | Type::F64 => true,
        Type::Array { element, .. } => scalar_or_fixed_array(element),
        _ => false,
    }
}

impl Lowerer {
    // SliceView checks the relative bounds before adding the parent offset. Keep the
    // original check (and its NodeId) on ordinary calls. Once checked, the absolute
    // offset is at most the length of the backing array.
    pub(super) fn protect_slice_view(
        &mut self,
        body: &mut Vec<Statement>,
        capture: &Capture<'_>,
    ) -> Result<(), Diagnostic> {
        let mut original = std::mem::take(body);
        let [check, result] = original.as_mut_slice() else {
            return Err(Diagnostic::new(
                "expected a checked slice view",
                capture.template.span,
            ));
        };
        self.guard_slice_check(check, capture, body)?;
        let StatementKind::Return { value: Some(value) } = &mut result.kind else {
            return Err(Diagnostic::new(
                "expected slice offset or range",
                result.span,
            ));
        };
        *value = self.capture_result(capture.template, CapturedValue::Success(value.clone()))?;
        body.append(&mut original);
        Ok(())
    }

    pub(super) fn guard_slice_check(
        &mut self,
        check: &mut Statement,
        capture: &Capture<'_>,
        body: &mut Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        let span = check.span;
        let (length, start, end) = match &mut check.kind {
            StatementKind::ArrayRangeCheck { length, start, end } => (length, start, Some(end)),
            StatementKind::ArrayIndexCheck { length, index } => (length, index, None),
            _ => return Err(Diagnostic::new("expected a slice bounds check", span)),
        };
        // Bind once, in the same order as the original check. Both paths use the slots.
        let mut bind = |value: &mut Expr| {
            let slot = self.capture_operand(value.clone(), body);
            *value = self.var(&slot, value.span);
            slot
        };
        let length = bind(length);
        let start = bind(start);
        let end = end.map(bind);
        let (outside, code) = self.slice_outside(&length, &start, end.as_ref(), span);
        self.return_if_failure(outside, code, (check.id, span), capture, body)
    }

    fn slice_outside(
        &mut self,
        length: &Parameter,
        start: &Parameter,
        end: Option<&Parameter>,
        span: Span,
    ) -> (Expr, FailureCode) {
        let negative = self.compare_integer(start, BinaryOp::Less, 0, span);
        let first = self.var(start, span);
        let limit = self.var(length, span);
        let (invalid, code) = if let Some(end) = end {
            let last = self.var(end, span);
            let reversed = self.binary(Type::Bool, BinaryOp::Greater, first, last, span);
            let last = self.var(end, span);
            let past = self.binary(Type::Bool, BinaryOp::Greater, last, limit, span);
            (
                self.combine_checks(LogicalOp::Or, reversed, past, span),
                FailureCode::ArrayRangeOutOfBounds,
            )
        } else {
            (
                self.binary(Type::Bool, BinaryOp::GreaterEqual, first, limit, span),
                FailureCode::ArrayIndexOutOfBounds,
            )
        };
        (
            self.combine_checks(LogicalOp::Or, negative, invalid, span),
            code,
        )
    }

    pub(super) fn protected_array(
        &mut self,
        mut array: Expr,
        capture: &Capture<'_>,
        body: &mut Vec<Statement>,
    ) -> Result<Expr, Diagnostic> {
        if named_backing(&array) {
            return Ok(array);
        }
        match &mut array.kind {
            ExprKind::Constant { .. } => {}
            ExprKind::Call { .. } => return self.protected_call(array, capture, body),
            ExprKind::Index { .. } => return self.protected_index(array, capture, body),
            ExprKind::FieldAccess { base, .. } if base.indexed_path() => {
                **base = self.protected_array((**base).clone(), capture, body)?;
            }
            ExprKind::Array(items) if scalar_or_fixed_array(&array.ty) => {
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
        let borrowed = named_backing(&base)
            || base.indexed_path()
            || matches!(base.kind, ExprKind::Constant { .. });
        let source = self.bind_operand(base, borrowed, body);
        let index = self.protected_number(*index, capture, body)?;
        let position = self.capture_operand(index, body);
        let outside = self.index_outside(&source, &position, span);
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
        if matches!(
            read.ty,
            Type::Bool | Type::Integer(_) | Type::F32 | Type::F64
        ) && body[first_step..].iter().any(|step| {
            matches!(
                step.kind,
                StatementKind::Binding {
                    borrowed: false,
                    ty: Type::DynamicArray { .. },
                    ..
                }
            )
        }) {
            let mut steps = body.split_off(first_step);
            let zero = self.expr(read.ty.clone(), scalar_zero(&read.ty), span);
            let result = self.mutable_slot("$element", zero, body);
            steps.push(self.set_slot(&result, read));
            let condition = self.bool(true, span);
            body.push(self.stmt(
                StatementKind::If {
                    branch: BranchOrigin::Check,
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

    fn index_outside(&mut self, source: &Parameter, position: &Parameter, span: Span) -> Expr {
        let subscript = self.var(position, span);
        let zero = self.int(0, span);
        let negative = self.binary(Type::Bool, BinaryOp::Less, subscript, zero, span);
        let subscript = self.var(position, span);
        let length = self.length(source, span);
        let past_end = self.binary(Type::Bool, BinaryOp::GreaterEqual, subscript, length, span);
        self.expr(
            Type::Bool,
            ExprKind::Logical {
                op: LogicalOp::Or,
                left: Box::new(negative),
                right: Box::new(past_end),
            },
            span,
        )
    }

    pub(super) fn protected_target(
        &mut self,
        target: &mut AssignmentTarget,
        span: Span,
        capture: &Capture<'_>,
        body: &mut Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        let mut source = Parameter {
            id: target.id,
            name: target.name.clone(),
            ty: target.root_ty.clone(),
            borrow: None,
            span,
        };
        let depth = target.projections.len();
        for (level, projection) in target.projections.iter_mut().enumerate() {
            let (AssignmentProjection::Index {
                index,
                element,
                span,
                ..
            }
            | AssignmentProjection::DynamicIndex {
                index,
                element,
                span,
            }) = projection;
            let span = *span;
            let evaluated = self.protected_number(index.clone(), capture, body)?;
            let position = self.capture_operand(evaluated, body);
            *index = self.var(&position, index.span);

            // The ordinary call checks this exact bracket before the next subscript
            // or RHS can run. A captured failure points at that same check.
            let length = self.length(&source, span);
            let subscript = self.var(&position, span);
            let check = self.stmt(
                StatementKind::ArrayIndexCheck {
                    length,
                    index: subscript,
                },
                span,
            );
            let outside = self.index_outside(&source, &position, span);
            let mut guarded = Vec::new();
            self.return_if_failure(
                outside,
                FailureCode::ArrayIndexOutOfBounds,
                (check.id, span),
                &Capture {
                    mode: None,
                    ..*capture
                },
                &mut guarded,
            )?;
            let condition = self.var(
                capture.mode.expect("assignment inside protected function"),
                span,
            );
            body.push(self.stmt(
                StatementKind::If {
                    branch: BranchOrigin::Check,
                    condition,
                    then_body: guarded,
                    else_body: vec![check],
                },
                span,
            ));

            if level + 1 < depth {
                let base = Box::new(self.var(&source, span));
                let index = Box::new(self.var(&position, span));
                let row = self.expr(element.clone(), ExprKind::Index { base, index }, span);
                source = self.bind_operand(row, true, body);
            }
        }
        Ok(())
    }
}
