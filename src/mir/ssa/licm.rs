//! Move total integer and boolean temporaries to a loop's existing preheader.
//! Only blocks on a dominator path from a latch to the header are candidates.
use super::{
    Construction, Function, Operand, Program, TerminatorKind, ValueId, dominators::Dominators,
};
use crate::{
    ir::{self, BinaryOp as B, UnaryOp as U},
    mir::{self, InstructionKind as I, Literal, Operation as O, Origin},
};
use Operand::Value;
use serde_json::json;

pub const PASS: &str = "ssa-licm-v1";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Move {
    header: usize,
    from: usize,
    to: usize,
    value: ValueId,
    instruction: mir::InstructionId,
    origin: Origin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hoisted {
    pub program: Program,
    moves: Vec<Vec<Move>>,
}

impl Hoisted {
    pub fn verify(&self, input: &Program) -> Result<(), mir::Error> {
        if self != &hoist(input)? {
            return Err(mir::Error::new(
                "inconsistent loop motion or evidence",
                Origin::Synthetic { reason: PASS },
            ));
        }
        Ok(())
    }

    pub fn record(&self) -> serde_json::Value {
        let source = &self.program.original;
        let functions: Vec<_> = self
            .moves
            .iter()
            .zip(source.functions.iter().chain([&source.main]))
            .map(|(moves, f)| {
                let moves: Vec<_> = moves.iter().map(|m| {
                    let origin = m.origin.source().map(|s| json!({
                        "node":s.node_id.0, "source":s.span.source_id().index(),
                        "start":s.span.start(), "end":s.span.end()
                    }));
                    json!({"header":m.header,"from":m.from,"to":m.to,"instruction":m.instruction.0,
                        "value":m.value.0,"origin":origin})
                }).collect();
                json!({"function":f.id.map(|id|id.0),"moves":moves})
            })
            .collect();
        json!({"pass":PASS,"input":"ssa","options":{},"output":"hoisted_ssa","functions":functions})
    }
}

pub fn hoist(input: &Program) -> Result<Hoisted, mir::Error> {
    super::validate(input)?;
    if input.construction != Some(Construction::ScalarSsaV1) {
        return Err(mir::Error::new(
            "loop motion requires scalar-ssa-v1",
            Origin::Synthetic { reason: PASS },
        ));
    }
    let mut program = input.clone();
    program.construction = Some(Construction::ScalarLicmV1);
    let moves = program
        .functions
        .iter_mut()
        .chain([&mut program.main])
        .zip(
            program
                .original
                .functions
                .iter()
                .chain([&program.original.main]),
        )
        .map(|(f, source)| rewrite(f, source))
        .collect();
    super::validate(&program)?;
    Ok(Hoisted { program, moves })
}

pub(super) fn replay(f: &mut Function, source: &mir::Function) {
    rewrite(f, source);
}

// These expressions may run even if the loop takes zero iterations. In
// particular, shifts can reject their count, and arithmetic can overflow.
fn safe(value: &O<Operand>, ready: impl Fn(ValueId) -> bool) -> bool {
    match value {
        O::Literal(Literal::Integer(_) | Literal::Boolean(_)) => true,
        O::Copy(Value(v))
        | O::Unary {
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

fn rewrite(f: &mut Function, source: &mir::Function) -> Vec<Move> {
    let n = f.blocks.len();
    let tree = Dominators::compute(f.entry, n, |b| {
        f.blocks[b]
            .terminator
            .kind
            .edges()
            .iter()
            .map(|e| e.target)
            .collect()
    });
    let ranges = tree.intervals();
    let Dominators {
        order,
        predecessors,
        parent,
    } = tree;
    let dominates = |a: usize, b: usize| ranges[a].contains(&ranges[b].start);
    let mut defs = vec![0; f.values.len()];
    for (id, b) in f.blocks.iter().enumerate() {
        for v in &b.arguments {
            defs[v.0] = id;
        }
        for i in &b.instructions {
            if let I::Assign {
                destination: Value(v),
                ..
            } = i.kind
            {
                defs[v.0] = id;
            }
        }
    }

    let mut moves = Vec::new();
    let mut seen = vec![None; n];
    // Inner loops first. A value moved twice keeps both steps in the record.
    for h in order.into_iter().rev() {
        let Some(pre) = parent[h] else { continue };
        if !matches!(&f.blocks[pre].terminator.kind, TerminatorKind::Jump(e) if e.target.0 == h)
            || predecessors[h]
                .iter()
                .any(|&p| p != pre && !dominates(h, p))
        {
            continue;
        }
        let mut candidates = Vec::new();
        for &tail in &predecessors[h] {
            if tail == pre {
                continue;
            }
            let mut b = tail;
            while seen[b] != Some(h) {
                seen[b] = Some(h);
                candidates.push(b);
                if b == h {
                    break;
                }
                b = parent[b].expect("the header dominates this block");
            }
        }
        // Dominance order makes moved operands available before their users.
        candidates.sort_unstable_by_key(|&id| ranges[id].start);
        for b in candidates {
            let scalar =
                |v: ValueId| matches!(f.values[v.0].ty, ir::Type::Integer(_) | ir::Type::Bool);
            let mut kept = Vec::with_capacity(f.blocks[b].instructions.len());
            for i in std::mem::take(&mut f.blocks[b].instructions) {
                if let I::Assign {
                    destination: Value(v),
                    ref value,
                } = i.kind
                    && scalar(v)
                    && matches!(
                        source.locals[f.values[v.0].original_local.0].kind,
                        mir::LocalKind::Temporary
                    )
                    && safe(value, |arg| scalar(arg) && dominates(defs[arg.0], pre))
                {
                    defs[v.0] = pre;
                    moves.push(Move {
                        header: h,
                        from: b,
                        to: pre,
                        value: v,
                        instruction: i.original_instruction,
                        origin: i.origin,
                    });
                    f.blocks[pre].instructions.push(i);
                } else {
                    kept.push(i);
                }
            }
            f.blocks[b].instructions = kept;
        }
    }
    moves
}
