# Cerune benchmarks

[日本語](README.md) · [Source](measure.ceru) · [Clock contract](../../docs/design/standard-modules.en.md) · [Timing host calls in Whitebase](../../docs/design/architecture.en.md#whitebase)

Check the answers first, then select the part of the program you want to time. For an inventory query, loading the source to answer once can have a different cost profile from repeatedly running prepared bytecode.

| Question | Experiment |
| --- | --- |
| How do spelling, programming style, compiler stages and execution routes affect a run? | [Inventory queries and four SSA passes](inventory_stages/README.en.md). Inspect stage timings, transformation counts and quartiles in CSV files. |
| How long does one part of a program take? | [Loops and clocks](#measure-elapsed-time-inside-a-program), [branches](#timing-a-loop-with-a-branch), [lookup and computation](#looking-up-a-packet-size-or-computing-it-on-each-call) |
| How does the cost of calling a function value change with the number of rows? | [Compare direct calls, `invoke` and `try_fold_rows`](#compare-call-times-as-the-row-count-grows) |
| How many copies and how much array storage are needed? | [Two-dimensional arrays](#updating-a-two-dimensional-array), [parcel totals](#borrow-arrays-when-aggregating-records), [search queries](#borrowing-the-array-in-a-search-query) |
| How does passing an array by value or borrowing it affect VM allocations? | [Passing or borrowing a dynamic array](#dynamic-array-arguments-and-vm-allocations), [reusing call buffers](#reusing-vm-call-buffers) |
| How do I compare time and allocations across HIR, MIR, SSA and the VM on the same input? | [Run a source file with saved expected output](#measuring-a-program-from-a-file) |
| How can I combine mouse moves while keeping other events in order? | [Deque and array shifts](deque.en.md). Compare time and allocations with 32 and 256 slots. |
| Where can we catch a traversal depth used as a file ID? | [Integers and typed IDs](arena.en.md). Test an incorrect assignment in Ribuné, then compare time and memory when recording branch targets in MIR. |
| How much space does it take to detect repeat visits? | [Bit sets and boolean arrays](visited.en.md). Compare array limits, executor memory and time for 129 and 4,096 numbers. |
| How should I choose a lookup or aggregation method? | [Stopping at the first error](#ending-a-scan-of-borrowed-records-at-the-first-error), [Maps and binary search](#record-stock-changes-and-look-up-warehouses), [batch insertion](#verify-batch-insertion-with-whitebase), [repeated lookups](#look-up-each-warehouse-four-times) |
| How do I check the effect in an application? | [Diff search in Repolarium](#comparing-diff-searches-in-repolarium), [matching exports in Paletta](#match-exported-functions-by-name-in-paletta) |

These experiments use the compiler and examples in this checkout. [Whitebase](https://github.com/Hokutaka/Whitebase) compares the results and timings of the same computation in Rust, C++, assembly and Cerune.

## Measure elapsed time inside a program

Choose a [registered benchmark](Cerune.toml) by name. First replay fixed times to check the result and stop location. Then use the real clock to [measure the cost of unused packet flags](../../docs/design/ssa-sccp.en.md).

```sh
cd experiments/timing
cerune project check --manifest Cerune.toml --allow-read .
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
cerune project run packet-flags --manifest Cerune.toml --allow-read . --route ssa-sccp-v1
```

Following [Whitebase Runner](https://github.com/Hokutaka/Whitebase/blob/ff5deec/crates/compute/whitebase-runner/src/runner.rs), prepare the program before timing and verify the result after each batch. Each batch adds `0.25` 10,000 times and must return `2500.0`.

```text
3 warm-ups → [start → batch() → stop → check] × 10 → summarize
```

```sh
cerune run experiments/timing/measure.ceru
cerune run-mir experiments/timing/measure.ceru
cerune run-mir experiments/timing/measure.ceru --ssa
cerune run-mir experiments/timing/measure.ceru --ssa --pass ssa-const-fold-v1
cerune run-vm experiments/timing/measure.ceru
cerune emit-wat experiments/timing/measure.ceru -o target/measure.wat
cargo run --release --locked --manifest-path experiments/wat_host/Cargo.toml --target-dir target/wat-host -- target/measure.wat --
```

The first array gives elapsed nanoseconds per batch. The last three lines show minimum, mean and maximum nanoseconds per iteration. Equal readings produce `too fast to measure`. Increase the batch size in that case.

## Read elapsed time in a compiled program

This Linux x64 example prints `4950` and `true`. Choose a new trace file on each run.

```sh
cerune emit-llvm examples/time/elapsed.ceru --target x86_64-unknown-linux-gnu --with-trace -o target/elapsed.ll
cerune emit-clock-runtime --with-trace -o target/clock-runtime.c
clang -std=c11 -O2 target/elapsed.ll target/clock-runtime.c -o target/elapsed
./target/elapsed --cerune-runtime-v1 --clock-samples-ns 0,19 --trace target/elapsed.jsonl --
```

Generated C and `build native` include the clock. When linking LLVM, QBE, ASM or Object manually, add the C file shown above. For an uninstrumented run, omit both `--with-trace` flags and the `--trace` option. For a live measurement, also omit `--clock-samples-ns` and run the executable without arguments.

For a clock comparison with `scripts/observe-native.cjs`, supply `--run --clock-samples-ns 0,19` so the VM and executable receive identical values.

## Sample run

Windows x64, Ryzen 9 5950X, development build at the time of measurement, compiled with `cargo build --release --locked --features sqlite,gpu`. One set per route. Times include function calls, loop control, assignment and clock overhead. A Whitebase host calling each function individually also measures the cost of passing arguments and returning values.

| Route | Min ns | Mean ns | Max ns |
| --- | ---: | ---: | ---: |
| HIR | 1971.45 | 1984.50 | 1990.96 |
| MIR | 919.29 | 925.85 | 936.72 |
| SSA | 1210.98 | 1239.68 | 1250.50 |
| SSA + `ssa-const-fold-v1` | 1199.55 | 1228.38 | 1235.64 |
| VM | 625.42 | 643.51 | 657.43 |

For a reproducible check, run the [short example](../../examples/time/elapsed.ceru) with `--clock-samples-ns 0,19`. Use live readings for performance comparisons.

## Swapping two values

[copy_swaps.ceru](copy_swaps.ceru) checks both odd and even swap counts. See [how copy elimination works and the measured results](../../docs/design/ssa-copy-elimination.en.md).

```sh
cerune run-mir experiments/timing/copy_swaps.ceru --ssa
cerune run-mir experiments/timing/copy_swaps.ceru --ssa --pass ssa-copy-elim-v1
```

## Timing a loop with a branch

[packet_samples.ceru](packet_samples.ceru) counts samples in 10,000 packets. See [Conditional constant propagation and branch simplification](../../docs/design/ssa-sccp.en.md) for timing and memory use.

## Looking up a packet size or computing it on each call

The [packet size benchmark](packet_sizes.ceru) adds a two-byte header, then rounds up to a multiple of four. Payloads of 0, 1, 2 and 3 bytes take 4, 4, 4 and 8 bytes on the wire. The same function builds the table at compile time and computes sizes at runtime.

Run these commands from the repository root with Cerune v0.13.0. The `check` argument runs both methods on 64 cycles of the four inputs and prints the totals in bytes, `[1280, 1280]`.

```sh
cerune project run packet-sizes --manifest experiments/timing/Cerune.toml --allow-read experiments/timing --route vm -- check
cerune run-vm experiments/timing/packet_sizes.ceru
cerune emit-ir experiments/timing/packet_sizes.ceru
```

With no argument, three warmups per method precede ten timed pairs. The first method alternates, but each line reports `[lookup, recomputation]` in nanoseconds per 256 packets. Lookup includes assigning the table to a local variable. Verification and printing follow both measurements.

Use `emit-ir` to compare the instruction count for the `TABLE` initializer with the work in `from_table` and `from_function`. The former reads a fixed array of integers. The latter calls `packet_size` for each payload. The timings include costs such as index checks and function calls.

## Formatting integers

The [measurement program](integer_format.ceru) formats 16 consecutive 19-digit IDs from `9223372036854775792` through `9223372036854775807`. The first method uses `slice` to select a digit and `concat` to prepend it. The second calls [`decimal_i64`](../../docs/design/standard-library.en.md#formatting-integers), which writes digits to a fixed array and creates the string once.

```sh
cerune project run integer-format --manifest experiments/timing/Cerune.toml --allow-read experiments/timing --route vm -- check
cerune run-vm experiments/timing/integer_format.ceru
```

With `check`, the program compares all 16 strings and prints the two byte totals `[304, 304]`. Without an argument it warms up each method three times, then measures ten pairs, alternating which method runs first. It checks all 16 strings after stopping the clock for each pair.

These sample medians cover one batch of 16 IDs on Windows x64, excluding compilation and startup. The Native executable used the default instruction selection in `build native` and Clang for linking.

| Execution | One concatenation per digit | `decimal_i64` |
| --- | ---: | ---: |
| Debug VM | 57.224 ms | 17.190 ms |
| Native | 188.50 µs | 37.65 µs |

We also tested a copy of [Paletta's JSON writer](https://github.com/Cerune-Lang/Paletta/blob/328651e/lib/json.ceru) with the body of `decimal` replaced by a call to `fmt::decimal_i64(value)`. For each version we printed the largest `i64` once and lowered one heap limit at a time to find the smallest passing value. HIR, MIR, SSA and VM all went from 38 B to 19 B for strings and from 8 B to 0 B for dynamic arrays. The measurements count the bytes Cerune uses to enforce each limit. The fixed scratch array was `[u8; 20]` at the time of the measurement. In v0.14.0, the formatter uses `[u8; 21]` to hold [20 padded digits and a minus sign](../../docs/design/standard-library.en.md#formatting-integers).

## Updating a two-dimensional array

In the commands above, replace `measure.ceru` with [array_stores.ceru](array_stores.ceru). Save a copy of an 8 × 16 array, update the original 10,000 times, then check the difference between the last value written (9999) and the saved value (0).

```text
cells[1][0] = 7
   ├ row shared with a saved value → detach this row before writing
   └ row owned by one array        → write in place
```

MIR, SSA and VM used to hold a temporary reference during each store, forcing a copy. They now access the array through its local slot. HIR already updated its binding directly.

Windows x64, Ryzen 9 5950X, `cargo build --locked --release --bin cerune`. Run five sets per version, alternating which version starts first. The first two columns show median set means before (`868ee4ec`) and after the change. The last two show median wall time from process launch through exit for [Waves](../../examples/gallery/waves.ceru) given `Q` and LF.

| Route | Before ns/iteration | After ns/iteration | Waves before ms | Waves after ms |
| --- | ---: | ---: | ---: | ---: |
| HIR | 2686.16 | 2546.04 | 3945.35 | 3783.67 |
| MIR | 1721.83 | 1160.72 | 2028.90 | 2019.87 |
| SSA | 2086.00 | 1432.76 | 2618.88 | 2612.22 |
| SSA + `ssa-const-fold-v1` | 2104.90 | 1446.29 | 2712.29 | 2680.88 |
| VM | 1990.06 | 1358.76 | 1290.71 | 1285.34 |

MIR, SSA and VM took about 31–33% less time on the array workload. All 50 Waves runs produced the [same 97,405 bytes](../../docs/design/waves-measurements.en.md). The frame also includes dynamic array writes and number formatting. The array result alone cannot predict the improvement for a whole frame.

## Checking array types in the VM

[The benchmark](vm_arrays.rs) runs 10,000 iterations for each fixed array length (2, 64 and 1,024). Reads alternate between 2 and 5. Writes compare the last updated element with a saved copy. HIR and the selected route must both print 35000 for reads, 9994 for writes and 9999 for the nested and dynamic cases.

The VM compares the element type and length directly with the instruction and constructs diagnostic types on a mismatch. Each assignment clears the previous indices and reuses their storage until a call or return ends the current execution loop.

```powershell
cargo build --release --locked --lib
$lib = @('--extern','cerune_lang=target/release/libcerune_lang.rlib','-L','dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/vm_arrays.rs -o target/array-time.exe
rustc --edition 2024 -O @lib --cfg count_allocs experiments/timing/vm_arrays.rs -o target/array-count.exe
./target/array-time.exe
./target/array-count.exe
```

Pass `--records` to the same programs to measure [record reads and updates](calls.en.md#reading-and-updating-records) and calls through function values.

Run from the repository root. The timing program reports nanoseconds for each batch. The counting program reports allocation requests, total requested bytes and the largest increase in live allocation bytes over the start of the batch. Process RSS also accounts for other resident pages, including code.

Both tools accept `--route hir`, `--route mir`, `--route ssa` or `--route vm`. The default is the VM. You can also [supply a source file and expected output](#measuring-a-program-from-a-file).

We compared VM array operations on Windows x64 with a Ryzen 9 5950X and Rust 1.98.0. The original comparison used `685fd214` → `1d8d56de`. After adding the standard APIs we repeated it with `7e038082` → `583323a7`. We saved the release library built before the merge and used the same `vm_arrays.rs` and `allocations.rs` for both versions. Each case compiles once, warms up three times and runs ten batches. Six pairs alternate which version runs first. Time per iteration is the median of all 60 batches divided by 10,000. Allocation counts and peak additional bytes matched the original measurements.

For the peak working set, we adapted a copy of the timing program. At the start of `measure`, skip all but the selected case. At the end of `main`, wait for standard input while reading the process’s `PeakWorkingSet64` on Windows. We started a fresh process for each case and took the median across six processes per version. This includes source compilation and executable code.

| Operation | Allocation requests | Peak extra bytes | Original (ns/iteration) | Repeat (ns/iteration) | Peak working set (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Read, length 2 | 40,012 → 12 | 1,600 → 1,599 | 562 → 396 | 574 → 403 | 6,136 → 6,176 |
| Read, length 64 | 40,016 → 16 | 13,360 | 566 → 394 | 571 → 403 | 6,198 → 6,240 |
| Read, length 1,024 | 40,020 → 20 | 197,680 | 574 → 405 | 580 → 415 | 6,636 → 6,686 |
| Update, length 2 | 50,019 → 16 | 1,712 → 1,719 | 524 → 313 | 537 → 330 | 6,104 → 6,148 |
| Update, length 64 | 50,023 → 20 | 13,432 → 13,431 | 519 → 317 | 535 → 329 | 6,162 → 6,206 |
| Update, length 1,024 | 50,027 → 24 | 197,752 → 197,751 | 532 → 325 | 552 → 345 | 6,600 → 6,656 |
| Nested array write | 190,042 → 20,031 | 2,088 → 2,031 | 1,346 → 614 | 1,376 → 642 | 6,118 → 6,156 |
| Dynamic array write | 210,046 → 170,042 | 2,916 | 2,609 → 2,509 | 2,773 → 2,584 | 6,346 → 6,398 |

Allocation requests cover one full run of 10,000 iterations. For example, reading an array of length 1,024 reduced total requested bytes from 1,255,893 to 295,893 while peak additional bytes stayed at 197,680. The median peak working set rose by 38–56 KiB depending on the input.

In an additional check on the dynamic array we varied `array_heap_limit` from 0 through 64 bytes in steps of one in both HIR and VM. Both versions printed `9999` starting at 16 bytes, enough for two `i64` elements. At 15 bytes or less, both stopped at `array_copy([0, 0])` with `allocation-limit-exceeded` before printing. The fixed and nested arrays succeeded at zero.

The repeat column uses runs after the other tests ended. Dynamic writes took less time in all six pairs, with a 6.8% drop in the overall median. The range per iteration was 2,695–2,838 → 2,485–2,818 ns. With tests running concurrently, six pairs gave a median of 3,052 → 2,730 ns and a range of 2,752–6,410 → 2,495–9,093 ns. Both comparisons include outliers.

### Dynamic array arguments and VM allocations

When a function takes an array, the VM compares the value with the parameter type. For example, it checks the element type and length for `[i64; 2]` and the element type for `borrow values: [i64]`. The [updated VM](../../src/vm.rs) reads the type information from the value and builds diagnostic types on a mismatch. It also reads the return type from the function definition.

The [commands above](#checking-array-types-in-the-vm) run three more cases in [`vm_arrays.rs`](vm_arrays.rs). Each function adds alternating values of 2 and 5 over 10,000 iterations. The subrange case passes `borrow values[1 .. 3]` from `[13, 2, 5, 17]`. Both HIR and the VM must print `35000`.

| Input | VM allocation requests | Peak extra bytes | Time per iteration (ns) |
| --- | ---: | ---: | ---: |
| By value `owned_read` | 160,071 → 120,043 | 3,668 → 3,556 | 2,418 → 2,112 |
| Borrow the whole array `borrow_read` | 340,065 → 200,041 | 5,548 → 5,372 | 4,594 → 3,725 |
| Borrow a subrange `slice_read` | 340,098 → 200,052 | 5,948 → 5,772 | 4,594 → 3,747 |

The arrows compare `37b5f053` with `e6cc2a1b` on Windows x64, Ryzen 9 5950X, Rust 1.98.0. We linked the same updated benchmark against both versions of the library. For each input, we ran three warmups and ten timed runs per version, alternating which version went first across six pairs. Times are the medians of 60 complete runs divided by 10,000. They include array setup, the call and formatting the output. Each case had a lower median in all six pairs.

Allocation counts include successful reallocations by the Rust implementation of the VM. Borrowing saves a copy of the elements. Each access also checks the index against the slice and computes its position in the original array. Reading two elements repeatedly took less time by value here. To measure the dynamic array storage required by the Cerune program, vary `--array-heap-limit` as in the [parcel example](#borrow-arrays-when-aggregating-records).

### Reusing VM call buffers

The [VM](../../src/vm.rs) takes arguments from the end of the caller’s operand stack in parameter order. On return it clears the values and initialization sites. The next call can reuse the storage for the operand stack, local variables and initialization sites. The VM keeps up to ten sets of empty buffers per execution. Each buffer can hold at most 64 entries to qualify for reuse. The largest capacities of the individual sets must add up to at most 192. The VM releases the sets at the end of execution. [Nested call measurements](calls.en.md#vm-memory-for-nested-calls) show how often the VM allocated memory and how much it kept live.

Reading a borrowed array can nest helper calls for index checks and value transfers. In `borrow_read`, keeping one set of empty buffers reduced allocation requests from 200,041 to 60,024. Keeping three brought the count to 30. Peak additional live bytes reached 5,820 with either reuse policy.

We built the same [driver](vm_arrays.rs) against `9ff33443` and the development compiler with [VM buffer reuse](https://github.com/Cerune-Lang/Cerune/commit/bf8f25732cdd659e0d091f37e22a97a111613ddc). We used Windows x64, a Ryzen 9 5950X and Rust 1.98.0 in release mode. Each process ran three warmups and ten samples per input. We alternated the first version across six pairs and took the median of all 60 samples per version. Timing starts after compilation. It covers initialization inside `vm::run`, array setup, 10,000 iterations and output formatting. Allocation counts and peak increases are medians of ten runs of a separate instrumented binary.

| Operation | Allocations | Peak increase (bytes) | VM run (ms) |
| --- | ---: | ---: | ---: |
| Pass a dynamic array by value `owned_read` | 120,043 → 22 | 3,556 → 4,115 | 21.087 → 14.705 |
| Borrow a dynamic array `borrow_read` | 200,041 → 30 | 5,372 → 5,820 | 36.842 → 25.724 |
| Borrow part of a dynamic array `slice_read` | 200,052 → 30 | 5,772 → 6,412 | 37.061 → 25.548 |
| Borrow a fixed array `fixed_borrow_read` | 200,034 → 29 | 5,088 → 5,280 | 36.823 → 25.528 |
| Borrow part of a fixed array `fixed_slice_read` | 200,045 → 27 | 5,488 → 5,552 | 36.919 → 25.616 |
| Update a dynamic array `dynamic` | 170,026 → 10,015 | 2,780 → 2,780 | 24.279 → 16.475 |

All six cases had lower median times in every pair. In the three controls that read fixed arrays directly without a function call, the allocation counts stayed the same and times changed by −1.1% to +1.0%. Retaining buffers can increase peak live bytes while reducing allocation requests. To compare how much space the Cerune program needs for dynamic arrays, vary `--array-heap-limit` as in [borrowing or copying a row](../../docs/design/collection-transform.en.md#borrowing-rows-that-contain-arrays).

#### Measuring a program from a file

Use `--program` to give the [two binaries built above](#checking-array-types-in-the-vm) a source file and its expected output. Choose a program that produces the same output for a given input. Save the expected output as UTF-8, including the final newline. From the repository root, try the [layer check](../../examples/layer_chain.ceru) with its [saved output](../../tests/fixtures/dynamic-arrays/layer-chain.stdout). Put `--route` before `--program`.

To fix the program arguments, follow the expected output file with `--` and the arguments. For example, pass `-- update 256` in the [mouse input benchmark](deque.en.md). The tool captures the arguments once before measuring. A bare `--` supplies an empty list. Omitting the separator leaves the argument source unconfigured.

```powershell
foreach ($route in 'hir', 'mir', 'ssa', 'vm') {
    Write-Output $route
    ./target/array-time.exe --route $route --program examples/layer_chain.ceru tests/fixtures/dynamic-arrays/layer-chain.stdout
    ./target/array-count.exe --route $route --program examples/layer_chain.ceru tests/fixtures/dynamic-arrays/layer-chain.stdout
}
```

Each tool checks the HIR output first and prepares the selected route once. It runs three warm-ups and takes ten samples. Each sample includes execution and the construction of the output string. MIR and SSA also validate the instructions on each run. The tool compares each result with the expected output after the measurement.

We used the same procedure to compare the two VM versions on these two applications with their original sources. Outputs matched on every run.

| Example | Allocations | Peak increase (bytes) | VM run (ms) |
| --- | ---: | ---: | ---: |
| [Quantelia numerics](https://github.com/Cerune-Lang/Quantelia/blob/f731944a7cac9e8717fbc273efacb975c3090582/examples/observable_numerics.ceru) | 173,210 → 32,130 | 42,832 → 45,904 | 45.428 → 37.570 |
| [Nerune inference](https://github.com/Cerune-Lang/Nerune/blob/3770bfb3c82c3951cf6ce9cf3380334579ed83fa/examples/mlp_inference.ceru) | 16,678 → 7,590 | 63,343 → 64,791 | 4.320 → 3.728 |

Nerune’s peak increase varied across samples, from 63,343 to 66,447 bytes before the change and from 63,527 to 67,679 bytes after it. The allocation count was constant within each version.

## Repeated reads of a string literal

The [literal example](literals.ceru) calls a function returning `byte_len("label") + 1` 20,000 times. Run `cerune project run literals --manifest Cerune.toml --allow-read .` here to check the sum of 120000.

The [measurement program](literals.rs) substitutes the requested number of ASCII bytes and checks the sum after every run. Run these commands at the repository root. Try `hir`, `mir` and `ssa` in place of `vm`, and lengths 0, 4096 and 4097 in place of 32.

```powershell
cargo build --release --locked --lib
$lib = @('--extern','cerune_lang=target/release/libcerune_lang.rlib','-L','dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/literals.rs -o target/literal-time.exe
rustc --edition 2024 -O @lib --cfg count_allocs experiments/timing/literals.rs -o target/literal-count.exe
./target/literal-time.exe vm 32
./target/literal-count.exe vm 32
```

The timing binary prints the route, literal length in bytes and elapsed nanoseconds. The counting binary prints the route, length, allocation requests and total requested bytes. A reallocation contributes its new size. Both measurements include function calls and output preparation.

### Sample on Windows x64

Rust 1.98.0, 32-byte literal. Each cell goes from the [baseline](https://github.com/Cerune-Lang/Cerune/commit/ac1dee1cb8dda93bd6dd9edf6fe6af01ef08b208) to [literal reuse](../../src/runtime/string_heap.rs). After compilation and lowering, each process ran three warmups and ten measurements. Elapsed time is the median of twenty measurements with the order reversed for the second set.

| Route | Allocation requests per run | Elapsed ms | Peak working set in KiB |
| --- | ---: | ---: | ---: |
| HIR | 100,009 → 60,012 | 36.546 → 35.102 | 6,404 → 6,336 |
| MIR | 60,097 → 20,100 | 19.691 → 17.492 | 6,396 → 6,340 |
| SSA | 100,315 → 60,318 | 25.632 → 23.976 | 6,428 → 6,384 |
| VM | 60,008 → 20,011 | 11.749 → 10.274 | 6,896 → 6,844 |

At 4,096 bytes the VM requested 86,721,497 bytes in total before and 3,846,409 after. At 4,097 bytes reuse is disabled and both versions requested 86,741,497 bytes. Peak working set includes compilation and preparation of all routes. We sampled `PeakWorkingSet64` every 10 ms and report the maximum across the timing processes. Peak working set varied between runs. The small differences here do not establish a reduction.

Each run can keep 32 candidates of up to 4,096 bytes each. An instruction's origin selects a candidate. Sharing requires an exact byte match. Replacing an entry preserves any value held by an existing variable. Strings allocated by `concat` keep their existing lifetime and are released when the last owner drops them.

## Returning captured output from the Rust API

Calls such as `ir_executor::run` return a string on success. On failure use `output()` on the error, or `vm_error().output()` for the VM, to read all preceding output. Debug formatting omits the text. The executors used to copy the entire string. They now take the [capture buffer](../../src/runtime/output.rs) and request that it release spare capacity before returning it. The CLI streams to a writer.

[The probe](capture.rs) prints 4,096 ASCII bytes and an LF per row. Run these commands at the repository root.

```powershell
cargo build --release --locked --lib
$lib = @('--extern','cerune_lang=target/release/libcerune_lang.rlib','-L','dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/capture.rs -o target/capture.exe
foreach ($n in 0,2047,2048,2049) { ./target/capture.exe $n }
```

The probe builds the expected output and all four programs before sampling. It warms up once and measures once for each combination of HIR, MIR, SSA or VM with normal completion or division by zero after printing. It checks all output bytes and compares the stop reason, node ID and source span.

`peak_live_delta` measures the largest increase in live bytes requested from the Rust allocator since entering the API. The [counters](allocations.rs) replace the old size with the new one on reallocation. Temporary storage inside the allocator and OS overhead fall outside this count. `requested` sums the full size of each new request. `returned_capacity` reports the string capacity on success.

Windows x64, Rust 1.98.0. We linked the same probe against [the previous library](https://github.com/Cerune-Lang/Cerune/commit/48c76125a74f15edf22c741a78b99b13bdc661db) and the updated library. Each range covers four routes and both outcomes.

| Rows | Output bytes | Peak additional live bytes before | Peak additional live bytes after |
| ---: | ---: | ---: | ---: |
| 2,047 | 8,386,559 | 16,782,127 | 8,405,008–8,410,064 |
| 2,048 | 8,390,656 | 16,786,224 | 8,405,008–8,410,064 |
| 2,049 | 8,394,753 | 25,180,977 | 16,795,664–16,800,720 |

Row 2,049 grew the buffer to 16,781,312 bytes. The returned string had capacity for 8,394,753 bytes. Request counts and cumulative sizes stayed the same for 2,047 and 2,049 rows. At exactly 2,048 rows the buffer was full. Each route saved one allocation request for the size of the output.

Rows marked `stream` compare each write from APIs such as `run_with_output` against the prepared bytes. Across all three row counts, `peak_live_delta` ranged from 14,352 to 19,408 bytes in both versions. Use capture when the caller needs to read the result later, or stream when it can finish checking as it goes.

We also sampled `PeakWorkingSet64` for the entire process every 5 ms over two runs per version. The highest readings were 32,276 → 24,012 KiB at 2,047 rows and 32,260 → 32,316 KiB at 2,049 rows. With the extra growth during printing, the second case showed no reduction in peak working set.

## Joining 1,000 lines

The [benchmark](string_join.ceru) prints one pair of durations per line in nanoseconds, ordered as `[concat loop, join]`. Run these commands from the repository root to compare generated C and the VM on Windows. See [timing and memory results](../../docs/design/strings.en.md) for the input and sampling method.

```sh
cerune run-vm experiments/timing/string_join.ceru
cerune emit-c experiments/timing/string_join.ceru -o target/string-join.c
clang -O2 target/string-join.c -o target/string-join.exe
./target/string-join.exe
```

## Compare 1,000 positions

The [range comparison](string_range.ceru) prepares the input, then alternates extracting each 32-byte candidate for comparison and comparing it directly. Each row reports nanoseconds for comparison after `slice` on the left and `range_equals` on the right. See the [measurements](../../docs/design/strings.en.md) for temporary storage.

```sh
cerune run-vm experiments/timing/string_range.ceru
cerune emit-c experiments/timing/string_range.ceru -o target/string-range.c
clang -O2 target/string-range.c -o target/string-range.exe
./target/string-range.exe
```

## Collect indices of rows containing 港

The [measurement program](matching_rows.rs) searches a fictional timetable for the string `港`. The `bytes` method reserves one index slot per row, converts the query and each row with `to_bytes` and calls `find` from `std:bytes`. The `select` method follows the [row search example](../../examples/matching_rows.ceru), testing each row with `contains` from `std:string::edit` and collecting indices with `positions_if` from `std:collections::select`. The `direct` loop calls `contains` directly and grows its array under the same conditions as `select`.

Run these commands from the repository root.

```powershell
cargo build --release --locked --lib
$lib = @('--extern','cerune_lang=target/release/libcerune_lang.rlib','-L','dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/matching_rows.rs -o target/matching-rows.exe
./target/matching-rows.exe
```

The `empty` case has zero rows. The other cases each have 64 rows. In `none` there are no matches, `sparse` matches indices `[3, 19, 35, 51]`, and `dense` matches every index from 0 through 63. Every run checks the full output against the expected sequence of indices.

After compilation, each of HIR, MIR, SSA and the VM runs three warmups per method and measures each method twelve times, running all six orders twice. `samples_ns` gives each duration in nanoseconds, including input array initialization and output string creation. `median_ns` gives the median. After timing, a binary search finds `min_array_bytes`, the smallest array limit in bytes that succeeds. This measures Cerune’s live dynamic array element storage, including unused reserved slots. For every positive minimum the program also checks that one byte less stops with `allocation-limit-exceeded`.

This sample run used a Rust 1.98.0 release build on Windows x86-64 with 4 matches in 64 rows.

| Executor | bytes (ms) | direct (ms) | select (ms) |
| --- | ---: | ---: | ---: |
| HIR | 37.88 | 11.22 | 11.90 |
| MIR | 24.25 | 8.02 | 9.11 |
| SSA | 40.64 | 18.68 | 20.42 |
| VM | 16.40 | 4.15 | 5.36 |

Across all four routes, the minimum array limit was 824 bytes for `bytes` and 88 for both `direct` and `select`. With no matches the limits were 824, 0 and 0 bytes respectively. With 64 matches they were 1,048, 1,024 and 1,024 bytes. Comparing `direct` to `select` holds the search and array growth rules constant while changing how the predicate is called.

To try the generated programs, export the four-match case into a new directory.

```powershell
./target/matching-rows.exe --export target/rows
```

Try `target/rows/direct.ceru` and `target/rows/select.ceru` with the same target. `--array-heap-limit 88` yields `[3, 19, 35, 51]`. At 87 both stop with `allocation-limit-exceeded` before printing. Look for `positions` in the body of `direct` and in the standard module called by `select`.

On Windows x64 we emitted and linked the programs before timing, warmed up each method three times and took ten measurements per method, alternating which one ran first. The medians below include process startup and exit. WAT includes Node.js and host initialization. Other tests ran concurrently, so small differences do not establish a ranking.

| Toolchain | direct (ms) | select (ms) |
| --- | ---: | ---: |
| C · Clang 22.1.8 | 19.50 | 20.07 |
| LLVM · Clang 22.1.8 | 20.55 | 21.44 |
| QBE 1.3 · amd64_win | 19.69 | 19.97 |
| WAT · WABT 1.0.39 · Node.js 26.8.1 | 77.65 | 77.96 |
| Native · MIR | 19.88 | 20.45 |
| Native · SSA | 20.95 | 19.56 |

For Native, we linked Cerune's x64 COFF object with Clang 22.1.8 and timed the packaged executable. In both the default and `--ssa` builds, functions reachable from `main` contained 57 `Call` sites for `direct` and 72 for `select`. These are instruction sites in LIR. How often they execute depends on the input. The distributed executable, object and LIR matched the build outputs.

## Borrow arrays when aggregating records

[Five boxes](../../examples/parcel_columns.ceru) weigh 1,650 g including the crate. Check that passing records by value to `fold` and borrowing them with `fold_rows` give the same three lines of output, then find the minimum array limit for each. Build `matching-rows.exe` using the [timetable instructions](#collect-indices-of-rows-containing-港) and run this from the repository root.

```powershell
$source = Get-Content -Raw -Encoding utf8 examples/parcel_columns.ceru
$owned = $source.Replace('borrow batch: Batch', 'batch: Batch').Replace('fold_rows(', 'fold(')
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("parcel-" + [guid]::NewGuid() + ".ceru")
try {
    [IO.File]::WriteAllText($tmp, $owned)
    ./target/matching-rows.exe --compare $tmp examples/parcel_columns.ceru
} finally {
    Remove-Item -LiteralPath $tmp
}
```

On HIR, MIR, SSA and VM, `min_array_bytes` was 56 for `before` and 40 for `after`. The five input weights take 40 bytes. Passing a record by value also holds a copy of up to two weights at a time, another 16 bytes. The [generated program tests](../../tests/dynamic_arrays.rs) check that a 55-byte limit stops the copy in `fold` and a 39-byte limit stops at the last `array_copy` while preparing the input.

## Borrowing the array in a search query

[Product recall](../../examples/recall.ceru) searches three parcels for product 110 or 305. The first matching index is 1 and the last is 2. How much time and live array storage does it take to copy the list of affected products for each comparison?

Build `matching-rows.exe` using the [timetable instructions](#collect-indices-of-rows-containing-港). Run the following at the repository root. The temporary version passes the query by value to both the search and its predicate.

```powershell
$source = Get-Content -Raw -Encoding utf8 examples/recall.ceru
$value = $source.Replace('borrow recall: Recall', 'recall: Recall').Replace('_with(borrow parcels, borrow recall,', '_by(borrow parcels, recall,')
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("recall-" + [guid]::NewGuid() + ".ceru")
try {
    [IO.File]::WriteAllText($tmp, $value)
    ./target/matching-rows.exe --compare $tmp examples/recall.ceru
} finally {
    Remove-Item -LiteralPath $tmp
}
```

On Windows x64 with a Ryzen 9 5950X and a Rust 1.98.0 release build, we alternated the order, warmed up each version three times and took the median of 12 runs each. Times include input creation, both searches and output string construction. Compilation and result checks run outside the timer.

| Route | By value (µs) | Borrowed (µs) |
| --- | ---: | ---: |
| HIR | 595.50 | 507.95 |
| MIR | 732.05 | 630.85 |
| SSA | 2,339.10 | 1,952.60 |
| VM | 236.45 | 201.95 |

On all four routes, the minimum `--array-heap-limit` was 88 bytes by value and 56 bytes with a borrowed query. Passing the two `i64` codes by value costs 16 bytes for the search and another 16 for the active predicate. At 87 bytes, the value version stops at `query` as it calls the predicate. At 55 bytes, the borrowed version stops earlier at `array_copy([110, 305])` while creating the recall list. The limit counts dynamic array storage as measured by Cerune. Timing depends on this input and machine.

## Comparing diff searches in Repolarium

We measured the time and array storage needed to search a diff and move between matches before and after [Repolarium #18](https://github.com/Cerune-Lang/Repolarium/pull/18). The [earlier implementation](https://github.com/Cerune-Lang/Repolarium/blob/ae17b666408fb1ae5c7fcb3a880c1bd5a73a7ea5/src/review.ceru#L43-L59) of `review::search` converts the query and each candidate line to byte arrays with `to_bytes` and searches with `find`. The [updated implementation](https://github.com/Cerune-Lang/Repolarium/blob/666a23326d156bdf32b0c305784cb813340c450e/src/review.ceru#L44-L50) checks each line with `contains` and collects matching indices with `positions_if`.

Each version loads its own `src/review.ceru` and `src/git.ceru`. Both use the [same test program](https://github.com/Cerune-Lang/Repolarium/blob/666a23326d156bdf32b0c305784cb813340c450e/tests/review_search.ceru) from the updated version. It supplies a fictional diff and a list of names.

```cerune
lines: = ["skip", "+ 港と港", "港", "さいご", "a\0港", "- 港", "outside 港"];
names: = ["café", "café", "CAFÉ", "café.ceru"];
```

Each output line gives the search field ID, the matching row indices and the index of the selected match. Both kinds of index start at zero. HIR, MIR, SSA and the VM produced the same nine lines for both versions.

```text
(41, [0, 1, 3, 4], 0)
(41, [0, 1, 3, 4], 3)
(41, [0, 1, 3, 4], 0)
(42, [4], 0)
(41, [], -1)
(42, [], 0)
(42, [], 0)
(41, [0, 3], 0)
(41, [0, 1, 3, 4], 0)
```

- Lines 1–3 show a search for `港` in `lines[1 .. 6]`, followed by a step back and a step forward. The line `+ 港と港` counts once. The matches are `[0, 1, 3, 4]` relative to the slice. The selection wraps from 0 to 3 and back to 0.
- Lines 4–7 come from searching all rows for `"\0港"`, clearing the query, searching for `空` and searching the empty slice `lines[1 .. 1]` for `港`. Clearing the query sets the selection to `-1`. Searching with no matches gives `0`.
- Line 8 searches `names` for `é`. Rows 0 and 3 match. Row 1 uses `e` followed by the combining accent `U+0301` and row 2 uses uppercase `É`. Line 9 prints the original search result again.

### Reproduce the comparison

From the Cerune repository root, build `target/matching-rows.exe` as in the [previous section](#collect-indices-of-rows-containing-港). With no arguments it measures the 48 combinations of four timetable inputs, three methods and four executors. With `--compare` it takes the two entry files in order, earlier version first. Have the `cerune` command available and use a Repolarium clone containing both commits. Set the clone path on the first line. These PowerShell commands extract both versions into a temporary directory.

```powershell
$repo = (Resolve-Path ../Repolarium).Path
$old = 'ae17b666408fb1ae5c7fcb3a880c1bd5a73a7ea5'
$new = '666a23326d156bdf32b0c305784cb813340c450e'
$dir = Join-Path ([IO.Path]::GetTempPath()) ("review-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $dir | Out-Null
git -C $repo archive --format=zip --output="$dir/before.zip" $old src/git.ceru src/review.ceru
git -C $repo archive --format=zip --output="$dir/after.zip" $new src tests Cerune.toml Cerune.test.toml
Expand-Archive -LiteralPath "$dir/before.zip" -DestinationPath "$dir/before"
Expand-Archive -LiteralPath "$dir/after.zip" -DestinationPath "$dir/after"
New-Item -ItemType Directory -Path "$dir/before/tests" | Out-Null
Copy-Item -LiteralPath "$dir/after/tests/review_search.ceru" -Destination "$dir/before/tests/"

cerune project test --manifest "$dir/after/Cerune.toml" --tests "$dir/after/Cerune.test.toml" --allow-read "$dir/after" --target review-search
if ($LASTEXITCODE -ne 0) { throw 'review-search' }
./target/matching-rows.exe --compare "$dir/before/tests/review_search.ceru" "$dir/after/tests/review_search.ceru"
```

The `cerune project test` command checks the updated output and stop location against [Repolarium’s expected results](https://github.com/Cerune-Lang/Repolarium/blob/666a23326d156bdf32b0c305784cb813340c450e/Cerune.test.toml#L18-L33). A dynamic array limit of 128 bytes allows all nine lines. At 127 bytes, the program prints the first line and stops with `allocation-limit-exceeded` at [`result.rows` in `report`](https://github.com/Cerune-Lang/Repolarium/blob/666a23326d156bdf32b0c305784cb813340c450e/tests/review_search.ceru#L4) on line 4, column 26.

The [`--compare` mode](matching_rows.rs) checks each run against the nine lines produced by the earlier version on HIR. We used a Windows x64 release build with `rustc -O`. After compiling both programs, we warmed up each version three times per executor and measured twelve runs each, alternating which version went first. The medians cover the entire test program, including input initialization and output formatting. Compilation, output checks and the search for the minimum array limit happen outside the timed runs.

| Executor | Before (ms) | After (ms) |
| --- | ---: | ---: |
| HIR | 6.97410 | 3.54925 |
| MIR | 13.85315 | 12.30800 |
| SSA | 50.91185 | 49.94160 |
| VM | 3.17280 | 1.48605 |

On all four executors the minimum dynamic array limit dropped from 328 bytes to 128. Other builds were running concurrently, so these times describe one run on this input and machine.

## Read eight inventory changes as integers

The [benchmark](integer_fields.ceru) records the byte positions of the commas after a warehouse name and its stock changes. Both `check` and `measure` first compare each field's result from [`slice`](../../src/standard/string.ceru) followed by [`parse_i64`](../../src/standard/num.ceru) with the result from [`std:num::range::parse_i64`](../../src/standard/num_range.ceru) on the original line.

```text
東京,12,-4,7,,9x,9223372036854775808,-3,0015
```

Five entries sum to 27. The empty field and `9x` have invalid syntax. The 19-digit number exceeds the maximum `i64` value. Parsing continues after each error. Run the following commands in `experiments/timing`.

```sh
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --case integer-fields
cerune run-vm integer_fields.ceru --array-heap-limit 0 --string-heap-limit 0
cerune run-vm integer_fields.ceru --array-heap-limit 152 --string-heap-limit 19 -- check
cerune run-vm integer_fields.ceru -- measure
```

With no arguments the program reads the original line directly. Both that run and `check` print `{total: 27, invalid: 2, outside: 1}`. Extracting the longest field needs 152 bytes for the temporary array and 19 bytes for the string. On all four routes below, reducing either limit in the `check` command by one byte caused `allocation-limit-exceeded` inside `slice`.

Each timed batch reads the same row 32 times for a total of 256 fields. The `measure` mode alternates which method runs first. After three warmups per method it prints nine pairs of nanosecond durations in the order `[slice then parse, parse in place]`. Locating the commas and checking the results take place outside the timed intervals. The table gives each column's median from a Windows x64 run of `target/debug/cerune.exe`.

| Route | Slice then parse (ms) | Parse in place (ms) |
| --- | ---: | ---: |
| HIR | 542.02 | 330.91 |
| MIR | 194.51 | 119.71 |
| SSA | 258.65 | 157.11 |
| VM | 138.12 | 79.57 |

To measure the other routes, use `cerune run integer_fields.ceru -- measure`, `cerune run-mir integer_fields.ceru -- measure` or `cerune run-mir integer_fields.ceru --ssa -- measure`. The whole-string parser validates the syntax before accumulating the value. The range parser does both in one loop. The times include this difference as well as the cost of extracting the field. Changing the row length or the proportion of invalid fields can change how many bytes each method reads.

## Reading 64 symbols in name order

When writing an object file, SASHIMI uses the original symbol numbers to resolve references and scans the numbers in name order to detect duplicates. The [benchmark](symbol_order.ceru) compares insertion sort with [`stable_indices_by`](../../src/standard/collections_sort.ceru). Both sort the input indices by comparing the UTF-8 bytes of the names with [`order::less`](../../src/standard/string_order.ceru).

Each of the 32 names starts with `cerune_origin_mir_main_bb` and ends in a number from 100 through 131. Each name occurs twice. The `check` run verifies all 64 indices from each method and prints the two input positions for the name ending in 100. Indices start at zero. For equal names, the earlier occurrence comes first.

| Input | Suffixes in input order | `check` output |
| --- | --- | --- |
| Two descending runs | 131, 130, …, 100, 131, 130, …, 100 | `[31, 63]` |
| Sorted | 100, 100, 101, 101, …, 131, 131 | `[0, 1]` |

Run the installed Cerune v0.13.0 compiler from the repository root on Windows x64. Choose a new output directory for the Native build. The VM timings below used a debug build. To use the same build type, replace the first line with `$cerune = '.\target\debug\cerune.exe'`.

```powershell
$cerune = (Get-Command cerune.exe -CommandType Application).Source
& $cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --case symbol-order
& $cerune run-vm experiments/timing/symbol_order.ceru -- check
& $cerune run-vm experiments/timing/symbol_order.ceru
$clang = (Get-Command clang.exe).Source
& $cerune build native experiments/timing/symbol_order.ceru --target x86_64-pc-windows-msvc --linker $clang -o target/symbol-order
.\target\symbol-order\program.exe
```

With no arguments, the program warms up each method three times on each input and then measures ten pairs, alternating which method runs first. Each pair reports `[insertion, stable_indices_by]` in nanoseconds per 64 symbols. Input preparation and verification of all indices take place outside the timed intervals. The table gives median times and the number of calls to `less` per sort.

| Input | Method | Comparisons | Debug VM (ms) | Native (µs) |
| --- | --- | ---: | ---: | ---: |
| Two descending runs | Insertion sort | 1,520 | 1,302.14 | 1,505.85 |
| Two descending runs | `stable_indices_by` | 223 | 227.66 | 246.90 |
| Sorted | Insertion sort | 63 | 68.10 | 69.40 |
| Sorted | `stable_indices_by` | 192 | 209.07 | 206.15 |

On descending runs, insertion sort compares each new name with earlier names until it finds the insertion point. On sorted input, one comparison with the preceding name suffices. The measured version of `stable_indices_by` started with runs of one index and merged adjacent runs in six passes.

To count comparisons, record a [trace](../../docs/design/observability.en.md) of `check` in a new file. The following commands print the number of calls to `less` during each `batch` in table order. The final `complete` confirms that the trace covers the entire run.

```powershell
$tracePath = 'target/symbol-order.jsonl'
& $cerune run-vm experiments/timing/symbol_order.ceru --trace $tracePath --trace-event-limit 200000 --trace-byte-limit 33554432 -- check
$events = Select-String -LiteralPath $tracePath -Pattern '_batch"|_less"|"event":"end"' |
    ForEach-Object { $_.Line | ConvertFrom-Json }
foreach ($e in $events) {
    if ($e.function -like '*_batch' -and $e.event -eq 'call') { $count = 0 }
    if ($e.function -like '*_less' -and $e.event -eq 'call') { $count++ }
    if ($e.function -like '*_batch' -and $e.event -eq 'return') { $count }
    if ($e.event -eq 'end') { $e.status }
}
```

### Check the object files produced by SASHIMI

In [SASHIMI 3da39eb](https://github.com/Cerune-Lang/Sashimi/tree/3da39eb), `object-pair` sorts four symbols for the caller and two for the provider in each of ELF64 and COFF. In the original `cerune/object.ceru`, `by_name` merges runs of indices and `before` compares names.

Start with two copies of that revision. In one copy, add these imports and replace `before` and `by_name` with `compare_symbols`. In `emit`, change `by_name(borrow symbols)` to `sort::stable_indices_by(borrow symbols, fn compare_symbols)`.

```cerune
import "std:collections::sort" as sort;
import "std:string::order" as name_order;

fn compare_symbols(a: Symbol, b: Symbol) -> bool {
    return name_order::less(a.name, b.name);
}
```

Check that `cerune --version` prints `cerune 0.13.0`, then run `bash scripts/check-object-pair.sh --images` from each root. The script checks HIR, MIR, SSA, VM and replays of saved IR and VM for each copy. Use `cmp` to compare the HIR outputs across copies as well. All routes produced byte-for-byte matches for `first.o`, `second.o`, `first.obj` and `second.obj`. With the standard modules, HIR and the replays of IR 70 and VM 63 produced identical 174,795-byte traces.

The table totals all four sorts. Count calls to `before` or `compare_symbols` in the trace to get the number of comparisons.

| Method | Name comparisons | String byte reads | Full index array copies | Array allocations | Total allocated |
| --- | ---: | ---: | ---: | ---: | ---: |
| `by_name` | 10 | 96 | 10 | 18 | 448 B |
| `stable_indices_by` | 10 | 76 | 4 | 12 | 256 B |

For the remaining columns, save the output of `cerune emit-c cerune/object_pair.ceru --target x86_64-pc-windows-msvc` as `pair.c` on Windows x64. Add counters for calls to `cerune_string_byte_at` and for the number and size of additions to `cerune_array_live_bytes` during each sort. Count full copies when the allocation's `origin` points to `next` or `order`. Build with `clang -std=c11 -O0 pair.c -o pair.exe -lshell32 -ladvapi32`, create an empty `out` directory and run `./pair.exe --cerune-runtime-v1 --file-root out --`.

The original copies the whole array at each merge pass with `order = next`. The standard function buffers only the left run and copies the whole array once per return, four times in total. Peak live array storage for the whole program was 21,776 B in both runs.

## Processing notifications in arrival order

The [benchmark](fifo_notifications.ceru) receives 256 notification IDs starting with 1, 74, 147, … and processes them first with 32 slots, then with 128. When the array fills up, it processes the oldest ID and retries the same arrival. After the last insertion, it drains the queue.

`shift` moves the remaining IDs one place to the left after each removal. With `std:collections::fifo`, the program writes to the slot selected by `plan_push` or reads from the slot selected by `plan_pop` before assigning `next` to the cursor.

Run these commands from the repository root. The `check` case verifies the complete delivery order and retry count for both methods. It prints `[IDs processed, retries on a full queue]`, giving `[256, 224]` for 32 slots and `[256, 128]` for 128.

```sh
cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --case fifo-notifications
cerune run-vm experiments/timing/fifo_notifications.ceru
```

With no arguments, the program warms up each method three times and measures ten pairs, alternating which method goes first. Each row reports `[shift, fifo]` in nanoseconds per 256 IDs. The times include allocating the slots and recording the processed IDs. Preparing the input and verifying the results take place outside the timed intervals.

On Windows x64 we used a debug build of the development compiler available at the time for the VM and the following commands for Native. Choose a new output directory.

```powershell
$clang = (Get-Command clang.exe).Source
cerune build native experiments/timing/fifo_notifications.ceru --target x86_64-pc-windows-msvc --linker $clang -o target/fifo-notifications
.\target\fifo-notifications\program.exe
```

| Slots | IDs shifted | VM shift (ms) | VM FIFO (ms) | Native shift (µs) | Native FIFO (µs) |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 7,440 | 163.12 | 97.57 | 239.25 | 296.20 |
| 128 | 24,384 | 495.66 | 93.50 | 626.50 | 270.65 |

Times are medians of ten runs. Native ran faster with shifting at 32 slots and with FIFO at 128. The VM ran faster with FIFO at both sizes. The move count sums the number of IDs left after each removal. FIFO advances the read position while the remaining IDs stay in their slots.

## Summing the weights of 32 shipments

The [timing program](parcel_totals.ceru) uses the three batches in the [parcel example](../../docs/design/collection-transform.en.md) for each shipment. The `for` loop adds each weight directly to the running total. `map` saves the weights in an array, then `fold` reads it. Both paths yield 1,650 g per shipment and 52,800 g for 32 shipments.

Run these commands from the repository root. The tests use `check` to compare the totals and `loop` to run the loop with a zero-byte array budget. A third test supplies fixed clock readings to verify column order as the methods take turns running first.

```sh
cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --target parcel-totals
cerune run-vm experiments/timing/parcel_totals.ceru
```

With no arguments, the program warms up each method three times, then measures ten pairs. Each row shows nanoseconds per 32 shipments, with the loop on the left and `map` plus `fold` on the right. Preparing the input, checking totals and printing take place outside the timed intervals.

We used a debug build of the development VM on a Ryzen 9 5950X running Windows x64. For Native we used the following commands with Clang 22.1.8 as the linker. Choose a fresh output directory.

```powershell
$clang = (Get-Command clang.exe).Source
cerune build native experiments/timing/parcel_totals.ceru --target x86_64-pc-windows-msvc --linker $clang -o target/parcel-totals
.\target\parcel-totals\program.exe
```

| Median per 32 shipments | Loop | `map` plus `fold` |
| --- | ---: | ---: |
| VM | 4.976 ms | 14.486 ms |
| Native | 16.05 µs | 50.05 µs |

For this input, the loop computed the total faster with one pass over the three batches and a zero-byte dynamic array budget. Saving the weights takes three conversion calls and three addition calls per shipment. While `map` returns its result, the three `i64` values occupy 24 bytes and their copy occupies another 24, for a total of 48 bytes. The times include reserving and copying this storage.

## Compare call times as the row count grows

[`call-counts`](call_counts.ceru) borrows one layer at a time and checks it with `connect`. It varies the number of rows and compares three ways to call `connect`. The first loop calls it directly, the second uses `invoke` and the third passes `fn connect` to `try_fold_rows`. Run these commands from the repository root.

```sh
cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --target call-counts
cerune project run call-counts --manifest experiments/timing/Cerune.toml --allow-read experiments/timing --route vm -- check
cerune run-vm experiments/timing/call_counts.ceru
```

`project test` uses fixed clock readings to check output order on all four routes. It also checks where each route stops when it runs out of readings or array space. `-- check` runs the four-row case with the real clock and prints `all checks passed` when the results agree. The last command measures each row count. See [measurement order and how to read the results](calls.en.md).

## Ending a scan of borrowed records at the first error

The [layer example](layer_checks.ceru) compares a loop calling `connect` directly with passing `fn connect` to `try_fold_rows`. Both borrow each layer and return the first `Err` from `connect`. The [by-value example](../../docs/design/collection-transform.en.md#borrowing-rows-that-contain-arrays) shows the cost of copying the arrays in a record.

Checking the last two layers gives a valid chain of widths 2 → 3 → 1 with 13 parameters. Starting at the first of the four layers, layer 0 has three outputs and layer 1 expects four inputs. The check stops at index 1. Repeating this pair of checks 32 times gives `(416, 32)` for the sum of the parameter counts and the sum of the error indices. An array limit of 216 bytes for 27 `f64` values suffices for both methods.

```sh
cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --target layer-checks
cerune run-vm experiments/timing/layer_checks.ceru
```

`project test` checks the totals and column order on four executors. With the supplied clock readings the program prints `[1, 2]` even as it alternates which method runs first. The `run-vm` command uses a live clock. The columns still show the loop first and `try_fold_rows` second, in nanoseconds per 32 pairs.

To compare with a Native executable on Windows x64, choose a new output directory.

```powershell
$clang = (Get-Command clang.exe).Source
cerune build native experiments/timing/layer_checks.ceru --target x86_64-pc-windows-msvc --linker $clang -o target/layer-checks
.\target\layer-checks\program.exe
```

We used a Ryzen 9 5950X running Windows x64, a release build of the development compiler and Clang 22.1.8 to link the Native executable. Each process ran three warmups followed by ten samples per method. The program prepared its input before timing and compared both totals afterwards. We launched each route six times, reversing the route order on alternate rounds, and took the median of 60 samples per method.

| Time per 32 pairs | Loop | `try_fold_rows` |
| --- | ---: | ---: |
| HIR | 6.610 ms | 7.863 ms |
| MIR | 4.640 ms | 5.538 ms |
| SSA | 5.685 ms | 6.809 ms |
| VM | 2.127 ms | 2.694 ms |
| Native | 40.60 µs | 46.35 µs |

For this input, the loop had the lower median in all six rounds on each route. `try_fold_rows` lets multiple checks share the code that visits records in order and returns the first `Err`. For repeated short checks, include the cost of calling through a function value in your comparison.

## Record stock changes and look up warehouses

The [measurement](stock_lookup.ceru) uses the six rows from the [stock example](../../examples/lookup_field.ceru), already sorted by warehouse number. It looks up warehouses 4, 10, 11 and 12 in that order and checks the answers against `[true, true, false, true]` every time. The `rows` and `map` cases also check counts and net changes. Warehouse 11 has no records. The two movements for warehouse 12 add up to zero.

Run the development build from the repository root.

```sh
cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --target stock-lookup
cerune run-vm experiments/timing/stock_lookup.ceru
cerune run-vm experiments/timing/stock_lookup.ceru --array-heap-limit 288 --clock-samples-ns 0,3,8 -- map
```

With no arguments, the program warms up each method three times and takes ten samples, reversing the order on each round. Each line gives two arrays in nanoseconds, first for recording six rows and then for looking up four warehouses. Both arrays follow the row order in the table. Input preparation, verification and printing happen outside the timed intervals.

We used a debug build of the development VM on a Ryzen 9 5950X running Windows x64. Each time is the median of ten samples.

| Argument | How the method records and finds data | Six writes (ms) | Four queries (ms) | Minimum dynamic array limit (bytes) |
| --- | --- | ---: | ---: | ---: |
| `rows` | Append IDs and changes to two columns and sum the range found by `equal_range` | 0.243 | 1.332 | 96 |
| `map` | Update counts and totals in a `Map` and read them with `get` | 2.826 | 0.700 | 288 |
| `ids` | Append IDs and check the position returned by `lower_bound` | 0.159 | 0.645 | 48 |
| `set` | Add IDs to a `Set` and check membership with `contains` | 1.718 | 0.665 | 96 |

All four methods start with fresh storage and process the six rows in order. The arrays reserve six slots per column and use the sorted input for binary search. To see how borrowing the original fixed arrays works with a zero-byte dynamic array budget, run `cerune run-vm examples/lookup_field.ceru --array-heap-limit 0`.

The `rows` case sums the changes at lookup time. The `map` case updates the total on each insertion. In this build, `Map` and `Set` search from the start. Both cases set a limit of six distinct IDs and verify after timing that three remain.

The last command runs `map` alone. The clock readings 0, 3 and 8 produce `[3, 5]`. The last column shows the smallest `--array-heap-limit` that lets each method run on its own. This counts dynamic array elements held at the same time, including reserved slots and temporary copies. Reducing each limit by one byte stops execution with `allocation-limit-exceeded`.

For example, during the last update to warehouse 12, a `map` with three entries takes 72 bytes. The previous map, the result of `try_insert`, the `next` value extracted from `Ok`, and the destination of `stock = next` briefly coexist, bringing the total to 288 bytes.

## Verify batch insertion with Whitebase

The [measurement program](whitebase_index.rs) starts with [six stock movements](../../examples/inventory/stock.ceru). A map keeps the latest row per warehouse. A set keeps the IDs. Their order of first appearance is `[10, 4, 12]` and the latest changes are `[8, 1, -2]`. Warehouse 10 has a [net change](../../docs/design/inventory-paradigms.en.md) of +9 and a final delivery of +8.

Each new group of six shifts the IDs up by 20. Set `limit` to the number of warehouses. On the left of each arrow, the program replaces the collection with the result of `try_insert` after each row. On the right it calls `try_index_by` for the [map](../../src/standard/collections_map.ceru) or `try_collect` for the [set](../../src/standard/collections_set.ceru) once per batch.

| Collection | Input rows | Warehouses | VM run (ms) | Minimum array limit (bytes) | Elements initialized |
| --- | ---: | ---: | ---: | ---: | ---: |
| `Map` | 6 | 3 | 0.561 → 0.341 | 288 → 144 | 54 → 9 |
| `Map` | 24 | 12 | 4.319 → 2.460 | 1,152 → 576 | 594 → 36 |
| `Map` | 96 | 48 | 43.652 → 23.344 | 4,608 → 2,304 | 8,424 → 144 |
| `Set` | 6 | 3 | 0.589 → 0.436 | 96 → 48 | 45 → 9 |
| `Set` | 24 | 12 | 3.644 → 2.431 | 384 → 192 | 504 → 36 |
| `Set` | 96 | 48 | 27.933 → 18.594 | 1,536 → 768 | 7,200 → 144 |

For 96 rows, the batch can reserve space for 48 warehouses up front. Repeated insertion copies the collection on each update. Both batch operations still scan IDs from the start to find a match. After timing, the [VM measurement code](vm_array_cost.rs) counts executions of `array.initialize-next`. This includes appends and copies and excludes overwriting stored rows. Reducing each minimum array limit by one byte triggers `allocation-limit-exceeded`.

The program first checks every output row in order on HIR and the VM, including the key and both fields of each stored movement. It then passes the numeric columns of VM output to `run_sum_f64` in [Whitebase Runner](https://github.com/Hokutaka/Whitebase/blob/1e35e0823f6bb082253eb6de9b7e09368504210c/crates/compute/whitebase-runner/src/runner.rs). `RustScalar` and `RustSimd` agreed at zero tolerance. For 6, 24 and 96 rows, the sums of IDs were 26, 464 and 7,616 in both collections. The sums of the latest changes in the map were 7, 28 and 112.

We used an optimized build on Windows x64 with a Ryzen 9 5950X and Rust 1.98.0. After three warm-ups, we reversed the order each round and took medians of ten samples per method. Each time covers a Cerune VM run, including constructing the input array, building the collection and formatting the output. Compilation, output checks and the Whitebase calculations take place outside the timer. With other builds active, a second run on 96 rows gave 31.777 → 17.002 ms for the map and 37.600 → 26.265 ms for the set. Both runs gave identical minimum array limits and initialization counts.

Follow the [Whitebase setup guide](https://github.com/Hokutaka/Whitebase/blob/1e35e0823f6bb082253eb6de9b7e09368504210c/CONTRIBUTING.en.md) for Windows x64. Run these PowerShell commands at the Cerune repository root, adjusting the path to Whitebase on the first line. We reused compiled copies of Runner and Core for these measurements.

```powershell
$whitebase = (Resolve-Path ../../Whitebase).Path
$release = "$whitebase/target/release"
& "$whitebase/scripts/ops.bat" c-api-release-build
cargo build --manifest-path "$whitebase/Cargo.toml" --locked --release -j1 -p whitebase-runner -p whitebase-core
cargo build --locked --release --lib -j1
$win = (Get-ChildItem -Path "$HOME/.cargo/registry/src/*/windows_x86_64_msvc-*/lib/windows.0.52.0.lib" | Select-Object -First 1).DirectoryName
$lib = @('--extern', 'cerune_lang=target/release/libcerune_lang.rlib', '-L', 'dependency=target/release/deps')
$wb = @(
    '--extern', "whitebase_runner=$release/libwhitebase_runner.rlib",
    '--extern', "whitebase_core=$release/libwhitebase_core.rlib",
    '-L', "dependency=$release/deps",
    '-L', "native=$whitebase/native/Whitebase.Cpp/x64/Release",
    '-L', "native=$win"
)
rustc --edition 2024 -O @lib @wb -C link-arg=/LTCG experiments/timing/whitebase_index.rs -o target/whitebase-index.exe
./target/whitebase-index.exe
```

## Look up each warehouse four times

The [measurement program](hash_lookup.rs) uses 1, 4 or 16 groups of the six movements in the batch example above. Adding 20 to the IDs in each successive group creates tables with 3, 12 and 48 warehouses. The first group queries IDs 4, 10, 11 and 12 in that order. Four passes over all groups give 16, 64 and 256 queries respectively.

| Method | How the program builds and searches the table |
| --- | --- |
| `linear` | Build with `map::try_index_by`. Start each `map::get` at the first key. |
| `spread` | Build with `hash::try_index_by`. Start each `hash::get` at the slot chosen for the ID. In the first group, IDs 10, 12 and 4 occupy slots 0, 2 and 4. The search for ID 11 ends at empty slot 1. |
| `collision` | Keep the same number of keys and slots and set every hash to zero. Search consecutive slots starting at slot 0. |

For these particular IDs, `spread` avoids collisions using `(id / 20) * 6 + id % 5`. Here `/` gives the integer quotient and `%` gives the remainder. The `collision` case applies a bitwise AND with zero to the same calculation. With other data, the number of collisions depends on the IDs and the hash function.

Run these commands at the repository root.

```powershell
cargo build --release --locked --lib
$lib = @('--extern', 'cerune_lang=target/release/libcerune_lang.rlib', '-L', 'dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/hash_lookup.rs -o target/hash-lookup.exe
./target/hash-lookup.exe
```

The program checks insertion order, each key and the warehouse ID in its row, the latest change and every query result on HIR and the VM. The first group has keys `[10, 4, 12]` in that order and latest changes `[8, 1, -2]`. ID 11 is absent.

- `build_ns` covers preparing the key functions for the hash cases, inserting all rows and extracting the table from `Ok`. The `lookup_ns` interval covers four passes and storing the answers in a fixed array. After three warm-ups per method, the VM runs all six orderings twice. Each time is the median of twelve samples in nanoseconds. Preparing the input and answer arrays, printing and checking results happen outside the timed intervals.
- `min_array_bytes` is the smallest dynamic array budget that lets the program finish. This includes reserved space and temporary copies. After timing, the [array measurement code](vm_array_cost.rs) checks that reducing the budget by one byte stops execution.
- `initialized_slots` counts executions of `array.initialize-next`. This includes filling vacant slots with `-1`, appending elements and copying arrays. Updating a stored row uses a regular assignment.
- `build_collisions` and `lookup_collisions` count comparisons of unequal IDs by the equality function `same` during insertion and lookup. The program runs the two hash cases again after timing to collect these counts.

For example, when building the first group in the `collision` case, the six rows pass 0, 1, 2, 0, 2 and 0 other IDs. This predicts five collisions. Queries for 4, 10, 11 and 12 pass 1, 0, 3 and 2 other IDs, giving 24 collisions over four passes. The program checks the observed counts against these predictions for every input size.

### Build and lookup times on the VM

These sample medians come from a v0.14.0 development build compiled with `--release` on Windows x86-64. Each timing cell shows the build time followed by the time for all lookups, in milliseconds. The last column shows the minimum array limit for linear search followed by the limit for either hash table.

| Warehouses | Lookups | Linear (ms) | No collisions (ms) | One starting slot (ms) | Arrays (B) |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 3 | 16 | 0.220 / 0.648 | 0.357 / 1.056 | 0.430 / 1.432 | 144 / 240 |
| 12 | 64 | 1.438 / 4.751 | 1.252 / 4.134 | 3.188 / 11.215 | 576 / 960 |
| 48 | 256 | 16.867 / 57.304 | 5.115 / 17.820 | 40.933 / 144.502 | 2,304 / 3,840 |

Linear search was fastest with three keys. At 48 keys, the [hash table](../../docs/design/collection-hash.en.md) with distinct starting slots was fastest. Starting at the same slot for all 48 keys caused 7,584 comparisons between different numbers during lookup. When choosing a table, measure with the number and distribution of keys you expect to use.

## Match exported functions by name in Paletta

[Paletta’s `compare` at f560b836](https://github.com/Cerune-Lang/Paletta/blob/f560b83608a7ab8b92efd65053bbd990d7dedb69/lib/exports.ceru#L155-L188) searches the WAT list from the beginning for each Native export. Each name is queried once, with at most 32 exports. Cerune added `std:collections::hash` after the v0.13.0 release, so we limited the changes to test copies.

Prepare three copies of this commit. Keep the first unchanged. In `lib/exports.ceru` in the other two, import `std:collections::hash` as `hash` and define `key_of` to return the `name` of a `Function`. After checking that the lists have equal lengths, extract `by_name` from the `Ok` result of this call.

```ceru
hash::try_index_by(borrow right, fn key_of, hash::string_keys(), 32)
```

Change the second parameter of `check` to `borrow others: hash::HashMap<string, Function>` and pass `borrow by_name`. Take row `b` from `Some` in `hash::get(borrow others, a.name)` and return `"name"` for `None`. In the third copy use `hash::keys(fn zero, fn same)` in place of `hash::string_keys()`. Have `zero` return `0u64` and `same` compare strings with `==`.

Run the [registered tests](https://github.com/Cerune-Lang/Paletta/blob/f560b83608a7ab8b92efd65053bbd990d7dedb69/Cerune.test.toml#L82-L98) at the root of each copy.

```sh
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --case exports
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --case export-cases
```

On Windows x64, the v0.14.0 development compiler built with `--release` passed all 24 runs within the ten-second limit per run. We tested three methods, two cases and four routes (HIR, MIR, SSA and VM). In an earlier debug build, the original `export-cases` timed out on HIR after ten seconds.

For the 32-row test, give [`tests/exports.ceru`](https://github.com/Cerune-Lang/Paletta/blob/f560b83608a7ab8b92efd65053bbd990d7dedb69/tests/exports.ceru) two lines of JSON, Native first and WAT second. List `step_00` through `step_31` in Native order and reverse them for WAT. For suffix `i`, both lists use `function` number `3*i+1` and byte range `[16+12*i, 23+12*i)` in file 1. Even suffixes take zero arguments and odd ones take one `f64`. All functions return `i32`. Assign `wrapper` names in WAT row order starting at `cerune_export_0`. Running `cerune run-vm tests/exports.ceru` printed `match` followed by `32` for all three methods.

| Method | Self-comparisons during insertion | Other names compared during insertion | Lookup comparisons | Total |
| --- | ---: | ---: | ---: | ---: |
| Linear search | 0 | 0 | 528 | 528 |
| FNV-1a | 32 | 0 | 32 | 64 |
| Every hash is zero | 32 | 496 | 528 | 1,056 |

We printed one line per name comparison and counted the lines. For FNV-1a, bind `hash::string_keys()` to `ops` and print inside `same` using `hash::keys(ops.hash, fn same)`. The 32 names occupied 32 distinct starting slots out of 64. Each method also performed [duplicate checks during parsing](https://github.com/Cerune-Lang/Paletta/blob/f560b83608a7ab8b92efd65053bbd990d7dedb69/lib/exports.ceru#L132-L135), with 496 additional name comparisons per list, or 992 in all. Computing hashes and allocating arrays also take time.

We also tried [borrowing both the row and the query](../../docs/design/standard-library.en.md#borrowing-both-the-rows-and-the-query) at the same commit. For each native entry, pass `borrow left[i]` and use `search::position_with(borrow others, borrow a, fn same_name)` to find the WAT entry. Borrow the selected row by index, then check the function number, source location, parameters and return type in their original order. Matching only the name during the search lets the caller report a specific parameter mismatch when the name matches.

Both the original and the borrowed version passed the two registered tests on four routes each. On the 32-entry VM case both printed `match`, then `32`. Renaming WAT entry `step_31` to `step_XY` produced `different`, `name`, `31`. Restoring the name and changing the parameter of `step_01` to `i32` produced `different`, `parameter`, `1` in both versions.
