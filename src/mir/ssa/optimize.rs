//! Explicitly selected SSA transformations. Keep evidence until it is written.
use super::{Program, copy, fold, licm, sccp};
use crate::mir;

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
