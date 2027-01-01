# What to verify before v1.0.0

[日本語](v1-readiness.ja.md) · [Tracking issue #498](https://github.com/Cerune-Lang/Cerune/issues/498) · [Work list](issue-triage.en.md) · [Roadmap](language-roadmap.en.md)

The [v0.13.0 release notes](../distribution/v0.13.0-notes.en.md) cover installation, project spelling, standard APIs and how to distribute IR and VM images. Use the original sources, settings and saved files when testing an upgrade.

We built [v0.12.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.12.0) from [1cd4dd3a](https://github.com/Cerune-Lang/Cerune/commit/1cd4dd3aac3d781ace4eca598f0d480428bad7ce). [Changes since v0.11.0](https://github.com/Cerune-Lang/Cerune/compare/v0.11.0...v0.12.0) include byte operations and binding-else for handling failures. Identify a release by `cerune --version` and the archive SHA-256. Record the commit used for a [development build](https://github.com/Cerune-Lang/Cerune/compare/v0.13.0...master).

**The v1.0.0 decision is pending.** An app that queries Git asynchronously can run with `run`, but `build native` currently stops at an asynchronous operation. Identify working distribution options, the APIs they support and projects that survive upgrades before committing to compatibility.

## Order of work

Repeat these checks for each candidate in [roadmap order](language-roadmap.en.md). The first review used [3f2bb5d7](https://github.com/Cerune-Lang/Cerune/commit/3f2bb5d7f1f1442d8f3fd5a2d26e10f2b61938bb) as its baseline. The initial implementations for stages 1–4 were integrated by [95122e4d](https://github.com/Cerune-Lang/Cerune/commit/95122e4d32150ed11bd554cdce9dccf77ba5f132). Build each candidate from one commit and record the results for the unpacked kits in [#498](https://github.com/Cerune-Lang/Cerune/issues/498).

| Stage | What to test | How to judge the result |
| --- | --- | --- |
| 1. Reproducible tests [#755](https://github.com/Cerune-Lang/Cerune/issues/755) and [#700](https://github.com/Cerune-Lang/Cerune/issues/700) | [Unpack and compare](verification.en.md) the full expected output for 34 examples in five formats. Reproduce array copies by seed and case number. | Changing one instruction or source location reveals the differing line. Updating the original array leaves the earlier value in the copy. |
| 2. Code generators [#742](https://github.com/Cerune-Lang/Cerune/issues/742) and [#732](https://github.com/Cerune-Lang/Cerune/issues/732) | Try `cerune backends --json`, `emit-qbe` and `observe` in builds with and without QBE. | The list identifies output formats, targets, required tools and whether linking and execution have been checked. A disabled QBE request produces a diagnostic before opening the input or output. Shared generators produce identical results. |
| 3. Project spelling | Compare `let` and `infer` ([#646](https://github.com/Cerune-Lang/Cerune/issues/646), [#654](https://github.com/Cerune-Lang/Cerune/issues/654)), [block styles](syntax-profile.en.md) ([#306](https://github.com/Cerune-Lang/Cerune/issues/306)), [parentheses around conditions](syntax-profile.en.md#choosing-parentheses-around-conditions) and [expression bodies](syntax-profile.en.md#writing-a-function-as-an-expression) in the CLI and editor. | Check four declarations under nine pairs of word settings for output `7` and the stop at `1 / x`. Exercise [all 243 combinations](../../tests/modules/project_fmt.rs) with the three additional settings. Check the call order `1`, `2`, `1`, the sum `3` and the `4` printed by the fallback branch. Formatting a second time must preserve the source. |
| 4. Standard APIs [#671](https://github.com/Cerune-Lang/Cerune/issues/671), [#675](https://github.com/Cerune-Lang/Cerune/issues/675) and [#694](https://github.com/Cerune-Lang/Cerune/issues/694) | Find `港` in a fictional timetable by searching bytes, calling `contains` directly and passing a predicate that calls `contains` to `positions_if`. | Check the complete sequence of indices in input order for empty input and for 0, 4 and 64 matches among 64 rows. Record time and the minimum array limit on four executors. |
| 5. Upgrades and distribution [#498](https://github.com/Cerune-Lang/Cerune/issues/498) and [#729](https://github.com/Cerune-Lang/Cerune/issues/729) | Try registered applications and saved files with [older inputs](#check-programs-after-an-upgrade) and an unpacked candidate. | Compare output and stop sites. Check stale permissions, file damage and reader compatibility. Record the number of required fixes and pending decisions for [release review](#evidence-for-a-release-decision). |

For the v0.14.0 development compiler, add these checks to stages 3 and 4.

- The [search example](../../tests/formatting/routes.rs) keeps `Samples<Reading>` while formatting the branch as `if (reading > 18) {` or `if reading > 18:`. Both the loop and `position_if` visit 17 and 19 in that order and return index 1 as `Some{value: 1}`.
- Compare [parcel weights](../../examples/parcel_limits.ceru) with 500 g. The `filter` result is `[550, 700, 550]`. The `any` test ends at the second parcel and `all` ends at the first. For [entries sorted by name](../../examples/symbol_lookup.ceru), `ordered::equal_range_by` returns the range `(3, 5)` for `size` and the insertion position `(3, 3)` for `remove`.
- Check that `fold_rows` and `try_zip_fold` both give 1,650 g for [five boxes and the crate](collection-transform.en.md#get-the-same-total-from-batch-records-and-two-columns). In the [array tests](../../tests/dynamic_arrays.rs), `fold_rows` borrows each row and finishes with a 40-byte array budget. Passing the row by value to `fold` takes 16 more bytes to copy two weights at a time, for a total of 56 bytes.
- For [axis lengths and layer connections](collection-transform.en.md#returning-the-first-error), check the elements visited up to the first `Err` and what the caller does next. For division by zero or an array allocation limit, compare the failing expression and all prior output.

Measure [compilation time and memory](compiler-roadmap.en.md) throughout. For standard APIs, try empty input, NUL, truncated data and capacity limits when reading Git records in Repolarium and ELF files in Symnexa.

## Try one candidate across projects

Record [application revisions](ecosystem.en.md), compiler commit and OS together. For example, Ribuné’s parser tests pass with v0.11.0. Its instruction checker calls Symnexa, which needs `bytes::encode_u32_le`. The v0.12.0 kit supports both checks. Repeat the comparison for each candidate.

| When | What to check |
| --- | --- |
| During development | Repeat the [nine checks](ecosystem.en.md) with the same compiler commit and fixed examples. When investigating a change, update only the compiler or only a library. |
| For a 0.x candidate | Try the same projects with the [unpacked kit](../distribution/compiler/README.en.md) and the previous compiler. For examples using new features, record the first supported version and the earlier diagnostic. For existing examples, compare output, stop sites and origins. |
| After publication | Switch routine CI to the verified kit. Compare compiler build counts and elapsed time before and after. Keep both versions identified in differential tests. |

Review every entry in the [issue inventory](issue-triage.en.md). Required fixes need an implementation and regression tests. Proposals need a decision and rationale. Research needs an experiment and an assessment of compatibility impact. Include new reports at the next review.

### Check a saved application

The [#81 tests](https://github.com/Cerune-Lang/Cerune/issues/81#issuecomment-8135173199) saved and loaded 30 registered applications from ten public projects in both IR and VM formats. Execution comparisons include Cordette, whose response depends on the key used after a restart, and [a Ribuné checker that stops when the read location is omitted](https://github.com/Cerune-Lang/Cerune/issues/81#issuecomment-8141159639). For the next candidate, record inputs and permissions per application and count how many applications also passed replay checks.

Try the [threshold example](../../examples/thresholds.ceru) with Cerune v0.13.0 from the repository root. Choose fresh output names. These commands inspect the saved instructions before execution.

```sh
cerune build ir examples/thresholds.ceru --include-sources -o thresholds.ir.json
cerune build vm examples/thresholds.ceru --include-sources -o thresholds.vm.json
cerune inspect-image ir thresholds.ir.json --json
cerune inspect-image vm thresholds.vm.json --json
```

In the [`inspect-image` report](owned-routes.en.md#inspect-instructions-and-sources-before-running), `format_version` is 70 for IR and 63 for VM. Check the complete file with `image_sha256` and the embedded sources with `sources.files`. The `operations` list includes unused functions. Review `limits` and the permissions needed for execution. Move both files into a fresh directory. Running `cerune run-image ir thresholds.ir.json` and `cerune run-image vm thresholds.vm.json` there should print `4` followed by `2` each time.

Here `count` calls the predicate, so saving the example with a call depth limit of 1 produces a stop at `invoke` on line 10 before the first output. Account for this extra call when comparing it with a test written directly in the loop. The [test for reordered captures](../../src/ir/image/tests/captured_dispatch.rs) shows the diagnostic during loading.

In the [packet example](../../experiments/images/packet_queue.ceru) from [#728](https://github.com/Cerune-Lang/Cerune/issues/728), pushing into one reserved slot returns `true` and then `false`. The first header `[7, 2]` and payload `[65, 66]` remain. In the [v0.12.0 reader test](https://github.com/Cerune-Lang/Cerune/issues/729#issuecomment-8181931033), the published kit reported `invalid image` and `invalid VM image` for IR 66 and VM 59 files saved by development build `e5ccb7d6`. Check reader compatibility first in this situation. Even among builds displaying the same version number, [a change to an imported standard module's source](https://github.com/Cerune-Lang/Cerune/issues/729#issuecomment-8165228968) can stop loading.

The following checks remain for distributing saved files.

| Issue | Next tests and decisions |
| --- | --- |
| [#729 Package contents and reader versions](https://github.com/Cerune-Lang/Cerune/issues/729) | Use the [package inspection steps](owned-routes.en.md#distribute-a-saved-program) to compare the image, inventory and checksums. The package records the version and SHA-256 of the reader used at packaging time. Check the publisher’s build log for the original writer. Exercise [missing files, edits, and permission mismatches](../../tests/main_entry/image_release.rs) and [replay with an older reader](../../tests/modules/upgrade_v012.rs). Authenticating the publisher requires a trusted signature. |
| [#734 Function values and `attempt`](https://github.com/Cerune-Lang/Cerune/issues/734) | The v0.14.0 development build saved [all nine `attempt` examples](owned-routes.en.md#recover-from-division-by-zero-and-continue) in IR 71 and VM 64. Output and traces matched source execution. Before distribution, use the [array tests](../../src/ir/image/tests/runtime_attempt/arrays.rs) to check the failure location for a read outside the borrowed range and verify that the next call fits the 32-byte heap limit after a failed assignment. |
| [#733 Networking, databases and external C functions](https://github.com/Cerune-Lang/Cerune/issues/733) | Check how to keep saving and inspection free of external operations and verify registered names, types and permissions at launch. Use fixed responses, a fresh database per run and test C functions to compare partial updates and release order. |

### Compare execution before and after saving

Use [Paletta configuration](https://github.com/Cerune-Lang/Paletta/blob/04659c29d52734bf7b2c46269787a452bddc55aa/src/configure.ceru) to compare a candidate with the [development measurements](https://github.com/Cerune-Lang/Cerune/issues/81#issuecomment-7901171225).

1. Run identical sources and arguments through HIR, MIR, SSA and VM, then replay saved IR and VM images. Review [file permissions](owned-routes.en.md#grant-file-access-to-a-saved-application) each time and give each run a directory with the same initial contents.
2. Compare created bytes, pre-existing files, prior output, stop reason and location. Repeat from the same input with tracing enabled and compare outcomes and traces.
3. Measure total source bytes and serialized JSON bytes. A VM build checks the IR first, so record which step stopped. For successful builds compare startup-to-exit time and peak resident memory.

### Create a configuration file with Paletta

We compared the Windows x64 kits for v0.12.0 and [development commit 17f5318f](https://github.com/Cerune-Lang/Cerune/commit/17f5318f577ef0bbd54166df953a58452563f668) on the Paletta revision above. Four cases covered fictional Windows and Linux paths, a file that already exists and a missing argument. Each run could only create `process.json` in a fresh directory, either empty or containing that file with the bytes `keep`.

- All 80 runs (ten routes across the two versions, four cases, tracing on and off) produced the expected output and files. The pre-existing file retained `keep` after `already-exists` at bytes `190..237` in `std:fs`.
- Traces matched across routes within each version. Three branches in `std:string` changed `NodeId` between versions. Compare file names and contents, byte ranges, branch outcomes and order to identify the same work across builds.
- Sources including bundled modules totalled 21,727 bytes. The development kit wrote 1,564,409 bytes of IR and 1,252,733 bytes of VM instructions. v0.12.0 rejected bundled modules when saving an image, so only the development kit has measurements in the last two rows.

Cells show the medians for **process launch through exit (ms) / peak working set (KiB)**. We passed `windows`, `C:\example folder\cerune.exe` and `C:\example folder\empty` with tracing off, warmed up each route once, then varied the order over seven runs per route. The slowest development MIR run took 421.51 ms. Check the spread again when repeating these measurements.

| Execution | v0.12.0 | 17f5318f |
| --- | ---: | ---: |
| HIR | 63.58 / 16,820 | 64.57 / 16,852 |
| MIR | 73.26 / 21,080 | 75.24 / 21,036 |
| SSA | 119.89 / 33,832 | 125.76 / 33,900 |
| VM | 66.04 / 18,448 | 61.74 / 18,452 |
| IR 38 | — | 69.54 / 17,196 |
| VM 33 | — | 61.39 / 13,896 |

## Implementation and proposed priority

Required covers behavior proposed for a compatibility promise. Targets need evidence from applications before adoption. Research proceeds independently. The final column identifies the next check.

| Area | Features in v0.13.0 | Priority | Next check and related work |
| --- | --- | --- | --- |
| Types and ownership | [Generic functions](generic-functions.en.md), [enums](sum-types.en.md), [read-only arguments](slice-parameters.en.md) and [recursion](recursion.en.md) work. | Required | Compare evaluation order, copies, values after a borrow, call depth and resource exhaustion. |
| Type aliases [#763](https://github.com/Cerune-Lang/Cerune/issues/763) | With [type aliases](type-aliases.en.md) in the development compiler, use `Mass` for a weight and `Batch<Mass>` for an array of weights. | Target | The [alias tests](../../tests/modules/type_aliases.rs) compare generated instructions with those for the underlying type. Check the alias use sites and confirm the same results in saved IR and VM programs. Evaluate [other proposals](type-choices.en.md) by use case. |
| Generic types | [`type Pair<T>`](../../examples/generic_pairs.ceru), [type and length inference](../../examples/generic_inference.ceru) and [numeric constraints](../../examples/generic_constraints.ceru) work. | Target | Check that inferred and explicit type arguments select the same function. In the [multi-module test](../../tests/modules.rs), update a copy of a `Pair<string>`, read the original 海 and the new 波, and check the type definition and use sites. |
| Function values and patterns | [Pass a predicate](../../examples/count_matching.ceru) or [capture values in a function](../../examples/thresholds.ceru) and call it with `invoke`. `match` supports guards and exhaustiveness checks. | Target | Evaluate user-defined constraints, nested patterns and storage and release of recursive values. |
| Inference, branching and tuples | Cerune v0.13.0 supports omitted `infer` in array iteration, `else if` and [`if` expressions](../../examples/value_selection.ceru) from [#105](https://github.com/Cerune-Lang/Cerune/issues/105), plus [nested destructuring and `_`](../../examples/tuple_bindings.ceru) from [#673](https://github.com/Cerune-Lang/Cerune/issues/673). | Target | Check that `report(17, 0)` skips division and prints `0` and `17`. For [tuples](product-types.en.md), check evaluation count and order on the right, then update an extracted array and compare the original value. |
| Compile-time evaluation | Cerune v0.13.0 accepts strings, fixed arrays, records and enum values in [`const fn`](constants.en.md) ([#678](https://github.com/Cerune-Lang/Cerune/issues/678) and [#747](https://github.com/Cerune-Lang/Cerune/issues/747)). | Target | Compare the [packet size table](../../examples/packet_sizes.ceru) `[4, 4, 4, 8]` with runtime results. Check [limit and overflow sites](../../tests/constants/functions.rs) and [diagnostics for changed saved values and instruction counts](../../src/ir/image/tests/constant_records.rs). |
| Arithmetic and failures | [#341](https://github.com/Cerune-Lang/Cerune/issues/341) covered returning `Err` or `None` with [`?` in a typed declaration](error-handling.en.md) and stopping during evaluation. Cerune supports checked integers, [explicit wrapping arithmetic](../../examples/wrapping.ceru) added after v0.11.0 and [`attempt` for selected expressions](runtime-diagnostics.en.md). | Required | Use the [`match` and `?` tests](../../tests/support/propagate.rs) to check that the callee prints `before` and stops at the same division by zero. In [#677](https://github.com/Cerune-Lang/Cerune/issues/677), check bytes written before a failure and which range to retry. |
| Standard library | [Standard modules](runtime-roadmap.en.md) cover strings, bytes, numeric parsing and file I/O. | Required | Record types, limits, failures, routes and migrations for each public function in #342. |
| Library additions | [Collections, math, time, pseudorandom sequences and paths](standard-modules.en.md) have initial APIs. `std:test` checks conditions, equality, inequality and tolerances. The development build supports [maps and sets](collection-map-set.en.md) with insertion-order iteration. | Target | Check [decimal and hexadecimal output](../../examples/integer_format.ceru) across applications. Evaluate alignment, precision and encoding conversions using real examples. Replay fixed time and random inputs. Compare JSON with an external package option. |
| External effects | Synchronous operations appear below. [Async](async-io.en.md) allows one child and one TCP task. [FFI](c-ffi.en.md) supports single files and registered applications. | Required | Test permissions, timeouts, partial sends and cleanup on cancellation for each supported operation. See #89, #104 and #153. |
| Cancellation and cleanup | [#672](https://github.com/Cerune-Lang/Cerune/issues/672) covered [cancelling and collecting a receive task](../../examples/network/scoped_receive.ceru) and [TCP close tickets](tcp-client.en.md). | Required | In the [reconnection test](../../tests/tcp_client/lease.rs), check that the new connection still works after an old `defer` tries to close it. Record pending cleanup after runtime stops and count releases on normal `return`. |
| More integrations | [TLS clients and HTTPS GET](secure-clients.en.md) require `tls`. Rust hosts can receive [C notifications](c-ffi.en.md) in acceptance order. | Target | Check shutdown order, connections after cancellation and certificate failures in real applications. Reentry and asynchronous code generation remain open. |
| Optimization and observation | Choose one of four SSA passes with [before and after records](observation-bundle.en.md). | Required | Keep inputs, reasons, origins and counterexamples in #60, #94 and #131. Include [time and memory](compiler-roadmap.en.md) when evaluating a new pass. |
| GUI and graphics | [Input and replay](gui-interaction.en.md) and [CPU/GPU comparison](gpu-rendering.en.md) work. Hardware checks are partial. | Target | Test IME, mixed display scales, Retina and WSLg in #472. Add regressions for supported operations. |
| Tools and distribution | [CPS](project-core.en.md) locks dependencies and runs tests. [Native builds](native-build.en.md) and distribution work. | Required | Open old projects and detect changed dependencies, missing permissions and damaged packages in #338–#340. [Distributing shared libraries](https://github.com/Cerune-Lang/Cerune/issues/738) for external callers is under review. |
| Saved computations | [IR and VM images](owned-routes.en.md) support single files and registered apps with numbers, booleans, strings, arrays of up to eight dimensions, `type` and `enum`. Cerune v0.13.0 also saves tuples, calls through function values and six `attempt` examples. The v0.14.0 development build saves [all nine examples](owned-routes.en.md#recover-from-division-by-zero-and-continue). | Target | [Load tests](../../tests/main_entry/images.rs) check types, instruction references and failure sites. [VM initialization checks](../../experiments/lean/README.en.md#reading-variables-after-a-branch) track writes on each path. Record compatible readers in the [distribution checks](#check-a-saved-application). |
| Editing and inspection | [The two LSP commands](../reference/cli.en.md) check a single document or a registered target with unsaved imports. `debug-trace` follows recorded events over DAP. The development compiler accepts `else` on a later line in [`cerune repl`](../reference/cli.en.md#run-programs-at-the-prompt). Enter `:run` to execute the program. | Target | [Check revision ordering](../../tests/support/editor_session.rs) and [imported revisions and locks](../../tests/support/editor_project.rs). Use examples edited in Tint* and VS Code to check that `else` matches the same `if` [in a file and at the prompt](../../tests/formatting/repl.rs) (#306). |
| Parallel computation | [CPU parallelism and WGSL](compute.en.md) cover selected functions. Metal hardware remains unverified. | Target | Measure numerical error, first failure and time including setup and transfers with Nerune and Quantelia. |
| Long-term work | [Experiments and proposals](compiler-roadmap.en.md) | Research | Ouroboros, RISC-V, FPGA, JIT, direct GPU APIs, learned optimization, Lean, K and neural network compilation. Bring counterexamples back into the test suite. |

## Support by operation

✓ indicates implementation for this operation. D indicates a generation diagnostic with a location. A dash means the route skips that transform. C, LLVM and QBE require external tools. WAT needs a host.

| Operation | HIR | MIR | SSA | VM | C | LLVM | QBE | WAT | Native | Conditions and evidence |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| [Function values](../../examples/count_matching.ceru) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | Counting even and then positive values in the same array prints 4 and 2. [Target and evaluation order](../../tests/support/function_refs.rs) |
| [Capturing a value](../../examples/thresholds.ceru) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | Of five readings, four exceed 18 and two exceed 22. [Function and call site](../../tests/support/closures.rs) |
| [`?` in a typed declaration](../../examples/modules/port.ceru) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | Bind the success value or return early. [Expansion and failure sites](../../tests/support/propagate.rs) |
| [binding-else](../../examples/modules/total.ceru) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | Add the lines that parse as integers and skip the rest with `continue`. [Branch tests](../../tests/support/binding_else.rs) |
| [Line input](standard-modules.en.md) and [files](file-io.en.md) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | Line limit, permitted directory and [input tests](../../tests/standard_input.rs). |
| [Synchronous child processes](subprocess-execution.en.md), [TCP](tcp-client.en.md) and [SQLite](sqlite.en.md) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | Explicit registration. Generated programs need the corresponding runtime or host. |
| [TLS clients and HTTPS GET](secure-clients.en.md) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | Synchronous. Enable `tls` on the host and [compare using loopback peers](../../tests/tcp_client/tls.rs). |
| [Async child processes and TCP transfers](async-io.en.md) | ✓ | ✓ | ✓ | ✓ | D | D | D | D | D | [Cancellation and cleanup tests](../../tests/tcp_client/tasks.rs). Connect and disconnect are synchronous. |
| [Registered C functions](c-ffi.en.md) | ✓ | ✓ | ✓ | ✓ | D | D | D | D | D | [Types and registration](../../tests/modules/ffi.rs), [application permissions and stop locations](../../tests/modules/project_ffi.rs), [generation checks](../../src/codegen/support.rs) and [Native checks](../../src/codegen/x86_64/lower.rs). |
| [SSA constant folding](../../tests/ssa_cli/fold.rs) | — | — | ✓ | — | — | — | — | — | ✓ | Select `--ssa --pass ssa-const-fold-v1`. [Native tests](../../tests/ssa_native.rs). |
| [Integer and boolean copy elimination](ssa-copy-elimination.en.md) | — | — | ✓ | — | — | — | — | — | ✓ | Select `--ssa --pass ssa-copy-elim-v1` for SSA, Native and [compute](compute.en.md). |
| [Conditional constant propagation and branch simplification](ssa-sccp.en.md) | — | — | ✓ | — | — | — | — | — | ✓ | `--ssa --pass ssa-sccp-v1`. [Tests](../../tests/ssa_cli/sccp.rs). |
| [Loop-invariant code motion](ssa-licm.en.md) | — | — | ✓ | — | — | — | — | — | ✓ | `--ssa --pass ssa-licm-v1`. [Tests](../../tests/ssa_cli/licm.rs). |
| [Four integer positions at a time](compute.en.md) | — | — | ✓ | — | — | — | — | — | — | `compute --backend compare-simd` on x86-64 SSE2. Compare checked and wrapping addition, subtraction and multiplication of `i32` or `u32` in a single block. [First failures and tails](../../tests/compute/simd.rs). |
| [Register reuse](native-encoder.en.md) | — | — | — | — | — | — | — | — | ✓ | Select `--reuse-registers` on `emit-asm` or `emit-obj`. Compare original instructions with removed loads using `observe`. |
| [Depth-limit records](observability.en.md) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | [Compare limits of one and three](../../tests/execution_output_cli/trace.rs). The stop records `call` and `depth-limit` at the rejected call site. |

- **Packages and OS**. [v0.13.0 packages](../distribution/compiler/README.en.md) target Windows x64, Linux x64 and ARM64, and macOS on Apple Silicon. The [v0.11.0 tests](https://github.com/Cerune-Lang/Cerune/actions/runs/49169383107) also covered Intel Macs. Native and the process runtime target Windows x64 MSVC and Linux x86-64 GNU. See [QBE limits on Windows](qbe-windows.en.md).
- **Drawing and computation**. GUI hosts handle drawing commands and events. `compute` evaluates the selected function's SSA per element. Calls, loops and I/O are excluded. Use `f32` on CPU or in comparison mode. See [compute tests](../../tests/compute.rs) and device records.

### Choosing a distribution target

Use each kit with the examples from its own tag. For example, `jobs::wait` in the v0.12.0 TCP example requires the newer compiler. On Windows x64, both [v0.11.0](https://github.com/Cerune-Lang/Cerune/tree/v0.11.0/examples) and [v0.12.0](https://github.com/Cerune-Lang/Cerune/tree/v0.12.0/examples) passed `check` on all four examples. Each of `emit-c`, `emit-llvm`, `emit-qbe`, `emit-wat` and `emit-asm` then reported the unsupported operation with a location and emitted no code. All except WAT targeted `x86_64-pc-windows-msvc`.

| Example | v0.11.0 | v0.12.0 |
| --- | --- | --- |
| [TCP](../../examples/network/async_echo.ceru) | `std:net::tcp::task:5:12` | `async_echo.ceru:10:9` |
| [Subprocess](../../examples/process_execution/async_registered.ceru) | `std:process::task:5:12` | `async_registered.ceru:8:15` |
| [Static C call](../../examples/ffi/hypot.ceru) | `1:1` | `4:11` |
| [Dynamic call](../../examples/ffi/dynamic.ceru) | `std:ffi:18:12` | `dynamic.ceru:5:11` |

Locations give the line and column. In v0.12.0 they point to [the call in the application](../../tests/modules/executor_sites.rs). Showing a distribution plan still reads only the manifests.

## Check programs after an upgrade

Start at the repository root with the upgrade tests that use the bundled inputs.

```sh
cargo test --locked --test modules upgrade_v011::
cargo test --locked --test modules upgrade_v012::
```

To compare a [published kit](../distribution/compiler/README.en.md) directly, verify its archive SHA-256 and set `CERUNE_V011_BIN` or `CERUNE_V012_BIN` to the absolute path of the unpacked executable. Append `-- --include-ignored` to the corresponding command. The v0.11.0 comparison checks the test plan, dependency changes and permission approvals. The v0.12.0 comparison covers ten examples, running the sources with both versions, replaying old IR and VM files and rebuilding with the candidate. Record the kit version and SHA-256 with those results.

Check the following outputs and locations in the upgrade tests and project comparisons.

| Comparison | What the test checks |
| --- | --- |
| [Standard APIs](standard-modules.en.md#check-calls-and-types-from-previous-releases) | Load the 33 modules in v0.11.0 and v0.12.0 and check 240 public declarations and 15 aliases. |
| [v0.12.0 IR 26 and VM 21](../../tests/modules/upgrade_v012.rs) | Copy an array and update one copy. Expect `朝\0\r\n\n8\n9\n` followed by `array-index-out-of-bounds` on the third element. With tracing on or off, expect exit status 1, node 4 and bytes `84..97`. Compare [all seven records](../../tests/fixtures/images/hours.jsonl) when tracing. |
| [v0.11.0 counter](../../tests/modules/upgrade_v011.rs) | Check counting, arguments and overflow with LF and CRLF. All six ways to run the overflow case should print `counting` and report `integer-overflow` in `src/counter.ceru` at line 1, column 41. Review the additional standard modules and supply the new `--source-sha256`. With argument `-2`, expect `-1`. |
| [Image formats in development](owned-routes.en.md#how-the-writer-chooses-an-image-format) | Compare the prior output `7`, stop site and trace for [saved IR 6 and VM 1 programs](../../tests/main_entry/images.rs). In the [IR 10 and VM 5 loop](../../experiments/lean/for_control.ceru), check the update after `continue` and the return value after `break`. |
| [Project calling C](../../examples/ffi/README.en.md) | The [archive test](../../scripts/ffi-archive-smoke.cjs) verifies the policy digest and requested names for `probe`. It checks call counts and results against the single-file run on HIR, MIR, SSA and VM. |
| [Parallax stop example](https://github.com/Cerune-Lang/Parallax/blob/99fbbec2afbcb8bbcb336331c758121312d6f4a8/cases/stop_after_loop.ceru) | Two divisions can fail. Expect `0`, `1`, then `計測`, followed by a stop at [the specified expression](https://github.com/Cerune-Lang/Parallax/blob/99fbbec2afbcb8bbcb336331c758121312d6f4a8/cases/stop_after_loop.json). Compare results with tracing on and off, including diagnostic and stop offsets, on HIR, MIR, VM, original SSA and four individual passes. |
| [Whitebase addition](https://github.com/Hokutaka/Whitebase/blob/52a3777bf235fb1a8da2bd91edc2cf2dcf290ca7/crates/compute/whitebase-runner/examples/cerune_routes.rs) | A Rust host checks reloaded functions on eight executors. It compares all 64 result bits, call depth and output on four inputs before timing 36 routes. |

### Moving from v0.13.0 to the v0.14.0 development compiler

Before v1.0.0 we favor consistent notation for operations with the same meaning. When a spelling changes, check the affected sources and saved programs and try the upgrade with projects that use them.

- **Empty arrays.** `array_empty::<T>()` needs only the element type and creates an array with zero length and capacity. `array_repeat::<T>(x, 0)` still evaluates `x`. Keep that evaluation if it can produce output or stop.
- **Existing names.** Rename functions, constants and generic parameters named `array_empty`. The [four local cases](../../tests/dynamic_arrays.rs) and [two imported cases](../../tests/modules/collection_transform.rs) are fixtures that measure the effect of reserving a name. These declarations use integers or pass a value through. None constructs an empty array.
- **Reading the syntax tree in Rust.** Add `Item::TypeAlias(alias)` to exhaustive matches on [`ast::Item`](../../src/ast.rs). Read the alias name from `alias.name` and the type it denotes from `alias.target`.
- **Rust formatters.** `format::Style` and `project::Syntax` now include `blocks` and `conditions`. With `..Default::default()`, the formatter uses `ConditionStyle::Preserve` and the project uses `ConditionPolicy::Either`. An implementation of `modules::ProjectInput` that supplied `let_policy` and `infer_policy` now returns the file’s `project::Syntax` from `syntax_for(path)`.
- **Tools that read JSON.** With `[syntax]` in `Cerune.toml`, the `syntax` field in `cerune project list --manifest Cerune.toml --json` includes `blocks` and `conditions`. For sources with type aliases, `emit-sources` lists declarations and use sites in `type_aliases`.
- **Saved IR and VM files.** The sources of `std:collections`, `std:collections::ordered`, `std:collections::search`, `std:collections::select`, `std:string` and `std:num::format` have changed since v0.13.0. For files saved with an earlier v0.14.0 development compiler, also check `std:collections::transform`. If a saved module differs from the bundled source, `inspect-image` and `run-image` ask for a rebuild, including for indirect imports. Check the original sources and write new files alongside the old ones.

```sh
cerune build ir app.ceru --include-sources -o app-new.ir.json
cerune run-image ir app-new.ir.json
cerune build vm app.ceru --include-sources -o app-new.vm.json
cerune run-image vm app-new.vm.json
```

To run the [upgrade test](../../tests/modules/upgrade_v013.rs), set `CERUNE_V013_BIN` to the absolute path of the released executable and run `cargo test --locked --test modules upgrade_v013:: -- --ignored`. Six direct imports and one through `std:string::edit` require a rebuild and produce the same output afterwards. An example using only `std:option` and two examples without imports run from the original files.

### How to announce a change (proposal)

Start with what the user has installed or saved. When support ends, list the affected item, its last supported release, when to switch and a migration example in both languages in the distribution guide and release notes. Here are examples for v0.13.0.

| What you use today | What to check when upgrading |
| --- | --- |
| An Intel Mac kit | [v0.11.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0) is the last Intel Mac release. For v0.13.0 on a Mac, check that `uname -m` prints `arm64` on Apple Silicon and choose `aarch64-apple-darwin`. |
| A tool that consumes `project test --json` | Run the [same counter inputs](../../tests/modules/upgrade_v011.rs) with both versions. Compare the exit code and all fields of `cerune-project-test-result-v2`. |
| An app allowed to copy files | Upgrade the compiler before requesting C functions. v0.11.0 stops at `ffi-targets`. After changing the request, [review `project plan`](project-core.en.md) and supply the new `permissions-sha256`. |
| A plain TCP configuration | Keep v1 for clients or v2 for listeners. To add TLS, use the [v3 example](secure-clients.en.md) to update the runtime, allowed endpoints and calls. |
| Development files in IR 6 or VM 1 | Try the old files with `run-image`. To use new types, [rebuild from the original source](owned-routes.en.md) and save a new file that includes the full source text. |

Keep the old input and expected result so others can repeat the comparison. For an expected stop, check the output before it, the reason and the source location. If CI cancels an earlier run, report results only for the [commit that completed testing](ci.en.md).

## Evidence for a release decision

1. **Specification and compatibility**. Publish contract versions, supported systems, deprecation notices and migration examples in both languages for stable language features, standard APIs, CLI and artifact formats.
2. **Implementation and tests**. Link each operation to commits, examples, independent expected values and results. Compare success, inputs around limits, failure reasons, locations and prior output with observation on and off.
   Compare execution, SSA passes and saved programs with [Parallax](https://github.com/Cerune-Lang/Parallax/tree/c33e43501f94774395a1e2cccbf8dee0319eb32f) and check failures with [Fracta](https://github.com/Cerune-Lang/Fracta/tree/284b03da80232c0d242d2bc4a7bd290c1a4af062). Report which deliberate instruction or condition changes the tests detect and which rules [Lean and K](lean-k-verification.en.md) cover.
3. **Permissions and safety**. Isolate data per route or replay recorded events. Perform each live write once. Verify cleanup, handling of secrets in records and input limits.
4. **Applications**. Test multiple apps from editing to running an unpacked build. Reproduce stelle event order, Repolarium cancellation and malformed Symnexa inputs. Save small regressions in Cerune.
5. **Candidate and packages**. Check [CI](https://github.com/Cerune-Lang/Cerune/actions/workflows/ci.yml), CodeQL and package tests for each commit under consideration. Compare the published inventory and SHA-256 values with the tested candidate. Include remaining issues in the decision.
6. **Review and approval**. Record the candidate commit, changes to coverage, outstanding checks and the decision for each issue in [#498](https://github.com/Cerune-Lang/Cerune/issues/498). When both unresolved requirements and pending decisions reach zero, request approval.

Creating the official v1.0.0 tag and publishing the release require the project owner’s explicit approval of the commit and package test results. In the meantime, ship verified improvements in 0.x releases.
