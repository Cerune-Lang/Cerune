//! Local SSA constant folding. Each known definition is recorded once. Following
//! operand IDs reaches its literals and copies without expanding a shared DAG.
use super::{Operand::Value, Program, ValueId, validate};
use crate::{
    ir::{self, BinaryOp},
    mir::{self, InstructionKind, Literal, Operation, Origin},
    runtime::{
        numeric::Number,
        value::{self, Value as Scalar},
    },
};
use serde_json::json;
use std::collections::HashMap;

pub const PASS: &str = "ssa-const-fold-v1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    Literal,
    Copy(ValueId),
    Fold(BinaryOp, ValueId, ValueId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Constant {
    Integer(i128),
    Boolean(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Definition {
    pub value: ValueId,
    pub instruction: mir::InstructionId,
    pub origin: Origin,
    pub ty: ir::Type,
    pub literal: Constant,
    pub reason: Reason,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockFacts {
    pub function: Option<ir::FunctionId>,
    pub block: mir::BlockId,
    pub original_block: mir::BlockId,
    pub definitions: Vec<Definition>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folded {
    pub program: Program,
    pub facts: Vec<BlockFacts>,
}

impl Folded {
    pub fn count(&self) -> usize {
        self.facts
            .iter()
            .flat_map(|b| &b.definitions)
            .filter(|d| matches!(d.reason, Reason::Fold(..)))
            .count()
    }

    /// Recompute the permitted replacements and check both IR and evidence.
    pub fn verify(&self, input: &Program) -> Result<(), mir::Error> {
        if self != &fold(input)? {
            return Err(mir::Error::new(
                "SSA constant fold: inconsistent result or evidence",
                Origin::Synthetic { reason: PASS },
            ));
        }
        Ok(())
    }

    pub fn record(&self) -> serde_json::Value {
        let blocks: Vec<_> = self
            .facts
            .iter()
            .map(|b| {
                let definitions: Vec<_> = b
                    .definitions
                    .iter()
                    .map(|d| {
                        let operation = match d.reason {
                            Reason::Literal => json!({"op":"literal"}),
                            Reason::Copy(from) => json!({"op":"copy","inputs":[from.0]}),
                            Reason::Fold(op, l, r) => {
                                json!({"op":format!("{op:?}"),"inputs":[l.0,r.0],"replaced":true})
                            }
                        };
                        let origin = d.origin.source().map(|s| {
                            json!({
                                "node":s.node_id.0, "source":s.span.source_id().index(),
                                "start":s.span.start(),"end":s.span.end()
                            })
                        });
                        // Decimal text preserves the entire u64 range in JSON clients.
                        let literal = match d.literal {
                            Constant::Integer(n) => n.to_string(),
                            Constant::Boolean(v) => v.to_string(),
                        };
                        json!({"value":d.value.0,"instruction":d.instruction.0,"origin":origin,
                    "type":mir::text::type_name(&d.ty), "literal":literal,"operation":operation})
                    })
                    .collect();
                json!({"function":b.function.map(|id| id.0),"block":b.block.0,
                "original_block":b.original_block.0,"definitions":definitions})
            })
            .collect();
        json!({"pass":PASS,"options":{},"input":"ssa","output":"folded_ssa",
            "replacements":self.count(),"blocks":blocks})
    }
}

/// Invalid SSA is a compiler error. Arithmetic failure stays at the original
/// instruction and occurs only if execution actually reaches that instruction.
pub fn fold(input: &Program) -> Result<Folded, mir::Error> {
    validate(input)?;
    let mut program = input.clone();
    let mut facts = Vec::new();
    for (function, original) in program.functions.iter_mut().chain([&mut program.main]).zip(
        input
            .original
            .functions
            .iter()
            .chain([&input.original.main]),
    ) {
        for (bi, block) in function.blocks.iter_mut().enumerate() {
            let mut known: HashMap<ValueId, Scalar> = HashMap::new();
            let mut definitions = Vec::new();
            let mut changed = false;
            for inst in &mut block.instructions {
                let InstructionKind::Assign {
                    destination: Value(dest),
                    value,
                } = &mut inst.kind
                else {
                    continue;
                };
                let ty = &function.values[dest.0].ty;
                let (result, reason) = match (&*value, ty) {
                    (Operation::Literal(Literal::Boolean(v)), ir::Type::Bool) => {
                        (Scalar::Bool(*v), Reason::Literal)
                    }
                    (Operation::Literal(Literal::Integer(n)), ir::Type::Integer(t)) => {
                        (Scalar::Number(Number::Integer(*n, *t)), Reason::Literal)
                    }
                    (Operation::Copy(Value(from)), _) => {
                        let Some(v) = known.get(from) else { continue };
                        (v.clone(), Reason::Copy(*from))
                    }
                    (
                        Operation::Binary {
                            op,
                            left: Value(l),
                            right: Value(r),
                        },
                        _,
                    ) if supported(*op) => {
                        let (Some(a), Some(b)) = (known.get(l), known.get(r)) else {
                            continue;
                        };
                        match value::binary(*op, a.clone(), b.clone()) {
                            Ok(v) => (v, Reason::Fold(*op, *l, *r)),
                            Err(value::Error::Runtime(_)) => continue,
                            Err(value::Error::Invalid(msg)) => {
                                return Err(mir::Error::new(msg, inst.origin));
                            }
                        }
                    }
                    _ => continue,
                };
                let literal = match result {
                    Scalar::Bool(b) => Constant::Boolean(b),
                    Scalar::Number(Number::Integer(i, _)) => Constant::Integer(i),
                    _ => return Err(mir::Error::new("invalid SSA constant type", inst.origin)),
                };
                if matches!(reason, Reason::Fold(..)) {
                    *value = Operation::Literal(match literal {
                        Constant::Integer(n) => Literal::Integer(n),
                        Constant::Boolean(b) => Literal::Boolean(b),
                    });
                    changed = true;
                }
                known.insert(*dest, result);
                definitions.push(Definition {
                    value: *dest,
                    instruction: inst.original_instruction,
                    origin: inst.origin,
                    ty: ty.clone(),
                    literal,
                    reason,
                });
            }
            if changed {
                facts.push(BlockFacts {
                    function: original.id,
                    block: mir::BlockId(bi),
                    original_block: block.original_block,
                    definitions,
                });
            }
        }
    }
    validate(&program)?;
    Ok(Folded { program, facts })
}

fn supported(op: BinaryOp) -> bool {
    use BinaryOp::*;
    matches!(
        op,
        Add | Subtract
            | Multiply
            | Wrapping(_)
            | Equal
            | NotEqual
            | Less
            | LessEqual
            | Greater
            | GreaterEqual
    )
}
