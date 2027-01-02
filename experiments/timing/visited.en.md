# Bit sets and boolean arrays

[日本語](visited.ja.md) · [Benchmarks](README.en.md) · [Program](visited.ceru) · [Using a bit set](../../docs/design/standard-library.en.md#bit-sets) · [Nested call measurements](calls.en.md#vm-memory-for-nested-calls)

The [block traversal](../../examples/reachable_blocks.ceru) skips blocks it has visited before. Here we visit consecutive numbers starting at zero twice and print the number of new visits on each pass. With 4,096 numbers, the first pass prints `4096` and the second prints `0`.

## Array storage

`flags` uses one boolean per number. `bits` uses one `u64` per 64 numbers. Cerune counts [eight bytes per element of either type](../../src/ir/mod.rs#L843-L848) when checking the array limit. With 129 numbers, the last bit requires a third `u64`.

| Numbers | Booleans | Minimum for `flags` | `u64` words | Minimum for `bits` |
| ---: | ---: | ---: | ---: | ---: |
| 129 | 129 | 1,032 B | 3 | 24 B |
| 4,096 | 4,096 | 32,768 B | 64 | 512 B |

The first command checks the result for 129 numbers and the stop location one byte below the minimum on HIR, MIR, SSA and VM. The next two run the 4,096-number case. For either size, lowering the limit in the table by one byte stops at `array_repeat` with `allocation-limit-exceeded` and empty output.

```sh
cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --target visited
cerune run-vm experiments/timing/visited.ceru --array-heap-limit 32768 -- flags 4096
cerune run-vm experiments/timing/visited.ceru --array-heap-limit 512 -- bits 4096
```

## Time and memory

Build the [two measurement programs](README.en.md#checking-array-types-in-the-vm) to compare the same source and expected output. This example measures 4,096 numbers on the VM. Choose from `hir`, `mir`, `ssa` and `vm`. To try 129 numbers, change both the argument and expected output to 129.

```powershell
$src = 'experiments/timing/visited.ceru'
$expected = New-TemporaryFile
try {
    [IO.File]::WriteAllText($expected.FullName, "4096`n0`n", [Text.UTF8Encoding]::new($false))
    foreach ($mode in 'flags', 'bits') {
        $options = @('--route', 'vm', '--program', $src, $expected.FullName, '--', $mode, 4096)
        ./target/array-time.exe @options
        if ($LASTEXITCODE) { throw 'time' }
        ./target/array-count.exe @options
        if ($LASTEXITCODE) { throw 'count' }
    }
} finally {
    Remove-Item -LiteralPath $expected.FullName
}
```

We ran [`8328cf30`](https://github.com/Cerune-Lang/Cerune/tree/8328cf300357588d4283d63cf859392fcfff073d/experiments/timing) on Windows x64 with logical processor 16 of a Ryzen 9 5950X and optimized Rust 1.98.0 builds. Following the [deque measurement procedure](deque.en.md#results), we took the median of ten runs after three warm-ups for each configuration. The figures below come from a run after the other builds and tests finished.

**Executor / whole command (ms)**. Executor timing starts with prepared instructions. The whole command includes process launch.

| Route | Numbers | `flags` | `bits` |
| --- | ---: | ---: | ---: |
| HIR | 129 | 2.425 / 37.219 | 14.280 / 47.120 |
| HIR | 4,096 | 73.563 / 107.023 | 475.877 / 483.263 |
| MIR | 129 | 1.291 / 35.276 | 5.992 / 42.110 |
| MIR | 4,096 | 27.325 / 62.340 | 172.853 / 209.160 |
| SSA | 129 | 3.362 / 41.428 | 10.354 / 48.595 |
| SSA | 4,096 | 46.006 / 86.320 | 257.103 / 303.220 |
| VM | 129 | 0.609 / 32.728 | 4.164 / 38.769 |
| VM | 4,096 | 17.849 / 52.620 | 128.011 / 165.434 |

**Allocation calls / peak live bytes above the starting level** per executor run. This includes storage for arguments, return values and instruction validation.

| Route | Numbers | `flags` | `bits` |
| --- | ---: | ---: | ---: |
| HIR | 129 | 4,874 / 15,871 | 27,358 / 21,798 |
| HIR | 4,096 | 147,688 / 206,340 | 860,430 / 24,779 |
| MIR | 129 | 5,221 / 16,314 | 8,584 / 21,710 |
| MIR | 4,096 | 9,190 / 206,783 | 115,695 / 24,691 |
| SSA | 129 | 20,579 / 533,230 | 37,514 / 533,230 |
| SSA | 4,096 | 151,492 / 533,230 | 688,226 / 533,230 |
| VM | 129 | 210 / 13,698 | 8,223 / 14,574 |
| VM | 4,096 | 4,179 / 204,167 | 258,146 / 17,555 |

On the VM with 4,096 numbers, `bits` used one sixty-fourth of the array allowance. The executor's peak fell from 204,167 to 17,555 bytes. At 129 numbers, `flags` had a lower peak on the VM. SSA reached the same peak for both methods at both sizes.

On this input, `flags` took less time on all four routes. For every number, including repeat visits, `bits` calls `plan_insert` to check the word count and number and return the proposed word and a change flag. When the array fits comfortably and the cost per visit matters, try a boolean array first.
