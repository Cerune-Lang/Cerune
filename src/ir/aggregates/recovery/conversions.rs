//! Use ordinary IR operations to check representability before the source conversion.
//! Only the source conversion can stop an ordinary call.
use super::*;
use crate::types::{ConversionMode, ConversionOverflow, NumericType, RoundingMode};

pub(in crate::ir) fn integer_conversion_checks(
    operand: &Parameter,
    to: IntegerType,
    span: Span,
) -> Vec<(Expr, FailureCode)> {
    let mut checks = Vec::new();
    let Ok(()) =
        Lowerer::default().emit_integer_conversion_checks(operand, to, span, |_, test, code| {
            checks.push((test, code));
            Ok::<_, std::convert::Infallible>(())
        });
    checks
}

// Use the same limits, signed-zero test and rounding rules in both image readers.
pub(in crate::ir) fn float_integer_checks(
    operand: &Parameter,
    to: IntegerType,
    mode: ConversionMode,
    span: Span,
) -> Vec<(Expr, FailureCode)> {
    let mut checks = Vec::new();
    let Ok(()) =
        Lowerer::default().emit_float_integer_checks(operand, to, mode, span, |_, test, code| {
            checks.push((test, code));
            Ok::<_, std::convert::Infallible>(())
        });
    checks
}

impl Lowerer {
    // Compare in the source type. Emit each reachable bound and its failure
    // branch before assigning node IDs to the next comparison.
    pub(super) fn emit_integer_conversion_checks<E>(
        &mut self,
        operand: &Parameter,
        to: IntegerType,
        span: Span,
        mut emit: impl FnMut(&mut Self, Expr, FailureCode) -> Result<(), E>,
    ) -> Result<(), E> {
        let Type::Integer(from) = operand.ty else {
            return Ok(());
        };
        for (op, limit, required) in [
            (BinaryOp::Less, to.minimum(), from.minimum() < to.minimum()),
            (
                BinaryOp::Greater,
                to.maximum(),
                from.maximum() > to.maximum(),
            ),
        ] {
            if required {
                let test = self.compare_integer(operand, op, limit, span);
                emit(self, test, FailureCode::IntegerConversionOutOfRange)?;
            }
        }
        Ok(())
    }

    pub(super) fn guard_conversion(
        &mut self,
        input: &Parameter,
        conversion: (NumericType, NumericType, ConversionMode),
        site: (NodeId, Span),
        capture: &Capture<'_>,
        body: &mut Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        use NumericType as N;
        let (from, to, mode) = conversion;
        if from == to || mode.saturates() {
            return Ok(());
        }
        let span = site.1;
        let mut checks = Vec::new();
        let active = Capture {
            mode: None,
            ..*capture
        };
        match (from, to) {
            (N::Integer(ty), _) => {
                let bits = if to == N::F32 {
                    f32::MANTISSA_DIGITS
                } else {
                    f64::MANTISSA_DIGITS
                };
                if u32::from(ty.bit_width()) <= bits {
                    return Ok(());
                }
                self.guard_significand(input, bits, site, &active, &mut checks)?;
            }
            (_, N::Integer(ty)) => {
                self.emit_float_integer_checks(input, ty, mode, span, |lowerer, test, code| {
                    lowerer.return_if_failure(test, code, site, &active, &mut checks)
                })?;
            }
            _ => {
                let a = self.var(input, span);
                let b = self.var(input, span);
                let nan = self.binary(Type::Bool, BinaryOp::NotEqual, a, b, span);
                self.return_if_failure(
                    nan,
                    FailureCode::ConversionNaN,
                    site,
                    &active,
                    &mut checks,
                )?;
                if to == N::F32 {
                    // Both infinities preserve their sign when changing width.
                    let infinite = self.nonfinite(input, span);
                    let mut finite = Vec::new();
                    let max = f64::from(f32::MAX);
                    let low = self.compare_float(input, BinaryOp::Less, -max, span);
                    let high = self.compare_float(input, BinaryOp::Greater, max, span);
                    let outside = self.combine_checks(LogicalOp::Or, low, high, span);
                    self.return_if_failure(
                        outside,
                        FailureCode::ConversionOutOfRange,
                        site,
                        &active,
                        &mut finite,
                    )?;
                    let inexact = self.loses_f32_precision(input, span, &mut finite);
                    self.return_if_failure(
                        inexact,
                        FailureCode::ConversionInexact,
                        site,
                        &active,
                        &mut finite,
                    )?;
                    checks.push(self.stmt(
                        StatementKind::If {
                            branch: BranchOrigin::Check,
                            condition: infinite,
                            then_body: vec![],
                            else_body: finite,
                        },
                        span,
                    ));
                }
            }
        }
        if let Some(flag) = capture.mode {
            let condition = self.var(flag, span);
            body.push(self.stmt(
                StatementKind::If {
                    branch: BranchOrigin::Check,
                    condition,
                    then_body: checks,
                    else_body: vec![],
                },
                span,
            ));
        } else {
            body.extend(checks);
        }
        Ok(())
    }

    fn guard_significand(
        &mut self,
        input: &Parameter,
        bits: u32,
        site: (NodeId, Span),
        capture: &Capture<'_>,
        checks: &mut Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        let span = site.1;
        // Removing a trailing zero preserves the significant bits. An odd
        // value that still exceeds the precision cannot be represented.
        let original = self.var(input, span);
        let n = self.mutable_slot("$significand", original, checks);
        let limit = 1i128 << bits;
        let large = self.compare_integer(&n, BinaryOp::Greater, limit, span);
        let condition = if matches!(input.ty, Type::Integer(ty) if ty.is_signed()) {
            let small = self.compare_integer(&n, BinaryOp::Less, -limit, span);
            self.combine_checks(LogicalOp::Or, small, large, span)
        } else {
            large
        };
        let mut steps = Vec::new();
        let x = self.var(&n, span);
        let two = self.expr(n.ty.clone(), ExprKind::Integer(2), span);
        let remainder = self.binary(n.ty.clone(), BinaryOp::Remainder, x, two, span);
        let zero = self.expr(n.ty.clone(), ExprKind::Integer(0), span);
        let odd = self.binary(Type::Bool, BinaryOp::NotEqual, remainder, zero, span);
        self.return_if_failure(
            odd,
            FailureCode::ConversionInexact,
            site,
            capture,
            &mut steps,
        )?;
        let x = self.var(&n, span);
        let two = self.expr(n.ty.clone(), ExprKind::Integer(2), span);
        let half = self.binary(n.ty.clone(), BinaryOp::Divide, x, two, span);
        steps.push(self.set_slot(&n, half));
        checks.push(self.stmt(
            StatementKind::While {
                condition,
                body: steps,
            },
            span,
        ));
        Ok(())
    }

    fn emit_float_integer_checks<E>(
        &mut self,
        input: &Parameter,
        ty: IntegerType,
        mode: ConversionMode,
        span: Span,
        mut emit: impl FnMut(&mut Self, Expr, FailureCode) -> Result<(), E>,
    ) -> Result<(), E> {
        let from = builder::numeric_type(&input.ty);
        let to = NumericType::Integer(ty);
        let nonfinite = self.nonfinite(input, span);
        emit(self, nonfinite, FailureCode::ConversionNotFinite)?;
        if mode == ConversionMode::Exact {
            let zero = self.compare_float(input, BinaryOp::Equal, 0.0, span);
            let one = self.float_literal(&input.ty, 1.0, span);
            let x = self.var(input, span);
            let reciprocal = self.binary(input.ty.clone(), BinaryOp::Divide, one, x, span);
            let bound = self.float_literal(&input.ty, 0.0, span);
            let negative = self.binary(Type::Bool, BinaryOp::Less, reciprocal, bound, span);
            let signed_zero = self.combine_checks(LogicalOp::And, zero, negative, span);
            emit(self, signed_zero, FailureCode::ConversionNegativeZero)?;
        }
        let [(lo, min), (hi, max)] = integer_limits(ty, from, mode);
        let low = self.compare_float(input, lo, min, span);
        let high = self.compare_float(input, hi, max, span);
        let outside = self.combine_checks(LogicalOp::Or, low, high, span);
        emit(self, outside, FailureCode::ConversionOutOfRange)?;
        if mode == ConversionMode::Exact {
            // In range, truncation of a finite float always produces an
            // integer exactly representable in the original float width.
            let x = self.var(input, span);
            let whole = self.expr(
                Type::Integer(ty),
                ExprKind::ConvertNumeric {
                    from,
                    to,
                    mode: ConversionMode::Rounded {
                        rounding: RoundingMode::Truncate,
                        overflow: ConversionOverflow::Saturating,
                    },
                    syntax: ConversionSyntax::Explicit,
                    value: Box::new(x),
                },
                span,
            );
            let back = self.expr(
                input.ty.clone(),
                ExprKind::ConvertNumeric {
                    from: to,
                    to: from,
                    mode,
                    syntax: ConversionSyntax::Explicit,
                    value: Box::new(whole),
                },
                span,
            );
            let x = self.var(input, span);
            let fractional = self.binary(Type::Bool, BinaryOp::NotEqual, back, x, span);
            emit(self, fractional, FailureCode::ConversionInexact)?;
        }
        Ok(())
    }

    fn loses_f32_precision(
        &mut self,
        input: &Parameter,
        span: Span,
        body: &mut Vec<Statement>,
    ) -> Expr {
        // Scaling by 2^(53-24) makes one f64 spacing at the bias equal to
        // one f32 spacing at x. Adding then subtracting that bias preserves
        // exactly the values on the f32 grid. Below the smallest normal f32,
        // use a fixed spacing of 2^-149 for both signs.
        let x = self.var(input, span);
        let scale = self.float_literal(&Type::F64, 2f64.powi(29), span);
        let scaled = self.binary(Type::F64, BinaryOp::Multiply, x, scale, span);
        let bias = self.mutable_slot("$bias", scaled, body);
        let min = f64::from(f32::MIN_POSITIVE);
        let above = self.compare_float(input, BinaryOp::Greater, -min, span);
        let below = self.compare_float(input, BinaryOp::Less, min, span);
        let condition = self.combine_checks(LogicalOp::And, above, below, span);
        let fixed = self.float_literal(&Type::F64, 1.5 * 2f64.powi(-97), span);
        let set = self.set_slot(&bias, fixed);
        body.push(self.stmt(
            StatementKind::If {
                branch: BranchOrigin::Check,
                condition,
                then_body: vec![set],
                else_body: vec![],
            },
            span,
        ));
        let x = self.var(input, span);
        let b = self.var(&bias, span);
        let sum = self.binary(Type::F64, BinaryOp::Add, x, b, span);
        let b = self.var(&bias, span);
        let back = self.binary(Type::F64, BinaryOp::Subtract, sum, b, span);
        let x = self.var(input, span);
        self.binary(Type::Bool, BinaryOp::NotEqual, back, x, span)
    }

    fn nonfinite(&mut self, input: &Parameter, span: Span) -> Expr {
        let x = self.var(input, span);
        let y = self.var(input, span);
        let difference = self.binary(input.ty.clone(), BinaryOp::Subtract, x, y, span);
        let zero = self.float_literal(&input.ty, 0.0, span);
        self.binary(Type::Bool, BinaryOp::NotEqual, difference, zero, span)
    }

    fn float_literal(&mut self, ty: &Type, n: f64, span: Span) -> Expr {
        self.expr(
            ty.clone(),
            ExprKind::Float {
                text: format!("{n:?}"),
            },
            span,
        )
    }

    fn compare_float(&mut self, input: &Parameter, op: BinaryOp, n: f64, span: Span) -> Expr {
        let x = self.var(input, span);
        // Match source expressions: the sign is an operator, never part of a literal.
        let magnitude = self.float_literal(&input.ty, n.abs(), span);
        let y = if n.is_sign_negative() {
            self.expr(
                input.ty.clone(),
                ExprKind::Unary {
                    op: UnaryOp::Negate,
                    value: Box::new(magnitude),
                },
                span,
            )
        } else {
            magnitude
        };
        self.binary(Type::Bool, op, x, y, span)
    }
}

// Compare before rounding. Both endpoints are powers of two or zero. If a
// half-step or unit is too small for this float width, the adjacent input
// beyond the endpoint is already out of range.
fn integer_limits(
    ty: IntegerType,
    from: NumericType,
    mode: ConversionMode,
) -> [(BinaryOp, f64); 2] {
    use BinaryOp::{Greater, GreaterEqual, Less, LessEqual};
    use RoundingMode::*;
    let min = ty.minimum() as f64;
    let end = (ty.maximum() + 1) as f64;
    let at_width = |n: f64| {
        if from == NumericType::F32 {
            f64::from(n as f32)
        } else {
            n
        }
    };
    let lower = match mode.rounding() {
        Some(Truncate | Ceil) if at_width(min - 1.0) != min => (LessEqual, min - 1.0),
        Some(Round) if at_width(min - 0.5) != min => (LessEqual, min - 0.5),
        Some(TiesEven) if at_width(min - 0.5) != min => (Less, min - 0.5),
        _ => (Less, min),
    };
    let upper = match mode.rounding() {
        Some(Ceil) if at_width(end - 1.0) != end => (Greater, end - 1.0),
        Some(Round | TiesEven) => (GreaterEqual, at_width(end - 0.5)),
        _ => (GreaterEqual, end),
    };
    [lower, upper]
}
