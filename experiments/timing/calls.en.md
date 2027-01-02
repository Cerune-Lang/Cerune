# Measuring function calls, arrays and records

[日本語](calls.ja.md) · [Timing examples](README.en.md#compare-call-times-as-the-row-count-grows)

How much time does it take to pass a function to a loop? In [the layer example](call_counts.ceru), `connect` checks whether the number of outputs from one layer matches the number of inputs to the next. Each row holds six `f64` values. All three methods borrow the row.

| Method | Expression that checks one row | Where the loop runs |
| --- | --- | --- |
| Direct call | `connect(state, borrow layers[i])` | `direct` in the example |
| Function value | `invoke(step, state, borrow layers[i])` | `callback` in the example |
| Standard library | `invoke(step, state, borrow items[index])` | [`try_fold_rows`](../../src/standard/collections_transform.ceru) |

## Call counts and elapsed time

The last command in the [instructions](README.en.md#compare-call-times-as-the-row-count-grows) prints a row count and three times in nanoseconds. A line of the form `(4, [a, b, c])` reports 32 passes over 4 rows. Each method calls `connect` 128 times. All rows pass the check. For an early exit, use the [example with a failing row](README.en.md#ending-a-scan-of-borrowed-records-at-the-first-error).

- Each interval covers the calls, loop and transfer of results. The program prepares the array before timing. Afterwards it checks the number of layers, final output width and parameter count, then prints the times.
- The program cycles through all six orders of the three methods. At each row count it runs six warmups and records 30 samples. The printed columns always follow the order in the table.
- The zero-row case measures work such as setting up and leaving the loop and returning the result. Additional rows also require index checks and arithmetic. The measurements include this work.

We ran release builds with default features on Windows x64, Ryzen 9 5950X and Rust 1.98.0. We supplied the same source to the implementations at `8b2fc7c8` and `352ef668`, alternating which ran first over four launches of each. For Native we linked the output of `build native` for `x86_64-pc-windows-msvc` with Clang 22.1.8.

**Function value, after the change.** Each cell gives the median of 120 measurements in milliseconds per 32 passes.

| Route | 0 rows | 1 row | 4 rows | 16 rows | 64 rows |
| --- | ---: | ---: | ---: | ---: | ---: |
| HIR | 1.1646 | 2.4095 | 6.0020 | 21.1191 | 90.0720 |
| MIR | 0.6552 | 1.3985 | 3.5077 | 11.8408 | 51.1982 |
| SSA | 0.9024 | 1.8497 | 4.6215 | 15.7302 | 75.5717 |
| VM | 0.4091 | 0.8666 | 2.1697 | 7.2317 | 31.4889 |
| Native | 0.0075 | 0.0153 | 0.0384 | 0.1300 | 0.4928 |

**64 rows, 2,048 calls.** Each cell gives the median in milliseconds before → after the change.

| Route | Direct call | Function value | `try_fold_rows` |
| --- | ---: | ---: | ---: |
| HIR | 89.8653 → 85.0749 | 100.3398 → 90.0720 | 100.4953 → 90.5536 |
| MIR | 61.4624 → 46.8188 | 69.2817 → 51.1982 | 68.8950 → 51.6162 |
| SSA | 78.1244 → 66.9907 | 88.6066 → 75.5717 | 88.5429 → 73.7216 |
| VM | 27.5974 → 28.3376 | 31.9488 → 31.4889 | 32.1333 → 30.8859 |
| Native | 0.4765 → 0.4682 | 0.5126 → 0.4928 | 0.5099 → 0.4938 |

For this input the direct call took the least time on every route. On the VM it took slightly longer than before, while the function value and `try_fold_rows` took less time. Changes to array reads and local storage also affect these timings. To compare call styles, read across the three columns for a single version.

## Instructions and execution traces

```sh
cerune emit-bytecode experiments/timing/call_counts.ceru
```

Count the bytecode instructions in the helpers that prepare one row and call the check. The counts exclude the outer loop, the indexing helper and the body of `connect`.

| Method | Before | After |
| --- | ---: | ---: |
| Direct call | 24 | 24 |
| Function value and `try_fold_rows` | 29 + 9 + 6 = 44 | 29 + 4 = 33 |

With [one target and no captured variables](../../docs/design/owned-routes.en.md#when-there-is-one-target), the compiler can omit a copy of the tag identifying the target. The program still evaluates the function expression first, evaluates its arguments once from left to right and calls `connect` at the same source location.

We replayed the 36 clock readings from [`call-order`](Cerune.test.toml) in `check` mode, with one pass over four rows per method. Output and traces agreed across eight runs per version. These covered HIR, MIR, SSA and VM, plus SSA with constant folding, copy elimination, SCCP or loop-invariant code motion enabled individually. Each trace contained 72 calls to `connect` and 588 events excluding the final status. Node numbers changed between versions. Event order, targets, source ranges and clock readings all matched.

## Memory use during repeated reads

In [`vm_arrays.rs`](vm_arrays.rs), `borrow_read` borrows `[2, 5]`, alternates between the elements for 10,000 reads and checks the sum of `35000`. We ran the [measurement programs](README.en.md#checking-array-types-in-the-vm) with `--route hir`, `--route mir`, `--route ssa` and `--route vm`.

After lowering each input, the harness runs three warmups and ten samples. The interval covers the executor call through receipt of the result, including MIR or SSA validation. We report medians from 40 samples, alternating version order across four launches of each. A separate build counts [Rust allocator calls](allocations.rs) over ten samples per case and records the peak increase in live bytes since the start of a run.

| Route | Time (ms) | Allocations and reallocations | Peak increase in live bytes |
| --- | ---: | ---: | ---: |
| HIR | 137.0232 → 125.8073 | 380,080 → 200,048 | 8,908 → 8,908 |
| MIR | 75.4616 → 46.7790 | 420,699 → 635 | 7,332 → 8,364 |
| SSA | 99.3864 → 74.5034 | 622,248 → 162,161 | 85,849 → 85,849 |
| VM | 29.0979 → 27.2996 | 30 → 30 | 5,820 → 5,820 |

Array type checks can read the element type stored in the value. The MIR executor releases local values on return and can reuse the empty slots for another call. This lowered the number of allocations and raised the peak by 1,032 bytes.

Cerune applies `--array-heap-limit` to the dynamic array capacity in use by the program. In the [parcel example](../../docs/design/collection-transform.en.md#weigh-each-parcel-by-borrowing-its-record), the loop that computes just the total needs 64 bytes. Recording each weight takes 112 bytes with `map_rows` and 120 bytes with `map` passing rows by value.

## Reading and updating records

Copying all eight fields of a manifest to read the packaging weight adds up over 1,600 reads. [The VM](../../src/vm/aggregate.rs) can share the fields of records built by bytecode across reads. If an update using `..manifest` must preserve the original, it copies the fields for the new record. For example, after a return shipment swaps the origin and destination, [the original manifest still gives the original destination](../../tests/modules/values.rs).

[Build the measurement programs](README.en.md#checking-array-types-in-the-vm) and run these commands from the repository root.

```powershell
./target/array-time.exe --route vm --records
./target/array-count.exe --route vm --records
```

The first four of the [eight cases](record_cases.rs) alternate between 250 g and 500 g for 1,600 parcels, adding 100 g of packaging per parcel. The output `(42, 100, 760000, 0)` gives the route number, packaging weight, total weight and weight on the original manifest.

| Input | How the loop uses the manifest |
| --- | --- |
| `record_read` | Read the packaging weight and keep the total in a variable |
| `record_update` | Update only the total weight on the previous manifest |
| `record_create` | Write a new manifest with eight fields in declaration order |
| `record_reorder` | Write a new manifest with the first four fields in reverse order |

The other four cases count how many of five numbers exceed 18. Over 128 passes, 640 predicate calls yield `512` matches. The prefixes `one` and `two` give the number of possible targets. Both `two` cases select the first target throughout the run. The `plain` predicate contains the literal 18. The `capture` predicate stores the threshold when the program creates the function value.

### VM measurements

We linked the same driver against the libraries built from `b3268af7` and `8aa8bc13`, using Rust 1.98.0 on logical processor 16 of a Ryzen 9 5950X running Windows x64. After lowering each input and warming up three times, we timed ten VM runs, including input array creation, predicate selection and output string formatting. With A for the earlier version and B for the updated one, we repeated the launch sequence ABBA, BAAB, BAAB, ABBA four times. Within each group we took the median of 20 samples per version. The time and percentage columns each report the median of their 16 group values.

| Input | Time (ms) | Change | Faster groups |
| --- | ---: | ---: | ---: |
| `record_read` | 1.0286 → 0.8615 | -16.31% | 16/16 |
| `record_update` | 1.4546 → 1.2400 | -14.90% | 16/16 |
| `record_create` | 1.4056 → 1.3251 | -6.26% | 16/16 |
| `record_reorder` | 1.4009 → 1.3800 | -1.84% | 14/16 |
| `one_plain` | 3.1219 → 3.0830 | -1.35% | 15/16 |
| `one_capture` | 4.2260 → 3.7250 | -11.89% | 16/16 |
| `two_plain` | 3.9775 → 3.6559 | -8.21% | 16/16 |
| `two_capture` | 4.7294 → 4.0550 | -14.60% | 16/16 |

The [allocation counter](allocations.rs) build gave identical counts across ten runs of each version per case. Cumulative bytes include the full requested size after each reallocation. Peak increase measures the largest rise in live bytes over the amount at VM entry.

| Input | Allocations and reallocations | Cumulative bytes | Peak increase in live bytes |
| --- | ---: | ---: | ---: |
| `record_read` | 1,654 → 46 | 621,577 → 4,905 | 4,487 → 4,048 |
| `record_update` | 3,255 → 1,646 | 1,236,361 → 644,905 | 4,487 → 4,448 |
| `record_create` | 1,655 → 1,646 | 621,961 → 644,905 | 4,487 → 4,448 |
| `record_reorder` | 1,655 → 1,647 | 621,961 → 644,969 | 4,487 → 4,448 |
| `one_plain` | 4,389 → 1,311 | 483,107 → 335,379 | 8,304 → 7,792 |
| `one_capture` | 9,125 → 1,567 | 1,183,539 → 457,987 | 9,968 → 8,544 |
| `two_plain` | 9,125 → 1,567 | 820,579 → 457,811 | 9,200 → 8,496 |
| `two_capture` | 10,793 → 1,315 | 1,718,211 → 353,395 | 10,800 → 8,656 |

In `record_read`, reading the packaging weight no longer copies the entire manifest. Both `record_create` and `record_reorder` build a fresh set of fields each time. The reference counts take space, so they requested roughly 23 KB more overall despite making slightly fewer allocations. The additional 64 bytes in `record_reorder` come from one reusable array of positions for the eight fields.

In the [three-parcel example](../../examples/parcel_weights.ceru), allocations and reallocations fell from 166 to 113. A dynamic array limit of 112 bytes still suffices in both versions. At 111 bytes both print the first `1650` and stop at `return results` in `map_rows`.

### Generating drawing commands

[Pulse](../../examples/gallery/pulse.ceru) turns twelve petals drawn with cubic Bézier curves over 96 frames. Save the HIR output to a fresh file, then compare it with the VM output. The following Windows commands use Node.js to preserve the bytes.

```powershell
cargo build --release --locked --bin cerune
node -e "const data = require('node:child_process').execFileSync('target/release/cerune.exe', ['run', 'examples/gallery/pulse.ceru'], {maxBuffer: 4194304}); require('node:fs').writeFileSync('target/pulse.stdout', data, {flag: 'wx'})"
./target/array-count.exe --route vm --program examples/gallery/pulse.ceru target/pulse.stdout
```

Both versions produced the same 1,770,252 bytes. Allocations and reallocations fell from 7,866,482 to 3,021,170 and cumulative bytes from 1,364,742,515 to 821,109,107. This measurement ends when the VM returns the `gui-v1` command string. Measure `cerune-gui` to time the rendering step.

Fewer allocations can coincide with a higher peak. We also ran [Tides](../../examples/gallery/tides.ceru) three times with no input attached, up to its first input request. Both versions produced identical output and stopped at the same location. The peak increase rose from 1,148,012 to 1,149,276 bytes.

## Comparing record operations across four execution routes

Copying all eight fields on every call allocates memory even when a function only reads the wrapping weight. [HIR](../../src/ir_executor.rs) and [MIR and SSA](../../src/mir_executor/semantics.rs) now use the same [field storage strategy](../../src/runtime/value/fields.rs) as the VM. MIR and SSA already read just the selected value on field access. They can now share fields when passing an entire manifest as an argument or assigning it to a variable.

- When an update uses `..manifest` and the original is still in use, the new manifest gets its own copy of the fields.
- Constructors evaluate expressions in source order, then arrange the values in declaration order. The executor can reuse the temporary slots for the next manifest.
- External I/O writes results into storage reserved before the operation.

This experiment compares `891cc1ce` with `77a53559`. [Build the measurement programs](README.en.md#checking-array-types-in-the-vm) for each revision and run all eight inputs on each route.

```powershell
foreach ($route in 'hir', 'mir', 'ssa', 'vm') {
    ./target/array-time.exe --route $route --records
    ./target/array-count.exe --route $route --records
}
```

The driver first runs each input once on HIR and checks the result against the expected output. It warms up the selected route three times, then times ten calls from entry to the return of the output string. MIR and SSA include their per-run validation. Source loading, lowering, and output checks take place outside the timed interval.

We alternated the two builds on logical processor 16 of a Ryzen 9 5950X running Windows x64, using Rust 1.98.0. Each group compares the median of 20 runs per build. The table shows the median percentage change across 16 groups. Negative values mean a shorter execution time.

| Input | HIR | MIR | SSA | VM |
| --- | ---: | ---: | ---: | ---: |
| `record_read` | -6.71% | -16.17% | -5.65% | -0.16% |
| `record_update` | -9.27% | -22.75% | -11.25% | -0.53% |
| `record_create` | -7.31% | -11.89% | -3.29% | +0.51% |
| `record_reorder` | -7.30% | -11.52% | -3.27% | +0.01% |
| `one_plain` | -2.77% | -12.03% | -2.91% | -3.10% |
| `one_capture` | -5.97% | -19.03% | -8.23% | -3.27% |
| `two_plain` | -5.66% | -16.99% | -6.79% | -2.59% |
| `two_capture` | -7.59% | -22.66% | -11.40% | -2.24% |

The following Rust allocation counts and byte totals cover 1,600 updates in `record_update`. All ten runs of each build produced the same values.

| Route | Allocations and reallocations | Cumulative bytes | Peak increase (bytes) |
| --- | ---: | ---: | ---: |
| HIR | 3,257 → 1,649 | 1,237,961 → 646,889 | 5,491 → 5,836 |
| MIR | 5,002 → 1,791 | 1,859,036 → 652,604 | 10,032 → 6,832 |
| SSA | 6,986 → 3,775 | 2,253,963 → 1,047,531 | 42,616 → 42,616 |
| VM | 1,646 → 1,646 | 644,905 → 644,905 | 4,448 → 4,448 |

HIR requested almost half as many bytes in total. Keeping the temporary slots for the next manifest increased its peak by 345 bytes. The VM already shared fields and all three memory measures stayed the same across all eight inputs. One VM constructor case took 0.51% longer.

### Running applications

In [Parallax’s nested record example](https://github.com/Cerune-Lang/Parallax/blob/d44d2dba4be78160752e6c44cc5c7395f2b80780/cases/record_copy.ceru), reading the saved value still gives `[2, 3]` after the update produces `[8, 9]`. The [Nerune example](https://github.com/Cerune-Lang/Nerune/blob/3770bfb3c82c3951cf6ce9cf3380334579ed83fa/examples/model_semantic_ir_v2.ceru) compares the outputs of two ReLU models with their extracted formulas at 289 points each. It keeps the original model while testing copies with updated weights or biases. Both examples produced identical output on all four routes before and after the change.

For Nerune, the table measures elapsed time from starting the command until the reader receives its standard output, including source loading and compilation. We ran ABBA, BAAB, BAAB, ABBA, with A for the earlier build and B for the later one. Each entry is the median of eight launches per build.

| Route | Command | Elapsed time (s) |
| --- | --- | ---: |
| HIR | `cerune run <file>` | 5.073 → 4.475 |
| MIR | `cerune run-mir <file>` | 2.668 → 1.766 |
| SSA | `cerune run-mir <file> --ssa` | 3.622 → 2.697 |
| VM | `cerune run-vm <file>` | 1.166 → 1.143 |

Applying the same timing method to Pulse on HIR, elapsed time fell from 7.712 to 7.279 seconds. Both builds produced identical drawing commands for 96 frames, totalling 1,770,252 bytes. Rendering takes place in `cerune-gui`.

To measure allocations during execution, save the expected output for each example as in the [Pulse example](#generating-drawing-commands). If Cerune and Nerune share a parent directory, use `../Nerune/examples/model_semantic_ir_v2.ceru` for `<file>`. We ran `./target/array-count.exe --route mir --program <file> <expected-output-path>` for Nerune and selected `--route hir` for Pulse.

| Example (route) | Allocations and reallocations | Cumulative bytes | Peak increase (bytes) |
| --- | ---: | ---: | ---: |
| Nerune (MIR) | 3,447,698 → 475,623 | 2,184,946,996 → 357,479,540 | 474,775 → 297,583 |
| Pulse (HIR) | 16,917,745 → 11,885,810 | 6,210,952,687 → 5,649,403,663 | 2,150,833 → 2,139,105 |

## VM memory for nested calls

The [visited ID example](visited.en.md) makes two passes over 4,096 IDs. Inserting an ID calls `plan_insert`, which calls `edit`, then `mask_for`, then `words_for`. Insertion alone calls each function 8,192 times. Even a compact bitset can take time to update if the VM repeatedly allocates space for locals and the operand stack.

The [VM](../../src/vm.rs) clears values on return and reuses the empty buffers on the next call. It used to retain up to three sets. It now checks the capacities of the [three buffers](README.en.md#reusing-vm-call-buffers) in each set and can retain up to ten small sets. For example, four sets whose largest buffers hold 64, 64, 32 and 32 entries reach the limit of 192. Taking a set out makes its share available again.

In a trial with different set limits, the bitset and deque examples needed fewer allocations with ten sets than with three. Raising the limit to twelve or sixteen gave the same counts as ten, so we chose ten for this implementation.

### Measurements and reproduction

The arrows compare [`4457a11a`](https://github.com/Cerune-Lang/Cerune/commit/4457a11a309c79e967eb5f66422b23f6d2009260) → [`c38ec4a8`](https://github.com/Cerune-Lang/Cerune/commit/c38ec4a807f2b253fe2a427a1a59d219686cbf52). We built both versions in release mode on Windows x64 with a Ryzen 9 5950X and Rust 1.98.0. The [driver](vm_arrays.rs) used identical inputs and expected output. Each run included three warmups and ten timed samples. We alternated which version ran first across six pairs and report the median of 60 samples per version. Timing covers VM initialization through output formatting. Allocation figures are medians of ten runs of a separate instrumented build.

| Input | VM time (ms) | Allocations and reallocations | Cumulative bytes requested | Peak increase in live bytes |
| --- | ---: | ---: | ---: | ---: |
| Bitset, 4,096 IDs | 122.853 → 105.893 | 258,146 → 28,758 | 71,620,824 → 3,465,688 | 17,555 → 18,451 |
| Bitset, 129 IDs | 4.020 → 3.410 | 8,223 → 987 | 2,274,682 → 130,426 | 14,574 → 15,470 |
| Boolean array, 4,096 IDs | 18.232 → 18.075 | 4,179 → 4,159 | 246,325 → 242,869 | 204,167 → 206,855 |
| MIR block traversal | 0.730 → 0.657 | 1,073 → 316 | 270,384 → 51,824 | 17,912 → 23,135 |
| Task scheduling | 0.165 → 0.158 | 262 → 164 | 55,783 → 28,519 | 16,625 → 18,417 |
| Deque, 256 slots | 53.691 → 52.228 | 58,123 → 13,437 | 14,553,039 → 1,700,559 | 32,699 → 35,643 |
| Update the last slot, 256 slots | 15.967 → 15.495 | 12,169 → 3,447 | 2,818,790 → 324,966 | 32,488 → 34,920 |
| Shift entries, 256 slots | 77.018 → 77.848 | 34,506 → 34,504 | 306,970 → 306,842 | 24,092 → 25,244 |
| `one_capture` | 3.585 → 3.481 | 1,567 → 43 | 457,987 → 10,947 | 8,544 → 8,079 |
| Repolarium diff search | 0.935 → 0.888 | 1,440 → 759 | 294,043 → 135,771 | 30,576 → 35,440 |
| `borrow_read` | 27.570 → 27.515 | 30 → 30 | 7,361 → 7,361 | 5,820 → 5,867 |

The bitset and [MIR traversal](../../examples/reachable_blocks.ceru) ran faster in all six pairs. Shifting array entries took 1.1% longer at the median. Holding on to empty buffers can raise the peak even when allocation counts fall. Traversal used 5,223 more bytes at peak. The memory columns measure Rust allocator requests and exclude the variables the VM uses to track the sets.

On this 64-bit build, the `SpareFrames` value itself grew from 224 to 816 bytes. Tracking the seven additional sets takes 504 bytes and the running totals take another 88 bytes. The VM keeps one such value per execution.

Build the [two drivers](README.en.md#checking-array-types-in-the-vm) for each version. For visited IDs and [GUI input](deque.en.md), follow the instructions on those pages with `--route vm`. For traversal and [task scheduling](../../examples/task_deque.ceru), pass the source and expected output paths to `--program`. Use `--records` for `one_capture` and run without arguments for `borrow_read`.

For the [Repolarium search](README.en.md#comparing-diff-searches-in-repolarium), we used the [test at `666a2332`](https://github.com/Cerune-Lang/Repolarium/blob/666a23326d156bdf32b0c305784cb813340c450e/tests/review_search.ceru) with both VM versions. Pass that source to `--program` along with a UTF-8 file containing `tests.review-search.expect.stdout` from `Cerune.test.toml`. Both versions matched all nine lines (154 bytes).
