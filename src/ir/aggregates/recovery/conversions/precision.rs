//! Expressions used while lowering numeric conversions and verifying saved code.
//! Build each expression when its statement is emitted to preserve the order of node IDs.
use super::*;

pub(in crate::ir) enum PrecisionChecks {
    Widen {
        nan: Box<Expr>,
    },
    Narrow {
        nan: Box<Expr>,
        infinite: Box<Expr>,
        outside: Box<Expr>,
        scaled: Box<Expr>,
        subnormal: Box<Expr>,
        fixed: Box<Expr>,
        inexact: Box<Expr>,
    },
    Integer {
        original: Box<Expr>,
        large: Box<Expr>,
        odd: Box<Expr>,
        half: Box<Expr>,
    },
}

// The image reader supplies the slot in which the generated code saved
// the bias or significand. Every read must use that slot, even after a branch.
pub(in crate::ir) fn precision_checks(
    input: &Parameter,
    to: NumericType,
    scratch: BindingId,
    span: Span,
) -> Option<PrecisionChecks> {
    let mut builder = Lowerer::default();
    let variable = |name: &str| Parameter {
        id: scratch,
        name: name.into(),
        borrow: None,
        ty: input.ty.clone(),
        span,
    };
    Some(match (&input.ty, to) {
        (Type::F32, NumericType::F64) => PrecisionChecks::Widen {
            nan: builder.is_nan(input, span).into(),
        },
        (Type::F64, NumericType::F32) => {
            let bias = variable("$bias");
            PrecisionChecks::Narrow {
                nan: builder.is_nan(input, span).into(),
                infinite: builder.nonfinite(input, span).into(),
                outside: builder.outside_f32(input, span).into(),
                scaled: builder.scale_for_f32(input, span).into(),
                subnormal: builder.below_f32_normal(input, span).into(),
                fixed: builder.subnormal_bias(span).into(),
                inexact: builder.off_f32_grid(input, &bias, span).into(),
            }
        }
        (Type::Integer(ty), _) => {
            let bits = checked_precision(*ty, to)?;
            let n = variable("$significand");
            PrecisionChecks::Integer {
                original: builder.var(input, span).into(),
                large: builder.exceeds_significand(&n, bits, span).into(),
                odd: builder.is_odd(&n, span).into(),
                half: builder.halve(&n, span).into(),
            }
        }
        _ => return None,
    })
}

pub(super) fn checked_precision(ty: IntegerType, to: NumericType) -> Option<u32> {
    let bits = match to {
        NumericType::F32 => f32::MANTISSA_DIGITS,
        NumericType::F64 => f64::MANTISSA_DIGITS,
        _ => return None,
    };
    (u32::from(ty.bit_width()) > bits).then_some(bits)
}

impl Lowerer {
    pub(super) fn is_nan(&mut self, input: &Parameter, span: Span) -> Expr {
        let a = self.var(input, span);
        let b = self.var(input, span);
        self.binary(Type::Bool, BinaryOp::NotEqual, a, b, span)
    }

    pub(super) fn outside_f32(&mut self, input: &Parameter, span: Span) -> Expr {
        let max = f64::from(f32::MAX);
        let low = self.compare_float(input, BinaryOp::Less, -max, span);
        let high = self.compare_float(input, BinaryOp::Greater, max, span);
        self.combine_checks(LogicalOp::Or, low, high, span)
    }

    fn exceeds_significand(&mut self, n: &Parameter, bits: u32, span: Span) -> Expr {
        let limit = 1i128 << bits;
        let large = self.compare_integer(n, BinaryOp::Greater, limit, span);
        if matches!(n.ty, Type::Integer(ty) if ty.is_signed()) {
            let small = self.compare_integer(n, BinaryOp::Less, -limit, span);
            self.combine_checks(LogicalOp::Or, small, large, span)
        } else {
            large
        }
    }

    fn is_odd(&mut self, n: &Parameter, span: Span) -> Expr {
        let x = self.var(n, span);
        let two = self.expr(n.ty.clone(), ExprKind::Integer(2), span);
        let remainder = self.binary(n.ty.clone(), BinaryOp::Remainder, x, two, span);
        let zero = self.expr(n.ty.clone(), ExprKind::Integer(0), span);
        self.binary(Type::Bool, BinaryOp::NotEqual, remainder, zero, span)
    }

    fn halve(&mut self, n: &Parameter, span: Span) -> Expr {
        let x = self.var(n, span);
        let two = self.expr(n.ty.clone(), ExprKind::Integer(2), span);
        self.binary(n.ty.clone(), BinaryOp::Divide, x, two, span)
    }

    // Scaling by 2^(53-24) makes one f64 spacing at the bias equal to
    // one f32 spacing at x. Adding then subtracting that bias preserves
    // exactly the values on the f32 grid. Below the smallest normal f32,
    // use a fixed spacing of 2^-149 for both signs.
    fn scale_for_f32(&mut self, input: &Parameter, span: Span) -> Expr {
        let x = self.var(input, span);
        let scale = self.float_literal(&Type::F64, 2f64.powi(29), span);
        self.binary(Type::F64, BinaryOp::Multiply, x, scale, span)
    }

    fn below_f32_normal(&mut self, input: &Parameter, span: Span) -> Expr {
        let min = f64::from(f32::MIN_POSITIVE);
        let above = self.compare_float(input, BinaryOp::Greater, -min, span);
        let below = self.compare_float(input, BinaryOp::Less, min, span);
        self.combine_checks(LogicalOp::And, above, below, span)
    }

    fn subnormal_bias(&mut self, span: Span) -> Expr {
        self.float_literal(&Type::F64, 1.5 * 2f64.powi(-97), span)
    }

    fn off_f32_grid(&mut self, input: &Parameter, bias: &Parameter, span: Span) -> Expr {
        let x = self.var(input, span);
        let b = self.var(bias, span);
        let sum = self.binary(Type::F64, BinaryOp::Add, x, b, span);
        let b = self.var(bias, span);
        let back = self.binary(Type::F64, BinaryOp::Subtract, sum, b, span);
        let x = self.var(input, span);
        self.binary(Type::Bool, BinaryOp::NotEqual, back, x, span)
    }

    pub(super) fn guard_significand(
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
        let condition = self.exceeds_significand(&n, bits, span);
        let mut steps = Vec::new();
        let odd = self.is_odd(&n, span);
        self.return_if_failure(
            odd,
            FailureCode::ConversionInexact,
            site,
            capture,
            &mut steps,
        )?;
        let half = self.halve(&n, span);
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

    pub(super) fn loses_f32_precision(
        &mut self,
        input: &Parameter,
        span: Span,
        body: &mut Vec<Statement>,
    ) -> Expr {
        let scaled = self.scale_for_f32(input, span);
        let bias = self.mutable_slot("$bias", scaled, body);
        let condition = self.below_f32_normal(input, span);
        let fixed = self.subnormal_bias(span);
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
        self.off_f32_grid(input, &bias, span)
    }
}
