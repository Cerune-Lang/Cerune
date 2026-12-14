# SSA constant folding

[日本語](ssa-constant-folding.ja.md) · [SSA](mir-ssa.en.md) · [Observation files](observation-bundle.en.md) · [Issue #94](https://github.com/Cerune-Lang/Cerune/issues/94)

## What changes

The compiler knows both operands of `6 * 7` in [constant_candidates.ceru](../../examples/ir_stages/constant_candidates.ceru). Add `--pass ssa-const-fold-v1` to `--ssa` to replace the multiplication with a literal of the same type.

```text
Before  mir-i2 v2 = binary.Multiply v0, v1 ; hir=#13 source=0 bytes=281..286
After   mir-i2 v2 = 42                     ; hir=#13 source=0 bytes=281..286
```

The instruction, value ID and source location stay the same. The byte offsets above assume LF line endings. Choose a new output directory.

```sh
cerune run-mir examples/ir_stages/constant_candidates.ceru --ssa --pass ssa-const-fold-v1
cerune observe examples/ir_stages/constant_candidates.ceru --ssa --pass ssa-const-fold-v1 --lir --target x86_64-unknown-linux-gnu -o folded
```

The eight lines contain `42 / 18446744073709551615 / true / false / true / 4 / 10 / 7`. The second value is the u64 maximum. A call prints 4 before the sum prints 10. Short-circuiting skips a function that would overflow.

## Eligible operations

The [pass](../../src/mir/ssa/fold.rs) clones the validated SSA, starts with an empty table in each basic block and visits instructions once in order.

| Instruction | Known value | Emitted instruction |
| --- | --- | --- |
| Integer literal of any of the eight widths and signs, or bool | Type and value | Original literal |
| Copy of a known value | Source ID, type and value | Original copy |
| Checked and wrapping integer addition, subtraction and multiplication, six comparisons, bool equality and inequality | Result if both operands are known and evaluation succeeds | Result literal on success, original operation otherwise |
| Parameters, definitions from other blocks and other operations | Unknown | Original instruction |

The pass calls the executor's `runtime::value::binary`. In [constant_overflow.ceru](../../examples/runtime_failures/constant_overflow.ceru), `limit + 1` exceeds u8. Keeping the addition lets execution print 7 before it reports `integer-overflow` at the original expression. Validation checks types and references before and after the pass.

The frontend evaluates source-level `const` expressions. This pass works on runtime expressions. Unary operators, division, remainder, bit operations, conversions, floating-point math, calls, strings, arrays, ownership and I/O retain their order.

## Follow the transformation

```text
HIR → baseline MIR ────────────────────────────→ baseline ASM
            └→ SSA ┬→ MIR ─────────────────────→ SSA-derived ASM
                   └→ ssa-const-fold-v1 → SSA → MIR → optimized ASM
```

Version 5 of `observe` adds the following files to the baseline set. In `manifest.json`, `transformations` gives the order, name, options, input and output of each step. `artifact_inputs` identifies the input for each generated stage.

| File | Contents |
| --- | --- |
| `program.folded.ssa.txt` | SSA after folding |
| `program.folded.ssa-map.txt` | Correspondence with original MIR |
| `program.fold.json` | Types, values, inputs and origins |
| `program.folded.mir.txt` | MIR reconstructed from folded SSA |
| `program.folded-map.txt` | SSA values and MIR locals |
| `program.folded.lir.txt` | LIR with `--lir` |
| `program.folded.origins.s` | Assembly from the optimized route |

The example replaces six operations. In `program.fold.json`, follow `inputs` from an entry with `replaced` set to true to its operands, copies and original literals in that block and function. Each entry records the original MIR block and instruction, type, NodeId, SourceId and byte span. Decimal strings preserve all u64 values. A selected pass with zero changes still has a name and count.

The two flags work with `emit-mir`, `run-mir`, `emit-lir`, `emit-asm`, `emit-obj`, `observe` and `build native`. Each flag can occur once. Native builds retain `program.ssa.txt` and evidence, then derive `program.ssa-lowered.mir.txt` and later stages from the selected SSA. `release native` packages the build files and records the selected pass.

## Tests and measurements

The Rust API `mir::ssa::fold::fold` borrows the input and returns the resulting SSA and evidence. `verify` recomputes the pass and checks values and origins. A second application keeps the same SSA and reports zero replacements. [Executor comparisons](../../tests/ssa_executor.rs) cover runnable examples, runtime failures and array and string budgets across HIR, MIR, SSA, reconstructed MIR and VM. [Native tests](../../tests/ssa_native.rs) exercise linked assembly and object files.

For the [Lean fixture](../../experiments/lean/ssa_fold.ceru), the proofs check completion and outcomes on all 256 inputs across both SSA snapshots, original MIR and reconstructed MIR. Inputs below 128 return the input plus 20. Other inputs overflow at the specified addition. Three mutations change the value, type and failure origin. Lean rejects all three. The proof covers this specific u8 function.

```cerune
mut total: i64 = 0;
for (mut i: i64 = 0; i < 200000; i = i + 1) {
    total = total + (13 * 5 + 7 * 9);
}
print(total);
```

On Windows x64 we compared release builds of `run-mir --ssa` with and without the pass. After one warmup each, we alternated the order for seven pairs. Median process duration went from 256.95 ms to 228.63 ms. Median peak working set sampled every 3 ms went from 8,196 KiB to 8,272 KiB. Both printed 25600000. On shorter runs the cost of folding can outweigh the savings.

## Further work

[Integer and boolean copy elimination](ssa-copy-elimination.en.md) covers joins and loop transfers. Dead instruction removal needs checks for traps, allocations, releases and output. Branch simplification needs checks for short-circuiting and reachability. Each is a candidate for its own named pass and record.
