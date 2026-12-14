//! Sparse conditional constant propagation for integer and boolean SSA values.
//! Revisit the users of a changed value, including edge arguments on backedges.
use crate::mir::ssa::{Edge, Function, Operand, Operand::Value, TerminatorKind as T, ValueId};
use crate::{
    ir,
    mir::{self, InstructionKind as I, Literal, Operation as O},
    runtime::{
        numeric::Number,
        value::{self, Value as Scalar},
    },
};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fact {
    Pending,
    Int(i128),
    Bool(bool),
    Varying,
}

impl Fact {
    fn join(self, incoming: Self) -> Self {
        match (self, incoming) {
            (Self::Pending, other) | (other, Self::Pending) => other,
            (a, b) if a == b => a,
            _ => Self::Varying,
        }
    }
    pub(super) fn literal(self) -> Option<Literal> {
        match self {
            Self::Int(n) => Some(Literal::Integer(n)),
            Self::Bool(b) => Some(Literal::Boolean(b)),
            _ => None,
        }
    }
    fn scalar(self, ty: &ir::Type) -> Scalar {
        match (self, ty) {
            (Self::Int(n), ir::Type::Integer(t)) => Scalar::Number(Number::Integer(n, *t)),
            (Self::Bool(b), ir::Type::Bool) => Scalar::Bool(b),
            _ => unreachable!("checked scalar SSA"),
        }
    }
}

// A failing operation must still execute at its original location. Treat
// its result as varying, including when its only use is a branch condition.
fn evaluate(op: &O<Operand>, f: &Function, facts: &[Fact]) -> Fact {
    let scalar = |v: ValueId| facts[v.0].scalar(&f.values[v.0].ty);
    let result = match op {
        O::Literal(Literal::Integer(i)) => return Fact::Int(*i),
        O::Literal(Literal::Boolean(b)) => return Fact::Bool(*b),
        O::Copy(Value(v)) => return facts[v.0],
        O::Unary {
            op,
            value: Value(v),
        } => match facts[v.0] {
            unknown @ (Fact::Pending | Fact::Varying) => return unknown,
            _ => value::unary(*op, scalar(*v)),
        },
        O::Binary {
            op,
            left: Value(a),
            right: Value(b),
        } => match (facts[a.0], facts[b.0]) {
            (Fact::Varying, _) | (_, Fact::Varying) => return Fact::Varying,
            (Fact::Pending, _) | (_, Fact::Pending) => return Fact::Pending,
            _ => value::binary(*op, scalar(*a), scalar(*b)),
        },
        _ => return Fact::Varying,
    };
    match result {
        Ok(Scalar::Bool(v)) => Fact::Bool(v),
        Ok(Scalar::Number(Number::Integer(n, _))) => Fact::Int(n),
        _ => Fact::Varying,
    }
}

// An index equal to the instruction count identifies the terminator.
type Use = (usize, usize);
pub(super) struct Analysis {
    pub live: Vec<bool>,
    pub facts: Vec<Fact>,
}
struct Work {
    result: Analysis,
    users: Vec<Vec<Use>>,
    queued: Vec<Vec<bool>>,
    pending: VecDeque<Use>,
}
impl Work {
    fn enqueue(&mut self, (b, i): Use) {
        if self.result.live[b] && !self.queued[b][i] {
            self.queued[b][i] = true;
            self.pending.push_back((b, i));
        }
    }
    fn reach(&mut self, b: usize) {
        if !std::mem::replace(&mut self.result.live[b], true) {
            for i in 0..self.queued[b].len() {
                self.enqueue((b, i));
            }
        }
    }
    fn merge(&mut self, v: ValueId, new: Fact) {
        let current = &mut self.result.facts[v.0];
        let next = current.join(new);
        if next != *current {
            *current = next;
            for index in 0..self.users[v.0].len() {
                self.enqueue(self.users[v.0][index]);
            }
        }
    }
    fn visit(&mut self, f: &Function, (b, i): Use) {
        self.queued[b][i] = false;
        let block = &f.blocks[b];
        if let Some(inst) = block.instructions.get(i) {
            if let I::Assign {
                destination: Value(dst),
                value,
            } = &inst.kind
            {
                self.merge(*dst, evaluate(value, f, &self.result.facts));
            }
            return;
        }
        let decision = if let T::Branch { condition, .. } = block.terminator.kind {
            self.result.facts[condition.0]
        } else {
            Fact::Pending
        };
        let mut follow = |edge: &Edge| {
            let target = edge.target.0;
            self.reach(target);
            for (dst, src) in f.blocks[target].arguments.iter().zip(&edge.arguments) {
                self.merge(*dst, self.result.facts[src.0]);
            }
        };
        match &block.terminator.kind {
            T::Jump(edge) | T::Resolved { edge, .. } => follow(edge),
            T::Branch {
                then_edge,
                else_edge,
                ..
            } => match decision {
                Fact::Bool(true) => follow(then_edge),
                Fact::Bool(false) => follow(else_edge),
                Fact::Varying => {
                    follow(then_edge);
                    follow(else_edge);
                }
                Fact::Pending => {}
                Fact::Int(_) => unreachable!("checked branch"),
            },
            T::Return(_) | T::External => {}
        }
    }
}

pub(super) fn analyze(f: &Function) -> Result<Analysis, mir::Error> {
    let mut users = vec![Vec::new(); f.values.len()];
    for (b, block) in f.blocks.iter().enumerate() {
        for (i, inst) in block.instructions.iter().enumerate() {
            if matches!(
                inst.kind,
                I::Assign {
                    destination: Value(_),
                    ..
                }
            ) {
                for op in mir::validate::reads(&inst.kind) {
                    if let Value(v) = op {
                        users[v.0].push((b, i));
                    }
                }
            }
        }
        let term = (b, block.instructions.len());
        if let T::Branch { condition, .. } = block.terminator.kind {
            users[condition.0].push(term);
        }
        for edge in block.terminator.kind.edges() {
            for v in &edge.arguments {
                users[v.0].push(term);
            }
        }
    }
    let mut work = Work {
        result: Analysis {
            live: vec![false; f.blocks.len()],
            facts: vec![Fact::Pending; f.values.len()],
        },
        users,
        queued: f
            .blocks
            .iter()
            .map(|b| vec![false; b.instructions.len() + 1])
            .collect(),
        pending: VecDeque::new(),
    };
    for v in &f.blocks[f.entry.0].arguments {
        work.merge(*v, Fact::Varying);
    }
    work.reach(f.entry.0);
    while let Some(site) = work.pending.pop_front() {
        work.visit(f, site);
    }
    for (b, block) in f.blocks.iter().enumerate() {
        if work.result.live[b]
            && let T::Branch { condition, .. } = block.terminator.kind
            && work.result.facts[condition.0] == Fact::Pending
        {
            return Err(mir::Error::new(
                "undetermined SSA branch",
                block.terminator.origin,
            ));
        }
    }
    Ok(work.result)
}
