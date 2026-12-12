# Language capabilities and next steps

[日本語](language-roadmap.ja.md)

This roadmap covers published features, the v0.6.0 tag candidate and planned v0.7.0 work. [Language reference](../reference/language.en.md) · [Related projects](ecosystem.en.md)

## Development order for v0.7.0

The [v0.6.0 candidate](../distribution/v0.6.0-notes.en.md) can test a registered application and verify it again after extracting its executable. The table lists operations available on the development branch and how to verify them.

| Order | Available on the development branch | What to check |
| --- | --- | --- |
| 1 | Byte indexing, [Unicode scalar counts](../../examples/string_scalar_count.ceru), parsing each signed and unsigned integer width, f32 and f64 | Compare combining marks, NUL, numeric limits and invalid formats with the same UTF-8 input |
| 2 | [Projects](project-core.en.md) load local directories, pinned Git commits and source packages. Select by name and version range from an HTTPS catalog and pin in `Cerune.lock`. | Move the [temperature app](../../examples/project_dependencies/Cerune.toml) and library, rebuild Native and compare the entry, dependency lock, loaded sources and output |
| 3 | [Reserve and retry](../../examples/dynamic_arrays/reserve_retry.ceru), [read-only loop borrows](../../examples/dynamic_arrays/borrowed_range.ceru), [read-only slice parameters](slice-parameters.en.md), generic `Option` and `Result`, and failure capture | Check independent copies, operations during a borrow and the failures below |
| 4 | Select a [SQLite database](sqlite.en.md) at startup and bind values to SQL parameters | Give each route a fresh database with identical rows. Compare values, types, order, rows after rollback and call locations and order in `--trace-db`. |
| 5 | Connect, send, receive and disconnect via a registered [TCP endpoint](tcp-client.en.md). A [listener](../../examples/network/echo_server.ceru) accepts successive connections. | Try fragmented reads and a disconnect in the [dialog](../../examples/network/echo.ceru). Compare output and the call site, byte counts, EOF and status in `--trace-tcp`. |

### Check a registered application

- Pass the SHA-256 from `project check --sources` to `project run --source-sha256` to verify the loaded sources before startup. [Project management #338](https://github.com/Cerune-Lang/Cerune/issues/338)
- Tests can specify initial and expected SQLite rows and a [TCP peer](../../examples/network/README.en.md). The [packet example](../../examples/sqlite/app/tcp_blob.ceru) stores four received bytes as a BLOB, commits and then replies.
- Compare TCP on HIR, MIR, SSA, VM, generated C, LLVM, QBE, WAT and Native. Native build and release records identify the linked TCP runtime by target and SHA-256.

### Capture failures in numeric and boolean expressions

Use [runtime diagnostics](runtime-diagnostics.en.md) to compare evaluation order, output before failure, reason and source location across routes. [Errors and recovery #341](https://github.com/Cerune-Lang/Cerune/issues/341)

| Example | What the caller can inspect |
| --- | --- |
| [Booleans and short-circuit evaluation](../../examples/runtime_boolean.ceru) | A false condition returns `Ok` with `false`. Division by zero during evaluation returns `Err` with the reason and location. |
| [Integer arithmetic and shifts](../../examples/runtime_arithmetic.ceru), [conditions and loop updates](../../examples/runtime_conditions.ceru) | The operation that failed in an initializer, assignment, integer output or return expression in a function returning a number |
| [Integer conversions](../../examples/runtime_conversion.ceru), [floating-point conversions](../../examples/runtime_float.ceru) | Where a range error or loss of precision occurred |
| Array [reads](../../examples/runtime_index.ceru) and [writes](../../examples/runtime_assignment.ceru) | The first out-of-bounds access |

SQLite and network tests record the operations each execution performs. Inspecting or rereading the record must preserve the database and send zero additional bytes. Each item needs a bilingual specification, a runnable example and expected results for success and failure. [Comparing external operations #104](https://github.com/Cerune-Lang/Cerune/issues/104)

## Distribution checks for v0.6.0

In the v0.6.0 candidate, each project declares its distribution plan, required tests, inputs and expected results. [Issue #371](https://github.com/Cerune-Lang/Cerune/issues/371) tracks the following four checks.

| Order | Work | How to check it |
| --- | --- | --- |
| 1 | Select the application and required tests | Show the entry, cases, routes, candidate inputs and expected results before execution. Diagnose unknown names when planning. |
| 2 | Test the selected application's candidate | Run every required test and match its sources to the candidate. Reject partial runs, a different application, and stale builds. For expected stops, compare prior output, reason, and source position. |
| 3 | Package the tested candidate and run it after extraction | Reuse Native distribution. Compare executable and build manifest hashes, then verify output and termination with the specified inputs after extraction. |
| 4 | Qualify the release with a second project | Use a different application name, entry, input, and expected result. Run both examples on x64 Windows and Linux. Test the five compiler packages and two subprocess runtime packages. |

See the [counter and line-size walkthrough](project-core.en.md) for the manifests and commands.

## Available in v0.3.0

| Task | Implementation and examples |
| --- | --- |
| Write a program | [Bindings and formatting](formatting.en.md), [inferred binding shorthand](infer-omission.en.md), and [recursion](../../examples/recursion/README.en.md) |
| Handle input and output | [Arguments](../../examples/arguments/README.en.md), [integer parsing](../../examples/integer_parsing/README.en.md), [line input](line-input.en.md), [text and binary file reads and exclusive creation](../../examples/files/README.en.md), and [child processes](../../examples/process_execution/README.en.md) |
| Trace execution | `run <file> --trace <new-file>` records calls, branches, returns and stops with the locations of their source expressions. [CLI examples](../reference/cli.en.md) |
| Check a project | Inspect entries with `project list` and `project check`, preview expectations with `project test plan`, and compare each route with them using `project test`. [Configuration and counter example](project-core.en.md) |
| Distribute a native executable | [Sashimi](native-encoder.en.md) generates the object. [Link it with the selected Clang](native-build.en.md) and [package it for distribution](native-release.en.md). |

The tag workflow unpacked and ran five compiler packages and two child-process runtime packages. The published files were checked against their SHA-256 digests. [v0.3.0 release notes](../distribution/v0.3.0-notes.en.md) · [Merge checks #262](https://github.com/Cerune-Lang/Cerune/issues/262) · [Execution tracing #282](https://github.com/Cerune-Lang/Cerune/issues/282) · [Distribution test results #312](https://github.com/Cerune-Lang/Cerune/issues/312)

## Run a project application in v0.4.0

The packaged CLI runs a registered application by name. In the counter example, `project plan count` shows the entry `src/main.ceru`, the source read permissions and the execution route. Passing `-2` to `project run count` prints `-1`. All five compiler packages produced the same plan and output. [Release checks #360](https://github.com/Cerune-Lang/Cerune/issues/360) · [Implementation #358](https://github.com/Cerune-Lang/Cerune/pull/358)

Work on saved IR continues under #81. The experiment compares output, stop reasons and source locations before and after loading. A public `build ir` command belongs to a later release. [IR and VM image design #81](https://github.com/Cerune-Lang/Cerune/issues/81) · [IR experiment #359](https://github.com/Cerune-Lang/Cerune/pull/359)

Tint-St tracks trace display and Symnexa tracks ELF linking. Record both repositories’ commits when comparing either project with Cerune. Cerune v0.3.0 provides the binary file operations. [Symnexa use case #243](https://github.com/Cerune-Lang/Cerune/issues/243)

## K and Cranelift experiments

Use the [Lean branch example](../../experiments/lean/branch.ceru) throughout. The experiments inform a future adoption decision.

| Order | Work | Evidence for the next decision |
| --- | --- | --- |
| 1 | Record VM execution alongside HIR, MIR and SSA. | Compare output, exit status and source events for short circuits, successful returns and overflow. Save these results for the two experiments. |
| 2 | Translate the completed HIR of `choose` to terms for an independent K definition. Start with checked u8 addition, short circuits, branches and return. | Compare all 256 inputs against the Lean specification and the executors. Input 128 returns 130. Input 254 skips the right operand and stops in the addition in the else branch. Check the stop code, NodeId and source span. Record which rules had to be written and how a change to a rule is detected before expanding coverage. |
| 3 | Take completed HIR as input, as the C, LLVM, QBE and WAT emitters do. Save the generated CLIF and run that artifact with a separate Cranelift driver. | Record the target, runtime ABI and tool version. Compare outcomes for all 256 inputs with the four executors and trace branches and stops back to the source. Estimate the cost of maintaining the HIR translation and driver before deciding whether to offer an optional `emit-clif`. |

Step 1 is implemented. Reproduce the four-executor comparison, including all 256 inputs to `choose`, with `cargo test --test execution_output_cli executors_match_hir_events_output_and_stops`.

Step 2 is complete. K ran every input to `choose` and agreed with Lean and the four executors. Changing the short-circuit rule produced a difference at input 128. Generated C, LLVM IR, QBE IL, WAT and Native also ran the same 256 inputs and matched the HIR trace byte for byte, including branches, returns and stops. The Native comparison covers both objects built directly from MIR and objects built through SSA. [K experiment results](../../experiments/k/README.en.md)

Lean continues to check properties of programs and correspondence between representations. A later self-hosting test can run a compiler written in Cerune via Native and Cranelift, then compare the IR each emits for the same source and the behavior of the resulting programs.

## Properties Cerune should preserve

Cerune prioritizes explaining a computation's meaning and its transformation into executable representations. New features should preserve these properties:

- Explicit types, evaluation order, short-circuiting, and failure conditions. No value loss through implicit numeric conversions.
- Independent values after copying. Updates through `mut` must not secretly change another value.
- Immutable UTF-8 strings preserving Japanese text, NUL, CR, and LF without Unicode normalization.
- Observable correspondence between source, Cerune IR, and artifacts. Observation must not expose an interface for changing running state.
- Explicit targets, artifact-consuming tools, and supported capabilities. The host OS must not silently select language behavior.

## Current language capabilities

| Area | Implemented | Limits and boundaries | Runnable examples |
| --- | --- | --- | --- |
| Signed integers | `i8`, `i16`, `i32`, `i64`, arithmetic, comparisons, bit operations | Out-of-range arithmetic stops; small types currently also occupy 64-bit storage | [sensor_calibration](../../examples/sensor_calibration.ceru), [integer_limits](../../examples/integer_limits.ceru) |
| Unsigned integers | `u8`, `u16`, `u32`, `u64` | `u64` covers 0–18446744073709551615; no implicit signedness changes or wrapping | [u64_values](../../examples/u64_values.ceru), [packet_counter](../../examples/packet_counter.ceru) |
| Floating point | `f32`, `f64` | Arithmetic rounds at the selected precision; `convert` preserves values; float-to-integer rounding and saturation are explicit | [floating_point](../../examples/floating_point.ceru) |
| Booleans | `bool`, comparisons, `!`, short-circuiting `&&` and `||` | No implicit numeric conversion | [short_circuit](../../examples/short_circuit.ceru) |
| Strings | `string`, printing, `==`, `!=`, `byte_len`, `concat` | `text[i]` reads one UTF-8 byte. `std:string::scalar_count` counts Unicode scalar values | [string_byte_length](../../examples/string_byte_length.ceru), [string_lookup](../../examples/string_lookup.ceru) |
| Fixed arrays | `[T; N]`, `array_len`, `for … in`, nesting, value passing, updates through `mut` | Length belongs to the type; indices are `i64`; use `[T]` for dynamic lengths; `in borrow a[start..end]` visits a range | [array_iteration](../../examples/array_iteration.ceru), [heat_diffusion](../../examples/heat_diffusion.ceru) |
| Dynamic arrays | `[T]`, explicit/range/repeat copies, independent nesting, display/equality/iteration | IR/MIR/VM/C/LLVM/QBE/WAT/ASM/native objects supported; `array_repeat` expands into common IR | [copy](../../examples/dynamic_arrays/copy.ceru), [nested](../../examples/dynamic_arrays/nested.ceru) |
| Named product types | Fields, defaults, update expressions, nesting, value passing | No direct field assignment; construct a new value and reassign the whole binding | [product-point](../../examples/product-point.ceru), [packet_counter](../../examples/packet_counter.ceru) |
| Functions and control flow | Typed parameters/results, explicit type/length parameters, `void`, `if`/`else if`/`else`, `while`/`for`, `break`/`continue`/`return` | No fixed parameter-count limit; recursive CLI calls default to depth 128 | [function_values](../../examples/function_values.ceru), [loop_control](../../examples/loop_control.ceru), [else_if](../../examples/else_if.ceru) |
| Bindings and conversions | Immutable by default, `mut`, explicit `infer`, `T(value)` and `convert<T>(value)` | `infer` is not a runtime type; five float-to-integer rounding modes and explicit saturation are supported | [integer_conversions](../../examples/integer_conversions.ceru) |
| Sum types | `enum` payload variants, exhaustive `match` statements/expressions and guards | Use explicit type arguments with `std:option` and `std:result` and match on each alternative | [sum_lookup](../../examples/sum_lookup.ceru), [option_result](../../examples/modules/option_result.ceru) |
| Compile-time constants | Typed `const`, dependency evaluation, array type lengths, `pub const` | No function calls or block-local declarations | [constants](../../examples/constants.ceru) |
| Modules | Explicit imports, namespaces, function/type/constant visibility | Cycles/private access diagnosed; no re-exports, module variables, or package distribution | [modules](../../examples/modules/README.en.md) |

The [example type tables](../../examples/README.en.md) list ranges and applications. Whole-array, whole-product, and whole-sum [printing and equality](aggregate-values.en.md) are supported.

## Separate language features from output routes

All features above, including dynamic arrays, are supported by the [IR Executor](ir-executor.en.md), [MIR Executor](mir-executor.en.md), VM, generated C, LLVM, QBE, WAT, Windows/Linux direct assembly, and objects from Cerune's own encoder. Windows/Linux distinguish targets; assembly/objects distinguish artifacts. Use the [route and target table](targets.en.md) when counting them.

Native constructs a SASHIMI typed Program from LIR and generates ASM and COFF/ELF from that same Program, without reparsing ASM for Object generation. Cerune retains instruction selection, ABI, runtime and source-provenance semantics; SASHIMI handles encoding, relocations and object formats. Linking uses external tools. A future internal linker would be compiler implementation work, not a new language feature. See the [native encoder design](native-encoder.en.md).

Language support does not imply equal observation detail. Language check failures have comparable reasons, source locations, and prior output across all routes. LLVM/assembly origin annotations still do not promise debugging information across all routes and optimization stages.

## Execution, distribution, and proof foundations

Language features are tracked separately from compiler stages, distribution, and proof. A new classification or proof experiment does not complete missing language features or route support.

| Status | Foundation | Progress and remaining work |
| --- | --- | --- |
| Implemented | [MIR](ir-stages.en.md) and [independent interpreter](mir-executor.en.md) | Non-SSA types, lowering, validation, `emit-mir`, and `run-mir`; output, failures, origins, and ownership lifetimes compared with existing routes |
| Implemented | [Native lowering from MIR](native-mir.en.md) | Before/after execution comparisons and MIR→LIR→ASM/Object provenance verified |
| Initial scope implemented | [Observation bundle](observation-bundle.en.md) | Saves sources, HIR, MIR, annotated ASM, and manifest from one compilation; `--ssa` adds SSA, reconstructed MIR, mappings, and SSA-derived ASM. Additional artifacts remain future work ([#60](https://github.com/Cerune-Lang/Cerune/issues/60)) |
| Partial experiment | [Lean verification](lean-verification.en.md) | HIR→Lean/HIR→MIR correspondence and properties checked for u8 increment/choose/advance, including if/short-circuiting/while/for/break/continue/nesting, update-failure origins, and completion within explicit bounds; no whole-language, general-lowering, or whole-compiler proof, or public `emit-lean` |
| Partly implemented | [SSA construction](mir-ssa.en.md) and later optimization passes | Scalar SSA/residual-slot representation, structural validator, observation text, automatic construction, and direct execution through the Rust API implemented; public SSA CLI/bundle support also implemented; SSA→MIR/Native also implemented; finite-fixture Lean checks for MIR→SSA→MIR implemented; constant folding is designed but unimplemented and deferred; general proofs also remain future work |
| Implemented | [LIR observation and validation](lir-observation.en.md) | `emit-lir`, `observe --lir`, validator, and example comparisons for both targets. Direct execution investigated and deferred |
| Distributed | Compiler binaries v0.5.0 | Published for Windows x64, Linux x64/arm64, and macOS x64/arm64. Separate from Cerune program build/release and a Darwin Native backend |
| Partially implemented | [IR/VM/Native build / release](owned-routes.en.md); Native build/initial release implemented | Follow [#81](https://github.com/Cerune-Lang/Cerune/issues/81), keeping completed artifacts and distribution separate from optimization |

## Implementation order, technical dependencies, and later candidates

Technical prerequisites are listed below. Features outside that sequence, such as array growth, do not yet have an assigned implementation order.

| Start condition | Work and status | Completion criteria and decisions |
| --- | --- | --- |
| Build implemented | [Native build](native-build.en.md); explicit target/Clang produce an executable | Compare examples with IR/MIR/VM; preserve generation stages, origins, and link records. Initial release saves distribution contents, direct runtime requirements and hashes |
| After each artifact stabilizes | IR/VM Images/release remain unimplemented. Initial Native distribution is implemented | Validate versions, types, references, ownership, and budgets before loading; compare saved/reloaded execution. As each route's artifact stabilizes, verify distribution contents, compatibility, and failure origins |
| Later; order undecided | Array growth/borrowing, more string operations, module distribution | Design borrowing lifetimes/mutation, re-exports, dependency versions, and reproducibility around actual uses |
| Deferred/experimental | Optimization passes, broader proofs, added AST/LIR execution, GPU/FPGA | Resume for concrete needs; these do not gate language features, I/O, or build |

Native build can serve current programs without new input or standard-library features. `array_repeat` is implemented. The new investigations do not all become prerequisites for I/O. Release is not another name for optimization. Do not treat observation text as a runnable artifact by bypassing IR/VM Image validation.

Pause SSA expansion after construction, direct execution, Native lowering, and finite-fixture Lean verification. Retain the [constant-folding design](ssa-constant-folding.en.md) and baseline examples, but defer pass implementation. Keep baseline MIR, explicit SSA selection, existing observations, and comparison tests.

## Completed milestones

These items are not the next work queue. Completing an initial scope does not close the entire issue; remaining work is recorded below and in the issue inventory.

| Status | Work | Completed scope and remaining work |
| --- | --- | --- |
| Complete | [LIR observation, validation, and executor decision](lir-observation.en.md) ([#123](https://github.com/Cerune-Lang/Cerune/issues/123)) | Baseline/SSA LIR display, saving, structural validation, and example comparisons implemented. Defer the executor and return to the next language feature |
| Implemented | [Dynamic-array `array_repeat`](owned-arrays.en.md) ([#122](https://github.com/Cerune-Lang/Cerune/issues/122)) | Runtime counts, zero/negative counts, evaluation order, budget failures, and independent nested copies implemented; examples, observable lowering, and existing-route comparisons added |
| Complete | Documentation/issue consistency ([#130](https://github.com/Cerune-Lang/Cerune/issues/130)) | Separate current status from historical audits; automate local-link and translation-pair checks |
| Complete | String-heap owner validation ([#134](https://github.com/Cerune-Lang/Cerune/issues/134)) | Reject another heap’s value even with the same ID; failed retain/release must preserve ownership counts, live bytes, and contents. Reachability from ordinary source remains unconfirmed |
| Initial scope complete | [Standard I/O](standard-io.en.md) ([#89](https://github.com/Cerune-Lang/Cerune/issues/89) / [#104](https://github.com/Cerune-Lang/Cerune/issues/104)) | Output, flush, and line input in four executors; CLI/C/LLVM/QBE/WAT/Native connections, failure and dialogue tests implemented. Windows console and shared generated-route success records remain follow-up work |
| Complete | [Floating-point rounding](float-rounding.en.md) ([#156](https://github.com/Cerune-Lang/Cerune/issues/156)) | Merged in PR #163. Minimal cases, bits, and assembly isolate FMA; generated C controls Clang/GCC contraction with regression tests |
| Initial scope implemented | [Compiler input limits](frontend-limits.en.md) ([#153](https://github.com/Cerune-Lang/Cerune/issues/153) / [#135](https://github.com/Cerune-Lang/Cerune/issues/135)) | Diagnose syntax/expression depth and per-file/total-byte/file-count excess. Iterative import traversal preserves order. Other #153 isolation/C/CI candidates remain |
| Initial decision and implementation complete | [Input capacity measurements](input-memory.en.md). Line-input allocation capacity and memory limits ([#154](https://github.com/Cerune-Lang/Cerune/issues/154) / [#133](https://github.com/Cerune-Lang/Cerune/issues/133)) | Capacity, accounted bytes, and release measured across routes; the same example output compared. [Rust/C/LLVM/QBE/Native compaction](input-compaction.en.md) implemented; [WAT policy comparisons](wat-input-storage.en.md) support retaining existing reuse without adopting splitting/coalescing. Broader memory work remains in #133 |
| i32/f64 exports implemented | [Typed calls from JS/TS](typed-host-calls.en.md) ([#161](https://github.com/Cerune-Lang/Cerune/issues/161)) | [WAT library API](wat-library.en.md) retains declarations, selects and validates exports, and emits i32/f64 wrappers with observable IR/conversions. [Checked JS/TS generation](wat-js-bindings.en.md) and an HTML example are also implemented |

### Standard I/O and standard-library status

Separate existing behavior from decisions for the next design.

| Area | Current behavior | Next decisions |
| --- | --- | --- |
| Standard output | `print` displays values; `run`/`run-mir`/`run-vm` deliver output during execution and flush at completion; captured Rust APIs remain | `flush();` is implemented; C/LLVM/QBE/WAT/Native write failures are also implemented; dialogue tests already verify prompts before waiting for input |
| Standard error | Used for compiler/runtime diagnostics; no general program-facing write API | Distinguish program output from runtime diagnostics and define write failures |
| Standard input/arguments | io::read_line and the line/EOF enum work in four executors, CLI, generated C/LLVM/QBE/Native, and versioned WAT hosts | Windows console support remains; arguments work in four executors, CLI and generated C/LLVM/QBE/WAT/Native; see the [file I/O design](file-io.en.md) for supported operations; FFI and networking follow separately |
| Standard library | The compiler bundles `std:option`, `std:result`, `std:db`, `std:db::run`, `std:io`, `std:env`, `std:num`, `std:num::float`, `std:string`, `std:fs`, `std:fs::bytes`, `std:process`, and `std:process::run`. Use `emit-sources` to inspect their text and origins | Distinguish language built-ins, runtime connections to external resources, and libraries written in Cerune |

The [standard I/O design](standard-io.en.md) records responsibilities and implementation order. The [input-value branching example](../../examples/io_protocol/README.en.md) runs today but does not use stdin. The [line-input contract and shared Rust connection](line-input.en.md) are added. The initial API returns a line or EOF and stops on errors; existing enums suffice without generic Result. Virtual std:io read_line/ReadLine are connected to four executors. CLI/C/LLVM/QBE/Native stdin is implemented within the [initial scope](stdin-connections.en.md); versioned WAT input hosts are implemented; Native input is implemented. Compare with identical inputs and controlled output destinations, testing real connections separately. A general record/replay or effect system is not a prerequisite.

The [fixed-capacity used-length](../../examples/bounded_sequence.ceru) and [range-copy](../../examples/array_window.ceru) examples run with current features; they do not implement dynamic arrays or borrowed slices.

Existing foundations are [common failure records](runtime-diagnostics.en.md), [file origins](source-files.en.md), [modules](modules.en.md), [constants](constants.en.md), [functions](functions.en.md), [product updates](product-updates.en.md), [sums](sum-types.en.md), and [fixed arrays](fixed-arrays.en.md). The [mixed-argument](../../examples/function_arguments.ceru) and [array-length](../../examples/array_length.ceru) examples check value passing and evaluation order.

This is not a commitment to implement everything together. GPU experiments need not await every stage. Inheritance, implicit shared mutable references, automatic GPU dispatch, and general async facilities are not prioritized without evidence from current examples.

## Open issues

The table groups outstanding work by use. [Open GitHub issues](https://github.com/Cerune-Lang/Cerune/issues?q=is%3Aissue+is%3Aopen)

| Area | Issues | Remaining work |
| --- | --- | --- |
| Compilation and execution records | [#60](https://github.com/Cerune-Lang/Cerune/issues/60), [#94](https://github.com/Cerune-Lang/Cerune/issues/94) | Inspect compile-time representations and the results of MIR and LIR transformations. |
| Project management | [#337](https://github.com/Cerune-Lang/Cerune/issues/337), [#338](https://github.com/Cerune-Lang/Cerune/issues/338), [#339](https://github.com/Cerune-Lang/Cerune/issues/339), [#340](https://github.com/Cerune-Lang/Cerune/issues/340) | v0.6.0 focuses on a distribution plan and candidate verification for registered applications. Dependency management, persistent grants and a separate CLI remain later candidates. |
| Standard library and errors | [#341](https://github.com/Cerune-Lang/Cerune/issues/341), [#342](https://github.com/Cerune-Lang/Cerune/issues/342) | Public APIs for standard modules, recoverable failures and runtime stops. |
| I/O and repeatable inputs | [#89](https://github.com/Cerune-Lang/Cerune/issues/89), [#104](https://github.com/Cerune-Lang/Cerune/issues/104), [#173](https://github.com/Cerune-Lang/Cerune/issues/173), [#243](https://github.com/Cerune-Lang/Cerune/issues/243) | UTF-8 files and child processes are available. HIR, MIR, SSA, VM, Native, generated C, LLVM, QBE and WAT support binary I/O. Comparisons that avoid repeating external effects remain open. |
| Arithmetic and source syntax | [#88](https://github.com/Cerune-Lang/Cerune/issues/88), [#105](https://github.com/Cerune-Lang/Cerune/issues/105), [#198](https://github.com/Cerune-Lang/Cerune/issues/198), [#306](https://github.com/Cerune-Lang/Cerune/issues/306) | Proposals for explicit wrapping, inference in array iteration and conditional expressions, block comments, and indentation-based blocks. |
| Artifacts and targets | [#81](https://github.com/Cerune-Lang/Cerune/issues/81), [#92](https://github.com/Cerune-Lang/Cerune/issues/92), [#284](https://github.com/Cerune-Lang/Cerune/issues/284) | IR/VM artifacts, rechecking Windows QBE argument passing, and RV64 Linux instruction selection. |
| Compiler maintenance and testing | [#103](https://github.com/Cerune-Lang/Cerune/issues/103), [#118](https://github.com/Cerune-Lang/Cerune/issues/118), [#131](https://github.com/Cerune-Lang/Cerune/issues/131), [#133](https://github.com/Cerune-Lang/Cerune/issues/133), [#153](https://github.com/Cerune-Lang/Cerune/issues/153), [#268](https://github.com/Cerune-Lang/Cerune/issues/268) | Code organization, observation files, generated differential tests, memory use, input checks and compiler costs. |
| Calls from the web | [#161](https://github.com/Cerune-Lang/Cerune/issues/161), [#258](https://github.com/Cerune-Lang/Cerune/issues/258) | WAT exports i32/f64. Strings, arrays and a dedicated CLI are candidates. Tarot owns its UI and application tests. |
| Research | [#325](https://github.com/Cerune-Lang/Cerune/issues/325), [#93](https://github.com/Cerune-Lang/Cerune/issues/93), [#235](https://github.com/Cerune-Lang/Cerune/issues/235), [#244](https://github.com/Cerune-Lang/Cerune/issues/244), [#249](https://github.com/Cerune-Lang/Cerune/issues/249), [#254](https://github.com/Cerune-Lang/Cerune/issues/254), [#255](https://github.com/Cerune-Lang/Cerune/issues/255), [#256](https://github.com/Cerune-Lang/Cerune/issues/256), [#257](https://github.com/Cerune-Lang/Cerune/issues/257) | FPGA, testing a self-hosted compiler across routes, hardware I/O for an OS, GUI APIs and event handling, and object-code optimization. |

## GPU direction

GPU compute remains an experiment proposal. The [GPU experiments](../idea/idea-catalog.en.md#future-gpu) describe types, CPU comparisons, failure locations, and transfer timings.

## Completion criteria for language additions

Update Japanese design rationale, matching English documentation, a small example categorized by type, known expected results, and successful/failing execution comparisons together. Distinguish normal completion, expected diagnostics/stops, unexpected failures, and unexecuted checks. A nonzero exit alone is not evidence of success.

For common language additions, preserve semantics across existing routes and verify evaluation order, short-circuiting, independent copies, string bytes, and origins. Limited experiments such as GPU support must declare their scope; do not claim full route parity while features remain unsupported.
