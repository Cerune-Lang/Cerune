//! Check each integer operation in its own width before evaluating it.
//! Short-circuiting keeps the checks themselves in range.
use super::*;
use BinaryOp::*;
use LogicalOp::{And, Or};

// Image readers compare operations and operands using temporary node IDs.
pub(in crate::ir) fn integer_checks(
    op: BinaryOp,
    a: &Parameter,
    b: &Parameter,
    span: Span,
) -> Vec<(Expr, FailureCode)> {
    let mut checks = Vec::new();
    let Ok(()) = Lowerer::default().emit_integer_checks(op, a, b, span, |_, test, code| {
        checks.push((test, code));
        Ok::<_, std::convert::Infallible>(())
    });
    checks
}

impl Lowerer {
    pub(super) fn guard_integer_binary(
        &mut self,
        op: BinaryOp,
        a: &Parameter,
        b: &Parameter,
        site: (NodeId, Span),
        capture: &Capture<'_>,
        body: &mut Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        self.emit_integer_checks(op, a, b, site.1, |lowerer, test, code| {
            lowerer.return_if_failure(test, code, site, capture, body)
        })
    }

    // Lowering assigns node IDs to each failure branch before it builds the
    // next test. Emit one check at a time to preserve that order.
    fn emit_integer_checks<E>(
        &mut self,
        op: BinaryOp,
        a: &Parameter,
        b: &Parameter,
        span: Span,
        mut emit: impl FnMut(&mut Self, Expr, FailureCode) -> Result<(), E>,
    ) -> Result<(), E> {
        let Type::Integer(ty) = a.ty else {
            return Ok(());
        };
        if b.ty != a.ty {
            return Ok(());
        }
        let (min, max) = (ty.minimum(), ty.maximum());
        let overflow = match op {
            Add if !ty.is_signed() => self.crosses_limit(a, Greater, max, Subtract, b, span),
            Subtract if !ty.is_signed() => {
                let left = self.var(a, span);
                let right = self.var(b, span);
                self.binary(Type::Bool, Less, left, right, span)
            }
            Add | Subtract => {
                // For b > 0, addition can only exceed MAX and subtraction can
                // only fall below MIN. For b < 0, the two limits swap.
                let positive = self.compare_integer(b, Greater, 0, span);
                let negative = self.compare_integer(b, Less, 0, span);
                let (pos_limit, neg_limit) = if op == Add {
                    (
                        self.crosses_limit(a, Greater, max, Subtract, b, span),
                        self.crosses_limit(a, Less, min, Subtract, b, span),
                    )
                } else {
                    (
                        self.crosses_limit(a, Less, min, Add, b, span),
                        self.crosses_limit(a, Greater, max, Add, b, span),
                    )
                };
                let pos = self.combine_checks(And, positive, pos_limit, span);
                let neg = self.combine_checks(And, negative, neg_limit, span);
                self.combine_checks(Or, pos, neg, span)
            }
            Multiply => {
                let positive = self.compare_integer(b, Greater, 0, span);
                let high = self.crosses_limit(a, Greater, max, Divide, b, span);
                if ty.is_signed() {
                    let low = self.crosses_limit(a, Less, min, Divide, b, span);
                    let outside = self.combine_checks(Or, high, low, span);
                    let pos = self.combine_checks(And, positive, outside, span);

                    // A negative divisor reverses the comparisons. For b == -1
                    // only MIN overflows, caught by a < MAX / b. Never form MIN / -1.
                    let negative = self.compare_integer(b, Less, 0, span);
                    let low = self.crosses_limit(a, Less, max, Divide, b, span);
                    let below_minus_one = self.compare_integer(b, Less, -1, span);
                    let high = self.crosses_limit(a, Greater, min, Divide, b, span);
                    let high = self.combine_checks(And, below_minus_one, high, span);
                    let outside = self.combine_checks(Or, low, high, span);
                    let neg = self.combine_checks(And, negative, outside, span);
                    self.combine_checks(Or, pos, neg, span)
                } else {
                    self.combine_checks(And, positive, high, span)
                }
            }
            Divide | Remainder => {
                let zero = self.equals_integer(b, 0, span);
                let code = if op == Divide {
                    FailureCode::DivisionByZero
                } else {
                    FailureCode::RemainderByZero
                };
                emit(self, zero, code)?;
                if op == Divide && ty.is_signed() {
                    let lowest = self.equals_integer(a, min, span);
                    let minus_one = self.equals_integer(b, -1, span);
                    let overflow = self.combine_checks(And, lowest, minus_one, span);
                    emit(self, overflow, FailureCode::DivisionOverflow)?;
                }
                return Ok(());
            }
            ShiftLeft | ShiftRight => {
                let too_large =
                    self.compare_integer(b, GreaterEqual, i128::from(ty.bit_width()), span);
                let invalid = if ty.is_signed() {
                    let negative = self.compare_integer(b, Less, 0, span);
                    self.combine_checks(Or, negative, too_large, span)
                } else {
                    too_large
                };
                emit(self, invalid, FailureCode::InvalidShiftCount)?;
                if op == ShiftRight {
                    return Ok(());
                }
                // The smallest signed value is a power of two in magnitude.
                let high = self.crosses_limit(a, Greater, max, ShiftRight, b, span);
                if ty.is_signed() {
                    let low = self.crosses_limit(a, Less, min, ShiftRight, b, span);
                    self.combine_checks(Or, low, high, span)
                } else {
                    high
                }
            }
            BitAnd | BitOr | BitXor | Wrapping(_) | Equal | NotEqual | Less | LessEqual
            | Greater | GreaterEqual => return Ok(()),
        };
        emit(self, overflow, FailureCode::IntegerOverflow)
    }

    // Build a comparison such as a > MAX - b using the already evaluated operands.
    fn crosses_limit(
        &mut self,
        a: &Parameter,
        comparison: BinaryOp,
        limit: i128,
        operation: BinaryOp,
        b: &Parameter,
        span: Span,
    ) -> Expr {
        let literal = self.expr(b.ty.clone(), ExprKind::Integer(limit), span);
        let right = self.var(b, span);
        let bound = self.binary(b.ty.clone(), operation, literal, right, span);
        let left = self.var(a, span);
        self.binary(Type::Bool, comparison, left, bound, span)
    }
}
