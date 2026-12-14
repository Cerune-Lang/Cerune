//! Check each integer operation in its own width before evaluating it.
//! Short-circuiting keeps the checks themselves in range.
use super::*;
use BinaryOp::*;
use LogicalOp::{And, Or};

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
        let Type::Integer(ty) = a.ty else {
            unreachable!()
        };
        let (min, max) = (ty.minimum(), ty.maximum());
        let span = site.1;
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
                self.return_if_failure(zero, code, site, capture, body)?;
                if op == Divide && ty.is_signed() {
                    let lowest = self.equals_integer(a, min, span);
                    let minus_one = self.equals_integer(b, -1, span);
                    let overflow = self.combine_checks(And, lowest, minus_one, span);
                    self.return_if_failure(
                        overflow,
                        FailureCode::DivisionOverflow,
                        site,
                        capture,
                        body,
                    )?;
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
                self.return_if_failure(
                    invalid,
                    FailureCode::InvalidShiftCount,
                    site,
                    capture,
                    body,
                )?;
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
            BitAnd | BitOr | BitXor | Wrapping(_) => return Ok(()),
            _ => unreachable!("comparison results are boolean"),
        };
        self.return_if_failure(overflow, FailureCode::IntegerOverflow, site, capture, body)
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
