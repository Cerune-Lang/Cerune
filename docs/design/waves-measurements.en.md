# Time to send the first Waves frame

[日本語](waves-measurements.ja.md) · [Example](../../examples/gallery/waves.ceru) · [Drawing commands](gui.en.md) · [#469](https://github.com/Cerune-Lang/Cerune/issues/469)

Each row of the surface has 140 commands for triangles, lines and opacity. Individual sends use `print` on each command's numeric fields. A batch goes through [`submit`](../../src/standard/draw_batch.ceru), which checks the row and assembles a UTF-8 string.

```text
Same 140 commands × 16 rows
  ├ Individual   Print each array of numbers and an empty line
  └ Batch        Check → format digits → fill byte array → convert to string → print row
```

The surface accounts for 140 × 16 = 2,240 commands. [Individual sends](../../tools/gui/measure-waves.py) call `print` for each array and each blank line, or 4,480 times. Batching calls `submit` and `print` once per row and formats 20,160 integers (nine per command). The number of OS writes depends on how many bytes the output accepts at once.

## Time spent converting bytes to a string

Before the change, validating UTF-8 and making a string took about as long as formatting the numbers and filling the buffer. [Checking the leading ASCII bytes eight at a time](strings.en.md) reduced conversion time by 30.1–44.2%.

Windows x64, Ryzen 9 5950X, Rust 1.98.0, release builds. Each value is the median of ten runs in milliseconds, with 16 rows summed per run. Arrows compare the [previous build](https://github.com/Cerune-Lang/Cerune/commit/a6672ef69666bd939dd371071897a0da4a729337) with the change. Other columns show the new build.

| Route | Check, format and store | Copy used range | Validate UTF-8 and make string | print | Copy loop for comparison |
| --- | ---: | ---: | ---: | ---: | ---: |
| HIR | 1401.19 | 303.07 | 1524.59 → 1049.49 | 0.838 | 873.58 |
| MIR | 650.35 | 153.29 | 728.93 → 509.82 | 0.629 | 411.45 |
| SSA | 886.82 | 208.07 | 1026.07 → 716.38 | 0.666 | 551.11 |
| VM | 465.63 | 72.16 | 447.81 → 249.68 | 0.550 | 318.19 |

After printing, a separate loop copies the same data to another array one byte at a time and the program checks the result. The last column includes indexing, loads, stores and loop control. Its indexing and arithmetic differ from those in the formatter, so subtracting it would give a misleading estimate.

### Reproduce the stage timings

```sh
cargo build --locked --release --bin cerune
python3 tools/gui/measure-waves.py target/release/cerune --stages --previous /path/to/previous/cerune
```

The [script](../../tools/gui/measure-waves.py) inserts [clock reads](../../experiments/timing/README.en.md) into a temporary copy of the current `draw_batch.ceru`. Both compilers read that copy and use their own bundled `std:string`. On Windows use Python 3 and add `.exe` to the executable names.

A replay with seven known times per row checks the order and sum of the intervals. Each build then runs three warmups and ten timed trials with the live clock, alternating the order of the builds. After removing timing records, every frame matched the 97,405 bytes and SHA-256 below. The probes print extra lines and run the copy loop, so measure the original Waves program for whole-frame timings.

### Check the unmodified Waves example

Ubuntu 20.04.6, WSL 2, x86-64, Rust 1.97.1. Run the command above without `--stages` to measure one warmup and three trials with GNU time. Individual sends use the new build.

| Route | Individual ms | Batch ms | Reduction for batch | Peak batch RSS KiB |
| --- | ---: | ---: | ---: | ---: |
| HIR | 1084.74 | 3355.49 → 2894.75 | 13.7% | 12192 → 12272 |
| MIR | 729.61 | 1638.22 → 1435.40 | 12.4% | 17096 → 17304 |
| SSA | 830.63 | 2093.35 → 1839.69 | 12.1% | 30736 → 31036 |
| VM | 534.53 | 1033.63 → 932.20 | 9.8% | 14100 → 14124 |

The time from startup to exit in batch mode fell by 9.8–13.7%. Peak RSS rose by 24–300 KiB. For the first frame, individual sends remain faster on all four executors.

## Earlier measurements of number formatting

Ubuntu 24.04.4, WSL 2, x86-64. Each cell shows **median time (ms) / peak resident memory (KiB)**. The development build writes one to three digits directly. For example, 302 produces `3`, `0`, `2` in order. The search for the leading digit now starts at four digits.

| Route | Individual, development | Batch, v0.9.0 | Batch, development |
| --- | ---: | ---: | ---: |
| HIR | 866.56 / 14120 | 3524.79 / 15280 | 3274.84 / 14840 |
| MIR | 515.04 / 18836 | 1770.71 / 19456 | 1675.44 / 19308 |
| SSA | 615.22 / 31408 | 2268.40 / 31132 | 2118.13 / 31356 |
| VM | 315.57 / 15016 | 1116.54 / 16692 | 1021.09 / 16328 |

Batch time fell by 5.4–8.5%. Individual sends still gave the fastest first frame on these four routes. Memory changes varied by route. For sustained Native playback, batching was faster in [the v0.9.0 measurements](../distribution/v0.9.0-readiness.en.md).

### Sending 38 frames on Windows x64 Native

Following the [gallery benchmark](../../tools/gui/gallery.mjs), the inputs were play, 36 timer events and quit. Median times from launching each prebuilt executable to receiving the command stream were 2,713 ms for individual sends, 879 ms for v0.9.0 batches and 847 ms for development batches. Each case had one warmup and three timed trials. All three streams contained the same 3,702,445 bytes. Replaying the actions gave the same final PNG, with `--observe` enabled for the development batch replay.

## Reproduce

Install GNU time and Python 3 on Linux. Pass the compilers to the [measurement script](../../tools/gui/measure-waves.py). Omit `--previous` for a single compiler.

```sh
cargo build --locked --profile dist --bin cerune
python3 tools/gui/measure-waves.py target/dist/cerune --previous /path/to/v0.9.0/cerune
```

Input is `Q` followed by LF. Each invocation includes startup, compilation, writing the first frame's commands to a temporary file and exit. Pixel rendering falls outside the measurement. Each case runs one warmup and three timed trials, rotating which case runs first. The script checks every output including warmups. All 48 runs produced the same 97,405 bytes.

SHA-256 `d82a3e5aab7bad5cc08f490dde1581a8be59ceb61faf833c846634ceee6cf11b`

The [output test](../../tests/execution_output.rs) accepts three bytes at a time and fails after 17 bytes. With tracing on and off, it compares the prior output, requested and accepted counts and the source location of `print` across all four executors.
