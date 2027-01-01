//! Inspect VM array costs after completing all timed samples.
use cerune_lang::{
    bytecode::{BytecodeProgram, Instruction, InstructionKind as Op, InstructionOrigin, Type},
    ir::DEFAULT_ARRAY_HEAP_LIMIT,
    run_bytecode,
    runtime::FailureCode,
    source::SourceMap,
};
use std::{collections::BTreeMap, fmt::Write};

// Add a stack-neutral print after each array operation in an untimed copy.
// Jumps still land on the first instruction of their original target.
fn mark(code: &mut Vec<Instruction>, sources: &SourceMap) {
    let mut targets = Vec::with_capacity(code.len() + 1);
    for instruction in std::mem::take(code) {
        targets.push(code.len());
        let kind = match instruction.kind {
            Op::ArrayInitialize => "initialize",
            Op::ArrayAllocate { .. } => "allocate",
            Op::ArrayReserve { .. } => "reserve",
            Op::ArrayFree => "free",
            _ => {
                code.push(instruction);
                continue;
            }
        };
        let text = match instruction.origin {
            InstructionOrigin::Source { span, .. } => sources.slice(span).unwrap(),
            InstructionOrigin::Synthetic => "<generated>",
        };
        code.push(instruction);
        let site = text.split_whitespace().collect::<Vec<_>>().join(" ");
        code.push(Instruction::synthetic(Op::PushString(format!(
            "@{kind} {site}"
        ))));
        code.push(Instruction::synthetic(Op::Print(Type::String)));
    }
    targets.push(code.len());
    for instruction in code {
        if let Op::Jump(to) | Op::JumpIfFalse(to) = &mut instruction.kind {
            *to = targets[*to];
        }
    }
}

pub fn counts(
    sources: &SourceMap,
    mut code: BytecodeProgram,
    expected: &str,
) -> BTreeMap<String, usize> {
    mark(&mut code.instructions, sources);
    for function in &mut code.functions {
        mark(&mut function.instructions, sources);
    }
    let output = run_bytecode(&code).unwrap();
    let mut counts = BTreeMap::new();
    let mut report = String::new();
    for line in output.lines() {
        if let Some(operation) = line.strip_prefix('@') {
            *counts.entry(operation.to_owned()).or_insert(0) += 1;
        } else {
            writeln!(report, "{line}").unwrap();
        }
    }
    assert_eq!(report, expected);
    counts
}

pub fn minimum(code: &mut BytecodeProgram, expected: &str) -> u64 {
    let mut succeeds = |limit| {
        code.array_heap_limit = limit;
        match run_bytecode(code) {
            Ok(output) => {
                assert_eq!(output, expected);
                true
            }
            Err(error) => {
                assert_eq!(
                    error.runtime_failure().unwrap().code,
                    FailureCode::AllocationLimitExceeded
                );
                false
            }
        }
    };
    let (mut lo, mut hi) = (0, DEFAULT_ARRAY_HEAP_LIMIT);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if succeeds(mid) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    assert!(lo == 0 || !succeeds(lo - 1));
    // Leave the program at the successful limit for the instrumented run.
    assert!(succeeds(lo));
    lo
}
