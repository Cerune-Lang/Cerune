# Compiler development and verification

[日本語](compiler-roadmap.ja.md) · [Roadmap](language-roadmap.en.md) · [Routes](architecture.en.md) · [Experiment catalog](../idea/idea-catalog.en.md)

## Execution and code generation today

```text
Source → HIR ┬→ run / run-ir
             ├→ Bytecode → run-vm
             ├→ C / LLVM / QBE / WAT → external tools
             └→ MIR ┬→ run-mir
                    ├→ SSA → run-mir --ssa
                    ├→ SSA → compute (CPU) / WGSL → GPU
                    ├→ SSA → MIR with copies ┐
                    └→ baseline MIR ─────────┴→ LIR → Sashimi → Object → Clang → executable
```

[Observation bundles](observation-bundle.en.md) preserve the original MIR and the path through SSA. [LIR](lir-observation.en.md) supports display, validation and code generation. Direct execution is deferred. A [native build](native-build.en.md) takes an explicit target and linker and retains the object and link record.

## Proposed order for optimization

The [CLI](../../src/ssa_cli.rs) accepts one of four passes at a time. Choose [local constant folding](ssa-constant-folding.en.md), [copy elimination](ssa-copy-elimination.en.md), [conditional constant propagation and branch simplification](ssa-sccp.en.md) or [Loop-invariant code motion](ssa-licm.en.md). Plain SSA remains the default with `--ssa`. HIR, VM and C, LLVM, QBE and WAT emission keep their existing paths.

| Order | Work | Checks before adoption |
| --- | --- | --- |
| 1. Compilation (#268) | Measure entries copied, time and peak memory in name lookup, HIR construction, SSA construction and validation. | Compare `check` and generation results, shadowed names and diagnostic locations on the inputs below and real apps. |
| 2. Executors (#133 and #469) | Measured [fixed array updates and string literal reuse](../../experiments/timing/README.en.md). With a 32-byte literal and 20,000 calls, VM allocation requests fell from 60,008 to 20,011. Checking leading ASCII eight bytes at a time reduced [Waves](waves-measurements.en.md) batch time by 9.8–13.7% on Linux. | Compare the same 140 commands in HIR, MIR, SSA and the VM. Check command bytes, requested and accepted counts, stops and releases. |
| 3. SSA (#60 and #94) | Propagate agreed values at joins and keep the outcome of resolved branches in the trace. | Retain original instructions, reasons and resulting references per pass. Test joins, first and subsequent loop iterations, short circuits and unreachable failures. |
| 4. Unused computations (#131) | Drop [unused comparisons, negation and bitwise operations](ssa-sccp.en.md), integer and boolean literals, scalar copies and join arguments. Check for traps, external effects, allocation, release and budget consumption before extending this list. | Compare the counterexample below and generated cases before and after each pass against independent expectations. Trace deleted instructions back to source. |
| 5. Loops and Native | Trace [computations moved out of loops](ssa-licm.en.md) and [register reuse](native-encoder.en.md) back to the original instructions. | Compare zero iterations, extrema, early stops, call depth, array aliases and rounding. |
| 6. Parallel CPU computation | The [SSE2 example](compute.en.md) processes four pixels at a time. | With five pixels, compare all five against the original SSA, including the last pixel processed alone. Check supported types, instructions and time including startup. |

In the [constant folding measurements](ssa-constant-folding.en.md), a loop evaluating the same integer expression 200,000 times took 228.63 ms after folding compared with 256.95 ms before. Peak memory rose from 8,196 to 8,272 KiB. Include transformation time when measuring real applications.

Keep each pass explicit and retain the original MIR and SSA. Compare the same inputs, hardware and build settings. Record startup, transformation, execution, transfer and peak memory. The [parallel example](compute.en.md) measured 0.39 ms of Vulkan compute and 277 ms of setup for 65,537 elements. Measure both first and subsequent runs when evaluating device reuse.

### How the number of visible names affects checking

We timed `cerune check` on Windows x64 with a Ryzen 9 5950X and a v0.11.0 release build. Each file had one warm-up. The medians cover seven runs from process launch to exit, reversing the order of all eight cases each round.

| Total declarations | One block (ms) | Groups of 50 (ms) |
| ---: | ---: | ---: |
| 250 | 18.14 | 15.48 |
| 500 | 26.18 | 17.34 |
| 1,000 | 59.21 | 20.30 |
| 2,000 | 189.00 | 24.23 |

Write one declaration per line starting with `v0000: i64 = 1;` and increment the suffix by one. Wrap all declarations or each group of 50 in `if true { ... }`. End with one `print(7);` outside the blocks. All eight files printed 7 under `run`.

In v0.11.0 the ratio was about 7.8 at 2,000 declarations. During type checking, `check_statements` called `visible_bindings` for each statement, copying the names and types in scope. HIR construction made a similar copy. Since the block counts also differ, the next table measures the effect of the change on identical inputs.

### Looking up names on demand (#268)

Type checking and HIR construction now search from the innermost block for each referenced name. In `x: i64 = x + 1;` the initializer reads the outer `x`. The new `x` is visible from the next statement. Previously, checking 2,000 declarations copied 0 + 1 + … + 1,999 = 1,999,000 names and binding records into successive tables. We removed these table rebuilds. Match expressions and borrowed arguments keep only the names and borrow information introduced by the expression. [Scope and borrow tests](../../tests/borrowed_slices.rs)

We alternated v0.11.0 and the changed compiler on the same Windows system. Both used `--release --features sqlite,gpu`. Following [Whitebase](https://github.com/Hokutaka/Whitebase) defaults we warmed up three times and measured ten runs. The table shows mean time from process launch to exit. We checked outputs after timing each run.

| Input | `check` before → after (ms) | `emit-ir` before → after (ms) |
| --- | ---: | ---: |
| 2,000 declarations in one block | 248.49 → 34.78 | 441.62 → 38.80 |
| 2,000 declarations in groups of 50 | 38.76 → 34.86 | 47.85 → 41.03 |
| [Waves](../../examples/gallery/waves.ceru) | 39.29 → 39.23 | 57.95 → 55.41 |

Large blocks benefit most. The `check` time for Waves barely changed. For `emit-ir` on the single block, the median peak working set sampled at 2 ms intervals went from 13,092 to 9,926 KiB. Sampling can miss the end of a short run. We omitted `check` memory figures because some runs ended before the first sample.

### Checking programs with many branches (#268)

Before reading `x`, check that every incoming path initializes it.

```text
         condition
          ↙    ↘
   assign x    assign x
          ↘    ↙
          read x
```

MIR tracks one bit per local. AND of the two incoming sets keeps the locals initialized on both paths. SSA uses a dominator tree. Numbering each subtree as a range lets the checker test whether a definition must be reached before a use. For 14,641 four-block graphs including loops, tests also remove each block in turn and check whether the destination remains reachable.

| Source | Before ms | After ms | Before KiB | After KiB |
| --- | ---: | ---: | ---: | ---: |
| 100 `if` | 214.47 | 40.38 | 33,070 | 10,496 |
| 300 `if` | 1,448.87 | 65.95 | 146,530 | 17,948 |
| Waves | 219.58 | 155.44 | 39,574 | 38,406 |

Start with `mut total:i64=0;`. Repeat `if total < 1 { total=total+1; } else { total=total-1; }`, increasing the comparison literal by one each time. End with `print(total);`. The other input is [Waves](../../examples/gallery/waves.ceru).

Windows x64, Ryzen 9 5950X, `cargo build --release --locked --bin cerune`. Alternate which compiler runs `cerune emit-mir <file> --ssa` first, comparing `868ee4ec` with the updated build. After three warmups each, take the mean launch-to-exit time and the median peak working set over ten runs. Poll the peak every 2 ms. All runs produced identical text.

### Recording instructions and origins during a Native build (#268)

The machine listing and object map for [Ribuné](https://github.com/Cerune-Lang/Ribune/tree/79af48343fadec50a2d3c0214a9cf721762607d8) together exceed 1 GiB. [Writing three reports incrementally](native-build.en.md) saved about 1.2 GiB at peak compared with holding all the lines in memory.

| Windows x64, four runs each | Before [d1878e07](https://github.com/Cerune-Lang/Cerune/tree/d1878e0710b6f2d6ca9b507ff7f7d16224e78568) | After | Reduction |
| --- | ---: | ---: | ---: |
| Mean build time | 28.820 s | 22.305 s | 22.6% |
| Median peak memory for Cerune | 1,850 MiB | 626 MiB | 66.2% |

Build each compiler with `cargo build --release --locked --bin cerune`. In the Ribuné root, supply the Clang path for `<clang>` and a fresh output directory for `<out>` each time.

```text
cerune project build native ribune --manifest Cerune.toml --allow-read . --target x86_64-pc-windows-msvc --linker <clang> -o <out>
```

After one warm-up per version, we alternated which version ran first in each pair. Elapsed time covers Cerune launch through exit, including linking. Memory is the Cerune process's `PeakWorkingSet64`. After timing, we compared the names and SHA-256 digests of the ten files listed in `manifest.json` under `artifacts`. All runs matched. Both measured versions stopped at the release input size limit ([#600](https://github.com/Cerune-Lang/Cerune/issues/600)).

With [streaming report checks](native-release.en.md), the x86-64 Windows build of [Ribuné #12](https://github.com/Cerune-Lang/Ribune/tree/e9436ec682301d0f6a30a8c3b34103207be959dc) packaged successfully. The 2,549,244,065 bytes of input included a 1,069,148,965-byte machine listing and a 1,081,703,117-byte object map. The package retained both in full.

- `release native` took 29.04 seconds with a peak Cerune working set of about 48.2 MiB. Every packaged build file matched its original SHA-256.
- `project release package` produced a 116,149,630-byte `tar.gz`. The extracted executable matched the verification receipt by SHA-256 and reported the expected 13 instructions for `--check`.

We ran each check once on the same input, built by the [4283e8c5 development compiler](https://github.com/Cerune-Lang/Cerune/tree/4283e8c560cbd7980352623ddd89c5e2b6d009ab). The packaging compiler included the changes described above.

### Size and time with one Native record per line (#696)

[Grouping fields on the same line](native-build.en.md) for each instruction and symbol reduced the eight reports checked against the package size limit from 3,634,853,475 to 1,734,987,829 bytes for [Ribuné](https://github.com/Cerune-Lang/Ribune/tree/b825a9f8d55d588aaa94aefac1fa75b660436ad3). The compressed archive was about 35% smaller.

| Run | Layout | Build (s) | Package and verify extraction (s) | tar.gz (bytes) |
| ---: | --- | ---: | ---: | ---: |
| 1 | Previous | 40.844 | 30.647 | 168,691,235 |
| 2 | Updated | 15.515 | 14.091 | 109,217,860 |
| 3 | Updated | 14.227 | 13.980 | 109,217,622 |
| 4 | Previous | 45.330 | 51.166 | 168,657,991 |

We ran [the previous compiler](https://github.com/Cerune-Lang/Cerune/tree/3b10cf8cb34e4c279501cec544c71af941547dd9) and the updated compiler twice each on Ubuntu 24.04 x86-64 under WSL2, using Clang 22.1.8 and Rust 1.98.0 release builds. Other tests ran on the same PC, so timings are indicative. In the Ribuné root, choose fresh output paths for each run and time the first and third commands from launch to exit.

```sh
cerune project build native ribune --manifest Cerune.toml --allow-read . --target x86_64-unknown-linux-gnu --linker /usr/bin/clang-22 -o stage
cerune project release verify --manifest Cerune.toml --tests Cerune.test.toml --release Cerune.release.toml --target x86_64-unknown-linux-gnu --allow-read . --build stage --receipt receipt.json
cerune project release package --receipt receipt.json --build stage --archive ribune.tar.gz --json
```

The object, executable and origins JSON had identical SHA-256 digests across all four runs. The extracted executable reported 13 instructions with `--check` each time. Each archive includes records from its link step, so we verified its digest individually.

### Time to emit an object with origins (#268)

Building a Windows object from [Ribuné](https://github.com/Cerune-Lang/Ribune/tree/3b9a23a4f70f63f8e90a6fef39f9a09c105a96f9) produces 951,208 symbols and 17,868 relocations. [Sashimi #16](https://github.com/Cerune-Lang/Sashimi/pull/16) uses binary search on sorted symbol names to find the index for each relocation.

| Target | Before | After | Object bytes |
| --- | ---: | ---: | ---: |
| Windows x86-64 (COFF) | 22.661 s | 4.411 s | 55,942,771 |
| Linux x86-64 (ELF) | 22.780 s | 4.423 s | 61,859,888 |

We used [one Cerune revision](https://github.com/Cerune-Lang/Cerune/tree/a3860d60edfd74d2aa16657e3ec248f61acf3fac) and changed the Sashimi revision from [06b9737](https://github.com/Cerune-Lang/Sashimi/tree/06b9737451d9492e59d498f5b1d290461dc12e43) to [3cf82f1](https://github.com/Cerune-Lang/Sashimi/tree/3cf82f19b8a81baa4177f54b92e546303011e640). Both compilers were built with `cargo build --release --locked --bin cerune`. Times are medians of three runs per compiler and target on a Windows x64 host, from process startup through file output and exit. We checked SHA-256 after timing each run. Every object for the same target matched.

Run from the Ribuné root with `x86_64-pc-windows-msvc` or `x86_64-unknown-linux-gnu` for `<target>`.

```text
cerune emit-obj src/main.ceru --annotate-origins --target <target> -o <output.o>
```

### Keeping more than a million origin symbols

The [Ribuné reproduction](https://github.com/Cerune-Lang/Cerune/issues/610) adds 5,421 statements for Windows or 5,425 for Linux. Each input produces 1,000,001 symbols. The previous encoder stopped at one million. With [Sashimi #20](https://github.com/Cerune-Lang/Sashimi/pull/20), both inputs produced objects.

| Output | Bytes | Startup to exit | Observed peak working set |
| --- | ---: | ---: | ---: |
| Windows x64 COFF | 59,126,530 | 4.677 s | 1,302 MiB |
| Linux x64 ELF | 65,415,024 | 4.629 s | 1,305 MiB |

We ran the command above once per target with a Windows x64 release build, sampling the process peak working set every 30 ms. The ELF count excludes the reserved first row. We linked each object on its target OS and used the resulting Ribuné to compile `examples/harbour.ceru`. Both programs printed `17` followed by `-3`.

The [Lean checks](../../experiments/lean/ObjectTables.lean) cover the space for the first ELF row and the terminator of each long COFF name. Available memory, section sizes and the COFF relocation count also affect how large a program can be.

### Why an unused addition matters

```cerune
fn sample(x: u8) -> u8 {
    unused: u8 = x + 1;
    return x;
}
print(7);
print(sample(255));
```

With `--diagnostic-format runtime-v1` on v0.11.0, HIR, MIR, SSA, folded SSA and the VM all printed 7, reported `integer-overflow` at `x + 1` on line 2 and exited with code 1. The record was `node=1 bytes=42..47` with LF line endings. Removing the addition would print 255 and lose the failure and its location.

## Experiments and evidence

| Work | Today | Next comparison |
| --- | --- | --- |
| Developer tools | [Project commands](project-core.en.md) cover saved files. [Editor commands](../reference/cli.en.md) check one document or follow imports from a selected target with `project lsp`. In the development compiler, [`cerune repl`](../reference/cli.en.md#run-programs-at-the-prompt) runs all lines up to `:run` or end of input as one program. | Check editor integrations with real projects. If a future session retains definitions across submissions, decide how long variables live and what happens to output from earlier submissions. |
| Saved programs | [IR and VM images](owned-routes.en.md) support numbers, booleans, string concatenation, array copies and reservations, [nested updates and cleanup](../../src/ir/image/tests/nested.rs), [record copies and updates](../../examples/packet_counter.ceru), [field defaults](../../examples/product_update_order.ceru), [enums and guarded matches](../../examples/match_guards.ceru), [integer constants and fixed arrays of records](../../examples/generic_functions.ceru), functions, branches and loops. [Saved applications](../../tests/modules/project_images.rs) retain locations in imported files. The VM checks [jump targets and stack types](../../src/ir/image/machine/verify.rs) when loading an image. | Keep testing [rejection of malformed files before execution](../../tests/main_entry/images.rs). Check how each field retains and releases strings and arrays. Plan for compatibility when distributing images. |
| Self-hosting | Research proposal with Rust as a reference. | Port one small task and compare inputs and diagnostics. Compare IR, output and stops from a compiler built by Rust and its successor. Select representative routes for PRs and expand coverage in scheduled tests. |
| CPUs and operating systems | x86-64 objects provide a reference. | Start with Sashimi RV64I encoding and ELF tests, then MIR instruction selection, ABI and Linux execution. Check memory layout and hardware I/O with LiseOS. |

## Two stages of GPU work

```text
v0.10.0  Drawing commands → render a scene on CPU and GPU → compare images and transfer time
v0.11.0  Numeric program → emit GPU instructions and run in parallel → compare with CPU results
```

[Waves](../../examples/gallery/waves.ceru) now has a [pixel and timing comparison](gpu-rendering.en.md) across CPU, Vulkan and Direct3D 12 at matching times and viewpoints. [Compute array elements](compute.en.md) and trace each source expression to generated instructions, execution order, bytes transferred and numerical error. Keep the original MIR and baseline results during optimization.

## Research that can proceed independently

- **[Verification with Lean and K](lean-k-verification.en.md)** — K checked short circuits in `choose` and update order, stop sites and nested loops in five versions of `advance`. The Lean specification and eight execution variants agreed on all 256 inputs per fixture. Lean authors can use `ceru8%` to check input ranges. Deliberately targeting the outer loop with an inner `break` or `continue` changed the result in both tests.
- **Cranelift** — A proposed experiment would emit CLIF from the same HIR used by other external emitters and read it in a dedicated tool. Start with `choose` results and stop locations. Record the target, ABI and tool version.
- **FPGA** — [#93](https://github.com/Cerune-Lang/Cerune/issues/93) uses a small virtual CPU as a reference for comparing inputs, registers and outputs at each clock tick.
- **Automating transformations** — Use an independent checker for generated candidates. Retain the original, candidate, counterexample and reproduction steps to evaluate pre-link optimization or automated fixes.

### [Ouroboros #249](https://github.com/Cerune-Lang/Cerune/issues/249) and Ribuné

We [build stage 1 of Ribuné](https://github.com/Cerune-Lang/Ribune/pull/9) with both released and development Cerune compilers. We also [package, extract and run](https://github.com/Cerune-Lang/Ribune/pull/13) the development build. [This stage 1 revision](https://github.com/Cerune-Lang/Ribune/tree/24cebf23519e6997a0996f670bde360e1e439454) can recompile seventeen functions from seven of its own modules.

| Features used in recompilation | Behavior checked |
| --- | --- |
| [Functions](https://github.com/Cerune-Lang/Ribune/pull/10), [types and fields](https://github.com/Cerune-Lang/Ribune/pull/11), [enums and `match`](https://github.com/Cerune-Lang/Ribune/pull/12) | Inspect an instruction and return the callee number for a function call. |
| [Strings](https://github.com/Cerune-Lang/Ribune/pull/14), [indexing and `u8` arithmetic](https://github.com/Cerune-Lang/Ribune/pull/15) | Find operator precedence, read source bytes, and skip whitespace and nested comments. |
| [String concatenation](https://github.com/Cerune-Lang/Ribune/pull/17), [byte arrays](https://github.com/Cerune-Lang/Ribune/pull/18), [remainder and range copies](https://github.com/Cerune-Lang/Ribune/pull/20) | `directive_bytes` turns `"港\0A"` into `230,184,175,0,65,10` for assembly. The final 10 adds a line feed when printing. |

On Windows x64 we gave the same sources to two Native builds made with the released and development compilers and to HIR, MIR, SSA and VM from the released kit. All 81 assembly outputs and 178 rejection reasons and locations agreed. The [execution tests](https://github.com/Cerune-Lang/Ribune/actions/runs/50612832824) compare 44 normal exits and 37 expected stops. Each stop must match its reason, expression location and prior output.

Checks using the Cerune implementations in Sashimi and Symnexa detected all 161 single-byte changes across seven arithmetic operations. The [project comparison](ecosystem.en.md) follows object generation through linking with one development compiler.

Building the next generation still requires the remaining array operations and file I/O used by Ribuné, followed by recompiling the whole compiler. Ouroboros tracks inputs, outputs, routes compared and launch counts across generations.
