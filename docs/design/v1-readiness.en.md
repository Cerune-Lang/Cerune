# What to verify before v1.0.0

[日本語](v1-readiness.ja.md) · [Tracking issue #498](https://github.com/Cerune-Lang/Cerune/issues/498) · [Work list](issue-triage.en.md) · [Roadmap](language-roadmap.en.md)

Proposal as of 2026-12-14. [v0.11.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0) and master pointed to [c990908c](https://github.com/Cerune-Lang/Cerune/commit/c990908ca41e5ac36dc3c7b22b0d602f7f4548e0) with no open PRs. [Changes since v0.10.0](https://github.com/Cerune-Lang/Cerune/compare/v0.10.0...v0.11.0) include [SSA constant folding #497](https://github.com/Cerune-Lang/Cerune/pull/497) and [parallel computation #499](https://github.com/Cerune-Lang/Cerune/pull/499).

**The v1.0.0 decision is pending.** An app that queries Git asynchronously can run with `run`, but `build native` currently stops at an asynchronous operation. Identify working distribution options, the APIs they support and projects that survive upgrades before committing to compatibility.

## Order of work

```text
Types and failures → Standard APIs → Test and ship real apps → Migrate older projects
        ↑                  ↑                      ↑
Measure a baseline → Improve compilation and execution → Recheck outputs, stops and costs
```

| Stage | First task | Evidence to proceed |
| --- | --- | --- |
| 1. Proposed for v0.12.0 | Try `type` declarations with explicit type arguments. Start [measurements for #268 and SSA checks](compiler-roadmap.en.md) in parallel. | Pass the same `Pair<T>` between modules. Trace updates after copying, locations of type errors and instructions for each concrete type. |
| 2. Standard APIs | Decide how to report failures in #341 and #342. Look for repeated search, slicing and formatting code in Repolarium Git records and Symnexa ELF files. | Try empty inputs, NUL, truncated data and capacity limits. Explain consumption, surviving values and when a retry is possible. |
| 3. Runtime and distribution | Register real apps and lock dependencies in #338–#340. Select permissions and a distribution method for apps using async operations or FFI. | Reproduce edits, diagnostics, tests, builds, unpacking and execution in a fresh location. Flag missing permissions and unsupported operations before launch. |
| 4. Stabilization | Keep testing older sources, settings, observation records and packages. | Record versions and results against the criteria below. Resolve every confirmed requirement. |

Reconsider the number of releases at each stage. Check that inferred types and lengths reuse the same instance as explicit arguments. Keep measuring and testing existing applications throughout.

## Implementation and proposed priority

Required covers behavior proposed for a compatibility promise. Targets need evidence from applications before adoption. Research proceeds independently. The final column identifies the next check.

| Area | v0.11.0 features and subsequent changes | Priority | Next check and related work |
| --- | --- | --- | --- |
| Types and ownership | [Generic functions](generic-functions.en.md), [enums](sum-types.en.md), [read-only arguments](slice-parameters.en.md) and [recursion](recursion.en.md) work. | Required | Compare evaluation order, copies, values after a borrow, call depth and resource exhaustion. |
| Generic types | After v0.11.0, [`type Pair<T>`](../../examples/generic_pairs.ceru) and [type and length inference from arguments](../../examples/generic_inference.ceru) work. | First target | Try [numeric constraints](../../examples/generic_constraints.ceru), then check passing functions as values. |
| Abstraction and syntax | Traits, constraints, function values, nested patterns and recursive values are missing. `match` supports guards and exhaustiveness checks. | Target | Study collection comparators, callback lifetimes, storage and release of recursive values. See #105, #198 and #306 for syntax. |
| Arithmetic and failures | Checked integers, `Option`, `Result` and [attempt on supported expressions](runtime-diagnostics.en.md) work. | Required | Illustrate stops, recoverable failures and partial updates in #341. [Explicit wrapping arithmetic](../../examples/wrapping.ceru) is available after v0.11.0. [A trailing `?` in a typed declaration](error-handling.en.md) returns `Err` or `None` to the caller. |
| Standard library | [26 modules in v0.11.0, 32 in development](runtime-roadmap.en.md) include strings, bytes, numeric parsing and file I/O. | Required | Record types, limits, failures, routes and migrations for each public function in #342. |
| Library additions | [Collections, math, time, pseudorandom sequences and paths](standard-modules.en.md) have initial APIs. `std:test` checks conditions, equality, inequality and tolerances. General maps and sets remain open. | Target | Gather examples including numeric formatting and encodings. Replay fixed time and random inputs. Compare JSON with an external package option. |
| External effects | Synchronous operations appear below. [Async](async-io.en.md) allows one child and one TCP task. [FFI](c-ffi.en.md) takes a source file. | Required | Test permissions, timeouts, partial sends and cleanup on cancellation for each supported operation. See #89, #104 and #153. |
| More integrations | [TLS clients and HTTPS GET](secure-clients.en.md) work with a TLS-enabled host. Incoming notifications, reentry and async support for generated programs are proposals. | Target | Check certificate failures, late notifications after unregistration, shutdown order and runtime needs in concrete apps. |
| Optimization and observation | Choose one of four SSA passes with [before and after records](observation-bundle.en.md). | Required | Keep inputs, reasons, origins and counterexamples in #60, #94 and #131. Include [time and memory](compiler-roadmap.en.md) when evaluating a new pass. |
| GUI and graphics | [Input and replay](gui-interaction.en.md) and [CPU/GPU comparison](gpu-rendering.en.md) work. Hardware checks are partial. | Target | Test IME, mixed display scales, Retina and WSLg in #472. Add regressions for supported operations. |
| Tools and distribution | [CPS](project-core.en.md) locks dependencies and runs tests. [Native builds](native-build.en.md) and distribution work. | Required | Open old projects and detect changed dependencies, missing permissions and damaged packages in #338–#340 and #81. |
| Saved programs and tools | [IR and VM images](owned-routes.en.md) support single-file scalar programs. | Target | Validate instruction references and types. Check locations after edits with Tint* and VS Code. Assess LSP, DAP and REPL individually. |
| Parallel computation | [CPU parallelism and WGSL](compute.en.md) cover selected functions. Metal hardware remains unverified. | Target | Measure numerical error, first failure and time including setup and transfers with Nerune and Quantelia. |
| Long-term work | [Experiments and proposals](compiler-roadmap.en.md) | Research | Ouroboros, RISC-V, FPGA, JIT, direct GPU APIs, learned optimization, Lean, K and neural network compilation. Bring counterexamples back into the test suite. |

## Support by operation

✓ indicates implementation for this operation. D indicates a generation diagnostic with a location. A dash means the route skips that transform. C, LLVM and QBE require external tools. WAT needs a host.

| Operation | HIR | MIR | SSA | VM | C | LLVM | QBE | WAT | Native | Conditions and evidence |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| [Line input](standard-modules.en.md) and [files](file-io.en.md) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | Line limit, permitted directory and [input tests](../../tests/standard_input.rs). |
| [Synchronous child processes](subprocess-execution.en.md), [TCP](tcp-client.en.md) and [SQLite](sqlite.en.md) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | Explicit registration. Generated programs need the corresponding runtime or host. |
| [TLS clients and HTTPS GET](secure-clients.en.md) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | Synchronous. Enable `tls` on the host and [compare using loopback peers](../../tests/tcp_client/tls.rs). |
| [Async child processes and TCP transfers](async-io.en.md) | ✓ | ✓ | ✓ | ✓ | D | D | D | D | D | [Cancellation and cleanup tests](../../tests/tcp_client/tasks.rs). Connect and disconnect are synchronous. |
| [Registered C functions](c-ffi.en.md) | ✓ | ✓ | ✓ | ✓ | D | D | D | D | D | [Types and registration](../../tests/modules/ffi.rs), [generation checks](../../src/codegen/support.rs) and [Native checks](../../src/codegen/x86_64/lower.rs). |
| [SSA constant folding](../../tests/ssa_cli/fold.rs) | — | — | ✓ | — | — | — | — | — | ✓ | Select `--ssa --pass ssa-const-fold-v1`. [Native tests](../../tests/ssa_native.rs). |
| [Integer and boolean copy elimination](ssa-copy-elimination.en.md) | — | — | ✓ | — | — | — | — | — | ✓ | Select `--ssa --pass ssa-copy-elim-v1` for SSA, Native and [compute](compute.en.md). |
| [Conditional constant propagation and branch simplification](ssa-sccp.en.md) | — | — | ✓ | — | — | — | — | — | ✓ | `--ssa --pass ssa-sccp-v1`. [Tests](../../tests/ssa_cli/sccp.rs). |
| [Loop-invariant code motion](ssa-licm.en.md) | — | — | ✓ | — | — | — | — | — | ✓ | `--ssa --pass ssa-licm-v1`. [Tests](../../tests/ssa_cli/licm.rs). |

- **Packages and OS**. [Upcoming packages](../distribution/compiler/README.en.md) target Windows x64, Linux x64 and ARM64, and macOS on Apple Silicon. The [v0.11.0 tests](https://github.com/Cerune-Lang/Cerune/actions/runs/49169383107) also covered Intel Macs. Native and the process runtime target Windows x64 MSVC and Linux x86-64 GNU. See [QBE limits on Windows](qbe-windows.en.md).
- **Drawing and computation**. GUI hosts handle drawing commands and events. `compute` evaluates the selected function's SSA per element. Calls, loops and I/O are excluded. Use `f32` on CPU or in comparison mode. See [compute tests](../../tests/compute.rs) and device records.

### Choosing a distribution target

On v0.11.0 the [TCP](../../examples/network/async_echo.ceru), [subprocess](../../examples/process_execution/async_registered.ceru), [static C](../../examples/ffi/hypot.ceru) and [dynamic call](../../examples/ffi/dynamic.ceru) examples all passed `check`. Running `emit-c`, `emit-llvm`, `emit-qbe`, `emit-wat` and `emit-asm` on each reported the unsupported operation and location in all 20 cases. All except WAT targeted `x86_64-pc-windows-msvc`.

In v0.11.0 the TCP diagnostic pointed to `std:net::tcp::task:5:12`. The development build points to `jobs::wait` on [line 10 of the same example](async-io.en.md). The [generation checks](../../tests/modules/executor_sites.rs) also locate calls to static C functions and `std:ffi`. Showing a distribution plan still reads only the manifests.

## Evidence for a release decision

1. **Specification and compatibility**. Publish contract versions, supported systems, deprecation notices and migration examples in both languages for stable language features, standard APIs, CLI and artifact formats.
2. **Implementation and tests**. Link each operation to commits, examples, independent expected values and results. Compare success, inputs around limits, failure reasons, locations and prior output with observation on and off.
3. **Permissions and safety**. Isolate data per route or replay recorded events. Perform each live write once. Verify cleanup, handling of secrets in records and input limits.
4. **Applications**. Test multiple apps from editing to running an unpacked build. Reproduce stelle event order, Repolarium cancellation and malformed Symnexa inputs. Save small regressions in Cerune.
5. **Candidate and packages**. Check [CI](https://github.com/Cerune-Lang/Cerune/actions/runs/49166522372), [CodeQL](https://github.com/Cerune-Lang/Cerune/actions/runs/49166522068) and package tests for each commit under consideration. Compare the published inventory and SHA-256 values with the tested candidate. Include remaining issues in the decision.

This is the initial inventory. For each candidate, link the commit and changes to the tables from [#498](https://github.com/Cerune-Lang/Cerune/issues/498) and review unverified operations and requirements.
