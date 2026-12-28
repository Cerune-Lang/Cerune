# Timing a loop in Cerune

[日本語](README.md) · [Source](measure.ceru) · [Clock contract](../../docs/design/standard-modules.en.md) · [Timing host calls in Whitebase](../../docs/design/architecture.en.md#whitebase)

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

Windows x64, Ryzen 9 5950X, development build from `cargo build --release --locked --features sqlite,gpu`. One set per route. Times include function calls, loop control, assignment and clock overhead. A Whitebase host calling each function individually also measures the cost of passing arguments and returning values.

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

### Checking array types in the VM

[The benchmark](vm_arrays.rs) runs 10,000 iterations for each fixed array length (2, 64 and 1,024). Reads alternate between 2 and 5. Writes compare the last updated element with a saved copy. HIR and VM must both print 35000 for reads, 9994 for writes and 9999 for the nested and dynamic cases.

The VM compares the element type and length directly with the instruction and constructs diagnostic types on a mismatch. Each assignment clears the previous indices and reuses their storage until a call or return ends the current execution loop.

```powershell
cargo build --release --locked --lib
$lib = @('--extern','cerune_lang=target/release/libcerune_lang.rlib','-L','dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/vm_arrays.rs -o target/array-time.exe
rustc --edition 2024 -O @lib --cfg count_allocs experiments/timing/vm_arrays.rs -o target/array-count.exe
./target/array-time.exe
./target/array-count.exe
```

Run from the repository root. The timing program reports nanoseconds for each batch. The counting program reports allocation requests, total requested bytes and the largest increase in live allocation bytes over the start of the batch. Process RSS also accounts for other resident pages, including code.

We ran the same benchmark on `685fd214` and the updated VM on Windows x64 with a Ryzen 9 5950X and Rust 1.98.0. Each case compiles once, warms up three times and runs ten timed batches. Six sets alternate which version runs first. Time per iteration is the median of 60 batches divided by 10,000.

| Operation | Allocations per batch | Peak additional bytes | Time per iteration (ns) |
| --- | ---: | ---: | ---: |
| Read, length 2 | 40,012 → 12 | 1,600 → 1,599 | 562 → 396 |
| Read, length 64 | 40,016 → 16 | 13,360 | 566 → 394 |
| Read, length 1,024 | 40,020 → 20 | 197,680 | 574 → 405 |
| Update, length 2 | 50,019 → 16 | 1,712 → 1,719 | 524 → 313 |
| Update, length 64 | 50,023 → 20 | 13,432 → 13,431 | 519 → 317 |
| Update, length 1,024 | 50,027 → 24 | 197,752 → 197,751 | 532 → 325 |
| Nested array write | 190,042 → 20,031 | 2,088 → 2,031 | 1,346 → 614 |
| Dynamic array write | 210,046 → 170,042 | 2,916 | 2,609 → 2,509 |

Initializing a longer array increases peak live bytes. Direct type checks and index reuse primarily reduce the number of allocation requests in the loop.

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

The [range comparison](string_range.ceru) prepares the input, then alternates extracting each 32-byte candidate for comparison and comparing it directly. Each row reports nanoseconds for comparison after `slice` on the left and `range_equals` on the right. See the [measurements](../../docs/design/strings.en.md) for temporary storage. Use a development build of Cerune.

```sh
cerune run-vm experiments/timing/string_range.ceru
cerune emit-c experiments/timing/string_range.ceru -o target/string-range.c
clang -O2 target/string-range.c -o target/string-range.exe
./target/string-range.exe
```
