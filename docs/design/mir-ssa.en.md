# SSA construction for MIR

[日本語](mir-ssa.ja.md) · [IR stages](ir-stages.en.md) · [Issue #94](https://github.com/Cerune-Lang/Cerune/issues/94)

## Status and decisions

In SSA, each value ID has one definition. Assigning a new value to a `mut` variable gives that value a new ID. At a merge, the edge taken at run time supplies the block arguments.

Cerune retains the original MIR when it constructs SSA. Use `--ssa` to inspect or run SSA, lower it back to MIR for native code generation, or save the transformation records. Examples such as [ssa_values.ceru](../../examples/ir_stages/ssa_values.ceru) compare results across HIR, original MIR, SSA and the VM.

| Decision | Direction | Reason |
| --- | --- | --- |
| Pass selection | Construct SSA from MIR and apply the requested optimization | Compare the program before and after each change |
| Merge values | Typed block arguments and edge arguments | Trace values through branches, short-circuit evaluation and loops |
| Values assigned IDs | Boolean, integer, `f32` and `f64` locals and temporaries | Track each assignment |
| Other values | Keep typed storage slots | Preserve ownership and lifetimes for strings, arrays and named types |
| Execution comparison | Run original MIR and SSA in their respective interpreters | Check how transformed instructions and edges affect results |
| Native code | Validate SSA, lower it to MIR and use the existing LIR path | Inspect the instructions added to transfer values on edges |

This representation is **scalar SSA**. An array occupies a slot as a whole, and the executor manages heap state. The output header and the list of locals identify the use of slots.

Compare how [MLIR block arguments](https://mlir.llvm.org/docs/LangRef/#blocks) and [LLVM phi instructions](https://llvm.org/docs/LangRef.html#phi-instruction) express merge values. Cerune implements this transformation in Rust.

## Mapping from existing implementation

Initial SSA construction carries forward MIR instructions and values as follows.

| Current implementation | SSA treatment |
| --- | --- |
| `Assign` and empty-path `Store` in [mir/mod.rs](../../src/mir/mod.rs) | Each write to a promoted local defines a new `ValueId`. Reassignment becomes an explicit copy |
| `Operation::Copy` | Keep this instruction as a value read. Dedicated operations handle ownership copies and retains |
| Nonempty-path `Store`, `CheckIndex` | Use slots and SSA indices, preserving the order of checks, right-hand evaluation and updates |
| `Call`, checked operations, allocation, retain/release, output | Retain their block and order, types, ownership mode, and failure origins |
| [validate.rs](../../src/mir/validate.rs) | Validate original MIR types, definite initialization, and preceding index checks before construction |
| [mir_executor.rs](../../src/mir_executor.rs) | Share numeric and heap operations while SSA handles control flow and value references |
| [text.rs](../../src/mir/text.rs), [observation bundle](observation-bundle.en.md) | Keep the original MIR format and add SSA snapshots and transformation mappings |

Evaluate an assignment's RHS before registering the new definition. In `x = x + 1`, the RHS refers to the old x. Function arguments provide entry definitions and retain their ownership mode. Preparing residual-slot arguments must not introduce hidden ownership copies.

An SSA value ID identifies a static definition. Each time a loop executes the same instruction, the ID holds the result for that iteration.

## Representation and construction

[`mir::ssa::Program`](../../src/mir/ssa/mod.rs) stores a copy of the original MIR alongside SSA functions, values and blocks. MIR and SSA share `mir::Operation<R>` and `mir::InstructionKind<R>`. MIR uses `LocalId` for `R`. In SSA, `Operand::Value` refers to a value ID and `Operand::Slot` to a storage slot.

The following functions are available in Rust.

| Function | Operation and result |
| --- | --- |
| `mir::ssa::construct(&mir)` | Validate the input MIR, apply `scalar-ssa-v1`, validate the resulting SSA and return it |
| `mir::ssa::validate(&ssa)` | Validate the original MIR and check SSA definitions, uses, types, edges, slots and instruction mappings |
| `mir::ssa::mapping::emit(&ssa)` | Return the MIR to SSA mapping as text. Each `merge-of` entry identifies the original local whose value an edge supplies |
| `mir::ssa::text::emit(&ssa)` | Validate and return `Cerune scalar SSA v0.1` text for inspection as a `Result<String, mir::Error>` |
| `ssa_executor::run(&ssa)` | Validate and run once, returning standard output as a `Result<String, ExecutionError>` |
| `ssa_executor::prepare(&ssa)` | On successful validation, return a `PreparedProgram` for repeated execution of the same program |
| `mir::ssa::lower(&ssa)` | Expand edge transfers into parallel copies and return MIR and its mapping in `Lowered { program, mapping }` |

The [validator](../../src/mir/ssa/validate.rs) checks the original MIR, accounts for reachable blocks and retained unreachable blocks, and checks that each definition precedes its uses on every path. It maps SSA values to temporaries in a copy of MIR for type, initialization and index checks. Each time a block receives its arguments, previous index checks involving those values expire.

[Initial construction](../../src/mir/ssa/construct.rs) proceeds in this order.

1. Validate MIR and find the blocks reachable from each function entry. Follow both edges even for constant conditions.
2. Choose which locals receive value IDs and which keep slots. Locate the writes and reads.
3. A definition *dominates* a use when every path from entry to that use passes through the definition. Place block arguments at joins in the iterated dominance frontier where the value may be read before the next write. Treat each argument as a new definition and follow loop backedges until the set of arguments stabilizes.
4. Assign value IDs along the dominator tree and supply arguments on each edge. Visit arguments, locals and blocks in a fixed order, preserving instruction order within blocks.
5. Validate the resulting SSA. The [construction tests](../../tests/ssa_construction.rs) also check which definition each read refers to and how instructions, edges and source locations map to the original MIR.

This stage retains the original computations and copies. It keeps a block argument even when every incoming edge supplies the same value.

### Direct SSA execution

The [SSA executor](../../src/ssa_executor.rs) reads SSA instructions and chooses branches and call targets. It consults the original MIR for type definitions, function signatures, slot types, heap limits and source locations. It shares [individual operations](../../src/mir_executor/semantics.rs) on numbers, strings, arrays and ownership with the MIR interpreter.

Both `ssa_executor::run(&ssa)` and the CLI command `run-mir <file> --ssa` validate the entire program on each invocation. A validation failure returns an error before the program performs any input or output.

For repeated execution in Rust, validate once with `ssa_executor::prepare`. This example runs the result of constant folding twice and receives one line of output each time.

```rust
use cerune_lang::{compile_to_ir, mir, mir::ssa, ssa_executor};

fn main() {
    let hir = compile_to_ir("print(20 + 22);").unwrap();
    let mir = mir::lower(&hir).unwrap();
    let input = ssa::construct(&mir).unwrap();
    let optimized = ssa::Pass::ConstFold.apply(&input).unwrap();
    let prepared = ssa_executor::prepare(optimized.program()).unwrap();
    for _ in 0..2 {
        assert_eq!(prepared.run().unwrap(), "42\n");
    }
}
```

A `PreparedProgram` holds a shared reference to the exact `ssa::Program` it validated. Rust keeps that program immutable through the last use of the reference. After editing the program, call `prepare` again on the updated version.

Each run starts at the entry point with fresh heaps and call frames, even after a runtime error. A frame tracks the current block, next instruction, values, slots and return destination. Successful completion includes a check that all owned storage has been released. Use `prepared.run_with_call_limit(limit)` to set the [call depth limit](recursion.en.md).

Pass connections and options to `prepared.run_with_resources(input, output, resources, options)` on each invocation. Each run starts a fresh trace when requested, up to the specified event limit. File writes persist, and a reused input stream continues from its current position. To read the same line again, supply an input stream positioned at that line.

When execution stops with an error, `ExecutionError` provides the following details.

| Method | Information |
| --- | --- |
| `kind()` | Categories include validation, I/O, call depth, runtime failure and internal inconsistency (`InvalidMir`) |
| `origin()` / `runtime_failure()` | Source location of the failing operation and, when applicable, the failure code, `NodeId`, `SourceId` and `Span` |
| `location()` | Function and SSA block IDs with the corresponding original MIR block and instruction IDs |
| `output()` | Output captured before the failure by methods such as `run`. `run_with_resources` writes directly to the supplied destination |

### Unreachable blocks

SSA construction converts blocks reachable from function entry. Unreachable blocks have different initialization guarantees, so their instructions, edges and source locations remain in the original MIR. Follow `reason=unreachable` in the mapping to find those blocks. Validation checks that executable edges lead to SSA blocks.

When [sparse conditional constant propagation (SCCP)](ssa-sccp.en.md) resolves a branch, blocks that become unreachable join the retained list. Lowering after SCCP keeps each listed block's original number, clears its instructions and sets its terminator to `Unreachable`.

### Edge arguments

For `jump join(a, b)`, read **both** outgoing values before simultaneously binding the destination arguments. Edge arguments are existing value IDs, never embedded expressions, calls, or slot reads. A branch transfers along the selected edge only. Keep edge identities and arguments distinct even when then/else target the same block.

For the loop edge `jump head(right, left)`, sequential assignment could overwrite one of the values before the swap completes. Lowering uses MIR temporaries for SSA definitions and block arguments and keeps source binding names in the mapping. Each selected edge carrying arguments gets a helper block that copies through temporaries, preserving the program's I/O and ownership operations.

### SSA→MIR and Native

[lower.rs](../../src/mir/ssa/lower.rs) validates SSA, converts it into per-value temporaries and parallel edge copies, and validates the resulting MIR with the ordinary validator. It does not select the original MIR body for execution. Input snapshots remain unchanged.

| Input | Lowering and observation |
| --- | --- |
| SSA values/block arguments | Allocate a dedicated Temporary per value, recording its original LocalId |
| Function parameters | Preserve signature bindings and copy scalar parameters into SSA temporaries in an added entry block |
| Edges with arguments | A helper block reads all inputs, writes every destination, then jumps to the original target |
| Original instructions and failures | Keep `InstructionId` and `SourceOrigin`. Mark added copies as `ssa-edge-copy` or `ssa-parameter-copy` |
| Unreachable blocks | Keep original block numbers and ordinarily restore original instructions. After SCCP, use `Unreachable` terminators |
| Native | Pass `Lowered.program` to existing MIR→LIR→ASM/Object generation |

Edges without arguments transfer directly. Jumps and branches carrying arguments use parallel copies. The two arms of a branch keep distinct edges even when they share a destination. Dedicated temporaries and copy instructions can increase stack usage and instruction counts. String and array limits and ownership operations stay unchanged.

The mapping text is `Cerune SSA lowering mapping v0.1`, recording `ssa-lower-v1`. Follow SSA values to MIR locals, SSA blocks to original-numbered MIR blocks, edges to helper/read/write instructions, and parameters to entry copies. Existing MIR→LIR annotations and Object symbols continue the correspondence.

## Example representation

[ssa_values.ceru](../../examples/ir_stages/ssa_values.ceru) chooses a value with if, adds 0 and 2 in a loop, and swaps two values three times in a separate loop. IR/non-SSA MIR/SSA/VM routes should print `14\n16\n20\n10\n`.

The following is **explanatory shorthand, not current generated output or a finalized text grammar**. It omits literal/copy operations and origin annotations. Actual SSA construction will retain the original operations.

```text
Non-SSA:
  then: total = checked_add(total, 2); jump join
  else: total = checked_add(total, 4); jump join
  join: ... use total ...

Proposed SSA:
  then: v_then = checked_add(v_seed, 2); jump join(v_then)
  else: v_else = checked_add(v_seed, 4); jump join(v_else)
  join(v_total: u8): ... use v_total ...

Loop backedge:
  head(v_left: u8, v_right: u8, v_index: u8):
    ...
    jump head(v_right, v_left, v_next_index)
```

The [Rust API example](../../experiments/ssa/README.en.md) prints hand-authored SSA without arguments, or automatically constructs SSA from actual MIR when given a source file. Both modes display separate `original-mir` and `ssa` sections. Explicit `--run source.ceru` directly executes SSA.

```sh
cargo run --quiet --example ssa_model -- examples/ir_stages/ssa_values.ceru
cargo run --quiet --example ssa_model -- examples/ir_stages/owned_values.ceru
cargo run --quiet --example ssa_model -- --run examples/ir_stages/ssa_values.ceru
```

In the current `ssa_values` example, both arms of the conditional supply `bb3(v13)`. The loop condition `bb4(v16, v17)` receives total and index, and the update block `bb7(v25)` receives the current total. Follow `mir-iN` and `original-local` back to the original MIR. These IDs depend on the source and compiler version.

These commands are available for Cerune source today.

```sh
cargo run --quiet -- run examples/ir_stages/ssa_values.ceru
cargo run --quiet -- run-mir examples/ir_stages/ssa_values.ceru
cargo run --quiet -- run-mir examples/ir_stages/ssa_values.ceru --ssa
cargo run --quiet -- run-vm examples/ir_stages/ssa_values.ceru
cargo run --quiet -- emit-mir examples/ir_stages/ssa_values.ceru -o target/ssa_values.mir.txt
cargo run --quiet -- emit-mir examples/ir_stages/ssa_values.ceru --ssa -o target/ssa_values.ssa.txt
cargo run --quiet -- observe examples/ir_stages/ssa_values.ceru --ssa --target x86_64-unknown-linux-gnu -o target/ssa-observation
```

## Validation and semantic preservation

The [SSA validator](../../src/mir/ssa/validate.rs) performs the following checks.

| Check | Rejected examples |
| --- | --- |
| Unique definitions and function-local references | Duplicate ValueId, another function's value, unknown value |
| Dominance and within-block order | Using a branch-only value directly after a merge, reading a later definition first |
| Arguments and edges | Wrong argument count/type, entry/signature mismatch, unknown block |
| Initialization and residual slots | Uninitialized slot read, indexed store before checks, ownership-mode mismatch |
| Origins and mappings | An instruction ID or source location that disagrees with the original, or an instruction sequence that differs from a replayed optimization |
| Unreachable section | Executable edge into an unconverted record |

A block argument is defined at the receiving block's entry. The incoming value is used at the sending block's terminator. The same order applies to self-loops. Slots follow the MIR rules for types, initialization and index checks.

Initial construction preserves the original operation order and failure sites while passing values at joins. Value and block IDs can change. [Execution comparisons](../../tests/ssa_executor.rs) and the Lean examples below check agreement with the original computation. A general proof covering heap aliases and lifetimes remains open.

Comparison criteria include return values, output bytes, failure codes and sites, prior output, evaluation order, short-circuit behavior and copy independence. They also cover string and array limits, the timing of allocations and releases, floating-point evaluation order, NaN and negative zero.

## Observation, CLI, and implementation order

`emit-mir <file> --ssa` displays the original MIR and SSA. `run-mir <file> --ssa` supports the same heap limits, default diagnostics and `runtime-v1` diagnostics as the MIR route. With `--ssa`, `emit-asm` and `emit-obj` lower SSA back to MIR before generating code. Specify `--ssa` once on a supported command. To try an optimization, pass one of the names below to `--pass`.

The default [observation bundle](observation-bundle.en.md) uses v1. Adding only `--ssa` to `observe` selects v3, which saves the original MIR, SSA, reconstructed MIR, both mappings and assembly for the original and SSA routes. Follow `scalar-ssa-v1` and `ssa-lower-v1` in `manifest.json` to see their order, inputs, outputs and mappings. Adding `--pass` also saves the following records.

| Pass selected by `--pass` | Format and file | What to inspect |
| --- | --- | --- |
| [`ssa-const-fold-v1`](ssa-constant-folding.en.md) | v5 `program.fold.json` | Constants that replace operations within a block and the evidence for each replacement |
| [`ssa-copy-elim-v1`](ssa-copy-elimination.en.md) | v6 `program.copies.json` | Removed integer and Boolean copies and the replacement value IDs |
| [`ssa-sccp-v1`](ssa-sccp.en.md) | v7 `program.sccp.json` | Constant replacements, branch decisions, removed instructions and block ID mappings |
| [`ssa-licm-v1`](ssa-licm.en.md) | v8 `program.licm.json` | Instructions moved before a loop and their source and destination blocks |

For copy elimination, sparse conditional constant propagation (SCCP) and loop-invariant code motion (LICM), validation reconstructs the transformation from the original MIR and compares each function with the result. For plain and constant-folded SSA, it checks the instruction count, ordered instruction IDs and source locations against each original block.

In the Rust example above, `optimized.record()` returns the transformation record. To check the evidence for constant folding, call `verify(&input)` on the value inside `Optimized::Folded`, passing the original SSA. This [example covering all four passes](../../experiments/timing/inventory_stages/check.rs) uses each pass's `verify` method to check the resulting instructions and records, then compares output.

The following table summarizes the checks at each stage.

| Order | Work | Completion criteria |
| --- | --- | --- |
| 1 (implemented) | Value and edge representation, validation and text output | Hand-built branches, loops, parallel arguments and slots exercise checks for invalid definitions, edges and initialization |
| 2 (implemented) | MIR→SSA and mappings | Straight-line, branch/short-circuit, loop, and residual-slot conversion. Check baseline preservation, operations/edges/origins/latest definitions, unreachable records, and determinism for all runnable examples |
| 3 (implemented) | Direct SSA evaluation, CLI, and bundle integration | Compare HIR/MIR/SSA/VM using baseline examples and existing MIR/runtime tests, including heap budgets, prior output, and failure origins |
| 4 (implemented) | SSA→MIR and Native | Observe parallel copies and helper blocks and compare ASM and object execution on Windows and Linux |
| 5 (finite fixtures implemented) | Lean correspondence | Check concrete MIR→SSA→MIR fixtures using the independent SSA control model described below |
| 6 (implemented) | Four SSA optimizations | Check the original MIR, SSA before and after transformation, and each pass record |

## Finite-fixture Lean verification

The [proof experiment](../../experiments/lean/README.en.md#ssa-verification) exports baseline MIR, SSA and reconstructed MIR. The SSA evaluator models values, selected edges and simultaneous argument binding independently. It reads every incoming value before binding arguments and shares individual operations and instruction execution with the MIR model.

The implemented checks have the following scope.

| Item | Coverage |
| --- | --- |
| Programs | Seven fixtures (increment, if/short-circuit, while, break/continue, nesting, for, update overflow), a join and three swaps. One extra SSA API fixture swaps header arguments directly on the backedge |
| Correspondence and completion | Compare baseline MIR, SSA and reconstructed MIR across all 256 u8 inputs for each fixture, including returned values or overflow NodeId/SourceId/Span. Completion theorems require all cases to finish within explicit bounds |
| Bounds | 64 block visits for baseline MIR/SSA, 128 for reconstructed MIR. This proves neither bound inference nor general termination. Equal exhaustion in all routes fails the completion theorem |
| Independent properties | Join returns +3 for 0–127, +2 for 128–253, and fails at the return addition for 254–255. Swapping returns the original input. Correspondence transfers SSA properties to reconstructed MIR |
| Rejected mutations | Wrong join argument, missing loop update, sequential SSA binding, sequential lowered copies, failure origin, fuel, and user property |
| Execution comparison | Execute all three Lean models and compare every input with HIR, baseline MIR, SSA, reconstructed MIR, and VM using the same definitions as the proofs |
| Observations | Separately retain source, HIR, baseline MIR, SSA, reconstructed MIR, both mappings, Lean definitions/proofs, execution output, and rejected cases |

The Lean 4.34.1 kernel checks proofs. The test requires exactly one standard axiom dependency, `propext`, and rejects `sorry`, custom axioms and `native_decide`. The Rust exporters and shared operation semantics remain trusted parts requiring review and execution comparison.

Proofs cover selected pure u8 functions. Printing callers, general calls, residual slots, other numeric types, heap, output traces, Native, and general transformation correctness remain unproved. Unsupported operations are rejected rather than omitted. Default non-SSA routes, observation bundles, and optimization lists stay unchanged. Execution comparison, finite-fixture proofs, and general semantic-preservation proofs are separate results.
