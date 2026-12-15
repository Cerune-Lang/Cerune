# Propagating constants across branches

[日本語](ssa-sccp.ja.md) · [Timing example](../../experiments/timing/packet_samples.ceru) · [Regression tests](../../tests/ssa_cli/sccp.rs)

Count samples in a stream of packets. The packet layout comes from a runtime argument. Both layouts carry six samples.

```text
               stereo
            yes     no
             ↓       ↓
     channels=2×3    channels=6
             └───┬───┘
                 ↓ 6 on both paths
          channels == 6 ?
              ↓ yes      ╳ no
         total += 6     total += 1
```

With `--ssa --pass ssa-sccp-v1`, the compiler keeps the first branch. It replaces the second with a jump to the addition and records the known outcome. Every visit to the source `if` still produces the original condition location and outcome when tracing is enabled.

## Which instructions can go?

1. Function parameters depend on runtime inputs. Values on paths yet to be visited start as pending. Whenever an integer or boolean becomes known, revisit instructions that use it.
2. At a join, propagate a constant if every incoming executable edge supplies the same value. A loop counter that starts at zero becomes variable once a backedge supplies one. Wait until all updates finish before rewriting the program.
3. Remove unused integer and boolean literals, scalar copies and block arguments. Drop integer and boolean comparisons, logical negation and bitwise operations (`~`, `&`, `|`, `^`) when no surviving instruction needs the result. Keep output, clock reads, calls, allocation, release and operations that might fail. For example, `unused: i64 = 5 / 0;` still stops at the division.

## Reading a transformation

This command saves both versions of SSA, MIR, LIR and assembly for the [constant expression example](../../examples/ir_stages/constant_candidates.ceru).

```sh
cerune observe examples/ir_stages/constant_candidates.ceru --ssa --pass ssa-sccp-v1 --lir --target x86_64-unknown-linux-gnu -o target/decisions
```

| Question | Where to look |
|---|---|
| Which values became constants? | Match the value ID in `program.ssa.txt` to `constants` and `replaced` in the same function in `program.sccp.json`. |
| Which way did a branch go? | In `decisions`, `condition` gives the original value ID, `taken` the outcome and `origin` the source location. |
| Which definitions lost all their uses? | In `removed`, `instruction` and `value` identify the originals, `origin` gives the source location and `reason` is `unused-scalar`. Look up unreachable blocks in `block_map`. |
| What disappeared? | Index `block_map` and `value_map` by the old IDs. A null entry means removal. A number points into `program.simplified.ssa.txt`. |

Validation repeats the transformation from the original MIR of each function and checks the instructions, targets and origins. Rust callers can select `IrRoute::SsaSccpV1`.

## Reading the measurements

```sh
cerune run-mir experiments/timing/packet_samples.ceru --ssa
cerune run-mir experiments/timing/packet_samples.ceru --ssa --pass ssa-const-fold-v1
cerune run-mir experiments/timing/packet_samples.ceru --ssa --pass ssa-sccp-v1
```

| Selection | Per packet | Launch to exit | Sampled peak working set |
|---|---:|---:|---:|
| Original SSA | 1,108.75 ns | 182.45 ms | 9,554 KiB |
| Local constant folding | 1,108.00 ns | 177.31 ms | 9,696 KiB |
| Conditional constant propagation | 849.56 ns | 156.75 ms | 9,786 KiB |

Windows x64, Ryzen 9 5950X, `cargo build --locked --release --features sqlite,gpu --bin cerune`. Each set has three warmups and ten measurements of 10,000 packets. Every batch must return 60,000. Divide the sum of the ten durations measured inside the program by 100,000 to obtain the per-packet time. The table shows medians over six sets, reversing the order on alternate sets.

The last two columns use another six sets with the same ordering. External timing includes startup, compilation, result checks and exit. Polling the process peak working set about every millisecond can miss a final increase before exit. In this example the time per packet fell by about 23% and the sampled peak grew by 232 KiB.

## When the packet priority goes unused

In the [packet counter](../../experiments/timing/packet_flags.ceru), disabling verbose output removes the only use of `priority`. The pass can then drop `(i & mask) != 0` and keep `i & 1` for the count.

```sh
cd experiments/timing
cerune project check --manifest Cerune.toml --allow-read .
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
cerune project run packet-flags --manifest Cerune.toml --allow-read . --route ssa-sccp-v1
```

The [registered tests](../../experiments/timing/Cerune.test.toml) replay the same clock on HIR, MIR, SSA, simplified SSA and VM. They count 8 out of 17 packets. Samples 0 and 77 give an elapsed time of 77. With only 0 available, execution prints 8 and stops at line 22, column 23.

The last command uses the real clock. Both compilers (before at `affe1ac8` and after) used `cargo build --locked --release --bin cerune` on the same Windows x64 machine. After three warm-ups, each of ten batches counted 5,000 out of 10,000 packets. Values are medians of eight pairs with alternating order.

| Same `ssa-sccp-v1` selection | Before | After |
|---|---:|---:|
| Per packet | 1,381.46 ns | 938.95 ns |
| Start to exit | 244.32 ms | 191.30 ms |
| Peak working set | 10,966 KiB | 10,942 KiB |

Memory samples came from eight more pairs at roughly 1 ms intervals. The 24 KiB difference falls within the variation across runs.
