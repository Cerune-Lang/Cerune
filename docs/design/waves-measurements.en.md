# Time to send the first Waves frame

[日本語](waves-measurements.ja.md) · [Example](../../examples/gallery/waves.ceru) · [Drawing commands](gui.en.md) · [#469](https://github.com/Cerune-Lang/Cerune/issues/469)

Each row of the surface has 140 commands for triangles, lines and opacity. Individual sends use `print` on each command's numeric fields. A batch goes through [`submit`](../../src/standard/draw_batch.ceru), which checks the row and assembles a UTF-8 string.

```text
Same 140 commands × 16 rows
  ├ Individual   Print each array of numbers and an empty line
  └ Batch        Check → format digits → fill byte array → convert to string → print row
```

## Results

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
