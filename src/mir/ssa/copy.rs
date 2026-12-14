//! Eliminate integer and boolean SSA copies without changing the source MIR.
//! Value numbers are local to a function. A block argument stays a definition
//! even when one incoming edge passes the argument back to itself.
use super::{Construction, Function, Operand, Program, TerminatorKind, ValueId, dominators};
use crate::{
    ir,
    mir::{self, InstructionKind, Operation, Origin},
};
use serde_json::json;

pub const PASS: &str = "ssa-copy-elim-v1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removed {
    pub block: mir::BlockId,
    pub instruction: mir::InstructionId,
    pub origin: Origin,
    pub destination: ValueId,
    pub source: ValueId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewrites {
    pub function: Option<ir::FunctionId>,
    /// For each input value, the number used to read it in the output.
    pub values: Vec<ValueId>,
    pub removed: Vec<Removed>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Eliminated {
    pub program: Program,
    pub rewrites: Vec<Rewrites>,
}

impl Eliminated {
    pub fn count(&self) -> usize {
        self.rewrites.iter().map(|r| r.removed.len()).sum()
    }

    pub fn verify(&self, input: &Program) -> Result<(), mir::Error> {
        if self != &eliminate(input)? {
            return Err(mir::Error::new(
                "SSA copy elimination: inconsistent result or evidence",
                Origin::Synthetic { reason: PASS },
            ));
        }
        Ok(())
    }

    pub fn record(&self) -> serde_json::Value {
        let functions: Vec<_> = self.rewrites.iter().map(Rewrites::record).collect();
        json!({
            "pass": PASS, "options": {}, "input": "ssa", "output": "coalesced_ssa",
            "removed": self.count(), "functions": functions
        })
    }
}

impl Rewrites {
    fn record(&self) -> serde_json::Value {
        let copies: Vec<_> = self
            .removed
            .iter()
            .map(|c| {
                let origin = c.origin.source().map(|s| {
                    json!({
                        "node": s.node_id.0, "source": s.span.source_id().index(),
                        "start": s.span.start(), "end": s.span.end()
                    })
                });
                json!({
                    "block": c.block.0, "instruction": c.instruction.0, "origin": origin,
                    "reason": "immutable-scalar-copy", "destination": c.destination.0,
                    "source": c.source.0, "replacement": self.values[c.destination.0].0
                })
            })
            .collect();
        json!({
            "function": self.function.map(|id| id.0),
            "value_map": self.values.iter().map(|v| v.0).collect::<Vec<_>>(),
            "copies": copies
        })
    }
}

/// Accept the compiler's unmodified scalar SSA. Every removed instruction
/// remains available in input and in the output's original MIR snapshot.
pub fn eliminate(input: &Program) -> Result<Eliminated, mir::Error> {
    super::validate(input)?;
    if input.construction != Some(Construction::ScalarSsaV1) {
        return Err(mir::Error::new(
            "copy elimination requires scalar-ssa-v1",
            Origin::Synthetic { reason: PASS },
        ));
    }
    let mut program = input.clone();
    program.construction = Some(Construction::ScalarCopyElimV1);
    let mut rewrites = Vec::new();
    for (f, original) in program.functions.iter_mut().chain([&mut program.main]).zip(
        input
            .original
            .functions
            .iter()
            .chain([&input.original.main]),
    ) {
        let r = rewrite(f, original.id);
        if !r.removed.is_empty() {
            rewrites.push(r);
        }
    }
    super::validate(&program)?;
    Ok(Eliminated { program, rewrites })
}

pub(super) fn rewrite(f: &mut Function, function: Option<ir::FunctionId>) -> Rewrites {
    let mut values: Vec<_> = (0..f.values.len()).map(ValueId).collect();
    let mut removed = Vec::new();
    // Reading blocks by ID would miss chains when the dominating definition
    // has a larger ID. Visit every definition before copies that consume it.
    let graph = dominators::Dominators::compute(f.entry, f.blocks.len(), |i| {
        f.blocks[i]
            .terminator
            .kind
            .edges()
            .iter()
            .map(|e| e.target)
            .collect()
    });
    for block in graph.order {
        f.blocks[block].instructions.retain(|i| {
            if let InstructionKind::Assign {
                destination: Operand::Value(dst),
                value: Operation::Copy(Operand::Value(src)),
            } = i.kind
                && matches!(f.values[dst.0].ty, ir::Type::Bool | ir::Type::Integer(_))
            {
                values[dst.0] = values[src.0];
                removed.push(Removed {
                    block: mir::BlockId(block),
                    instruction: i.original_instruction,
                    origin: i.origin,
                    destination: dst,
                    source: src,
                });
                return false;
            }
            true
        });
    }
    if !removed.is_empty() {
        // Assign dense numbers to surviving definitions before resolving aliases.
        let mut compact = vec![ValueId(0); values.len()];
        let mut next = 0;
        let mut old = 0;
        f.values.retain(|_| {
            let keep = values[old].0 == old;
            if keep {
                compact[old] = ValueId(next);
                next += 1;
            }
            old += 1;
            keep
        });
        for v in &mut values {
            *v = compact[v.0];
        }
        let rename = |op| match op {
            Operand::Value(v) => Operand::Value(values[v.0]),
            Operand::Slot(_) => op,
        };
        let ids = |args: &mut [ValueId]| {
            for v in args {
                *v = values[v.0];
            }
        };
        for param in &mut f.parameters {
            *param = rename(*param);
        }
        for b in &mut f.blocks {
            ids(&mut b.arguments);
            for i in &mut b.instructions {
                i.kind = i.kind.map_operands(rename);
            }
            match &mut b.terminator.kind {
                TerminatorKind::Jump(e) => ids(&mut e.arguments),
                TerminatorKind::Branch {
                    condition,
                    then_edge,
                    else_edge,
                } => {
                    *condition = values[condition.0];
                    ids(&mut then_edge.arguments);
                    ids(&mut else_edge.arguments);
                }
                TerminatorKind::Return(v) => *v = v.map(rename),
                TerminatorKind::External => {}
            }
        }
    }
    Rewrites {
        function,
        values,
        removed,
    }
}
