# Cerune roadmap

[日本語](language-roadmap.ja.md) · [Language reference](../reference/language.en.md) · [Issue inventory](issue-triage.en.md) · [Related projects](ecosystem.en.md)

**[Get the latest release](https://github.com/Cerune-Lang/Cerune/releases/latest)** · **[Hardware checks in #472](https://github.com/Cerune-Lang/Cerune/issues/472)**

## Releases and plans

| Version | Focus | How to check it |
| --- | --- | --- |
| [v0.9.0](../distribution/v0.9.0-notes.en.md) released | GUI, 2D, 3D and CPU rendering | Animate a wave in the [gallery](../../examples/gallery/README.en.md), replay the controls and render a planet to PNG on the CPU. |
| [v0.9.1 released](../distribution/v0.9.1-notes.en.md) | GUI, rendering, executors, offline installation and CLI | Use the same app on Windows, Linux and macOS. Compare input, commands, pixels and elapsed time. |
| [v0.9.2](../distribution/v0.9.2-notes.en.md) released | Reproducible CPU drawing and GUI input | Compare commands and pixels when seeking or replaying. Check [cancellation](gui-interaction.en.md) and identify which frame failed in a truncated stream. |
| [v0.10.0](../distribution/v0.10.0-notes.en.md) | GPU rendering, asynchronous work and networking | Render the same commands on CPU and GPU. Keep the UI responsive during a request and trace permissions, completion order, cancellation and timeouts. |
| [v0.11.0](../distribution/v0.11.0-notes.en.md) | GPU code generation, parallel computing and optimization | Follow an expression to the generated GPU instructions. Compare results with CPU and unoptimized runs and report numerical error. |
| [v0.12.0](../distribution/v0.12.0-notes.en.md) released | Developer tools, standard library and language features | The published kits passed [nine checks across seven projects](ecosystem.en.md) on Windows and Linux. [CI measurements](ci.en.md) cover the runs before and after adoption. |
| [v0.13.0](../distribution/v0.13.0-notes.en.md) | Project spelling, standard APIs and package checks | Choose [`let` and `infer`](syntax-profile.en.md), try [searching a timetable](standard-library.en.md#selecting-matching-timetable-rows) and [verify an IR or VM package](owned-routes.en.md#distribute-a-saved-program) on the receiving side. |
| v0.14.0 in development | Indentation and condition parentheses, type aliases, calls starting with a value, array transforms and searches, integer padding, Unicode scalar traversal, expression bodies, maps and sets, interactive input | Combine `fmt --blocks` and `--conditions` in [the seat search](../../examples/formatting/blocks.ceru). Compare a loop with `map` and `fold` for [parcel weights](collection-transform.en.md) and display a [four-digit packet number](../../examples/packet_log.ceru). Find the [moon in a shop name](../../examples/scalar_positions.ceru) by byte offset. |
| Subsequent 0.x | Types, standard APIs, runtime and distribution | Evaluate types and standard APIs in [development order](#development-order-and-completion-criteria). Use [saved application results](#results-for-saved-applications) to check [upgrades from earlier releases](v1-readiness.en.md). |
| v1.0.0 target | Language specification, public APIs, compatibility and reliability | Record decisions for [all open issues](issue-triage.en.md) and hardware checks. Publish the compatibility commitments. The official tag and release require explicit approval from the project owner. |

In v0.10.0 inspect [Waves pixels and transfer times](gpu-rendering.en.md) and [cancellation during Git queries and TCP transfers](async-io.en.md). In v0.11.0 [generate WGSL for array computations](compute.en.md) and compare results with CPU execution. The [two films](https://cerune.hokutaka.dev/en/examples/gallery/#one-star) remain in the gallery.

## Development order and completion criteria

In v0.14.0 development, the [parcel example](../../examples/parcel_types.ceru) illustrates three choices. [Types](type-choices.en.md) determine which values a function accepts. Comparing [programming paradigms](https://github.com/Cerune-Lang/Cerune/issues/694) shows how memory use changes when we count parcels in a loop or pass a predicate to build an array. The same [Syntax Profile](syntax-profile.en.md) can apply to either program.

This order guides work starting with v0.14.0. Implementation and test results determine what ships in each release.

| Order | Work | How to tell when to proceed |
| --- | --- | --- |
| 1 | Teach the type system, programming paradigms and Syntax Profiles on the website ([#763](https://github.com/Cerune-Lang/Cerune/issues/763), [#694](https://github.com/Cerune-Lang/Cerune/issues/694), [#654](https://github.com/Cerune-Lang/Cerune/issues/654)). | Readers can run the same examples in both languages, identify a type error, compare allocation costs and explain why alternative spellings preserve results. Each lesson identifies the features available in the release and the development build. |
| 2 | Use the development [map and set](collection-map-set.en.md) in the [inventory example](../../examples/inventory_map.ceru) ([#671](https://github.com/Cerune-Lang/Cerune/issues/671), [#342](https://github.com/Cerune-Lang/Cerune/issues/342)). | Distinguish missing records from a net change of zero. Check updates to an existing key, deletion, iteration order, independent copies and values retained at the key limit. [Compare with arrays](../../experiments/timing/README.en.md#record-stock-changes-and-look-up-warehouses) for insertion time, lookup time and storage. |
| 3 | [Operations on a type](type-choices.en.md#choosing-operations-for-a-type) (#763, #671) | [Declaration lookup](../../examples/symbol_keys_by_type.ceru) specializes `key<T>` to distinguish identical names by file number. The [parcel manifest](../../examples/borrowed_operations.ceru) combines `T: Record` with `fn(borrow T) -> i64` to count and weigh shipments. Compare the storage for [parcel searches](../../examples/search_rows.ceru) and [product recalls](../../examples/recall.ceru) when borrowing each row and the query. Store hashing and equality functions in a [hash table](collection-hash.en.md). [Borrow the table](borrowed-records.en.md) to compare collisions, copies and the expression that failed. |
|   | Accumulator and error types (#763, #671) | [Folding records and columns](collection-transform.en.md#get-the-same-total-from-batch-records-and-two-columns) tests the cost of copying rows and the result of a length mismatch. [Returning the first error](collection-transform.en.md#returning-the-first-error) illustrates inference from a function’s return type, the element that produced the error and what the caller does next. [Parcel weights](../../examples/parcel_weights.ceru) compares `map_rows`, which borrows rows to build a result array, with a loop that computes just the total. Check [memory use and call order](../../experiments/timing/calls.en.md). |
| 4 | [Compute stock totals five ways](inventory-paradigms.en.md) (#694). | A loop, a receiver call, a fold, parallel arrays and a filtered aggregation distinguish a warehouse with no entries from one with zero net change. Trace evaluation order and call targets. Check output and the site of overflow under 243 syntax profiles. Compare copies, allocation and [time spent compiling and running](../../experiments/timing/inventory_stages/README.en.md). |
| 5 | [Write a function as an expression](syntax-profile.en.md#writing-a-function-as-an-expression) ([#306](https://github.com/Cerune-Lang/Cerune/issues/306)). | Combine `function_bodies` with `let`, `infer`, blocks and condition parentheses. Check types, evaluation order and stop reasons after formatting. Compare CLI and editor locations in each spelling. The [interactive prompt](syntax-profile.en.md#continuing-an-if-with-else-at-the-prompt) accepts `else` on a later line. Change the [REPL settings](../reference/cli.en.md#choose-spellings-for-the-prompt) ([#775](https://github.com/Cerune-Lang/Cerune/issues/775)) and compare the result with running the same program in a project. |
| 6 | Try the changes in [related projects](ecosystem.en.md). | The [Repolarium diff search](../../experiments/timing/README.en.md#comparing-diff-searches-in-repolarium) selects the same rows in the same order. The minimum dynamic array budget for the example fell from 328 bytes to 128. Check the migration and test results with both the release and development compilers. In [Paletta](../../experiments/timing/README.en.md) we reversed the exported functions and checked the first reported difference and number of name comparisons. |

**Choosing candidates.** The [type proposals](type-choices.en.md) discuss `char`, `unit`, `never` and recursive types. First write an example with existing types and library functions, then identify the errors that would justify a new compile-time or runtime rule.

Further candidates include statement terminators, shorter closures and calls, and presets for common combinations. If omitting a symbol changes how often an argument is evaluated, the proposal needs an evaluation rule of its own.

### Ongoing checks and release preparation

Each feature needs an implementation, regression tests and user guidance in both languages. Compare [alternative implementations](#comparing-ways-to-express-a-computation) with independent expectations, such as totals calculated by hand. Record findings and reproduction steps in the [issue inventory](issue-triage.en.md).

| Area | Work | What to check |
| --- | --- | --- |
| Storage | Protect unmerged commits and work in progress. Retire clean linked worktrees whose changes have landed. | Check which Cargo caches are shared and what automatic cleanup covers. Verify that Git references, including branches and tags, match before and after repacking and that pinned dependencies remain usable. |
| Regression tests | Shrink fixed test files. For [array copies](verification.en.md), vary lengths and update positions to check that the copy retains its values when the original changes ([#755](https://github.com/Cerune-Lang/Cerune/issues/755), [#700](https://github.com/Cerune-Lang/Cerune/issues/700)). | Each backend still detects the same errors. Reproduce a failure from its seed and rerun a reduced example on its own. |
| Code generators | Develop optional [code generators](owned-routes.en.md) in the Cerune repository ([#742](https://github.com/Cerune-Lang/Cerune/issues/742), [#732](https://github.com/Cerune-Lang/Cerune/issues/732), #103). | Use shared rules for types and evaluation order. Identify the tools required to generate, link and run a program. When the set of generators changes, compare output, stop sites and traces for the routes present in both builds. |
| Standard APIs | Choose [standard APIs](standard-library.en.md) using the [examples](#comparing-ways-to-express-a-computation) ([#342](https://github.com/Cerune-Lang/Cerune/issues/342)). | Test empty inputs, sizes around a limit and interrupted I/O. Record return values, progress, retry conditions and diagnostics for unsupported operations in the [route table](v1-readiness.en.md#support-by-operation). |
| Releases | [Check upgrades, security and reliability on one kit candidate](v1-readiness.en.md#evidence-for-a-release-decision) ([#498](https://github.com/Cerune-Lang/Cerune/issues/498)). | Test old settings, saved IR and VM programs and unpacked kits. Check missing permissions, damaged packages and cleanup after cancellation. When all required fixes and pending decisions are resolved, present the commit and test results for approval. |

## Comparing ways to express a computation

Alongside these steps, [compare ways to express the same computation (#694)](https://github.com/Cerune-Lang/Cerune/issues/694). A loop can test a threshold directly or [call a predicate](../../examples/thresholds.ceru). Try both with the same data and call limit. The counts agree when there is room for the extra call. A tighter limit reveals exactly which call stops.

| Lessons from closed issues | What to compare | Applications and follow-up work |
| --- | --- | --- |
| Returning and unpacking values (#673) | Compare the [tuple example](../../examples/tuple_bindings.ceru) with named products. Count evaluations and test whether extracted arrays are independent. | From [matched positions](../../examples/line_sizes.ceru) (#671) to [split fields](../../examples/split_fields.ceru) (#675). Compare a reader that only needs line offsets with one that needs both strings. |
| Selecting a value (#105) | Follow the order of conditions and the chosen arm in an `if` statement and expression. | Use [`const fn` in Cerune v0.13.0 (#678, closed)](constants.en.md) to build a [table of packet sizes](../../examples/packet_sizes.ceru). Call the same function at runtime and check all four results against `[4, 4, 4, 8]`. |
| Returning a failure (#341) | Rewrite `?` in the [port parser](../../examples/modules/port.ceru) as a `match` that returns the same error. Compare return values and output order. In cases that stop, check the failing expression too. | Check the byte count and resume position after a partial [file read or write](file-io.en.md) (#677). |
| Releasing resources (#672) | In the [reservation example](scope-exit.en.md), fail the second acquisition. Check the first release and the capacity available on the next call. | [Cancel a receive](../../examples/network/scoped_receive.ceru) and trace collection and disconnection in order (#676). Track when OS handles are acquired and released (#669). |

Choose names and units that explain the values ([#699](https://github.com/Cerune-Lang/Cerune/issues/699)) and derive expected results independently of the implementation (#700). For the same source across routes, check values, external effects in order, stop reason and source location. For different formulations, trace the [generated instructions](ir-stages.en.md) to their expressions. Compare copies, allocation, compilation time and execution time (#103, #133, #268).

### Use type names to read search results

In the v0.14.0 development compiler, [type aliases](type-aliases.en.md) can tell you what a number or function represents. Try the [type choices in #763](type-choices.en.md) with [array searches in #671](https://github.com/Cerune-Lang/Cerune/issues/671).

- In the [parcel example](../../examples/parcel_types.ceru), `type Mass = i64;` names the weight type. A `Predicate<Mass>` tests whether a parcel weighs over 500 g. The loop counts three parcels, matching the length of `[550, 700, 550]` returned by `filter`. With [the same weights](../../examples/parcel_limits.ceru), `any` returns `true` at the first 550 g parcel and `all` returns `false` at the first parcel, which weighs 500 g.
- In the [list of functions sorted by name](../../examples/symbol_lookup.ceru), `Line` names a source line number. Looking up `size` with `ordered::equal_range_by` gives `(3, 5)`, the range from array index 3 up to but excluding 5. The two entries refer to lines 3 and 10.

### Two ways to select timetable rows

A [Syntax Profile](syntax-profile.en.md) selects how to write declarations, blocks and conditions. A program can still combine a test written inside a loop with a predicate passed to a function. All targets follow the [language rules](../reference/language.en.md) for types, evaluation order and passing values.

The [timetable example](../../examples/matching_rows.ceru) in Cerune v0.13.0 captures the query `港` in a `fn(string) -> bool` predicate and passes it to [`positions_if<T>`](../../src/standard/collections_select.ceru). The element type of the borrowed rows and the predicate parameter both give `T = string`. The predicate receives each line by value once, in order.

Consider the data layout. The text stays in the original array and the result stores only the indices `[1, 3, 4]` of the rows to display. Passing `borrow lines[2 .. 5]` yields `[1, 2]` relative to the start of the slice. Add 2 to each index to display the corresponding row from the original array.

- In the `sparse` case of the [64-row benchmark](../../experiments/timing/README.en.md#collect-indices-of-rows-containing-港), all three variants find `[3, 19, 35, 51]`. The `bytes` version reserves space for every index up front and converts each line to bytes in a loop. The `select` version passes a predicate that calls `contains` and grows the index array as needed on a match. Copying the bytes and reserving space also affect elapsed time and array usage.
- The [failing predicate test](../../tests/modules/stable_order.rs) visits `[2, 7, 0, 1]` in order, printing each value before testing `6 / n > 1`. Even when the instructions differ, the test checks for the same output (`2`, `7`, `0` in order) and division by zero at `6 / n` in HIR, MIR, SSA, the VM and after each SSA optimization.
- The `direct` loop calls `contains` directly. Like `select`, which passes a predicate, it succeeds at an array limit of 88 bytes and stops while returning the result at 87. Follow calls in [LIR with and without SSA](lir-observation.en.md) to find the source that needs the extra capacity.

### Choosing how to express a computation

To evaluate a proposed notation, list which steps it saves in an existing example, which mistakes the type checker could catch and which changes the diagnostics and code generators would need.

| Approach | Available example | What to compare next |
| --- | --- | --- |
| Chain operations on a value | In [Move a point](../../examples/point_path.ceru), `start.move_right(5).climb(2)` and `climb(move_right(start, 5), 2)` both produce `(15, 22)`. The starting point stays at `(10, 20)`. | Check the number and order of evaluations for these named functions. If applications need dispatch by type, compare lookup rules and diagnostics for functions sharing a name. |
| Declarative queries | The [SQLite example](../../examples/sqlite/app/table_count.ceru) uses `WHERE` to select rows and `ORDER BY` to order them. | Store the original timetable indices and query for rows containing `港` in index order. Check the indices even when several rows have identical text. |
| Parallel computation | Compute [pixel differences](compute.en.md) one at a time or in groups of four using SIMD. | Run five pixels on the CPU with `--workers 1` and `--workers 2` and compare the result order with SIMD. Trigger overflow at several positions and compare the index reported. |
| Domain-specific languages (DSLs) and code generation | A [test definition](../../examples/project/Cerune.test.toml) specifies output and stop sites. The [Rust benchmark](../../experiments/timing/matching_rows.rs) generates Cerune source from an input table. | Generate tests from the same table. When a generated expression has a type error, check whether the diagnostic identifies the input field to fix. |

## What the next kit should support

1. **Try the operation in a project that uses it.** Exercise [generic records](../../examples/generic_pairs.ceru) and [function values](../../examples/thresholds.ceru). Read a Sashimi object with Symnexa and trace Ribuné instructions to source expressions. Check the permitted targets and results in the [saved Paletta application](owned-routes.en.md#run-a-child-process-from-a-saved-application), then read the same record in Luve.
2. **Fix Cerune and rerun the original example.** Keep a small regression case. Use Parallax to compare routes and Fracta to check stop sites. Change instructions or conditions deliberately to check that the tests catch the error. State which rules the [Lean proofs and K comparisons](lean-k-verification.en.md) cover.
3. **Test upgrades with one candidate.** Compare outputs, [compilation time and memory](compiler-roadmap.en.md) with the same inputs on the [published kit and the candidate](v1-readiness.en.md). Clean up the affected code. Record reproduction steps, results and remaining work in the issue and in both language editions of the docs.
4. **Publish a tested 0.x.** Check CI, CodeQL, unpacked programs and upgrades. Once published, select the version with [setup-cerune](https://github.com/Cerune-Lang/setup-cerune) for routine tests. For tests that need the development compiler, record the commit and the reason.

[Issue #498](https://github.com/Cerune-Lang/Cerune/issues/498) tracks results and remaining work for each candidate. Use application needs and regression results to choose the next 0.x release.

## Results for saved applications

These development builds replayed saved applications for comparison with runs from source.

- [Saved IR and VM programs](owned-routes.en.md) can read lines, accept arguments and [read and create files](owned-routes.en.md#grant-file-access-to-a-saved-application). They also replay [aggregate comparisons](../../experiments/images/section.ceru).
- Symnexa’s `apply` now [fits within 2 MiB](owned-routes.en.md#saving-large-ir-programs). [Sashimi’s objects](owned-routes.en.md#copying-an-array-inside-an-enum) reproduce the same [relocated instructions and ELF in Symnexa](owned-routes.en.md#when-bundled-modules-take-the-total-over-32-kib). A saved program with 1,141 functions can [trace machine code to source expressions](owned-routes.en.md#saving-an-application-that-traces-machine-code-to-the-source).
- Three saved Paletta apps can repeat their checks with the approved compiler. The saved stelle and Tocori programs [reply before reading more input](owned-routes.en.md#send-a-reply-before-waiting-for-input).
- [The three Luve servers with scoped guide search](owned-routes.en.md#save-a-multi-file-application) used IR 49 and VM 43. [After adopting Paletta #19](https://github.com/Cerune-Lang/Luve/blob/4c96835d9c723ef32d5b9dfabc901b767adc54d1/README.en.md#save-the-server-and-check-that-it-starts-development-build), all three exceeded 2,048 functions and used IR 50 and VM 44. The sources for `luve-exports` exceeded 64 KiB in total, so it used IR 47 and VM 41.
- [Ribuné](owned-routes.en.md#save-a-multi-file-application) produced matching Windows and Linux assembly from saved IR and VM images.

## [v0.9.2 distribution checks](https://github.com/Cerune-Lang/Cerune/actions/runs/49126421252)

1. Compute a crystal from time in [Halo](../../examples/gallery/halo.ceru). Compare drawing commands after 36 ticks with a rewind and seek to frame 36.
2. Use the [GUI tests](gui-interaction.en.md) for text and timeline selection. Check the preview and saved data after cancelling a drag.
3. Compare all 96 frames of [Pulse](../../examples/gallery/README.en.md#rotate-a-flower-in-96-frames) across execution routes, checking both commands and pixels.
4. Check that observation leaves RGB output unchanged. When input ends inside a frame, keep completed frames and report the failing index. Keep editing tools, intermediate artwork and encoders out of the compiler and GUI packages.

## v0.9.1 results and hardware checks

| Environment | Available today | Next check |
| --- | --- | --- |
| Windows x64 | Deliver committed text to two hidden windows. Compare input coordinates and pixels at five scales from 100% to 300%. | Pick IME candidates and move between displays at different scales. |
| Linux x64 and WSL 2 | [Replay Wayland and X11 interactions](../../examples/gui/README.en.md). All 152,000 Counter pixels matched the PNG on isolated displays. | Check desktop sessions, WSLg, Japanese composition and scaling. |
| macOS on Apple Silicon | [Replay examples](../../tools/gui/native/tests/replay.rs) in CI. Test resize and committed text in a hidden AppKit window. | Check IME, Retina output and focus changes on hardware. |
| Browser | Inspect [Bloom](https://cerune.hokutaka.dev/en/examples/gallery/) commands and test selection, paste, redraw and save order during composition or resizing. | Check applications that exchange text with the OS clipboard. |

1. **Display and input.** Exercise the [shared renderer](gui.en.md). Save a setting in Studio, restore it on restart and check that the preview remains usable after a failed write.
2. **Rendering time.** [Waves](../../examples/gallery/waves.ceru) provides a fixed command stream. [Stage timings](waves-measurements.en.md) show that checking the ASCII prefix eight bytes at a time reduced end-to-end batch time on Linux by 9.8–13.7%. Individual sends still win on the first frame in all four executors. Compare any direct transfer experiment with both methods on the same commands.
3. **Applications and examples.** Search and scroll through a diff in [Repolarium](https://github.com/Cerune-Lang/Repolarium/pull/5), save the view and restore it. Explore transforms, images, depth and materials in [Koi and Armillary](../../examples/gallery/README.en.md). One of the [six integration experiments](../../experiments/gui/README.en.md) led to [a playable map in stelle](https://github.com/Cerune-Lang/stelle/pull/19). All 19 frames matched across four routes.

v0.9.1 shipped after [distribution tests](https://github.com/Cerune-Lang/Cerune/actions/runs/49070626216). Follow the remaining hardware checks in [#472](https://github.com/Cerune-Lang/Cerune/issues/472).

## Research across releases

[Compiler development and verification](compiler-roadmap.en.md) covers Ouroboros and multi-route self-hosting, RISC-V, FPGA, search and learning for optimization, Lean and K verification, and running independently on LiseOS. [Standard modules and external calls](runtime-roadmap.en.md) tracks inputs, permissions and external effects. Use counterexamples from experiments as regression tests.

## Evidence for each change

1. Provide a small program, inputs, permissions and expected output. Check that enabling observation preserves call counts and results.
2. Give [each route](owned-routes.en.md) the same initial state. Compare return values, output and updates on success. For stops, match **reason, source location and all prior output**. Identify unsupported routes and explain why.
3. Include an example tracing the generated code back to source, bilingual documentation and regression tests. Use the [v0.9.0 checks](../distribution/v0.9.0-readiness.en.md) as an example and record the settings and results for the new release.

## Earlier releases

| Release | What changed |
| --- | --- |
| [v0.3.0](../distribution/v0.3.0-notes.en.md) → [v0.4.0](../distribution/v0.4.0-notes.en.md) | Launch a registered project application by name. |
| [v0.5.0](../distribution/v0.5.0-notes.en.md) → [v0.6.0](../distribution/v0.6.0-notes.en.md) | Apply the native counter distribution checks to other projects. Compare the plan, tests, package, extracted SHA-256 and execution results. |
| [v0.7.0](../distribution/v0.7.0-notes.en.md) | Pin dependencies, specify permissions, store TCP data in SQLite, reserve array capacity, pass slices to functions and handle supported expression failures as values. |

The [packet storage example](../../examples/sqlite) gives HIR, MIR, SSA and the VM their own peer and database with the same initial row. Check the incoming `00 FF 0D 0A`, the reply after commit and the hash of **two rows**. This comparison works across different physical database layouts.

### What to try in v0.8.0

[Release checks](../distribution/v0.8.0-readiness.en.md) · [#456](https://github.com/Cerune-Lang/Cerune/issues/456)

1. Read a dynamic array field directly. Use `find` and `starts_with` from `std:bytes` in [Repolarium](https://github.com/Cerune-Lang/Repolarium) and the [Symnexa ELF reader](https://github.com/Cerune-Lang/Symnexa).
2. Call registered C functions with [`extern "C"` and `std:ffi`](c-ffi.en.md). Trace the registration and call site for the [OS process ID](../../examples/ffi/README.en.md), and progress and cleanup for byte transfers.
3. Compare libgit2 with the [Git CLI example](../../examples/repolarium/README.en.md) on the same repositories. Check that an error leaves the next query usable.

[Earlier feature inventory and verification records at v0.7.0](https://github.com/Cerune-Lang/Cerune/blob/v0.7.0/docs/design/language-roadmap.en.md)
