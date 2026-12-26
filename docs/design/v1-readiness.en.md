# What to verify before v1.0.0

[日本語](v1-readiness.ja.md) · [Tracking issue #498](https://github.com/Cerune-Lang/Cerune/issues/498) · [Work list](issue-triage.en.md) · [Roadmap](language-roadmap.en.md)

We built [v0.12.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.12.0) from [1cd4dd3a](https://github.com/Cerune-Lang/Cerune/commit/1cd4dd3aac3d781ace4eca598f0d480428bad7ce). [Changes since v0.11.0](https://github.com/Cerune-Lang/Cerune/compare/v0.11.0...v0.12.0) include byte operations and binding-else for handling failures. Identify a release by `cerune --version` and the archive SHA-256. Record the commit used for a [development build](https://github.com/Cerune-Lang/Cerune/compare/v0.12.0...master).

**The v1.0.0 decision is pending.** An app that queries Git asynchronously can run with `run`, but `build native` currently stops at an asynchronous operation. Identify working distribution options, the APIs they support and projects that survive upgrades before committing to compatibility.

## Order of work

```text
Types and failures → Standard APIs → Test and ship real apps → Migrate older projects
        ↑                  ↑                      ↑
Measure a baseline → Improve compilation and execution → Recheck outputs, stops and costs
```

| Stage | First task | Evidence to proceed |
| --- | --- | --- |
| 1. Type arguments and performance | Compare [explicit type arguments](../../examples/generic_pairs.ceru) with [inferred calls](../../examples/generic_inference.ceru). Track [compilation time and memory](compiler-roadmap.en.md). | The [multi-module test](../../tests/modules.rs) updates a copy of a `Pair<string>`, reads the original 海 and the new 波, and checks the definition and use sites of the type. |
| 2. Standard APIs | Decide how to report failures in #341 and #342. Look for repeated search, slicing and formatting code in Repolarium Git records and Symnexa ELF files. | Try empty inputs, NUL, truncated data and capacity limits. Explain consumption, surviving values and when a retry is possible. |
| 3. Runtime and distribution | Register real apps and lock dependencies in #338–#340. Select permissions and a distribution method for apps using async operations or FFI. | Reproduce edits, diagnostics, tests, builds, unpacking and execution in a fresh location. Flag missing permissions and unsupported operations before launch. |
| 4. Stabilization | Keep testing older sources, settings, observation records and packages. | Record versions and results against the criteria below. Resolve every confirmed requirement. |

Reconsider the number of releases at each stage. Check that inferred types and lengths reuse the same instance as explicit arguments. Keep measuring and testing existing applications throughout.

## Try one candidate across projects

Record [application revisions](ecosystem.en.md), compiler commit and OS together. For example, Ribuné’s parser tests pass with v0.11.0. Its instruction checker calls Symnexa, which needs `bytes::encode_u32_le`. The v0.12.0 kit supports both checks. Repeat the comparison for each candidate.

| When | What to check |
| --- | --- |
| During development | Repeat the [nine checks](ecosystem.en.md) with the same compiler commit and fixed examples. When investigating a change, update only the compiler or only a library. |
| For a 0.x candidate | Try the same projects with the [unpacked kit](../distribution/compiler/README.en.md) and the previous compiler. For examples using new features, record the first supported version and the earlier diagnostic. For existing examples, compare output, stop sites and origins. |
| After publication | Switch routine CI to the verified kit. Compare compiler build counts and elapsed time before and after. Keep both versions identified in differential tests. |

Review every entry in the [issue inventory](issue-triage.en.md). Required fixes need an implementation and regression tests. Proposals need a decision and rationale. Research needs an experiment and an assessment of compatibility impact. Include new reports at the next review.

### Check a saved application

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

| Area | v0.12.0 features and subsequent changes | Priority | Next check and related work |
| --- | --- | --- | --- |
| Types and ownership | [Generic functions](generic-functions.en.md), [enums](sum-types.en.md), [read-only arguments](slice-parameters.en.md) and [recursion](recursion.en.md) work. | Required | Compare evaluation order, copies, values after a borrow, call depth and resource exhaustion. |
| Generic types | [`type Pair<T>`](../../examples/generic_pairs.ceru), [type and length inference](../../examples/generic_inference.ceru) and [numeric constraints](../../examples/generic_constraints.ceru) work. | Target | Check that inferred and explicit type arguments select the same function. |
| Function values and patterns | [Pass a predicate](../../examples/count_matching.ceru) or [capture values in a function](../../examples/thresholds.ceru) and call it with `invoke`. `match` supports guards and exhaustiveness checks. | Target | Evaluate user-defined constraints, nested patterns and storage and release of recursive values. See #105 and #306 for syntax. |
| Arithmetic and failures | Checked integers, `Option`, `Result` and [attempt on supported expressions](runtime-diagnostics.en.md) work. | Required | Illustrate stops, recoverable failures and partial updates in #341. [Explicit wrapping arithmetic](../../examples/wrapping.ceru) is available after v0.11.0. [A trailing `?` in a typed declaration](error-handling.en.md) returns `Err` or `None` to the caller. |
| Standard library | [Standard modules](runtime-roadmap.en.md) cover strings, bytes, numeric parsing and file I/O. | Required | Record types, limits, failures, routes and migrations for each public function in #342. |
| Library additions | [Collections, math, time, pseudorandom sequences and paths](standard-modules.en.md) have initial APIs. `std:test` checks conditions, equality, inequality and tolerances. General maps and sets remain open. | Target | Gather examples including numeric formatting and encodings. Replay fixed time and random inputs. Compare JSON with an external package option. |
| External effects | Synchronous operations appear below. [Async](async-io.en.md) allows one child and one TCP task. [FFI](c-ffi.en.md) supports single files and registered applications. | Required | Test permissions, timeouts, partial sends and cleanup on cancellation for each supported operation. See #89, #104 and #153. |
| More integrations | [TLS clients and HTTPS GET](secure-clients.en.md) require `tls`. Rust hosts can receive [C notifications](c-ffi.en.md) in acceptance order. | Target | Check shutdown order, connections after cancellation and certificate failures in real applications. Reentry and asynchronous code generation remain open. |
| Optimization and observation | Choose one of four SSA passes with [before and after records](observation-bundle.en.md). | Required | Keep inputs, reasons, origins and counterexamples in #60, #94 and #131. Include [time and memory](compiler-roadmap.en.md) when evaluating a new pass. |
| GUI and graphics | [Input and replay](gui-interaction.en.md) and [CPU/GPU comparison](gpu-rendering.en.md) work. Hardware checks are partial. | Target | Test IME, mixed display scales, Retina and WSLg in #472. Add regressions for supported operations. |
| Tools and distribution | [CPS](project-core.en.md) locks dependencies and runs tests. [Native builds](native-build.en.md) and distribution work. | Required | Open old projects and detect changed dependencies, missing permissions and damaged packages in #338–#340 and #81. |
| Saved computations | [IR and VM images](owned-routes.en.md) support single files and registered apps with numbers, booleans, strings, arrays of up to eight dimensions, `type`, and `enum`. | Target | [Load tests](../../tests/main_entry/images.rs) check types, instruction references and failure sites. [VM initialization checks](../../experiments/lean/README.en.md#reading-variables-after-a-branch) track writes on each path. Review source inclusion and format migration before distribution. |
| Editing and inspection | [The two LSP commands](../reference/cli.en.md) check a single document or a registered target with unsaved imports. `debug-trace` follows recorded events over DAP. | Target | [Check revision ordering](../../tests/support/editor_session.rs) and [imported revisions and locks](../../tests/support/editor_project.rs). Evaluate Tint*, VS Code and a REPL. |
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

- **Packages and OS**. [v0.12.0 packages](../distribution/compiler/README.en.md) target Windows x64, Linux x64 and ARM64, and macOS on Apple Silicon. The [v0.11.0 tests](https://github.com/Cerune-Lang/Cerune/actions/runs/49169383107) also covered Intel Macs. Native and the process runtime target Windows x64 MSVC and Linux x86-64 GNU. See [QBE limits on Windows](qbe-windows.en.md).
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

Use the v0.11.0 APIs, execution records and saved files to check upgrades.

| Comparison | What the test checks |
| --- | --- |
| [Standard APIs](standard-modules.en.md#check-calls-and-types-from-previous-releases) | Load the 33 modules in v0.11.0 and v0.12.0 and check 240 public declarations and 15 aliases. |
| [v0.12.0 IR 26 and VM 21](../../tests/modules/upgrade_v012.rs) | Run saved instructions that copy an array, update one copy and read past the end. Compare prior output, stop reason, location and all seven trace records. |
| [v0.11.0 counter](../../tests/modules/upgrade_v011.rs) | Check counting and arguments, then the output before overflow, the reason and the location. Try LF and CRLF and six ways to run the program. [Distribution checks](../distribution/compiler/README.en.md) explain how to supply the old executable. |
| [Image formats in development](owned-routes.en.md#how-the-writer-chooses-an-image-format) | Compare the prior output `7`, stop site and trace for [saved IR 6 and VM 1 programs](../../tests/main_entry/images.rs). In the [IR 10 and VM 5 loop](../../experiments/lean/for_control.ceru), check the update after `continue` and the return value after `break`. |
| [Project calling C](../../examples/ffi/README.en.md) | The [archive test](../../scripts/ffi-archive-smoke.cjs) verifies the policy digest and requested names for `probe`. It checks call counts and results against the single-file run on HIR, MIR, SSA and VM. |
| [Parallax stop example](https://github.com/Cerune-Lang/Parallax/blob/99fbbec2afbcb8bbcb336331c758121312d6f4a8/cases/stop_after_loop.ceru) | Two divisions can fail. Expect `0`, `1`, then `計測`, followed by a stop at [the specified expression](https://github.com/Cerune-Lang/Parallax/blob/99fbbec2afbcb8bbcb336331c758121312d6f4a8/cases/stop_after_loop.json). Compare results with tracing on and off, including diagnostic and stop offsets, on HIR, MIR, VM, original SSA and four individual passes. |
| [Whitebase addition](https://github.com/Hokutaka/Whitebase/blob/52a3777bf235fb1a8da2bd91edc2cf2dcf290ca7/crates/compute/whitebase-runner/examples/cerune_routes.rs) | A Rust host checks reloaded functions on eight executors. It compares all 64 result bits, call depth and output on four inputs before timing 36 routes. |

### How to announce a change (proposal)

Start with what the user has installed or saved. When support ends, list the affected item, its last supported release, when to switch and a migration example in both languages in the distribution guide and release notes. Here are examples for the development version.

| What you use today | What to check when upgrading |
| --- | --- |
| An Intel Mac kit | [v0.11.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0) is the last Intel Mac release. For v0.12.0 on a Mac, check that `uname -m` prints `arm64` on Apple Silicon and choose `aarch64-apple-darwin`. |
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
