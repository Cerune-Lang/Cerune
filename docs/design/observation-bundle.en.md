# Observation bundle

[日本語](observation-bundle.ja.md)

## Purpose and scope

[`cerune observe`](https://github.com/Cerune-Lang/Cerune/issues/60) saves the source text, HIR, baseline MIR and annotated assembly from one compilation. Look up file names and the selected transformations in `manifest.json`.

```text
cerune observe <file> [--ssa [--pass <name>]] [--emit <name>]... [--reuse-registers] [--lir] [--object] --target <triple> -o <new-directory>
```

Choose `x86_64-unknown-linux-gnu` or `x86_64-pc-windows-msvc` with `--target`. You can also set the string and array heap limits and the call depth limit.

### Before sharing a recording

In a Cerune checkout, save local runs under the Git-ignored `target/` directory. Create `target/` first, then choose a fresh name such as `-o target/observe-demo` for each run. The [Native script](../../scripts/observe-native.cjs) accepts `--output-dir target/observe-native`.

- `sources.json` and Native’s `source.ceru` include full source text. Rerun a small public example to prepare a recording for sharing.
- Check `program.o` and the machine listing for symbol names and string literals before sharing them.
- Review `manifest.json` and logs for absolute paths, tool arguments, environment details and any stdout or stderr captured on failure.
- When updating [regression fixtures](../../tests/fixtures/observation/), stage the intended files and review `git diff --cached` before publishing.

### Default files

| File | Contents |
| --- | --- |
| `manifest.json` | `cerune-observation-v1`, Cerune version, target, both heap limits, call depth limit, optimization passes (empty in v1), no-execution status, relative artifact paths |
| `sources.json` | File names, exact text, and SourceIds in the existing `emit-sources` format |
| `program.ceir` | Completed HIR |
| `program.mir.txt` | MIR lowered and validated once from the same HIR |
| `program.origins.s` | ASM from that MIR, annotated with HIR origins and MIR→LIR correspondence |

## Selecting SSA

`--ssa` constructs SSA from the same non-optimized MIR and adds five files. The original four artifacts remain byte-identical to the default bundle.

| Added file | Contents |
| --- | --- |
| `program.ssa.txt` | Same observation text as `emit-mir --ssa`, with separate complete original-MIR and SSA sections |
| `program.ssa-map.txt` | `Cerune SSA mapping v0.1`: functions, parameters, values/slots, blocks, instructions, terminators, edge transfers, and retained unreachable records |
| `program.ssa-lowered.mir.txt` | MIR reconstructed from SSA with dedicated temporaries and parallel copies |
| `program.ssa-lowered-map.txt` | SSA→MIR value/block/edge-copy/parameter/unreachable mappings |
| `program.ssa.origins.s` | Annotated Native ASM generated from reconstructed MIR |

Value IDs are scoped by function; instruction indexes by block. Record then/else separately even with the same target, identifying incoming values, destination arguments, and original locals. Original instruction IDs and origins refer back to the original MIR snapshot. The mapping is neither a semantic-preservation proof nor a loading format.

Using `--ssa` alone selects `cerune-observation-v3`. In addition to the SSA records from v2, it tracks lowering back to MIR and Native generation.

| v3 additions | Contents |
| --- | --- |
| `transformations` | Zero-based order, `kind=representation`, versioned pass names, `options={}`. `scalar-ssa-v1`: `mir`→`ssa` / `ssa_mapping`; `ssa-lower-v1`: `ssa`→`ssa_lowered_mir` / `ssa_lowering_mapping` artifact keys |
| `artifact_inputs` | Each artifact's input: baseline `assembly` comes from `mir`; added `ssa_assembly` comes from `ssa_lowered_mir` |
| Additional `artifacts` keys | `ssa`, `ssa_mapping`, `ssa_lowered_mir`, `ssa_lowering_mapping`, and `ssa_assembly`, referencing the files above |

With `--ssa` alone, `optimization_passes` stays empty and `executed` stays `false`. Compare the assembly generated from the original MIR with the assembly generated from SSA-derived MIR.

## Generation and storage

The compiler reads the entry and imports once and passes the same HIR and MIR to the selected transformations. For reproducible results, use the same compiler version, input path spelling, source text, target, limits and transformations.

Choose a fresh name under an existing parent directory. An existing file, directory or symlink at the destination causes an error. The compiler writes `manifest.json` last. On a write error it cleans up the files created by this invocation. If termination or a cleanup error leaves a partial directory, retry with a fresh name.

`observe` records compilation without launching external tools, linking or running the program. Use [`build native`](native-build.en.md) to produce an executable. See [#104](https://github.com/Cerune-Lang/Cerune/issues/104) for comparing I/O during execution.

## LIR and optimization records

Explicit `--lir` selects v4 and adds `program.lir.txt`. `--ssa --lir` also adds `program.ssa.lir.txt`, producing 12 files (6 without SSA). Each LIR and its ASM come from the same Module. The manifest records MIR→LIR→ASM with `mir-lir-v1` and `artifact_inputs`. Default v1 and SSA-only v3 remain unchanged. See [format and validation scope](lir-observation.en.md).

Use `--ssa --pass ssa-const-fold-v1` to select v5 and [compare the SSA snapshots and evidence](ssa-constant-folding.en.md). This adds seven files covering SSA, reconstructed MIR, both mappings, assembly and the replacement record. Add `--lir` for the optimized LIR.

Use `--ssa --pass ssa-copy-elim-v1` for [Integer and boolean copy elimination](ssa-copy-elimination.en.md) (v6). Look up the old value number in the function’s `value_map` in `program.copies.json`, then find that value in `program.coalesced.ssa.txt`.

Use `--ssa --pass ssa-sccp-v1` for [Conditional constant propagation and branch simplification](ssa-sccp.en.md) (v7). Read `decisions` in `program.sccp.json` for the original conditions and their outcomes.

Use `--ssa --pass ssa-licm-v1` for [Loop-invariant code motion](ssa-licm.en.md) (v8). Each entry in `moves` in `program.licm.json` identifies an instruction and its old and new block.

With `--reuse-registers`, v9 retains the selected LIR and original assembly and adds `reused_assembly` and `register_record` for [register reuse](native-encoder.en.md).

## Trace object bytes back to instructions and source

`--object` includes the files saved by `--lir` and adds four more. Without `--emit`, the manifest uses `cerune-observation-v10`. Look up these keys in `artifacts` to find the files.

| Key | File | What to inspect |
| --- | --- | --- |
| `machine` | `program.machine.txt` | Selected instructions, labels and constants in generation order |
| `object` | `program.o` | Object with origin symbols, ELF on Linux and COFF on Windows |
| `object_map` | `program.object-map.txt` | Section offsets for instructions and symbols, and references |
| `origins` | `program.origins.json` | Origin IDs mapped to source spans, MIR and LIR |

```sh
cerune observe examples/ir_stages/lir_layout.ceru --ssa --object --target x86_64-unknown-linux-gnu -o target/observe-object
```

This example keeps the baseline assembly and encodes the SSA-derived instructions in the object. The manifest records `ssa_lir` under `artifact_inputs.machine` and `ssa_assembly` under `object_assembly` for the assembly generated from the same instructions. The `object`, `object_map` and `origins` entries in `artifact_inputs` all point to `machine`. Follow the [object map and origins](native-build.en.md) to find the original expression.

`--ssa --pass <name>` selects the transformed LIR. With `--reuse-registers`, `object_assembly` points to `reused_assembly`. The bundle retains earlier records for comparison and writes one `program.o` from the final selection. Its bytes match `emit-obj --annotate-origins` with the same input, target, limits and transformations.

## Compare outputs from one compilation

This example shows how a branch appears in bytecode, LLVM IR and assembly.

```sh
cerune observe examples/ir_stages/control_flow.ceru --ssa --emit bytecode --emit llvm --emit asm --target x86_64-unknown-linux-gnu -o target/observe-flow
```

Selecting any `--emit` output uses `cerune-observation-v11` in `manifest.json`. Omitting it preserves the existing format and files. The `emissions` array lists each selected name once in the order below. Look up a key in `artifacts` for the file and in `artifact_inputs` for its input.

| `--emit` | Key | File | Input |
| --- | --- | --- | --- |
| `bytecode` | `bytecode` | `program.cebc` | `hir` |
| `bytecode` | `bytecode_map` | `program.bytecode-map.json` | `bytecode` |
| `c` | `c` | `program.c` | `hir` |
| `llvm` | `llvm` | `program.ll` | `hir` |
| `llvm` | `llvm_origins` | `program.origins.ll` | `hir` |
| `qbe` | `qbe` | `program.qbe.ssa` | `hir` |
| `wat` | `wat` | `program.wat` | `hir` |
| `asm` | `plain_assembly` | `program.s` | Same input as the final selected annotated assembly |
| `obj` | `object` | `program.o` | Same input as `asm` |
| `obj-origins` | `object` | `program.o` | Same input as `asm` |

To inspect sections or symbols, use `--emit obj` to add the same file as plain `emit-obj`. For source location symbols, choose `--emit obj-origins`, which matches `emit-obj --annotate-origins`. To trace individual instruction offsets, use `--object` as described above. Choose at most one of these options because all three write `program.o`.

For example, `--ssa --emit obj-origins` records `ssa_lowered_mir` in `artifact_inputs.object`. Adding `--lir` gives you the next stage, `ssa_lir`, as the recorded input. The `object_assembly` key identifies the listing generated from the same instructions. It points to `ssa_assembly` in this example and to `plain_assembly` for `--ssa --emit obj --emit asm`. With `--emit obj` alone the corresponding plain listing and this key are absent. The base files always include the full sources and annotated assembly.

`program.cebc` contains the text listing from `emit-bytecode`. `program.s` matches plain `emit-asm` with the selected `--ssa`, `--pass` and `--reuse-registers` options. Outputs generated directly from HIR use the original HIR. LLVM IR includes both the default `emit-llvm` output and the version generated with `--annotate-origins`.

`--target` applies to Native, C, LLVM and QBE. WAT and bytecode are target-independent. Every bundle includes Native generation, so the target is required and executor-only asynchronous tasks or FFI calls cause an error. If any selected output fails, Cerune reports the reason on stderr and cancels the entire save.

To compare with individual `emit-*` commands, omit `--with-trace` and match the heap and call depth limits. Omit `--call-depth-limit` for `emit-bytecode`. The v11 manifest also records the default program argument limits of 4096 arguments (`argument_count_limit`) and 1048576 UTF-8 bytes in total (`argument_byte_limit`).

When comparing two machines, check the source IDs and contents in `sources.json` first. For a relative import, `files[].name` can include the absolute path on the machine that loaded the file. Check the paths and the source text before sharing the folder.

### Trace a bytecode branch to its condition

The `schema` in `program.bytecode-map.json` is `cerune-bytecode-map-v1`. The `instructions` array covers every instruction, including compiler-generated ones, in function order followed by the top level. The `function` field holds the zero-based function number or `null` at the top level. The `pc` starts at zero for each function and again at the top level.

In this example, look for instructions where `function` is `null`. On a jump for an `if`, `if_condition` gives the condition’s node ID. It is `null` elsewhere. The instruction’s own origin is `source.node`. Match `source.file` to a SourceId in `sources.json` and read the UTF-8 bytes from `source.start` up to but excluding `source.end`. Instructions without a source position have `source` set to `null`.

## Validation

Use the [IR-stage examples](../../examples/ir_stages/README.en.md) to compare outputs byte-for-byte with their individual commands. Check instruction numbers and source positions in the bytecode map. Check both targets, multiple files, string bytes, heap budgets, determinism, input errors, and output collisions. Observing a program that would trap must not execute it.
