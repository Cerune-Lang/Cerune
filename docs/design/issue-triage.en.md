# Issue inventory and next steps, 2026-12-29

[日本語](issue-triage.ja.md) · [Roadmap](language-roadmap.en.md) · [Live list](https://github.com/Cerune-Lang/Cerune/issues?q=is%3Aissue+is%3Aopen)

The tables list available features, test results and examples to try next. Use the [priorities and route table](v1-readiness.en.md) to select tests for each 0.x candidate. For completed work, link the PR, commit, tests and user documentation.

| Issue | Status | Suggested update |
| --- | --- | --- |
| [#498](https://github.com/Cerune-Lang/Cerune/issues/498) | Release decision | The v0.12.0 kits passed the [nine project checks](ecosystem.en.md) on Windows and Linux. Record fixes, proposal decisions and research impact for every issue and count pending reviews. |
| [#610](https://github.com/Cerune-Lang/Cerune/issues/610) | Closed. Native origins | [Generated objects with 1,000,001 symbols](compiler-roadmap.en.md) and ran the harbour example after linking on Windows and Linux. See the [compiler change](https://github.com/Cerune-Lang/Cerune/pull/614) and [origin comparison](https://github.com/Cerune-Lang/Cerune/issues/610#issuecomment-7882987505). |
| [#103](https://github.com/Cerune-Lang/Cerune/issues/103) [#133](https://github.com/Cerune-Lang/Cerune/issues/133) [#268](https://github.com/Cerune-Lang/Cerune/issues/268) | Implementation and measurement | [Measurements on 2,000 declarations and SSA checks](compiler-roadmap.en.md) include time and memory. [Output capture](../../experiments/timing/README.en.md) measures peak live bytes on success and failure across four executors. Time [array updates and string operations](../../experiments/timing/README.en.md) in applications and compare failure sites and output. |
| [#60](https://github.com/Cerune-Lang/Cerune/issues/60) [#94](https://github.com/Cerune-Lang/Cerune/issues/94) | Transformation records | Select one of [four SSA passes](compiler-roadmap.en.md). Check original instructions and reasons in the [observation bundle](observation-bundle.en.md) for each new pass. |
| [#131](https://github.com/Cerune-Lang/Cerune/issues/131) | Closed. Differential tests | [Parallax #19](https://github.com/Cerune-Lang/Parallax/pull/19) checked output after an invalid index. [#36](https://github.com/Cerune-Lang/Parallax/pull/36) added binary read positions. On Windows and Linux the v0.12.0 kits each passed seven [Fracta](https://github.com/Cerune-Lang/Fracta/tree/284b03da80232c0d242d2bc4a7bd290c1a4af062) cases including the conversion failures from [Fracta #4](https://github.com/Cerune-Lang/Fracta/pull/4), plus 29 [Parallax](https://github.com/Cerune-Lang/Parallax/tree/c33e43501f94774395a1e2cccbf8dee0319eb32f) cases. [Parallax #53](https://github.com/Cerune-Lang/Parallax/pull/53) adds 25 argument cases including saved IR and VM runs. |
| [#657](https://github.com/Cerune-Lang/Cerune/issues/657) | Closed. Standard constants | [Six modules expose 74 constants](https://github.com/Cerune-Lang/Cerune/pull/662). See the [types and units](../reference/language.en.md#standard-module-constants). [Cordette](https://github.com/Cerune-Lang/Cordette/pull/15) compared 33 scheduling cases across four routes and three configurations. |
| [#341](https://github.com/Cerune-Lang/Cerune/issues/341) [#342](https://github.com/Cerune-Lang/Cerune/issues/342) | Failure categories documented. Reviewing individual APIs | The [count report](../../examples/files/count_report.ceru) compares rejected input, division by zero after saving and an existing destination. Use the [operation guide](error-handling.en.md) to evaluate use cases and information needed to return a partial write as a value. |
| [#338](https://github.com/Cerune-Lang/Cerune/issues/338) [#339](https://github.com/Cerune-Lang/Cerune/issues/339) [#340](https://github.com/Cerune-Lang/Cerune/issues/340) | Partial. Projects, tests and CLI | [Locks, permissions, test matrices and distribution plans](project-core.en.md) are available. The [upgrade checks](v1-readiness.en.md) also verify that an old approval expires when the app requests a C function. |
| [#104](https://github.com/Cerune-Lang/Cerune/issues/104) [#153](https://github.com/Cerune-Lang/Cerune/issues/153) | Continue. Effects and records | Compare [TLS and HTTPS](secure-clients.en.md) with local fixtures. Keep checking collection after cancellation and the exclusion of payloads from traces. |
| [#81](https://github.com/Cerune-Lang/Cerune/issues/81) | Closed. Execution, generation and distribution | See [save and load results for 30 registered applications](https://github.com/Cerune-Lang/Cerune/issues/81#issuecomment-8135173199) and [examples by format](#replaying-saved-applications). |
| [#728](https://github.com/Cerune-Lang/Cerune/issues/728) [#729](https://github.com/Cerune-Lang/Cerune/issues/729) [#733](https://github.com/Cerune-Lang/Cerune/issues/733) [#734](https://github.com/Cerune-Lang/Cerune/issues/734) | Saving and distributing IR and VM programs | See #728 for array copies and constant expressions. Test source inclusion and compatible versions in #729, network, database and C calls in #733, and function values and `attempt` in #734. IR 70 and VM 63 replay the [symbol sort](../../examples/symbol_order.ceru). Captures, multiple targets and void calls remain open. |
| [#730](https://github.com/Cerune-Lang/Cerune/issues/730) [#731](https://github.com/Cerune-Lang/Cerune/issues/731) [#732](https://github.com/Cerune-Lang/Cerune/issues/732) | Proposals | Explore `show` for reading types and evaluation order, `run --via` for invoking an external tool, and registration for listing available backends. See [current operations and proposals](owned-routes.en.md). |
| [#736](https://github.com/Cerune-Lang/Cerune/issues/736) | Editing a displayed expression | Use the source locations from #730 to preview edits and their effects on the original program. |
| [#737](https://github.com/Cerune-Lang/Cerune/issues/737) | Saving scripts with relative imports | Compare the [registered app workflow](owned-routes.en.md) with saving a script that keeps its top-level statements. |
| [#738](https://github.com/Cerune-Lang/Cerune/issues/738) | Shared libraries for host applications | Use the [Linux export API](native-library.en.md) to select functions. Determine the link steps and files needed to call them from C on another machine. |
| [#472](https://github.com/Cerune-Lang/Cerune/issues/472) | v0.9.1 released | [Item 4 on physical devices](language-roadmap.en.md) remains open. Record IME candidate selection, multiple displays, Retina and WSLg. |
| [#255](https://github.com/Cerune-Lang/Cerune/issues/255) [#256](https://github.com/Cerune-Lang/Cerune/issues/256) | System clipboard | [Native editing](gui.en.md) supports copying within one window. Track the paste request and selection after failure in #255, permissions and cancellation by host in #256. |
| [#161](https://github.com/Cerune-Lang/Cerune/issues/161) [#258](https://github.com/Cerune-Lang/Cerune/issues/258) | Partial. Web and Native | Start with WAT i32/f64 exports. Test additional types, CLI support and Tarot reproductions independently. |
| [#88](https://github.com/Cerune-Lang/Cerune/issues/88) [#105](https://github.com/Cerune-Lang/Cerune/issues/105) [#306](https://github.com/Cerune-Lang/Cerune/issues/306) | Arithmetic and syntax | [Wrapping addition, subtraction and multiplication](../../examples/wrapping.ceru) work. The development compiler supports [omitting `infer`](infer-omission.en.md), `else if` and [`if` expressions](../../examples/value_selection.ceru). Review saturation, carry reporting and braces. |
| [#646](https://github.com/Cerune-Lang/Cerune/issues/646) | Closed. Project spelling | The [counter example](project-core.en.md#choose-a-let-spelling-for-a-project) shows how to require, forbid or allow `let` and check diagnostics and edits. |
| [#92](https://github.com/Cerune-Lang/Cerune/issues/92) | Upstream check. QBE | Retest [Windows arguments](qbe-windows.en.md) with a minimal example. Record the upstream release and commit. |
| [#235](https://github.com/Cerune-Lang/Cerune/issues/235) [#249](https://github.com/Cerune-Lang/Cerune/issues/249) | Self-hosting research | Recompile functions from [Ribuné](compiler-roadmap.en.md) itself. Track generations, selected routes, launch counts and elapsed time in Ouroboros. |
| [#284](https://github.com/Cerune-Lang/Cerune/issues/284) [#244](https://github.com/Cerune-Lang/Cerune/issues/244) | Design. CPU and OS | RV64 depends on Sashimi encoding. Start LiseOS I/O with device, permissions and observation requirements. |
| [#93](https://github.com/Cerune-Lang/Cerune/issues/93) [#325](https://github.com/Cerune-Lang/Cerune/issues/325) | Research. Circuits and pre-link transforms | Compare circuits with CPU results. Check object transformations against original instructions and origins. |

## OS calls and proposals for libraries and language features

The last column suggests experiments based on current features and examples. Release decisions follow the findings.

| Issue and topic | Current support and examples | Suggested experiment |
| --- | --- | --- |
| [#669](https://github.com/Cerune-Lang/Cerune/issues/669) OS functions | The development compiler matches the full name `kernel32::GetCurrentProcessId` in the [registry](c-ffi.en.md) for the [Windows declaration](../../examples/ffi/pid_windows.ceru) under `extern "C" from "kernel32"`. [Linux and macOS](../../examples/ffi/pid_posix.ceru) use `posix::getpid`. Both examples read the process ID on HIR, MIR, SSA and VM. | Study handle lifetimes, C record layout and calling conventions on each CPU before adding Native calls. |
| [#671](https://github.com/Cerune-Lang/Cerune/issues/671) Collections and search | Find [the first and last items passing a predicate](../../examples/lookup_binding.ceru) or [equal keys in a sorted slice](ordered-lookup.en.md). The [stock example](../../examples/lookup_field.ceru) compares binary search with a full scan. [Sorting indices by name](../../examples/symbol_order.ceru) preserves the order of duplicate entries. | Check how queues and maps handle capacity limits, copying and memory use. |
| [#672](https://github.com/Cerune-Lang/Cerune/issues/672) Resource cleanup (closed) | [Completed and cancelled reads](../../examples/network/scoped_receive.ceru) are collected before disconnecting. [Transferring a TCP connection](tcp-client.en.md) invalidates the previous ticket. | [Reproduce the check for #741](https://github.com/Cerune-Lang/Cerune/issues/672#issuecomment-8172982057) where an old `defer` runs after reconnection. |
| [#673](https://github.com/Cerune-Lang/Cerune/issues/673) Multiple values | The [digit example](../../examples/tuple_bindings.ceru) returns an integer and a byte. Tests cover nesting, discards, output order, stops and copies of arrays. | The [discarded array example](product-types.en.md) takes 32 B or 64 B. Compare [splitting fields](../../examples/split_fields.ceru) by offsets with returning both strings (#675). |
| [#675](https://github.com/Cerune-Lang/Cerune/issues/675) Text and formatting | The development build adds [`join`](../../examples/string_join.ceru) and [in-place search and comparison](../../examples/string_range.ceru) with `find_in` and `range_equals`. See [copy volume and time for 1,000 items](strings.en.md). [Paletta](../../experiments/containers/README.en.md) now reads exports by byte position. The two-function example needs 2,032 B of array space, down from 5,280 B. Pass [byte offsets](integer-parsing.en.md) to parse an integer directly from a line. [Integer formatting](standard-library.en.md#formatting-integers-development-compiler) produces decimal and hexadecimal strings. [`compare`](../reference/language.en.md#compare-strings-in-utf-8-byte-order) orders strings by UTF-8 bytes. | Investigate floating-point precision, padding and grapheme cluster operations. |
| [#676](https://github.com/Cerune-Lang/Cerune/issues/676) Concurrency and synchronization | Tickets support polling, waiting and cancellation for [child processes and TCP](async-io.en.md). | Explore message passing and synchronization for concurrent functions and how to collect child tasks when the parent exits. |
| [#677](https://github.com/Cerune-Lang/Cerune/issues/677) Files and streams | Cerune can read text and bytes and create files in a [designated directory](file-io.en.md). | Check permissions for listing, overwriting and deleting files and the results of partial reads and writes on each OS. |
| [#678](https://github.com/Cerune-Lang/Cerune/issues/678) Compile-time computation | In the development compiler, use [`const fn`](constants.en.md) to build a [table of packet sizes](../../examples/packet_sizes.ceru) and check it at runtime with the same function. Integer constants can specify [array lengths](constant-array-lengths.en.md). [PR #749](https://github.com/Cerune-Lang/Cerune/pull/749) computes a fixed array of offsets from a fixed array of sizes. The [label example](../../experiments/images/packet_labels.ceru) passes and returns strings and fixed arrays of strings. The [temperature example](../../experiments/images/packet_record.ceru) passes and returns a record. The [packet status example](../../experiments/images/packet_status.ceru) returns an enum and reads the missing byte count with `match` ([#747](https://github.com/Cerune-Lang/Cerune/issues/747)). | Compare [lookup and recomputation](../../experiments/timing/README.en.md#looking-up-a-packet-size-or-computing-it-on-each-call). |
| [#687](https://github.com/Cerune-Lang/Cerune/issues/687) TOML | Start with the [project settings](project-core.en.md) an application needs to read. | Check when value round trips suffice and when editing must preserve comments and order. |
| [#688](https://github.com/Cerune-Lang/Cerune/issues/688) CSV | Try tables from measurements and numerical work. | Check quoted newlines, empty fields, leading zeros, original row and column positions and storage needs. |
| [#689](https://github.com/Cerune-Lang/Cerune/issues/689) CBOR and MessagePack | Compare candidate formats for records containing bytes. | Check value round trips, size and time, including JSON with Base64. |

## Replaying saved applications

The CLI and Rust API read the same [IR and VM images](owned-routes.en.md). The numbers below identify image formats supported by the development compiler. The writer selects a format based on program features and size.

| IR / VM | Application and check |
| --- | --- |
| 40 / 34 | Save a large program with Symnexa’s [`apply`](owned-routes.en.md#saving-large-ir-programs) |
| 41 / 35 | Copy an array inside an enum with Sashimi’s [`object-pair`](owned-routes.en.md#copying-an-array-inside-an-enum) |
| 42 / 36 | Save Symnexa’s [`pair` and `pair-exec`](owned-routes.en.md#when-bundled-modules-take-the-total-over-32-kib) when bundled modules take the total above 32 KiB |
| 43 / 37 | Trace machine instructions back to the original expressions with Symnexa’s [`origins`](owned-routes.en.md#saving-an-application-that-traces-machine-code-to-the-source) |
| 44 / 38 | Run an authorized child process with [Paletta](owned-routes.en.md#run-a-child-process-from-a-saved-application) |
| 45 / 39 | Use `flush();` to [send a reply before waiting for input](owned-routes.en.md#send-a-reply-before-waiting-for-input) |
| 46 / 40 | Save [three Luve servers at `4858a67`](owned-routes.en.md#save-a-multi-file-application) with up to 64 KiB of user sources and 32 KiB per file |
| 47 / 41 | Save [3,625 functions from Ribuné](owned-routes.en.md#save-a-multi-file-application) and reproduce Windows and Linux assembly and diagnostics for invalid input |
| 48 / 42 | Switch repositories, cancel a scan and restart it on the [Repolarium board](owned-routes.en.md#keep-the-screen-responsive-while-git-runs) |
| 49 / 43 | Save [Luve with scoped searches](https://github.com/Cerune-Lang/Luve/pull/10). Each route supports [up to 8 MiB](owned-routes.en.md#save-a-multi-file-application) when its IR 46 or VM 40 JSON exceeds 2 MiB |
| 62 / 55 | Trace the condition, its result and the selected output in the [division example](../../examples/value_selection.ceru). |
| 63 / 56 | Preserve the tuple type and field order in the [digit example](../../examples/tuple_bindings.ceru) and print `(12, 51)` then `[49, 50, 51]` after unpacking. |
| 65 / 58 | On loading a [table of packet sizes computed with `const fn`](owned-routes.en.md#rechecking-a-table-computed-with-functions), recompute the initializer and compare its value and instruction count. |
| 66 / 59 | In the [packet queue](../../experiments/images/packet_queue.ceru), [pass the number selected by `match` to `header` and recompute `[7, 2]` when loading](owned-routes.en.md#pass-the-selected-integer-to-a-constant-function). |
| 67 / 60 | When [loading the packet labels](owned-routes.en.md#reload-an-array-of-packet-labels), rebuild both names with a NUL between the station and the measurement and check the total of 23 bytes. |
| 68 / 61 | When [loading a packet of temperature readings](owned-routes.en.md#reload-a-packet-of-temperature-readings), recompute `next_packet(FIRST, 21)` and check that packet 8 contains `[20, 21]`. |
| 69 / 62 | [Reload the packet status](owned-routes.en.md#count-the-missing-bytes-in-a-packet) and check that 5 and 8 bytes received leave `[3, 0]` bytes to read. |

The development command `inspect-image` lists [sources, limits and I/O instructions](owned-routes.en.md#inspect-instructions-and-sources-before-running) before execution.

[Project tests](../../tests/modules/project_images.rs) compare stop reasons, source locations, prior output and traces. Try the following examples to inspect individual operations.

- **Values and types** include [array copies](../../experiments/images/series.ceru), [integer conversions](../../experiments/images/instruction.ceru) and [types from bundled modules and their origins](../../experiments/images/optional_byte.ceru).
- **Slice operations** include [borrowed arguments](../../experiments/images/borrowed_slice.ceru), [NUL searches](../../experiments/images/byte_search.ceru), [UTF-8 decoding](../../experiments/images/utf8_slice.ceru) and [section comparisons](../../experiments/images/section.ceru).
- **Runtime inputs** include [lines](owned-routes.en.md#pass-lines-to-a-saved-program) enabled by `--allow-stdin` and [arguments](owned-routes.en.md#pass-arguments-to-a-saved-program) passed after `--`. Use Paletta’s configuration example to test [permission to create files](owned-routes.en.md#grant-file-access-to-a-saved-application).
- **Row copies** in the [two-row example](../../experiments/images/rows.ceru) preserve the original values after an edit. Compare [output and stop sites at 31 and 32 bytes](owned-routes.en.md#copy-rows-whose-lengths-can-vary).
- **Packet copies** keep the byte 6 in `Data` after the [packet example](../../experiments/images/packets.ceru) replaces the original first element with `Missing`. The [tests](../../src/ir/image/tests/enum_arrays.rs) compare the values and counts of allocations, retains, releases and frees before and after saving.
- **Record copies** in the [CLI tests](../../tests/main_entry/images.rs) pair a string with a row of numbers in one record and store two rows of numbers in another. After replacing both originals, the first copy still holds `"xy"` and `[[2]]`, and the second holds `[[3]]` and `[[2]]`.
- **Queued packets** have a two-byte header and a variable-length payload. The [queue example](../../experiments/images/packet_queue.ceru) reserves space for one packet. The first push returns `true` and the second returns `false`. The queue keeps the first packet with header `[7, 2]` and payload `[65, 66]`.

For the record and queue examples, replaying the saved IR and VM reproduces the source output and trace. The development compiler can also save the [example from #728](https://github.com/Cerune-Lang/Cerune/issues/728#issuecomment-8161292636) that stores the result of `concat("a", "b")` and `"B"` in an enum field of type `[string; 2]`. The source, saved IR and saved VM all print `Some{names: ["ab", "B"]}`.

## Order of checks for 0.x

1. Check typing, failures, standard APIs and existing test settings with one candidate. See [which operations each release supports](ecosystem.en.md).
2. Build the projects and run the unpacked apps with inputs from the previous release. Reduce regressions in Cerune and rerun the original examples in the projects using each fix.
3. Record decisions and reasons for proposals, versions and examples for external tool limits, and the experiments and impact of research on everyday routes. Review every item in the [parent issue](https://github.com/Cerune-Lang/Cerune/issues/498) before publication.

## Completed in this review

- [#740](https://github.com/Cerune-Lang/Cerune/issues/740) added [multiline output checks](https://github.com/Cerune-Lang/Cerune/pull/750) to project tests in the development compiler. In the `expect` table of `Cerune.test.toml`, `stdout_lines = ["ready", "done"]` expects an LF after each line. Use `stdout_file = "expected/session.stdout"` for longer output. A difference in the text points to the first differing line and the byte within it.

- [#674](https://github.com/Cerune-Lang/Cerune/issues/674) checked [Paletta's JSON library](https://github.com/Cerune-Lang/Paletta/blob/072cfd822d2470ea866c3c5665e0d152781c3e5e/docs/json.en.md) on four routes. The [typed example](https://github.com/Cerune-Lang/Paletta/blob/072cfd822d2470ea866c3c5665e0d152781c3e5e/tests/json.ceru) distinguishes empty strings, omitted fields, `null` and type errors. [Luve](https://github.com/Cerune-Lang/Luve/blob/530f2b54efd6f37ac39489ee69ee2db8442eeafd/README.en.md) reads a search continuation line as an integer and reports how Native and WAT export declarations compare. The [array experiment](../../experiments/containers/README.en.md) measures the effect of reading one item at a time and the cost of extracting the input field.

- [#198](https://github.com/Cerune-Lang/Cerune/issues/198) adds [nested block comments](../../examples/formatting/comments.ceru). Formatting preserves the comment text. An unclosed comment points to its outermost opener. The [VS Code extension](https://github.com/Cerune-Lang/Cerune-vscode/pull/2) highlights nested comments.

- [#89](https://github.com/Cerune-Lang/Cerune/issues/89#issuecomment-7717075111) checked [interactive input](line-input.en.md) including QBE on Linux and WAT on Windows. The prompt arrives before input, and closing the pipe signals EOF.
- [#118](https://github.com/Cerune-Lang/Cerune/issues/118) moves the [observation examples](observation-bundle.en.md) under the Git-ignored `target/` directory.
- [#254](https://github.com/Cerune-Lang/Cerune/issues/254#issuecomment-7716991953) and [#257](https://github.com/Cerune-Lang/Cerune/issues/257#issuecomment-7717008362) document [events and display hosts](gui.en.md). Windows replay compared seven examples across four executors and Native.
- [#173](https://github.com/Cerune-Lang/Cerune/issues/173#issuecomment-7716836111) checked [command-line seeds](dogfooding-inputs.en.md), independent Parallax expectations and Fracta stop locations.
- [#243](https://github.com/Cerune-Lang/Cerune/issues/243#issuecomment-7716391755) checked [ELF header reads and integer writes](file-io.en.md) on ten routes and relocation reads on four executors. Symnexa and LiseOS track executable generation and boot.
- [#469](https://github.com/Cerune-Lang/Cerune/issues/469#issuecomment-7716427112) recorded [Waves timings](waves-measurements.en.md) and [per-example CI timings](https://github.com/Cerune-Lang/Cerune/pull/470). Individual sends were faster for the first frame on all four executors. Batches were faster for a 38-frame Native replay on Windows.

[#337](https://github.com/Cerune-Lang/Cerune/issues/337), [#371](https://github.com/Cerune-Lang/Cerune/issues/371) and the [initial Repolarium study #456](https://github.com/Cerune-Lang/Cerune/issues/456) are complete.

## Where to record test results

- For #498, use the [type argument checks](../../tests/support/generic_constraints.rs). Passing a floating-point value to an integer-only function locates the offending argument even when the type is inferred.
- For #338–#340, keep the [v0.11.0 upgrade test](../distribution/compiler/README.en.md) and update the [connection settings examples](v1-readiness.en.md).
- Keep the original inputs and comparison steps for transformations in #94, compilation time in #268 and drawing time in #469.

## Follow-up work

1. The [C notification test](c-ffi.en.md) covers concurrent closure, capacity and shutdown. Compare acceptance order and failure locations in an application next.
2. Review the glibc references and runner versions from [Linux archive tests](../distribution/compiler/README.en.md) and choose additional systems to test.

## Related project references

- [Sashimi#11](https://github.com/Cerune-Lang/Sashimi/issues/11) covers RV64I and ELF. [Sashimi#2](https://github.com/Cerune-Lang/Sashimi/issues/2) tracks a Cerune port. Share instruction byte comparisons.
- [Nerune#1](https://github.com/Cerune-Lang/Nerune/issues/1) studies model editing, [Nerune#2](https://github.com/Cerune-Lang/Nerune/issues/2) compares operation sequences and [Nerune#3](https://github.com/Cerune-Lang/Nerune/issues/3) explores capacity for adding functions. Keep experimental conditions and counterexamples in Nerune.
- [stelle#17](https://github.com/Cerune-Lang/stelle/issues/17) tracks image assets in the game repository.
