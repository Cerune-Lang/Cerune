# Function calls and the cost of reading arrays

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
