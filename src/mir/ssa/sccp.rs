//! Propagate constants along executable SSA edges before removing dead definitions.
//! The input SSA stays intact. IDs in the evidence refer to that input.
use super::{
    BlockId, Construction, Function, Operand::Value, Program, TerminatorKind as T, ValueId,
};
use crate::mir::{self, InstructionKind as I, Operation as O, Origin};
use serde_json::json;

mod analyze;
mod live;
use analyze::Fact;
pub const PASS: &str = "ssa-sccp-v1";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Removed {
    instruction: mir::InstructionId,
    value: ValueId,
    origin: Origin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Changes {
    removed: Vec<Removed>,
    blocks: Vec<Option<BlockId>>,
    values: Vec<Option<ValueId>>,
    facts: Vec<Fact>,
    decisions: Vec<(BlockId, ValueId, bool)>,
    replaced: Vec<(mir::InstructionId, ValueId)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Simplified {
    pub program: Program,
    changes: Vec<Changes>,
}

impl Simplified {
    pub fn verify(&self, input: &Program) -> Result<(), mir::Error> {
        if self != &simplify(input)? {
            return Err(mir::Error::new(
                "inconsistent SSA simplification or evidence",
                Origin::Synthetic { reason: PASS },
            ));
        }
        Ok(())
    }
    pub fn record(&self) -> serde_json::Value {
        let source = &self.program.original;
        let functions: Vec<_> = self
            .changes
            .iter()
            .zip(source.functions.iter().chain([&source.main]))
            .map(|(changes, f)| changes.record(f))
            .collect();
        json!({"pass":PASS,"input":"ssa","options":{},"output":"simplified_ssa","functions":functions})
    }
}

impl Changes {
    fn record(&self, f: &mir::Function) -> serde_json::Value {
        let origin_record = |s: mir::SourceOrigin| {
            json!({"node":s.node_id.0,"source":s.span.source_id().index(),
                   "start":s.span.start(),"end":s.span.end()})
        };
        let removed: Vec<_> = self
            .removed
            .iter()
            .map(|r| {
                json!({"instruction":r.instruction.0,"value":r.value.0,
                   "reason":"unused-scalar","origin":r.origin.source().map(origin_record)})
            })
            .collect();
        let mut constants = Vec::new();
        for (id, fact) in self.facts.iter().enumerate() {
            let text = match fact {
                Fact::Int(n) => n.to_string(),
                Fact::Bool(b) => b.to_string(),
                _ => continue,
            };
            constants.push(json!({"value":id,"literal":text}));
        }
        let mut decisions = Vec::new();
        for &(original, condition, taken) in &self.decisions {
            let t = &f.blocks[original.0].terminator;
            let origin = t
                .if_condition
                .or_else(|| t.origin.source())
                .map(origin_record);
            decisions.push(json!({"original_block":original.0,"condition":condition.0,
                       "taken":taken,"instruction":t.id.0,"origin":origin}));
        }
        let replaced: Vec<_> = self
            .replaced
            .iter()
            .map(|(i, v)| json!({"instruction":i.0,"value":v.0}))
            .collect();
        json!({
            "function": f.id.map(|i|i.0),
            "block_map": self.blocks.iter().map(|id|id.map(|v|v.0)).collect::<Vec<_>>(),
            "value_map": self.values.iter().map(|id|id.map(|v|v.0)).collect::<Vec<_>>(),
            "constants": constants, "decisions": decisions, "replaced": replaced, "removed": removed,
        })
    }
}

pub fn simplify(input: &Program) -> Result<Simplified, mir::Error> {
    super::validate(input)?;
    if input.construction != Some(Construction::ScalarSsaV1) {
        return Err(mir::Error::new(
            "conditional propagation requires scalar-ssa-v1",
            Origin::Synthetic { reason: PASS },
        ));
    }
    let mut program = input.clone();
    program.construction = Some(Construction::ScalarSccpV1);
    let changes = program
        .functions
        .iter_mut()
        .chain([&mut program.main])
        .map(rewrite)
        .collect::<Result<_, _>>()?;
    super::validate(&program)?;
    Ok(Simplified { program, changes })
}

pub(super) fn replay(f: &mut Function) -> Result<(), mir::Error> {
    rewrite(f).map(drop)
}

fn rewrite(f: &mut Function) -> Result<Changes, mir::Error> {
    let analyze::Analysis { live, facts } = analyze::analyze(f)?;
    let mut decisions = Vec::new();
    let mut replaced = Vec::new();
    let mut blocks = Vec::with_capacity(live.len());
    let mut next = 0;
    f.blocks.retain(|b| {
        let keep = live[blocks.len()];
        if !keep {
            f.retained_unreachable.push(b.original_block);
        }
        blocks.push(keep.then_some(BlockId(next)));
        next += usize::from(keep);
        keep
    });
    f.entry = blocks[f.entry.0].unwrap();
    for b in &mut f.blocks {
        for inst in &mut b.instructions {
            if let I::Assign {
                destination: Value(dst),
                value,
            } = &mut inst.kind
                && !matches!(value, O::Literal(_))
                && let Some(lit) = facts[dst.0].literal()
            {
                *value = O::Literal(lit);
                replaced.push((inst.original_instruction, *dst));
            }
        }
        let term = &mut b.terminator.kind;
        if let T::Branch {
            condition,
            then_edge,
            else_edge,
        } = term
            && let Fact::Bool(taken) = facts[condition.0]
        {
            decisions.push((b.original_block, *condition, taken));
            *term = T::Resolved {
                taken,
                edge: (if taken { then_edge } else { else_edge }).clone(),
            };
        }
        term.for_edges_mut(|e| e.target = blocks[e.target.0].expect("executable successor"));
    }
    let mut removed = Vec::new();
    let values = live::remove_unused(f, &mut removed);
    Ok(Changes {
        removed,
        blocks,
        values,
        facts,
        decisions,
        replaced,
    })
}
