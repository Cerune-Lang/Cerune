//! Lower fallible comparisons in the order in which their operands are needed.
use super::*;

impl Lowerer {
    pub(super) fn lower_statement_value(
        &mut self,
        value: &mut Expr,
        capture: &Capture<'_>,
        preceding: &mut Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        use ExprKind as E;
        if matches!(value.ty, Type::Integer(_) | Type::F32 | Type::F64) {
            *value = self.protected_number(value.clone(), capture, preceding)?;
            return Ok(());
        }
        if matches!(value.ty, Type::Array { .. } | Type::DynamicArray { .. }) {
            *value = self.protected_array(value.clone(), capture, preceding)?;
            return Ok(());
        }
        let span = value.span;
        match &mut value.kind {
            E::Variable { .. } | E::Constant { .. } | E::Boolean(_) | E::String(_) => {}
            E::Conditional { .. } if value.ty == Type::Bool => {
                *value = self.protected_choice(value.clone(), capture, preceding)?;
            }
            E::Call { .. } if value.ty == Type::Bool => {
                *value = self.protected_call(value.clone(), capture, preceding)?;
            }
            E::Index { .. } if value.ty == Type::Bool => {
                *value = self.protected_index(value.clone(), capture, preceding)?;
            }
            E::Unary {
                op: UnaryOp::Not,
                value,
            } => {
                self.lower_statement_value(value, capture, preceding)?;
            }
            E::Binary {
                op:
                    BinaryOp::Equal
                    | BinaryOp::NotEqual
                    | BinaryOp::Less
                    | BinaryOp::LessEqual
                    | BinaryOp::Greater
                    | BinaryOp::GreaterEqual,
                left,
                right,
            } => {
                self.lower_statement_value(left, capture, preceding)?;
                let mut right_steps = Vec::new();
                self.lower_statement_value(right, capture, &mut right_steps)?;
                if !right_steps.is_empty() {
                    // Finish the left operand before any call or check on the right.
                    let first = self.capture_operand((**left).clone(), preceding);
                    **left = self.var(&first, left.span);
                    preceding.extend(right_steps);
                }
            }
            E::Logical { op, left, right } => {
                self.lower_statement_value(left, capture, preceding)?;
                let mut right_steps = Vec::new();
                self.lower_statement_value(right, capture, &mut right_steps)?;
                if !right_steps.is_empty() {
                    let result = self.mutable_slot("$decision", (**left).clone(), preceding);
                    let condition = self.var(&result, left.span);
                    right_steps.push(self.set_slot(&result, (**right).clone()));
                    let (then_body, else_body) = match op {
                        LogicalOp::And => (right_steps, Vec::new()),
                        LogicalOp::Or => (Vec::new(), right_steps),
                    };
                    preceding.push(self.stmt(
                        StatementKind::If {
                            branch: BranchOrigin::Check,
                            condition,
                            then_body,
                            else_body,
                        },
                        span,
                    ));
                    value.kind = ExprKind::Variable {
                        id: result.id,
                        name: result.name,
                    };
                }
            }
            _ => {
                return Err(Diagnostic::new(
                    "unsupported expression in a function called by attempt",
                    span,
                ));
            }
        }
        Ok(())
    }

    // A failed check returns from the protected expression. Keep each check and
    // call inside the arm that requests it, including nested choices in operands.
    pub(super) fn protected_choice(
        &mut self,
        mut value: Expr,
        capture: &Capture<'_>,
        preceding: &mut Vec<Statement>,
    ) -> Result<Expr, Diagnostic> {
        let ExprKind::Conditional {
            mut condition,
            then_value,
            else_value,
            syntax,
        } = value.kind
        else {
            unreachable!()
        };
        let branch = match syntax {
            crate::source::SelectionSyntax::If => BranchOrigin::Protected(condition.id),
            crate::source::SelectionSyntax::Match => BranchOrigin::Check,
        };
        self.lower_statement_value(&mut condition, capture, preceding)?;
        let zero = self.expr(value.ty.clone(), scalar_zero(&value.ty), value.span);
        let result = self.mutable_slot("$choice", zero, preceding);
        let mut arm = |mut operand: Expr| -> Result<_, Diagnostic> {
            let mut body = Vec::new();
            self.lower_statement_value(&mut operand, capture, &mut body)?;
            body.push(self.set_slot(&result, operand));
            Ok(body)
        };
        let then_body = arm(*then_value)?;
        let else_body = arm(*else_value)?;
        preceding.push(self.stmt(
            StatementKind::If {
                branch,
                condition: *condition,
                then_body,
                else_body,
            },
            value.span,
        ));
        value.kind = ExprKind::Variable {
            id: result.id,
            name: result.name,
        };
        Ok(value)
    }

    pub(super) fn lower_loop_test(
        &mut self,
        condition: &mut Expr,
        body: &mut Vec<Statement>,
        capture: &Capture<'_>,
        mut prefix: Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        self.lower_statement_value(condition, capture, &mut prefix)?;
        if !prefix.is_empty() {
            // A continue must evaluate these checks again, including on the final test.
            let span = condition.span;
            let test = std::mem::replace(condition, self.bool(true, span));
            let exit = self.stmt(StatementKind::Break, span);
            prefix.push(self.stmt(
                StatementKind::If {
                    branch: BranchOrigin::Check,
                    condition: test,
                    then_body: vec![],
                    else_body: vec![exit],
                },
                span,
            ));
            prefix.append(body);
            *body = prefix;
        }
        Ok(())
    }

    pub(super) fn lower_for_update(
        &mut self,
        update: &mut Statement,
        capture: &Capture<'_>,
        preceding: &mut Vec<Statement>,
    ) -> Result<Vec<Statement>, Diagnostic> {
        let mut steps = Vec::new();
        self.lower_header_value(update, capture, &mut steps)?;
        if steps.is_empty() {
            return Ok(Vec::new());
        }
        // Each back edge (including continue) arms the update. Break skips it.
        let span = update.span;
        let initial = self.bool(false, span);
        let armed = self.mutable_slot("$decision", initial, preceding);
        let enabled = self.bool(true, span);
        steps.push(std::mem::replace(update, self.set_slot(&armed, enabled)));
        let condition = self.var(&armed, span);
        Ok(vec![self.stmt(
            StatementKind::If {
                branch: BranchOrigin::Check,
                condition,
                then_body: steps,
                else_body: vec![],
            },
            span,
        )])
    }

    pub(super) fn lower_header_value(
        &mut self,
        statement: &mut Statement,
        capture: &Capture<'_>,
        steps: &mut Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        let value = match &mut statement.kind {
            StatementKind::Binding { value, .. } => value,
            StatementKind::Assignment { target, value } if target.projections.is_empty() => value,
            _ => {
                return Err(Diagnostic::new(
                    "unsupported for header in a function called by attempt",
                    statement.span,
                ));
            }
        };
        self.lower_statement_value(value, capture, steps)
    }

    pub(super) fn mutable_slot(
        &mut self,
        name: &str,
        value: Expr,
        body: &mut Vec<Statement>,
    ) -> Parameter {
        let span = value.span;
        let slot = self.param(name, value.ty.clone(), span);
        body.push(self.stmt(
            StatementKind::Binding {
                borrowed: false,
                id: slot.id,
                mutable: true,
                name: slot.name.clone(),
                ty: slot.ty.clone(),
                value,
            },
            span,
        ));
        slot
    }

    pub(super) fn set_slot(&mut self, slot: &Parameter, value: Expr) -> Statement {
        let span = value.span;
        self.stmt(
            StatementKind::Assignment {
                target: AssignmentTarget {
                    id: slot.id,
                    name: slot.name.clone(),
                    root_ty: slot.ty.clone(),
                    projections: Vec::new(),
                    ty: slot.ty.clone(),
                },
                value,
            },
            span,
        )
    }
}
