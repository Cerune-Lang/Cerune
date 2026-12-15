//! Liveness starts at observable operations and control decisions. An edge
//! argument is needed only if the corresponding parameter is itself live.
use super::Removed;
use crate::mir::ssa::{Function, Operand::Value, TerminatorKind as T, ValueId};
use crate::mir::{self, InstructionKind as I, ssa::optimize::total_scalar};

pub(super) fn remove_unused(f: &mut Function, removed: &mut Vec<Removed>) -> Vec<Option<ValueId>> {
    let mut needed = vec![false; f.values.len()];
    let mut inputs = vec![Vec::new(); needed.len()];
    let mut roots = f.blocks[f.entry.0].arguments.clone();
    for block in &f.blocks {
        for inst in &block.instructions {
            let reads = mir::validate::reads(&inst.kind)
                .into_iter()
                .filter_map(|op| match op {
                    Value(v) => Some(v),
                    _ => None,
                });
            // An arithmetic operation that may still trap was not replaced
            // by the evaluator. It must run even when nobody reads the result.
            if let I::Assign {
                destination: Value(dst),
                value,
            } = &inst.kind
            {
                if total_scalar(value, &f.values, |_| true) {
                    inputs[dst.0].extend(reads);
                    continue;
                }
                roots.push(*dst);
            }
            roots.extend(reads);
        }
        match block.terminator.kind {
            T::Branch { condition, .. } => roots.push(condition),
            T::Return(Some(Value(v))) => roots.push(v),
            _ => {}
        }
        for edge in block.terminator.kind.edges() {
            for (to, from) in f.blocks[edge.target.0]
                .arguments
                .iter()
                .zip(&edge.arguments)
            {
                inputs[to.0].push(*from);
            }
        }
    }
    while let Some(v) = roots.pop() {
        if !std::mem::replace(&mut needed[v.0], true) {
            roots.extend_from_slice(&inputs[v.0]);
        }
    }
    let keep: Vec<Vec<_>> = f
        .blocks
        .iter()
        .map(|b| b.arguments.iter().map(|v| needed[v.0]).collect())
        .collect();
    for b in &mut f.blocks {
        b.arguments.retain(|v| needed[v.0]);
        b.instructions.retain(|i| match i.kind {
            I::Assign {
                destination: Value(dst),
                ..
            } if !needed[dst.0] => {
                removed.push(Removed {
                    instruction: i.original_instruction,
                    value: dst,
                    origin: i.origin,
                });
                false
            }
            _ => true,
        });
        b.terminator.kind.for_edges_mut(|edge| {
            let mut mask = keep[edge.target.0].iter();
            edge.arguments.retain(|_| *mask.next().unwrap());
        });
    }
    let mut map = Vec::with_capacity(needed.len());
    let mut next = 0;
    f.values.retain(|_| {
        let used = needed[map.len()];
        map.push(used.then_some(ValueId(next)));
        next += usize::from(used);
        used
    });
    f.rename_values(|v| map[v.0].expect("live definition"));
    map
}
