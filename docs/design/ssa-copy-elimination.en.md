# Removing integer and boolean copies in SSA

[日本語](ssa-copy-elimination.ja.md) · [Example](../../examples/ir_stages/ssa_values.ceru) · [Implementation](../../src/mir/ssa/copy.rs) · [Tests](../../tests/ssa_cli/copy.rs)

`choose_and_count(flag, seed)` initializes `total` from `seed` and branches on `flag`. The original SSA copies the condition into `v4`. Since each SSA value has one definition, the branch can use `v0` directly.

```text
Original SSA                          ssa-copy-elim-v1
v0 = flag, v1 = seed                  v0 = flag, v1 = seed
  i0  v2 = copy v1
  i1  v3 = copy v2
  i2  v4 = copy v0
  i3  branch v4                         i3  branch v0
      ↓ true                                ↓ true
  i4  v5 = copy v3
  i5  v6 = 2                            i5  v2 = 2
  i6  v7 = binary.Add v5, v6            i6  v3 = binary.Add v1, v2
```

Each listing has its own value numbers. For example, `v2` holds `seed` on the left and the integer `2` on the right. The addition keeps its instruction ID `mir-i6` and source location.

## Run and inspect

```sh
cerune run-mir examples/ir_stages/ssa_values.ceru --ssa
cerune run-mir examples/ir_stages/ssa_values.ceru --ssa --pass ssa-copy-elim-v1
cerune observe examples/ir_stages/ssa_values.ceru --ssa --pass ssa-copy-elim-v1 --lir --target x86_64-unknown-linux-gnu -o target/copies
```

Both executions print `14 / 16 / 20 / 10` on successive lines. The final two lines show the result of swapping 10 and 20 three times. Each loop transfer reads both values from the previous pair before assigning either new value.

| File in `target/copies/` | What to look for |
| --- | --- |
| `program.ssa.txt` | Original MIR and SSA. The first function copies `v1` to `v2` at `mir-i0`. |
| `program.copies.json` | All 30 removed copies with function, block, instruction, source location, original operands and replacement. In the first function, `value_map[2]` is 1, so look for `v1` in the new listing. |
| `program.coalesced.ssa.txt` | Remaining instructions with new references. Surviving values receive consecutive numbers starting at zero. |
| `program.coalesced.mir.txt` | The MIR used for native code generation, including temporaries for simultaneous transfers at joins. |

The pass targets integer and boolean SSA values. Floating-point, array and string copies keep their existing behavior. Block arguments still have their own numbers at joins. Validation reconstructs the copy sources from the original MIR and checks the remaining instructions and references. Select one pass per invocation.

The [timing example](../../experiments/timing/copy_swaps.ceru) checks that three swaps reverse the pair and that each timed batch of 10,000 restores it. On Windows x64, Ryzen 9 5950X, build with `cargo build --locked --release --bin cerune --features sqlite,gpu`. Alternate which SSA variant runs first for five sets of three warmups and ten timed batches each. The median of the five mean times per swap went from **840.33 ns to 377.02 ns**. Each timing includes loop updates and comparisons. Compilation and result checks happen outside the timed interval.
