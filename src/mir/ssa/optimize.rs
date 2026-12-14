//! Explicitly selected SSA transformations. Keep evidence until it is written.
use super::{Program, copy, fold};
use crate::mir;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    ConstFold,
    CopyElim,
}

impl Pass {
    pub fn name(self) -> &'static str {
        match self {
            Self::ConstFold => fold::PASS,
            Self::CopyElim => copy::PASS,
        }
    }

    pub fn apply(self, input: &Program) -> Result<Optimized, mir::Error> {
        match self {
            Self::ConstFold => fold::fold(input).map(Optimized::Folded),
            Self::CopyElim => copy::eliminate(input).map(Optimized::Coalesced),
        }
    }
}

pub enum Optimized {
    Folded(fold::Folded),
    Coalesced(copy::Eliminated),
}

impl Optimized {
    pub fn pass(&self) -> Pass {
        match self {
            Self::Folded(_) => Pass::ConstFold,
            Self::Coalesced(_) => Pass::CopyElim,
        }
    }
    pub fn program(&self) -> &Program {
        match self {
            Self::Folded(f) => &f.program,
            Self::Coalesced(c) => &c.program,
        }
    }
    pub fn into_program(self) -> Program {
        match self {
            Self::Folded(f) => f.program,
            Self::Coalesced(c) => c.program,
        }
    }
    pub fn record(&self) -> serde_json::Value {
        match self {
            Self::Folded(f) => f.record(),
            Self::Coalesced(c) => c.record(),
        }
    }
}
