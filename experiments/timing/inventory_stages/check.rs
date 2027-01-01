use super::{EXPECTED, Inventory, METHODS, PROFILES};
use cerune_lang::{
    mir::ssa::{self, Optimized, Pass, Program},
    ssa_executor,
};
use std::fmt::Write;

// Static instruction counts cover all functions and main. Each block stores
// its arguments and terminator separately from its instructions.
fn instructions(program: &Program) -> usize {
    program
        .functions
        .iter()
        .chain([&program.main])
        .flat_map(|f| &f.blocks)
        .map(|b| b.instructions.len())
        .sum()
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    instructions: usize,
    folded: usize,
    copies: usize,
    sccp_replaced: usize,
    sccp_resolved: usize,
    sccp_removed: usize,
    sccp_blocks_removed: usize,
    hoisted: usize,
}

fn replay(program: &Program, stage: &str) {
    ssa::validate(program).unwrap();
    assert_eq!(
        ssa_executor::run(program).unwrap().as_bytes(),
        EXPECTED,
        "{stage}"
    );
}

fn inspect(input: &Program) -> Counts {
    replay(input, "ssa");
    let mut counts = Counts {
        instructions: instructions(input),
        ..Counts::default()
    };
    for pass in Pass::ALL {
        let optimized = pass.apply(input).unwrap();
        let record = optimized.record();
        assert_eq!(record["pass"].as_str(), Some(pass.name()));
        let sum = |key: &str| -> usize {
            record["functions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f[key].as_array().unwrap().len())
                .sum()
        };
        match &optimized {
            Optimized::Folded(pass) => {
                pass.verify(input).unwrap();
                counts.folded = pass.count();
            }
            Optimized::Coalesced(pass) => {
                pass.verify(input).unwrap();
                counts.copies = pass.count();
                assert_eq!(
                    counts.instructions,
                    instructions(optimized.program()) + counts.copies
                );
            }
            Optimized::Simplified(pass) => {
                pass.verify(input).unwrap();
                // SCCP can replace an assignment and then remove it as unused.
                counts.sccp_replaced = sum("replaced");
                counts.sccp_resolved = sum("decisions");
                counts.sccp_removed = sum("removed");
                counts.sccp_blocks_removed = record["functions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .flat_map(|f| f["block_map"].as_array().unwrap())
                    .filter(|block| block.is_null())
                    .count();
            }
            Optimized::Hoisted(pass) => {
                pass.verify(input).unwrap();
                // One instruction can move out of several nested loops.
                counts.hoisted = sum("moves");
                assert_eq!(counts.instructions, instructions(optimized.program()));
            }
        }
        replay(optimized.program(), pass.name());
    }
    counts
}

pub(super) fn report(input: &Inventory) -> String {
    let mut csv = String::from(
        "method,instructions,folded,copies,sccp_replaced,sccp_resolved,sccp_removed,sccp_blocks_removed,hoisted\n",
    );
    for method in METHODS {
        let [a, b] = PROFILES.map(|(profile, _)| inspect(&input.ssa(profile, method)));
        assert_eq!(a, b, "profile mismatch in {method}");
        writeln!(
            csv,
            "{method},{},{},{},{},{},{},{},{}",
            a.instructions,
            a.folded,
            a.copies,
            a.sccp_replaced,
            a.sccp_resolved,
            a.sccp_removed,
            a.sccp_blocks_removed,
            a.hoisted
        )
        .unwrap();
    }
    csv
}
