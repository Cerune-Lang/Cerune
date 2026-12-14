//! Immediate dominators for a checked MIR or SSA control-flow graph.
use super::BlockId;
use std::ops::Range;

pub(super) struct Dominators {
    pub order: Vec<usize>,
    pub predecessors: Vec<Vec<usize>>,
    pub parent: Vec<Option<usize>>,
}

impl Dominators {
    /// The caller checks the entry and edge targets before traversing the graph.
    pub fn compute(
        entry: BlockId,
        count: usize,
        successors: impl Fn(usize) -> Vec<BlockId>,
    ) -> Self {
        let mut order = Vec::with_capacity(count);
        let mut predecessors = vec![Vec::new(); count];
        let mut seen = vec![false; count];
        let mut stack = vec![(entry.0, false)];
        while let Some((block, leaving)) = stack.pop() {
            if leaving {
                order.push(block);
            } else if !seen[block] {
                seen[block] = true;
                stack.push((block, true));
                for next in successors(block) {
                    predecessors[next.0].push(block);
                    stack.push((next.0, false));
                }
            }
        }
        order.reverse();
        let mut rank = vec![0; count];
        for (position, &block) in order.iter().enumerate() {
            rank[block] = position;
        }

        // In reverse postorder every non-entry block has a processed predecessor.
        // Loop edges can move the common ancestor closer to the entry on later visits.
        let mut parent = vec![None; count];
        parent[entry.0] = Some(entry.0);
        loop {
            let mut changed = false;
            for &block in &order[1..] {
                let next = predecessors[block]
                    .iter()
                    .copied()
                    .filter(|&p| parent[p].is_some())
                    .reduce(|mut a, mut b| {
                        while a != b {
                            if rank[a] > rank[b] {
                                a = parent[a].expect("known predecessor");
                            } else {
                                b = parent[b].expect("known predecessor");
                            }
                        }
                        a
                    });
                debug_assert!(next.is_some());
                if parent[block] != next {
                    parent[block] = next;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        parent[entry.0] = None;
        Self {
            order,
            predecessors,
            parent,
        }
    }

    /// Each subtree occupies one contiguous range of preorder numbers.
    pub fn intervals(&self) -> Vec<Range<usize>> {
        let mut children = vec![Vec::new(); self.parent.len()];
        for (child, parent) in self.parent.iter().copied().enumerate() {
            if let Some(p) = parent {
                children[p].push(child);
            }
        }
        let mut ranges = vec![0..0; children.len()];
        let mut stack = vec![(self.order[0], false)];
        let mut next = 0;
        while let Some((block, leaving)) = stack.pop() {
            if leaving {
                ranges[block].end = next;
            } else {
                ranges[block].start = next;
                next += 1;
                stack.push((block, true));
                stack.extend(children[block].iter().map(|&child| (child, false)));
            }
        }
        ranges
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A block dominates a reachable destination exactly when removing the
    // block makes the destination unreachable. This check uses no tree.
    fn reachable(edges: &[Vec<BlockId>], entry: usize, removed: Option<usize>) -> Vec<bool> {
        let mut path = vec![entry];
        let mut seen = vec![false; edges.len()];
        while let Some(b) = path.pop() {
            if removed != Some(b) && !seen[b] {
                seen[b] = true;
                path.extend(edges[b].iter().map(|to| to.0));
            }
        }
        seen
    }

    #[test]
    fn all_four_block_graphs_with_up_to_two_distinct_successors_match_removal() {
        // Enumerate successor sets, including self edges and irreducible loops.
        let options: Vec<Vec<BlockId>> = (0u32..16)
            .filter(|mask| mask.count_ones() <= 2)
            .map(|mask| {
                (0..4)
                    .filter(|i| mask & (1 << i) != 0)
                    .map(BlockId)
                    .collect()
            })
            .collect();
        for mut index in 0..options.len().pow(4) {
            let edges: Vec<_> = (0..4)
                .map(|_| {
                    let i = index % options.len();
                    index /= options.len();
                    options[i].clone()
                })
                .collect();
            let entry = 2;
            let graph = Dominators::compute(BlockId(entry), 4, |id| edges[id].clone());
            let active = reachable(&edges, entry, None);
            let ranges = graph.intervals();
            for d in 0..4 {
                let without = reachable(&edges, entry, Some(d));
                for b in 0..4 {
                    if active[b] {
                        assert_eq!(
                            ranges[d].contains(&ranges[b].start),
                            !without[b],
                            "{edges:?}: {d} -> {b}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn deep_graph_and_parallel_edges_use_an_explicit_stack() {
        let n = 20000;
        let tree = Dominators::compute(BlockId(0), n, |id| {
            if id + 1 < n {
                vec![BlockId(id + 1); 2]
            } else {
                vec![BlockId(0)]
            }
        });
        assert_eq!(tree.parent[0], None);
        assert_eq!(tree.parent[n - 1], Some(n - 2));
        let ranges = tree.intervals();
        assert_eq!(ranges[0], 0..n);
        assert_eq!(ranges[n - 1], n - 1..n);
    }
}
