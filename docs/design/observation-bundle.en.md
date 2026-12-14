# Observation bundle

[日本語](observation-bundle.ja.md)

## Purpose and scope

The first implementation of [#60](https://github.com/Cerune-Lang/Cerune/issues/60) saves HIR, non-SSA MIR, and annotated Native ASM from one frontend invocation. The manifest is an index, not a new IR.

Use `cerune observe <file> [--ssa] [--reuse-registers] [--lir] --target <triple> -o <new-directory>`. An explicit Windows/Linux x86-64 target is required. Existing heap-budget options apply.

### Before sharing a recording

In a Cerune checkout, save local runs under the Git-ignored `target/` directory. Create `target/` first, then choose a fresh name such as `-o target/observe-demo` for each run. The [Native script](../../scripts/observe-native.cjs) accepts `--output-dir target/observe-native`.

- `sources.json` and Native’s `source.ceru` include full source text. Rerun a small public example to prepare a recording for sharing.
- Review `manifest.json` and logs for absolute paths, tool arguments, environment details and any stdout or stderr captured on failure.
- When updating [regression fixtures](../../tests/fixtures/observation/), stage the intended files and review `git diff --cached` before publishing.

### Saved files

| File | Contents |
| --- | --- |
| `manifest.json` | `cerune-observation-v1`, Cerune version, target, both heap budgets, optimization passes (empty in v1), no-execution status, relative artifact paths |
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

SSA manifests use `cerune-observation-v3`, extending v2's SSA observation with SSA→MIR/Native. The default retains existing v1 output.

| v3 additions | Contents |
| --- | --- |
| `transformations` | Zero-based order, `kind=representation`, versioned pass names, `options={}`. `scalar-ssa-v1`: `mir`→`ssa` / `ssa_mapping`; `ssa-lower-v1`: `ssa`→`ssa_lowered_mir` / `ssa_lowering_mapping` artifact keys |
| `artifact_inputs` | Each artifact's input: baseline `assembly` comes from `mir`; added `ssa_assembly` comes from `ssa_lowered_mir` |
| Additional `artifacts` keys | `ssa`, `ssa_mapping`, `ssa_lowered_mir`, `ssa_lowering_mapping`, and `ssa_assembly`, referencing the files above |

`optimization_passes` stays empty and `executed` stays false. Observe baseline Native and SSA-derived Native separately. Objects are not bundled; use `emit-obj --ssa` to emit them individually.

## One compilation

Read entry/imports once and run the common frontend once. Pass the resulting HIR and MIR snapshots to generation rather than collecting repeated CLI invocations. Do not reinterpret types, names, or ownership rules, or optimize implicitly.

The same version, input names/text, target, and heap budgets produce identical contents. Do not record timestamps, output-directory names, or environment variables. Bundles include input names and text. Different input path spellings need not produce identical bytes.

## Saving and failures

The parent directory must exist. The output must be a new directory; never overwrite existing files, directories, or symlinks. Generate all artifacts in memory before writing, then write the manifest last.

Report write failures as failures. A directory without a manifest is not a complete bundle. Ordinary write failures clean up only files created by this operation. Forced termination or cleanup failures can leave an incomplete directory; this is not a transaction or crash-durability guarantee.

## Execution and distribution

Do not run the program, launch external tools, or link. No repeated external effects or record/replay from [#104](https://github.com/Cerune-Lang/Cerune/issues/104) are introduced. This is not a completed `build`/`release` artifact and adds no IR/MIR loader.

Explicit `--lir` selects v4 and adds `program.lir.txt`. `--ssa --lir` also adds `program.ssa.lir.txt`, producing 12 files (6 without SSA). Each LIR and its ASM come from the same Module. The manifest records MIR→LIR→ASM with `mir-lir-v1` and `artifact_inputs`. Default v1 and SSA-only v3 remain unchanged. See [format and validation scope](lir-observation.en.md).

Use `--ssa --pass ssa-const-fold-v1` to select v5 and [compare the SSA snapshots and evidence](ssa-constant-folding.en.md). This adds seven files covering SSA, reconstructed MIR, both mappings, assembly and the replacement record. Add `--lir` for the optimized LIR. Use `emit-obj` for objects, individual emitters for other targets and run commands for execution results.

Use `--ssa --pass ssa-copy-elim-v1` for [Integer and boolean copy elimination](ssa-copy-elimination.en.md) (v6). Look up the old value number in the function’s `value_map` in `program.copies.json`, then find that value in `program.coalesced.ssa.txt`.

Use `--ssa --pass ssa-sccp-v1` for [Conditional constant propagation and branch simplification](ssa-sccp.en.md) (v7). Read `decisions` in `program.sccp.json` for the original conditions and their outcomes.

Use `--ssa --pass ssa-licm-v1` for [Loop-invariant code motion](ssa-licm.en.md) (v8). Each entry in `moves` in `program.licm.json` identifies an instruction and its old and new block.

With `--reuse-registers`, v9 retains the selected LIR and original assembly and adds `reused_assembly` and `register_record` for [register reuse](native-encoder.en.md).

## Validation

Use the [IR-stage examples](../../examples/ir_stages/README.en.md) to compare each file byte-for-byte with individual emits using identical options. Check both targets, multiple files, string bytes, heap budgets, determinism, input errors, and output collisions. Observing a program that would trap must not execute it.
