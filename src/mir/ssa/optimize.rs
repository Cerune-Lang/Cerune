//! Explicitly selected SSA transformations. Keep evidence until it is written.
use super::{Operand, Program, Value, ValueId, copy, fold, licm, sccp};
use crate::mir;

// A loop may execute zero times and a discarded value may never be read.
// Both passes need expressions that cannot stop, allocate or observe state.
// Shifts can reject their count and ordinary arithmetic can overflow.
pub(super) fn total_scalar(
    value: &mir::Operation<Operand>,
    values: &[Value],
    available: impl Fn(ValueId) -> bool,
) -> bool {
    use super::Operand::Value;
    use crate::ir::{BinaryOp as B, Type, UnaryOp as U};
    use mir::{Literal, Operation as O};
    let ready =
        |v: ValueId| matches!(values[v.0].ty, Type::Integer(_) | Type::Bool) && available(v);
    match value {
        O::Literal(Literal::Integer(_) | Literal::Boolean(_)) => true,
        O::Copy(Value(v)) => available(*v),
        O::Unary {
            op: U::Not | U::BitNot,
            value: Value(v),
        } => ready(*v),
        O::Binary {
            op:
                B::BitAnd
                | B::BitOr
                | B::BitXor
                | B::Less
                | B::LessEqual
                | B::Greater
                | B::GreaterEqual
                | B::Equal
                | B::NotEqual,
            left: Value(a),
            right: Value(b),
        } => ready(*a) && ready(*b),
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    ConstFold,
    CopyElim,
    Sccp,
    Licm,
}

impl Pass {
    pub const ALL: [Self; 4] = [Self::ConstFold, Self::CopyElim, Self::Sccp, Self::Licm];
    pub fn name(self) -> &'static str {
        match self {
            Self::ConstFold => fold::PASS,
            Self::CopyElim => copy::PASS,
            Self::Sccp => sccp::PASS,
            Self::Licm => licm::PASS,
        }
    }

    pub fn apply(self, input: &Program) -> Result<Optimized, mir::Error> {
        match self {
            Self::ConstFold => fold::fold(input).map(Optimized::Folded),
            Self::CopyElim => copy::eliminate(input).map(Optimized::Coalesced),
            Self::Sccp => sccp::simplify(input).map(Optimized::Simplified),
            Self::Licm => licm::hoist(input).map(Optimized::Hoisted),
        }
    }
}

pub enum Optimized {
    Folded(fold::Folded),
    Coalesced(copy::Eliminated),
    Simplified(sccp::Simplified),
    Hoisted(licm::Hoisted),
}

impl Optimized {
    pub fn pass(&self) -> Pass {
        match self {
            Self::Folded(_) => Pass::ConstFold,
            Self::Coalesced(_) => Pass::CopyElim,
            Self::Simplified(_) => Pass::Sccp,
            Self::Hoisted(_) => Pass::Licm,
        }
    }
    pub fn program(&self) -> &Program {
        match self {
            Self::Folded(f) => &f.program,
            Self::Coalesced(c) => &c.program,
            Self::Simplified(c) => &c.program,
            Self::Hoisted(c) => &c.program,
        }
    }
    pub fn into_program(self) -> Program {
        match self {
            Self::Folded(f) => f.program,
            Self::Coalesced(c) => c.program,
            Self::Simplified(c) => c.program,
            Self::Hoisted(c) => c.program,
        }
    }
    pub fn record(&self) -> serde_json::Value {
        match self {
            Self::Folded(f) => f.record(),
            Self::Coalesced(c) => c.record(),
            Self::Simplified(c) => c.record(),
            Self::Hoisted(c) => c.record(),
        }
    }
}
