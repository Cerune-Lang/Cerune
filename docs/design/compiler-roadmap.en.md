# Compiler development and verification

[日本語](compiler-roadmap.ja.md) · [Roadmap](language-roadmap.en.md) · [Routes](architecture.en.md) · [Experiment catalog](../idea/idea-catalog.en.md)

## Execution and code generation today

```text
Source → HIR ┬→ run / run-ir
             ├→ Bytecode → run-vm
             ├→ C / LLVM / QBE / WAT → external tools
             └→ MIR ┬→ run-mir
                    ├→ SSA → run-mir --ssa
                    ├→ SSA → MIR with copies ┐
                    └→ baseline MIR ─────────┴→ LIR → Sashimi → Object → Clang → executable
```

[Observation bundles](observation-bundle.en.md) preserve the original MIR and the path through SSA. [LIR](lir-observation.en.md) supports display, validation and code generation. Direct execution is deferred. A [native build](native-build.en.md) takes an explicit target and linker and retains the object and link record.

## Experiments and evidence

| Work | Today | Next comparison |
| --- | --- | --- |
| Optimization | SSA conversion and conversion back to MIR work. [Constant folding](ssa-constant-folding.en.md) is a design. | Keep baseline MIR and record instructions and origins before and after each selected pass. Check skipped expressions, overflow and prior output. Measure time and peak memory on identical inputs, targets and tool versions. |
| Developer tools | [Projects](project-core.en.md), diagnostics, formatting and observation records work. | Consider LSP once locations survive edits and DAP once stops are reproducible. A REPL needs rules for definition lifetime and repeating external operations. |
| Saved programs | [IR round trips](owned-routes.en.md) cover functions and branches. Public IR and VM packages are pending. | Check loops, ownership and multiple sources in IR, jump targets and stack types in the VM. Test rejection of malformed artifacts before committing to compatibility rules. |
| Self-hosting | Research proposal with Rust as a reference. | Port one small task and compare inputs and diagnostics. Compare IR, output and stops from a compiler built by Rust and its successor. Select representative routes for PRs and expand coverage in scheduled tests. |
| CPUs and operating systems | x86-64 objects provide a reference. | Start with Sashimi RV64I encoding and ELF tests, then MIR instruction selection, ABI and Linux execution. Check memory layout and hardware I/O with LiseOS. |

## Two stages of GPU work

```text
v0.10.0  Drawing commands → render a scene on CPU and GPU → compare images and transfer time
v0.11.0  Numeric program → emit GPU instructions and run in parallel → compare with CPU results
```

[Waves](../../examples/gallery/waves.ceru) now has a [pixel and timing comparison](gpu-rendering.en.md) across CPU, Vulkan and Direct3D 12 at matching times and viewpoints. Then compute array elements and trace each source expression to generated instructions, execution order, bytes transferred and numerical error. Keep the original MIR and baseline results during optimization.

## Research that can proceed independently

- **Semantics** — [K](../../experiments/k/README.en.md) and [Lean](../../experiments/lean/README.en.md) agree on all 256 inputs of `choose`. Input 128 returns 130. Input 254 short-circuits and stops at the selected addition. The example covers four executors and generated C, LLVM, QBE, WAT and Native (baseline and via SSA). Document the property proved and the inputs tested for each example.
- **Cranelift** — A proposed experiment would emit CLIF from the same HIR used by other external emitters and read it in a dedicated tool. Start with `choose` results and stop locations. Record the target, ABI and tool version.
- **FPGA** — [#93](https://github.com/Cerune-Lang/Cerune/issues/93) uses a small virtual CPU as a reference for comparing inputs, registers and outputs at each clock tick.
- **Automating transformations** — Use an independent checker for generated candidates. Retain the original, candidate, counterexample and reproduction steps to evaluate pre-link optimization or automated fixes.
