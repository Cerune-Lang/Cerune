# Apply a function to matching positions in arrays

[日本語](compute.ja.md) · [Source](../../examples/compute/cells.ceru) · [Constant folding](ssa-constant-folding.en.md) · [Integer and boolean copy elimination](ssa-copy-elimination.en.md) · [Conditional constant propagation and branch simplification](ssa-sccp.en.md)

Try mixing two colors with `channel(left: u8, right: u8)`. Widening both inputs to `u16` before addition lets the function average even two 255s safely.

```text
left           240    40   100   255
right           80   200   180   255
                ↓     ↓     ↓     ↓
             channel once at each position
                ↓     ↓     ↓     ↓
output         160   120   140   255
```

## Try it

Run these commands from the repository root. To build the GPU version locally, run `cargo build --release --locked --features gpu,sqlite` and use `target/release/cerune`. The `compute-gpu` line in `cerune doctor` shows build support. Check the run report for the actual device.

```sh
cerune run examples/compute/cells.ceru
cerune compute examples/compute/cells.ceru --function channel --input examples/compute/channel.json --workers 2
cerune emit-wgsl examples/compute/cells.ceru --function exposure -o exposure.wgsl
cerune compute examples/compute/cells.ceru --function exposure --input examples/compute/exposure.json --backend compare --gpu-api vulkan --gpu-device hardware --ssa --pass ssa-const-fold-v1 --observe exposure-run
```

| Operation | What to look for |
| --- | --- |
| `run` | The three top-level calls print 160, 19 and 8 in order. |
| `compute` | Only the selected function runs. The [argument columns](../../examples/compute/channel.json) give `[160,120,140,255]`. |
| `emit-wgsl` | Read the WGSL even without a device. Comments identify original MIR instructions and source positions. |
| `compare` | Fold `2 * 3` in `exposure` and check `[19,-59,2147483647]` on the original CPU path, the folded CPU path and the GPU. The third lane branches around the multiplication. |

`--backend` defaults to `cpu`. Choose `gpu` for GPU only or `compare` to check against CPU and return the GPU results. Both require `--gpu-api vulkan|dx12|metal` and `--gpu-device hardware|software`. Missing devices or capabilities stop the run. CPU execution defaults to `--workers 1` and accepts up to 64.

## Subtract four local averages at a time

[contrast](../../examples/compute/cells.ceru) subtracts the local average from a pixel. Positive values mark brighter pixels and negative values mark darker ones. Try [five pixels](../../examples/compute/contrast.json) on x86-64 with SSE2.

```sh
cerune compute examples/compute/cells.ceru --function contrast --input examples/compute/contrast.json --backend compare-simd --observe contrast-run
```

```text
Index       0     1     2     3    │    4
Pixel      64   160    14   255    │    0
Average    64   128   128   128    │  255
Difference  0    32  -114   127    │ -255
            ← one subtraction →    │ first of next group
```

- `simd` runs on one thread in groups of four. Only actual pixels contribute results or failures in the last group.
- `compare-simd` evaluates the original SSA one position at a time and checks every position against SIMD. With a pass selected, it also checks scalar execution of the transformed SSA before running those instructions on SIMD.
- In `contrast-run/compute.json`, expect 5 for `comparison.exact`, 2 for `simd.groups` and 1 for `simd.tail`. The original SSA takes `cpu_ns`, SIMD takes `simd_ns` and comparison takes `compare_ns`.

Use a single block with `i32`, `u32` and `bool` values. Supported operations include literals, copies, addition, subtraction, multiplication, `wrapping_add`, `wrapping_sub`, `wrapping_mul`, negation, comparisons, bitwise operations and logical negation. Other instructions and builds without x86-64 SSE2 return a diagnostic.

Each position retains its first overflowing instruction. If position 1 fails at an addition and position 0 fails at the next subtraction, the host reports the subtraction at position 0. The comparison checks the failure reason, original instruction, NodeId, source ID and byte range.

On Windows x64 with a Ryzen 9 5950X and Rust 1.98.0 in release mode, we tested 65,539 pairs using `(71*i+11)%256` for pixel `i` and `(43*i+59)%256` for its average. After three warmups the median of ten runs was 645.50 ns/pixel for original SSA and 27.10 ns/pixel for SIMD. Alternating the two commands without observation, from launch through JSON output capture, gave 83.64 ms and 41.79 ms. SIMD also reuses temporary storage and avoids preparing a fresh function call for each pixel.

## Square pixel differences and check multiplication overflow

[squared_difference](../../examples/compute/cells.ceru) subtracts the corresponding pixels in two images and squares each difference. The same five pairs produce `[0,1024,12996,16129,65025]`.

```sh
cerune compute examples/compute/cells.ceru --function squared_difference --input examples/compute/contrast.json --backend compare-simd --observe squares
```

```text
Position         0     1     2     3   │     4
Difference       0    32  -114   127   │  -255
Square           0  1024 12996 16129   │ 65025
                 └─ First four ────┘     Tail
```

A difference of 46,340 squares exactly in `i32`. For 46,341 the product triggers `integer-overflow`. If the subtraction already overflowed, the report points to the subtraction.

SSE2 forms 64-bit products for even and odd positions and restores the four positions in input order. For `u32`, the upper word must be zero. For `i32`, the sign-corrected upper word must match the sign extension of the lower word. [`wrapping_mul`](../reference/language.en.md) takes the low 32 bits. [Tests](../../tests/compute/simd.rs) put an overflowing pair at each position, including groups ending with one to three pixels.

We repeated the squared-difference test twice on the same 65,539 pairs. In each round, three warmups preceded ten measurements. Median times per pixel from `compare-simd` were 932.45 and 963.92 ns for original SSA and 37.82 and 33.92 ns for SIMD. Each output matched the independently calculated square.

From process launch through JSON output capture, medians were 146.92 and 211.80 ms for [the previous build](https://github.com/Cerune-Lang/Cerune/tree/80eb6e72293abc05fcb2d78f4d3701c428c7e07e) with `cpu` and 86.94 and 133.09 ms for this build with `simd`. We alternated launch order and omitted observation files. The previous SIMD implementation rejected this function at the multiplication.

## CPU and GPU operations

- Select a named function with 1–16 arguments and one result. Use `bool`, 8-, 16- or 32-bit signed and unsigned integers, or `f32`. Operations include integer conversions, arithmetic, integer remainder, bitwise operations, comparisons, short circuits and branches.
- Calls, I/O, array indexing, loops and shifts are outside the supported set. The compiler checks the reachable SSA instructions and allows up to 64 blocks, 256 instructions and 512 values.
- Supply one JSON array per argument. Lengths must agree. The host checks types and ranges before dispatch. Limits are 16 MiB per file, 1,048,576 elements per column and 4,194,304 elements overall. With empty columns a requested device is initialized and dispatch is skipped.

```text
Source → HIR → MIR → SSA ┬→ CPU reference
                         └→ selected SSA with optional pass
                              ├→ second CPU run after a pass
                              ├→ SSE2 → groups of four
                              └→ WGSL → GPU → collect results by index
```

Each workgroup processes 64 elements. The input holds contiguous columns in parameter order with one 32-bit word per value. Signed inputs are sign-extended and booleans use 0 and 1. Each output has a 32-bit status and a 32-bit value. Extra invocations exit before reading or writing elements. Each lane owns one output pair.

Status 0 means unwritten, 1 means success, and higher numbers refer to `failures` in `compute.json`. If several lanes fail, the lowest index wins. The report identifies the reason, instruction, NodeId, source ID and UTF-8 byte range. Comparison checks all lanes before reporting a failure and withholding the result array.

## Send consecutive frames to one function

In Rust builds with the `gpu` feature, call `prepare_gpu` once after selecting the kernel. Here `kernel` computes `contrast` and each entry in `frames` contains two columns of pixels and their local averages.

```rust
use cerune_lang::codegen::compute::{Backend, Device, Options};

let target = Device { api: "vulkan", software: false };
let mut batch = kernel.prepare_gpu(Options {
    backend: Backend::Compare(target),
    ..Options::default()
})?;
for columns in frames {
    let run = batch.run(&columns);
    println!("{}", run.report);
    let pixels = run.output?;
    // Use pixels here.
}
```

```text
prepare_gpu     select device → compile WGSL → retain pipeline
  ├─ run(1)     validate → compute → read back → compare → first result and report
  └─ run(2)     validate → compute → read back → compare → next result and report
```

`Backend::Compare` checks each input on the CPU. `Backend::Gpu` runs only the GPU. Prepare again to change the kernel, device or comparison settings. Each call creates fresh input and output buffers and finishes readback before accepting more data. After a failure the caller can examine the report and decide whether to submit a new frame.

`batch.setup_ns()` gives the initial preparation time. Each report repeats this value in `prepared_setup_ns`. Count it once for the entire batch. Per-call `setup_ns` is zero. The original `kernel.run` prepares its own device and records `setup_ns` on every call.

## Heat transfer

```sh
cerune compute examples/compute/cells.ceru --function heat --input examples/compute/heat.json --backend compare --gpu-api vulkan --gpu-device hardware --observe heat-run
```

Start a rod at `[0,0,16,0,0]` with both ends fixed at zero. The [left, center and right columns](../../examples/compute/heat.json) give the next three interior temperatures `[4,8,4]`. The original [f64 example](../../examples/heat_diffusion.ceru) still runs as written.

Use CPU or comparison mode for `f32`. The CPU accepts normal finite values and zeros for inputs and intermediate results. [WGSL floating-point rules](https://www.w3.org/TR/WGSL/#floating-point-evaluation) can affect rounding, including multiply-add operations. By default bits must agree, including the sign of zero. Setting a positive finite `--atol` or `--rtol` in comparison mode applies the following test to floating-point results.

```text
| GPU − CPU | ≤ atol + rtol × | CPU |
```

`comparison` reports bitwise matches, maximum absolute error, maximum relative error for nonzero CPU results, the count of nonzero GPU results where CPU returned zero and the first mismatch. Integers and failures always require exact agreement.

## Trace an expression

Give `--observe` a new directory. Look up a one-based line in `kernel.wgsl` using `instructions` in `compute.json`. Trace it through `program.ssa-map.txt` and `program.mir.txt`. Review `sources.json` before sharing, since it includes the source text. The record omits input columns. With constant folding, it includes both SSA versions and the reasons for each replacement.

With `--ssa --pass ssa-copy-elim-v1`, WGSL uses the SSA after copy elimination. Both `cpu` and `compare` compare the two CPU runs. See `copy_check` for matches and the first mismatch, and `coalesced_cpu_ns` for the transformed CPU run.

## Measurements

These runs used Windows, Ryzen 9 5950X, GeForce RTX 3070, driver 617.42, wgpu 31.0.1 and a release build. In the `exposure` comparison, pass `i - 64` and whether i is even for each zero-based index i. Each invocation started a new process. Figures are median milliseconds over five runs after one warm-up. All elements matched their expected values.

| Elements | CPU workers | API | Original CPU | Folded CPU | Device and shader setup | Upload | Compute | Readback |
| ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 129 | 1 | Vulkan | 0.18 | 0.15 | 275 | 18.39 | 0.40 | 0.16 |
| 65,537 | 1 | Vulkan | 60.46 | 58.17 | 288 | 5.25 | 0.46 | 0.26 |
| 65,537 | 4 | Vulkan | 16.60 | 15.90 | 277 | 7.91 | 0.39 | 0.22 |
| 65,537 | 4 | DX12 | 16.30 | 17.20 | 362 | 2.75 | 0.47 | 0.27 |

Compute time includes command submission and the host wait for completion. Timings vary with system load. The low setup cost makes the CPU a practical choice for short one-off runs.
