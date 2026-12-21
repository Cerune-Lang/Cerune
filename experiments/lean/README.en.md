# Lean verification experiment

[日本語](README.md)

The experimental generator verifies the `u8` functions `increment`, `choose`, `advance` and `swap` using HIR, MIR, SSA and MIR lowered from SSA as produced by Cerune. The calling `print` statements and other functions fall outside these proofs.

[Checking short circuits with K](../../docs/design/lean-k-verification.en.md) · [Lean verification scope and design](../../docs/design/lean-verification.en.md)

## Files

Proofs, inputs, and generation tools live here; `examples/` remains the Cerune program list.

| File | Purpose |
| --- | --- |
| [increment.ceru](increment.ceru) | Checked u8 increment |
| [Model.lean](Model.lean) | HIR parameters, constants, addition, overflow, and origins |
| [MirModel.lean](MirModel.lean) | Independent typed locals, instructions, and CFG semantics |
| [branch.ceru](branch.ceru) · [BranchModel.lean](BranchModel.lean) | If/short-circuit fixture and HIR reference model |
| [branch.rs](branch.rs) · [BranchProperties.lean](BranchProperties.lean) | HIR branch exporter and independent properties |
| [emit.rs](emit.rs) | HIR reference terms and direct Lean code |
| [mir.rs](mir.rs) | Exports the supplied MIR snapshot, without rebuilding it from HIR |
| [Properties.lean](Properties.lean) | Independent properties and transfer to HIR/MIR |
| [loop.ceru](loop.ceru) · [LoopModel.lean](LoopModel.lean) | Four increments and structured HIR while/local semantics |
| [LoopCorrespondence.lean](LoopCorrespondence.lean) | Shared loop correspondence and completion theorems |
| [loops.rs](loops.rs) · [LoopProperties.lean](LoopProperties.lean) | Exporter with explicit bounds and plain-while specification |
| [loop_control.ceru](loop_control.ceru) · [LoopControlProperties.lean](LoopControlProperties.lean) | Break/continue inside if; body/return failure origins |
| [nested_loop_control.ceru](nested_loop_control.ceru) · [NestedControlProperties.lean](NestedControlProperties.lean) | Innermost-loop behavior |
| [for_control.ceru](for_control.ceru) · [ForProperties.lean](ForProperties.lean) | Initialization, continue through update, break skipping update |
| [for_update_failure.ceru](for_update_failure.ceru) · [ForFailureProperties.lean](ForFailureProperties.lean) | Expected failure distinguishing update and body overflow |
| [ImageSlots.lean](ImageSlots.lean) | Which variables a saved VM program can read after a branch |
| [Instruction.lean](Instruction.lean) | Recover the opcode and operand from a 32-bit instruction |
| [ImageNodes.lean](ImageNodes.lean) | Recover IDs, source ranges and operations in order and check byte limits for IR 40, 42 and 43 |
| [ImageFields.lean](ImageFields.lean) | Count record elements, compute row widths and check field visits during retain and release |
| [SliceWindow.lean](SliceWindow.lean) | Indices, lengths and invalid requests when slicing a borrowed range |
| [FileRead.lean](FileRead.lean) | Native read sizes, the EOF probe at the limit and the destination of each byte |
| [FileWrite.lean](FileWrite.lean) | Where a short write resumes and why an invalid count leaves the saved length uncertain |
| [LittleEndian.lean](LittleEndian.lean) | Valid read positions, preserved bits and relative branch destinations |
| [ObjectTables.lean](ObjectTables.lean) | ELF64 row numbers, COFF rows and string offsets |
| [CheckedI64.lean](CheckedI64.lean) | Prove results and stop conditions for signed `i64` arithmetic |
| [main.rs](main.rs) · [lean-toolchain](lean-toolchain) | Development tool and pinned checker |

## When an i64 result can be stored

For example, `-17 / 4` gives −4 because division truncates toward zero. Dividing −2⁶³ by −1 exceeds the largest signed result by one. The x86-64 [lowering pass](../../src/codegen/x86_64/lower.rs) checks for failures before division and checks overflow immediately after addition, subtraction, multiplication and negation.

For all 64-bit inputs, [the Lean model](CheckedI64.lean) proves that the tests and results below agree with computing over mathematical integers and checking the inclusive range −2⁶³ through 2⁶³−1.

| Expression | When execution stops | Theorem |
| --- | --- | --- |
| `x + y` | The inputs have the same sign and the result has the opposite sign to `x`. | `add_correct` |
| `x - y` | The inputs have different signs and the result has the opposite sign to `x`. | `sub_correct` |
| `x * y` | The product of the two sign-extended 128-bit operands falls outside the range. | `mul_correct` |
| `-x` | The input is −2⁶³. | `neg_correct` |
| `x / y` | A zero divisor causes division by zero. Dividing −2⁶³ by −1 causes division overflow. | `div_correct` |

The 128-bit product describes the overflow condition. The actual [machine code](../../src/codegen/x86_64/emit.rs) reads the overflow flag from `imul`. [Execution tests](../../tests/support/runtime_cases.rs) compare the stop location and preceding output across routes. [Proof tests](../../tests/lean_verification.rs) inject nine errors, one at a time, including zero-extending an operand, reporting the wrong reason for a zero divisor and rounding a quotient toward negative infinity.

## Reading variables after a branch

Suppose the left path writes slots 63 and 64 and the right path writes slots 64 and 255. After the paths join, only slot 64 has a value on both paths.

The [VM image verifier](../../src/ir/image/machine/verify.rs) tracks slots 0–255 in four 64-bit words. Lean proves three properties of this model.

| Theorem | Slots available to read |
| --- | --- |
| `read_empty` | None in an empty state |
| `read_insert` | Previously initialized slots and the slot just written |
| `read_join` | Slots initialized on both paths |

The proof covers the four-word model. A Rust test checks the bit positions, writes, reads, and joins in the implementation across all 65,536 slot pairs. The [Lean test](../../tests/lean_verification.rs) also checks that four mutations break the proof, including accepting a write from just one path.

## Packing and reading instructions

The [instruction example](../images/instruction.ceru) converts the results of a shift and a mask to `u8` and `u16`. For every opcode and operand, [extract](Instruction.lean) proves equality with the original values while both results still have 32 bits. The [Rust tests](../../tests/main_entry/images.rs) check types and stop sites after loading.

## How many items does a record occupy?

Suppose a point has two coordinates and a record stores 64 points and one label.

| Field | Copies | Items per copy | Running total |
| --- | ---: | ---: | ---: |
| Points | 64 | 2 | 128 |
| Label | 1 | 1 | 129 |

[The reader](../../src/ir/image/records.rs) multiplies the two counts for each field and adds the product to the total. It stops above 4,096 items. An empty record counts as one item.

In [ImageNodes](ImageNodes.lean), `restore` proves that a sequence of five-field rows preserves the IDs, ranges and operations in order. Given equal lengths for the values and delimiters, `fits` checks the byte limit using the 31 bytes saved per node and the 37 bytes added to the header. [Rust tests](../../src/ir/image/tests/compact.rs) check actual JSON sizes, mixed encodings and the origins used for diagnostics.

For IR 42, `read_fits` checks the limit with 17 bytes saved per variable read and 16 added to the header. Given the class of the next file, `source_step` proves that checking its size against the remaining space is equivalent to checking both updated totals against their limits. [Rust tests](../../src/ir/image/tests/sources.rs) also check bundled names, versions and text.

For IR 43, `bind_fits` checks whether the saved declarations fit in the available bytes. It counts the six bytes of `false,` that the old encoding omitted for each declaration without a borrow. [Binding tests](../../src/ir/image/tests/bindings.rs) compare the calculation with the serialized JSON.

[ImageFields](ImageFields.lean) models this step after the reader has resolved the field types. `count_expanded` proves that the result, including rejection, agrees with listing each copy and summing its size. `step_fits` shows that the addition before the check fits in 32 unsigned bits when each operand is at most 4,096.

In the [forecast example](../images/forecast.ceru) the copy retains the string in `sky`. Given a flag per field, `visits_once` proves that the declaration-order list and its reverse contain each marked field exactly once and omit every other field. [Loader tests](../../src/ir/image/tests/records.rs) check the order of the actual IR and VM operations.

The [packet example](../images/packet.ceru) copies bytes only when the packet carries data. For an ordered test of every variant, `dispatch_count` proves that a valid tag selects exactly one write. Given the variant of each managed field, `copy_transfers` shows that a reverse traversal transfers each selected field once and skips the others. [IR and VM loader tests](../../src/ir/image/tests/enum_arrays.rs) exercise the actual tag tests and destinations.

For a point `P` with two coordinates, consider `[[[P; 64]]; 3]`. The outer array holds three dynamic arrays, each made of rows of 64 points.

| Quantity | Calculation | Lean theorems |
| --- | --- | --- |
| Dynamic array descriptors inside a record | 3, the outer length. Each row accounts for its own points. | `descriptor_count` |
| References and lengths stored by the outer value | 3 pairs × 16 bytes = 48 bytes | `first_dynamic`, `fixed_width` |
| Coordinates in one row of a dynamic array | 64 points × 2 coordinates = 128 items | `last_dynamic`, `fixed_copies` |

[The Lean tests](../../tests/lean_verification.rs) omit a field multiplier, reject exactly 4,096 items, count an empty record as zero, carry the outer count into the inner row, or use the point width for a reference and length. Each change breaks a proof. [Rust tests](../../src/ir/image/tests/static_data.rs) check types and counts in saved files. [CLI tests](../../tests/main_entry/images.rs) compare allocation limits and stop sites.

## Reading part of a borrowed range

Suppose a function borrows five bytes at `[2..7]` in a nine-byte array. [The generated check](../../src/ir/builder/slices.rs) measures the request against those five bytes.

| Requested range | Position in the array | Result |
| --- | --- | --- |
| `[1..4]` | `[3..6]` | Three bytes |
| `[5..5]` | `[7..7]` | Empty range |
| `[1..6]` | End past 7 | Out of bounds |

The [Lean model](SliceWindow.lean) covers any element type. In a function that receives `rows[2 .. 5]`, index `0` selects the original `rows[2]`. The theorem `same_row` proves that reading directly selects the same row as indexing a copy, including rejection of negative indices and the end index. The theorem `same_elements` proves that selecting a subrange also gives the same elements or the same failure. If the end of the borrowed range fits in `i64`, `range_fits` proves that both computed indices fit and that the length stays the same.

The proof covers index arithmetic. [Execution tests](../../tests/support/utf8_cases.rs) check UTF-8 decoding and the saved string after a change to the array. An empty range is valid UTF-8. The [Git example](../../examples/repolarium/README.en.md) treats an empty branch name as missing input.

## Where to resume after a short read

[FileRead.lean](FileRead.lean) models the arithmetic of [Native binary reads](../../docs/design/file-io.en.md). `buffer_fits` bounds each regular request by the buffer size and remaining capacity. `probe` excludes the EOF probe from array writes. `slot_fits` bounds the source and destination index of each accepted byte.

After five bytes, a read of three raises the total to eight. Moving `(3 − 8) × 8` bytes from the first element selects slot 5. `same_address` proves the address calculation for arbitrary counts using 64-bit arithmetic. The [Native tests](../../src/codegen/x86_64/files/tests.rs) exercise instruction selection.

## Where to resume a short write

[FileWrite.lean](FileWrite.lean) models one count returned to the [write loop](../../src/runtime/files.rs). When the request fits the input and the reply is positive and within the request, `accepted` proves that appending the accepted bytes gives the prefix ending at the new position.

For a reply larger than the request, `unconfirmed` proves what the record contains and that saving none or all of the requested bytes produces different files. The [WAT test](../../tests/file_io/wat.rs) leaves one or three bytes for the same diagnostic. The proof covers byte sequences and positions. [Real file tests](../../tests/file_io/partial_write.rs) exercise the OS.

The [verification suite](../../tests/lean_verification.rs) checks that the proofs fail after skipping the first byte of the next chunk or treating an impossible count as confirmed.

## Read back an integer written low byte first

[ObjectTables.lean](ObjectTables.lean) checks ELF64 relocation indices and the first non-local row after reserving row zero. For COFF it counts 18 bytes per row and the trailing zero in each long name. Four tests check that the proofs fail if we relax the first non-local index limit, omit the reserved row, read one byte past a row or omit the terminator.

In [LittleEndian.lean](LittleEndian.lean), `positions` proves the range test and index bounds for reads of 1 to 8 bytes. For a 64-bit word, `selected_bits` shows that writing low bytes first and reading in reverse preserves the selected bits and clears the higher bits. With eight bytes, `roundtrip` recovers the original word.

Changing the width check, the end position or either shift in the model breaks a proof. [Execution tests](../../tests/dynamic_arrays.rs) exercise the [Cerune implementation](../../src/standard/bytes.ceru) at 100 offset and width combinations and compare the results with Rust.

### Finding the target of a relative branch

A two-byte jump starts at offset 100. Its displacement occupies byte 101. The processor adds the signed displacement to 102, the start of the next instruction. To reach 90, the assembler writes `90 − 102 = −12` as `0xf4`. Reading it back gives `102 − 12 = 90`.

`relative_target` proves this calculation for any displacement that fits in one or four signed bytes. It covers the arithmetic and byte order used for branches in [Sashimi](https://github.com/Cerune-Lang/Sashimi/blob/6dfe177c6374b3011549725d7341f332566ead16/cerune/x64.ceru) and for a four-byte PC-relative field with an addend of −4 in [Symnexa](https://github.com/Cerune-Lang/Symnexa/blob/8815585fb10ef1ca5f86157c80e7dbe21a3ba0ec/examples/pc32/lib/pc32.ceru). The tests change the base address, admit one past the signed maximum and misencode negative values. Each change breaks the proof. [Ribuné](https://github.com/Cerune-Lang/Ribune/pull/19) checks the actual instruction bytes against Clang output.

## Writing a `u8` value in a proof

[U8Literals.lean](U8Literals.lean) lets a proof author write `ceru8% 254` for `⟨254, by decide⟩ : Fin 256` in Lean. The commands below generate `target/lean-verification/U8Literals.lean` with the same functions and theorems as `Verified.lean`.

| Input | What to check |
| --- | --- |
| `ceru8% 254` | Apply `increment_exact` to prove that addition returns 255. |
| `ceru8% 255` | The input is valid. The overflowing addition reports the original site `rootOrigin`. |
| `ceru8% 256` | Lean points to the three digits of `256` when checking the input. `#guard_msgs` checks the span and message. |

Lean 4.34.1 evaluates `#eval (256 : Fin 256).val` to 0. To avoid proving a property about the wrong input, `ceru8%` checks the numeral against 0–255 before constructing the value.

## Commands

Run from the repository root; the example prints `1 → 42 → 255`.

`branch.ceru` prints `1 → 127 → 129 → 130 → 255`. The condition `value < 128 && value + 128 < 255` skips an overflowing RHS for inputs ≥128. The complete input specification follows.

| Input | Result |
| --- | --- |
| 0–126 | `input + 1` |
| 127–253 | `input + 2` |
| 254–255 | Overflow at the else-side `value + 2` |

`loop.ceru` prints `4 → 5 → 254 → 255`. `advance` increments four times: inputs 0–251 return `input + 4`; inputs 252–255 overflow during `current + 1`.

The added control fixtures have the following complete input specifications and sample outputs.

| Fixture | Full specification | Output |
| --- | --- | --- |
| `loop_control.ceru` | +6 through 249; return overflow at 250–253; body overflow at 254–255 | `6 → 7 → 254 → 255` |
| `nested_loop_control.ceru` | +2 through 253; inner-body overflow at 254–255 | `2 → 3 → 254 → 255` |

The two for fixtures have the following expected results.

| Fixture | Specification | Sample |
| --- | --- | --- |
| `for_control.ceru` | +5 through 250; return overflow at 251–253; body overflow at 254–255 | `5 → 6 → 254 → 255` |
| `for_update_failure.ceru` | Update overflow after continue through 254; body overflow at 255 | Input 1 fails in update, no output, exit 1 |

The failure example is expected to fail at runtime. Tests pass only when its failure code and origin match the specification.

`Cargo --example lean_verification` names a Rust development tool, not a language backend. Normal Cerune execution needs no Lean. The `+toolchain` form uses elan; a preinstalled matching binary can be selected with `CERUNE_TEST_LEAN`. Tests never auto-install Lean.

```sh
cargo run --quiet -- run experiments/lean/increment.ceru
cargo run --quiet -- run-mir experiments/lean/increment.ceru
cargo run --quiet -- run-vm experiments/lean/increment.ceru
cargo run --quiet -- run experiments/lean/branch.ceru
cargo run --quiet -- run-mir experiments/lean/branch.ceru
cargo run --quiet -- run-vm experiments/lean/branch.ceru
cargo run --quiet -- run experiments/lean/loop.ceru
cargo run --quiet -- run-mir experiments/lean/loop.ceru
cargo run --quiet -- run-vm experiments/lean/loop.ceru
cargo run --quiet -- run experiments/lean/loop_control.ceru
cargo run --quiet -- run-mir experiments/lean/loop_control.ceru
cargo run --quiet -- run-vm experiments/lean/loop_control.ceru
cargo run --quiet -- run experiments/lean/nested_loop_control.ceru
cargo run --quiet -- run-mir experiments/lean/nested_loop_control.ceru
cargo run --quiet -- run-vm experiments/lean/nested_loop_control.ceru
cargo run --quiet -- run experiments/lean/for_control.ceru
cargo run --quiet -- run-mir experiments/lean/for_control.ceru
cargo run --quiet -- run-vm experiments/lean/for_control.ceru
# Expected exit 1.
cargo run --quiet -- run experiments/lean/for_update_failure.ceru
cargo run --quiet --example lean_verification
lean +leanprover/lean4:v4.34.1 target/lean-verification/Verified.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/U8Literals.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/BranchVerified.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/LoopVerified.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/LoopControlVerified.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/NestedControlVerified.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/ForVerified.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/ForFailureVerified.lean
cargo test --test lean_verification
cargo test --test lean_verification -- --include-ignored
```

Outputs under `target/lean-verification` are `Generated.lean` (models, reference terms, generated function, correspondence), `Verified.lean` (independent properties appended), `increment.ceir`, `increment.mir.txt`, and `lean-toolchain`. Inspect source representations, instruction order/locals, and theorem assumptions together. Neither the generated function nor the MIR evaluator calls HIR `eval`.

The same directory also contains `BranchGenerated.lean`, `BranchVerified.lean`, `branch.ceir`, and `branch.mir.txt`, exposing structured HIR conditions alongside their MIR block/jump/branch lowering.

The loop fixture adds `LoopGenerated.lean`, `LoopVerified.lean`, `loop.ceir`, and `loop.mir.txt`; generated definitions retain `hirFuel = 16` and `mirFuel = 11`.

Control fixtures also save `LoopControl{Generated,Verified}.lean` / `loop_control.{ceir,mir.txt}` and `NestedControl{Generated,Verified}.lean` / `nested_loop_control.{ceir,mir.txt}`. Their definitions record the following bounds.

| Fixture | Statement visits | Block visits |
| --- | --- | --- |
| Plain while | 16 | 11 |
| break/continue | 22 | 22 |
| Nested loops | 28 | 23 |

For artifacts are `For{Generated,Verified}.lean` / `for_control.{ceir,mir.txt}` and `ForFailure{Generated,Verified}.lean` / `for_update_failure.{ceir,mir.txt}`. Their bounds are 23 HIR statements/25 MIR blocks and 8/5 respectively.

Each definition is checked with `LoopCorrespondence.lean` appended. Execution and below-bound tests use the exact definition prefix from that checked file, omitting redundant correspondence checks; they never regenerate a different proof subject.

## Proofs and tests

Proof subjects and dependencies are explicit.

| Subject | Claim | Axioms |
| --- | --- | --- |
| HIR→direct Lean | Correspondence for every valid input, exact addition below 255 and transfer to HIR, overflow at 255 | Existing four: none |
| HIR→MIR | `∀ x : Fin 256, evalMir mirReference x.val = .completed (eval reference x.val)` | `propext` |
| properties | Transfer the same exact addition and overflow | `propext` |
| Branch HIR→MIR | For all 256 inputs, `evalMir = .completed (evalBranch …)` | `propext` |
| Branch specification | Prove the input table above for HIR | None |
| Branch MIR property | Transfer the input-table specification through correspondence | `propext` |
| Loop correspondence, completion, MIR property | Same result and completion within each explicit bound for every input | `propext` |
| Loop specifications | Input-specific while, break/continue, nesting, and for specifications | `propext` |

With frames in the HIR model, the plain-while specification theorem also uses `propext`, whereas it previously had no dependencies. Checks still require the exact current axiom list.

The MIR theorem uses `decide` over the finite domain and is checked by Lean's kernel. `propext` is Lean's standard propositional-extensionality axiom used by finite quantification/equality decision procedures. Tests require the exact declared dependencies; `sorryAx`, custom axioms, and additional native-evaluation trust are not accepted. Runtime output comparison alone does not produce the proof.

Tests compare all 256 inputs across HIR, MIR, VM, direct Lean, the Lean MIR model, and known expectations, including overflow FailureCode/NodeId/SourceId/Span and empty prior output. With HIR fixed, changing MIR literals, NodeIds, SourceIds, spans, or returns breaks the proof. Invalid instruction order and unsupported operations are rejected before export. Existing generated-value/origin/user-specification mutation tests remain.

The branch fixture also compares all 256 inputs across HIR, MIR, VM, Lean HIR/MIR models, and known expectations. Checks reject swapped branch targets/comparison operands, eager RHS execution, altered failure NodeIds, and changing the independent specification's 127 boundary. A variant using `||` also checks correspondence.

The loop fixture also compares all 256 inputs. Checks reject changed iteration counts, update stores, backedges, failure NodeIds, a self-looping condition block, and the independent specification's 252 boundary. Reducing either bound by one or setting both to zero is rejected; matching exhaustion is not success. Mutations run only in bounded models, never as potentially nonterminating executables.

Both control fixtures compare all 256 inputs. Checks reject continue-to-exit, break-to-condition, inner-to-outer transfers, swapped if targets, and changed specification boundaries. They also check exhaustion immediately below each bound and invalid break/continue outside a loop.

The for fixtures also compare values/failure origins for all 256 inputs. Checks reject skipped initialization, continue/body completion bypassing update, break executing update, altered update failure NodeIds, and changed specification boundaries. Finishing mutants are checked with an increased MIR bound.

Lean execution is explicitly ignored in ordinary runs and mandatory in the dedicated CI job. Proofs, rejected mutations, and MIR observations remain in `target/lean-verification-test`.

## Limits and trust

`Nat` is a mathematical domain: inputs are `Fin 256`, constants are 0–255, and each addition checks its range. This does not turn `u8` into an unbounded integer. MIR exports u8/bool literals, copy/scalar store/add/less, jump/branch/return/unreachable. Straight-line/branch exporters reject cyclic CFGs, including unreachable blocks. Only the loop experiment allows cycles, with separate explicit bounds and a completion proof.

HIR frames store the innermost loop first, with its condition restart and statements after the loop. An if adds no frame. While body completion and continue resume the condition. For a for-loop they execute the update once before retesting. Break skips the update and resumes after that loop. Frame restoration is administrative and consumes no statement fuel. HIR frames are not derived from MIR targets.

`forLess` retains initialization, condition, update, and body. Internal `forNext` repeats after initialization without rerunning it. HIR fuel counts for entry, initialization, each condition test, and update separately.

For acyclic fixtures, the MIR model uses block count as fuel, which bounds every path. Correspondence checks that every input reaches `.completed`. `.completed (.error …)` is a Cerune failure, `.invalid` an invalid state, and `.exhausted` insufficient fuel. The last two are neither language failures nor proof success.

The loop fixtures count HIR statement visits (including while/if tests and break/continue) and MIR block visits. Expressions and finite block instruction lists are evaluated structurally. Bounds 16 and 11 have different units, not a shared fuel scale or time measurement. Completion is proved for all 256 inputs, not for arbitrary loops or an algorithm that discovers bounds.

General loop termination, calls, output traces, heap/ownership, other integers, floats, and other features are not covered. Use these finite fixtures as an unoptimized MIR baseline; the experiment below checks finite SSA fixtures. Track heap and other proof extensions separately, without fixing a permanent language subset.

The Rust HIR/MIR-to-model correspondence, exporters, Lean kernel, and declared axioms remain trusted. This is translation validation of individual actual lowering results, not proof of the general lowering algorithm, whole compiler, or Native output.

## SSA verification

Actual baseline MIR, SSA, and reconstructed MIR snapshots are exported separately. Independent SSA control reads all incoming values before binding block arguments; operations and instruction evaluation share the MIR model.

The added files have these roles.

| File | Purpose |
| --- | --- |
| [ssa.rs](ssa.rs) · [SsaModel.lean](SsaModel.lean) | Actual SSA exporter and independent control semantics |
| [SsaCorrespondence.lean](SsaCorrespondence.lean) | Correspondence and completion for every input |
| [ssa_join.ceru](ssa_join.ceru) · [SsaJoinProperties.lean](SsaJoinProperties.lean) | Join and independent specification; prints 3 → 130 → 130 → 255 |
| [ssa_swap.ceru](ssa_swap.ceru) · [SsaSwapProperties.lean](SsaSwapProperties.lean) | Three swaps and independent specification; prints 0 → 127 → 255 |
| [lean_ssa.rs](../../tests/lean_ssa.rs) | All-input proofs, execution comparisons, and mutation rejection |

Ten cases (seven existing fixtures, join, swap, and direct header-argument swapping via the SSA API) each cover all 256 inputs. Bounds are 64 block visits for baseline MIR/SSA and 128 for reconstructed MIR; a separate theorem requires success or language-level overflow by proving baseline completion and transferring it through the checked correspondences, retaining failure code and NodeId/SourceId/Span. Printing callers, heap, general termination, and the entire transformer are outside the proof scope.

Run from the repository root.

```sh
cargo run --quiet -- run experiments/lean/ssa_join.ceru
cargo run --quiet -- run-mir experiments/lean/ssa_join.ceru --ssa
cargo run --quiet -- run experiments/lean/ssa_swap.ceru
cargo run --quiet -- run-mir experiments/lean/ssa_swap.ceru --ssa
cargo test --test lean_ssa
# Requires the pinned Lean toolchain.
cargo test --test lean_ssa -- --include-ignored
```

Normal tests check export scope and sample execution across five routes without Lean. The ignored tests use Lean 4.34.1 to check proofs and rejected mutations, then compare execution of all three Lean models against HIR, baseline MIR, SSA, reconstructed MIR, and VM for every input. CI explicitly runs them. Every Lean process has a 120-second limit; timeouts fail validation.

Observations live under `target/lean-verification-test/ssa`: each case's `.ceru` source, `.ceir` HIR, baseline MIR, SSA, reconstructed MIR, both mappings, `Generated.lean`, `Verified.lean`, `Execute.lean`, rejected cases, process output, and toolchain version. Only `Parallel` changes the generated SSA backedge to an equivalent direct exchange through the API; the SSA snapshot and mapping expose that change.

Correspondence, completion, and added property theorems use `decide`, kernel checking, and exact `#print axioms` list checks (standard `propext` only). No `native_decide` or custom axioms. Rust exporters and shared operation semantics remain trusted; these finite-fixture proofs are distinct from general semantic preservation. See the [SSA design](../../docs/design/mir-ssa.en.md#finite-fixture-lean-verification).

## Check constant folding

[adjust](ssa_fold.ceru) folds a u8 sum and product and keeps the overflowing addition. [Additional theorems](SsaFoldProperties.lean) compare SSA before and after folding on all 256 inputs and check the expected result. Three mutations change a value, a type and the failure origin.

```sh
cargo test --test lean_ssa lean_checks_the_actual -- --ignored
```
