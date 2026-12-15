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
