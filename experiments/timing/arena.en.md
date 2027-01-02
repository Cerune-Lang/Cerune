# Recording branch targets with integers and typed IDs

[日本語](arena.ja.md) · [Benchmarks](README.en.md) · [Program](arena_blocks.ceru) · [Using an arena](../../docs/design/standard-library.en.md#an-arena-of-basic-blocks)

If a file ID and the depth of an import both use integers, storing one in place of the other passes type checking. What can the element type on an ID catch? We tried this in [Ribuné's import traversal](https://github.com/Cerune-Lang/Ribune/blob/adf36e16ef26448f9a8507c361ab71e2ce01909a/src/modules.ceru#L50-L108) and measured time and memory on a set of Cerune basic blocks.

## File IDs and traversal depth

Ribuné's [`station.ceru`](https://github.com/Cerune-Lang/Ribune/blob/adf36e16ef26448f9a8507c361ab71e2ce01909a/examples/station.ceru) imports `tide.ceru` and `tower.ceru`. Both occur at depth 1. Their file IDs are 1 and 2. Since `tower.ceru` also imports `tide.ceru`, the traversal finds three files and three imports.

In a working copy of [`adf36e16`](https://github.com/Cerune-Lang/Ribune/blob/adf36e16ef26448f9a8507c361ab71e2ce01909a/src/modules.ceru), we changed the element type of the stack of pending files from `i64` to `arena::Id<File>`. We obtained each ID with `next_id` just before appending the file, then stored that ID in `stack[depth]` after the append.

| Assignment | Integer | Typed ID |
| --- | --- | --- |
| Store the file ID | Three files and three imports | Same result |
| Deliberately write `stack[depth] = depth;` | Revisits file 1 in place of file 2 and records only two imports | The type checker points to the right-hand `depth` and reports that it expected `Id<File>` and received `i64`. |

We compared both correct versions in HIR, MIR, SSA and the VM on the example above, two import cycles and a duplicate alias. The file list, links and error kinds and positions produced the same 319 bytes. We kept the changes to Ribuné in a local copy. Cerune now has a [regression test for the assignment](../../tests/modules/arena.rs).

## Basic blocks

The [benchmark](arena_blocks.ceru) creates the nine blocks from the MIR of [`for_sum.ceru`](../../examples/for_sum.ceru), then fills in their targets. Six edges lead to higher block numbers and four to lower ones. Both versions compare all 18 slots, including unused ones, with the input and print `(9, 6, 4)`. A [regression test](../../tests/modules/bitset.rs) checks the target table against compiler output.

| Operation | `raw` | `ids` |
| --- | --- | --- |
| Obtain nine IDs before appending | `array_len` | `arena::next_id` |
| Validate the nine blocks to update | Compare the integer with zero and the length | `arena::contains` |
| Validate ten targets | Compare the integer with zero and the length | Extract the ID from the `Some` returned by `arena::id_at` |

For each block, Cerune counts 16 bytes for the targets, 8 for the ID and 16 for the copy made on return. Both versions finish with an array limit of 360 bytes and stop at `blocks` in `return blocks;` with 359 bytes. The [registered tests](Cerune.test.toml) check output and stop locations on all four routes.

## Measurements

We ran [`c243ccab`](https://github.com/Cerune-Lang/Cerune/tree/c243ccab1e5de931a99c2e1b684d1eb8fb114854/experiments/timing) on Windows x64 with a Ryzen 9 5950X and Rust 1.98.0 in release mode. Each cell shows `raw` → `ids`. Timing starts after preparing the instructions and arguments for that executor and ends when the output string is ready. MIR and SSA include their runtime validation.

| Route | Time (µs) | Allocations and reallocations | Cumulative bytes requested | Peak increase (bytes) |
| --- | ---: | ---: | ---: | ---: |
| HIR | 1,373.75 → 1,734.20 | 2,589 → 3,245 | 1,013,960 → 1,343,491 | 20,941 → 29,652 |
| MIR | 1,232.20 → 1,379.65 | 8,433 → 8,585 | 376,755 → 434,214 | 30,065 → 35,332 |
| SSA | 3,950.95 → 4,161.05 | 28,674 → 29,118 | 3,750,988 → 3,934,351 | 891,510 → 891,510 |
| VM | 339.55 → 433.15 | 248 → 345 | 33,996 → 45,855 | 20,753 → 24,372 |

For this input, `ids` took longer on every route. The difference in the VM was 93.60 µs. The measurements include function calls and extracting values from `Option` as well as creating the IDs. The three memory columns report activity at the Rust allocator.

## Reproduction

Build the [timing and allocation tools](README.en.md#checking-array-types-in-the-vm). The following commands run one pair in the VM. The other choices for `--route` are `hir`, `mir` and `ssa`.

```powershell
$src = 'experiments/timing/arena_blocks.ceru'
$expected = New-TemporaryFile
try {
    [IO.File]::WriteAllText($expected.FullName, "(9, 6, 4)`n", [Text.UTF8Encoding]::new($false))
    foreach ($mode in 'raw', 'ids') {
        $options = @('--route', 'vm', '--program', $src, $expected.FullName, '--', $mode)
        ./target/array-time.exe @options
        if ($LASTEXITCODE) { throw 'time' }
        ./target/array-count.exe @options
        if ($LASTEXITCODE) { throw 'count' }
    }
} finally {
    Remove-Item -LiteralPath $expected.FullName
}
```

Each process warms up three times and measures ten runs. We ran six pairs, alternating which version went first, and report the median of 60 runs per version. The allocation tool reported identical counts and byte totals across its ten runs for each input.
