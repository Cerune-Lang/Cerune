# Compute a value once before a loop

[日本語](ssa-licm.ja.md) · [Scanline example](../../experiments/timing/pixels.ceru) · [Benchmark](../../experiments/timing/scanline.ceru) · [Implementation](../../src/mir/ssa/licm.rs) · [Tests](../../tests/ssa_cli/licm.rs)

One scanline uses the same red and green values while blue cycles from 0 to 255. The caller chooses the color at run time. Each pixel in the line can reuse the same base.

```text
Per pixel                              Once per row
  color & 0x00ffff00  ──┐                 base = (color & 0x00ffff00) | 0xff000000
  set alpha to 255    ──┘                              ↓
  combine with low byte of x  ─────→   Per pixel, compute base | (x & 255)
```

The diagram uses hexadecimal to show the color channels. The source spells the mask `0x00ffff00` as `16776960u32`.

## Which instructions can move?

Select `--ssa --pass ssa-licm-v1`. The loop needs a single outside predecessor that jumps unconditionally to its header. The pass examines blocks that dominate a back edge, visiting definitions before their uses. It moves integer and boolean temporaries whose operands are already available at the end of the predecessor. Eligible operations are literals, copies, bitwise complement, logical negation, bitwise AND, OR and XOR, and comparisons.

For a zero-width row, the body runs zero times. Moving `7 / 0` before the loop would make this row fail. Checked arithmetic, shifts, conversions, array access, calls, clocks and I/O stay in place, as do assignments to source variables and floating-point calculations.

## Follow an instruction

```sh
cerune observe experiments/timing/pixels.ceru --ssa --pass ssa-licm-v1 --lir --target x86_64-unknown-linux-gnu -o target/pixel-steps
cerune run-mir experiments/timing/scanline.ceru --ssa
cerune run-mir experiments/timing/scanline.ceru --ssa --pass ssa-licm-v1
```

1. Choose an entry in `functions` in `target/pixel-steps/program.licm.json`. Each entry in `moves` names a loop `header` and the SSA block numbers `from` and `to` within that function. Nested loops can move a single instruction twice.
2. Search for `mir-i` followed by the `instruction` number in `program.ssa.txt` and `program.hoisted.ssa.txt`. The `value` identifies the same SSA value. The `origin` points to the source node, file and byte range.
3. Validation rebuilds SSA from the retained MIR and repeats the moves, checking instruction order and origins.

## A row of 10,000 pixels

On Windows x64 with a Ryzen 9 5950X and rustc 1.98.0, we alternated the order of the two runs of the release binary over ten pairs of processes. Each process warmed up for three rows and measured ten rows with `std:time`, checking the sum after each measurement. An external sampler read the process peak working set every 5 ms.

| Median across ten processes per variant | Original SSA | After motion |
| --- | ---: | ---: |
| Mean time per pixel | 1,633 ns | 1,100 ns |
| Peak working set | 8,880 KiB | 9,132 KiB |

Timing includes the function call and pixel sum. Compilation and transformation finish before the timer starts. Check short loops and workloads that change the color on every pixel separately.

## Inspect an integer loop in a program that uses strings

The [timing app](../../examples/project_timing/src/main.ceru) prints elapsed time when passed `elapsed`. Its `std:env` module allocates strings for command-line arguments. Previously this import introduced ownership helpers even in `total`, which adds integers.

```text
Inspect parameters, return type and every intermediate value in total
  ├─ numeric and boolean arithmetic only → preserve the HIR expressions
  └─ strings, arrays or other values     → emit the required retains and releases
```

For example, `concat("a", "b") == "ab"` returns a boolean. The temporary string needs a release, so the second rule applies. This rule also covers operations such as input and external calls that can allocate storage.

```sh
cerune observe examples/project_timing/src/main.ceru --ssa --pass ssa-licm-v1 --lir --target x86_64-unknown-linux-gnu -o target/sum-steps
```

Find the source range for `(flags & 7)` in the moves in `target/sum-steps/program.licm.json`. In `total(100, 14)`, the loop now computes `14 & 7` once before entry. It adds 6 to each term from 0 through 99 for a sum of 5,550.

### Cost with and without the import

On the same Windows machine, we compared the change with [the previous build](https://github.com/Cerune-Lang/Cerune/commit/e85e559446df5b183932e3cc5e89abc16ca02f51). We substituted the app's `total(10000, 14)` for the pixel calculation in the [timing loop](../../experiments/timing/scanline.ceru), expecting 50,055,000 as an `i64`. The imports were `std:time` and, where indicated, `std:env`. Each process ran three warmups, timed ten calls and divided the total by 100,000. Each entry is the median across six launches.

| Time per iteration | Before | After |
| --- | ---: | ---: |
| SSA with `std:env` | 3,830 ns | 1,110 ns |
| SSA + `ssa-licm-v1` with import | 3,742 ns | 782 ns |
| SSA without `std:env` | 1,071 ns | 1,107 ns |
| SSA + `ssa-licm-v1` without import | 773 ns | 780 ns |

With the import, the program went from 31 to 23 `ownership-expression` helpers. Without it both builds emitted zero helpers and timings stayed similar. These measurements cover the SSA executor.
