//! Tags shared by the IR and VM image formats. Existing addition, less-than
//! and string comparisons keep their original tags and minimum versions.
use super::{BinaryOp, Scalar};
use crate::types::WrappingOp;
use serde::{Deserialize, Serialize};

// Use serde's remote derive so that saving a program does not expose a
// serialization API for all IR operators or change their representation.
#[derive(Serialize, Deserialize)]
#[serde(remote = "BinaryOp", rename_all = "snake_case")]
pub(super) enum Operator {
    #[serde(skip)]
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    BitAnd,
    BitOr,
    BitXor,
    Wrapping(#[serde(with = "Wrapping")] WrappingOp),
    ShiftLeft,
    ShiftRight,
    Equal,
    NotEqual,
    #[serde(skip)]
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "WrappingOp", rename_all = "snake_case")]
enum Wrapping {
    Add,
    Subtract,
    Multiply,
}

impl Scalar {
    pub(super) fn integer(self) -> Result<crate::types::IntegerType, &'static str> {
        match self {
            Self::Integer(t) => Ok(t),
            _ => Err("expected integer operand"),
        }
    }

    // Both operands must have this type. Comparison results are always bool.
    pub(super) fn binary_result(self, op: BinaryOp) -> Result<Self, &'static str> {
        use BinaryOp::*;
        match op {
            Subtract | Multiply | Divide if self.is_number() => Ok(self),
            Remainder | BitAnd | BitOr | BitXor | ShiftLeft | ShiftRight | Wrapping(_) => {
                self.integer()?;
                Ok(self)
            }
            Equal | NotEqual if self.is_number() || self == Self::Bool => Ok(Self::Bool),
            LessEqual | Greater | GreaterEqual if self.is_number() => Ok(Self::Bool),
            _ => Err("invalid binary operator or operand type"),
        }
    }
}
