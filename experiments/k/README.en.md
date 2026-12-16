# Checking short circuits and loop control with K

[日本語](README.md) · [Comparing Lean, K and Cerune](../../docs/design/lean-k-verification.en.md)

## When does the right operand run?

[choose](../lean/branch.ceru) tests `value < 128 && value + 128 < 255`. Evaluating the right operand would overflow for any input from 128 up. [Four claims](choose-spec.k.in) check the order and count of `enteredRight` events, recorded on entry to that operand.

| Input | Right operand evaluations | Branch | Outcome |
| --- | ---: | --- | --- |
| 0–126 | 1 | then | Input + 1 |
| 127 | 1 | else | 129 because `255 < 255` is false |
| 128–253 | 0 | else | Input + 2 |
| 254–255 | 0 | else | `integer-overflow` at `value + 2` |

## What follows continue and break?

The [first loop](../lean/for_control.ceru) starts at `index = 0`. For input 0 it finishes with `current = 2` and `index = 3`, returning 5.

```text
index 0    continue ────→ index + 1
index 1    current + 1 → index + 1
index 2    current + 1 → index + 1
index 3    break ───────→ return current + index
```

The [failing update](../lean/for_update_failure.ceru) starts at `index = 254`. Taking `continue` leads to an overflow at the very first `index + 2`. The [six loop claims](for-spec.k.in) count each `enteredUpdate` just before evaluating the update, so a failed attempt counts once.

| Loop | Input | Update entries | Result or overflow site |
| --- | --- | ---: | --- |
| First | 0–250 | 3 | Input + 5 |
| First | 251–253 | 3 | `current + index` in the return |
| First | 254 | 2 | Second `current + 1` in the body |
| First | 255 | 1 | First `current + 1` in the body |
| Failing update | 0–254 | 1 | `index + 2` in the update |
| Failing update | 255 | 0 | `current + 1` in the body |

## Where does a while loop resume?

[Nine claims](while-spec.k.in) cover three examples. The last two rows stop at the same addition. The branch decisions identify which iteration failed.

| Example | Input | Outcome |
| --- | --- | --- |
| [Four additions](../lean/loop.ceru) | 0–251 / 252–255 | Input + 4 / overflow in the body |
| [Early exit](../lean/loop_control.ceru) | 0–249 / 250–253 / 254–255 | Input + 6 / stop in the return expression / stop in the body |
| [Nested loops](../lean/nested_loop_control.ceru) | 0–253 | One addition per outer iteration gives input + 2 |
| Nested loops | 254 | `inner < 2` yields true, false, true, false. The second addition fails. |
| Nested loops | 255 | `inner < 2` yields true, false. The first addition fails. |

Targeting the outer loop with the inner `continue` changes the result for 0 from 2 to 0. Changing just the `break` target gives 1. Both mistakes hide the overflow at 254. Lean defines expected results for [four additions](../lean/LoopProperties.lean), [early exit](../lean/LoopControlProperties.lean) and [nested loops](../lean/NestedControlProperties.lean).

## Reading the proof and execution records

The [exporter](main.rs) translates each HIR function body to a K term. [CHOOSE-CALL](choose.k) stores values by binding ID and places `afterBody` after the loop body. A `continue` drops pending statements up to the nearest marker. A `for` loop runs the update and a `while` loop immediately retests its condition. A `break` removes that marker as well and resumes after the loop. At `endCall`, the batch driver in `CHOOSE` clears the locals and starts the next input.

`kprove` checks one call at a time. Success requires exit code zero and `#Top`. The harness reads node IDs, source IDs and byte ranges from HIR execution and checks the corresponding source text. Each solver run has a 300-second limit. The proof covers these six functions under the supplied evaluation rules.

For each of the 256 inputs per fixture, the [comparison script](verify.py) compares `krun` results with the Lean specifications for [short circuits](../lean/BranchProperties.lean), the [first loop](../lean/ForProperties.lean) and the [failing update](../lean/ForFailureProperties.lean). It checks K's right-operand and update entry order, then matches `if` decisions, returns and stops with Cerune's `trace-v1` at their original sites.

| Check | Inputs and outputs |
| --- | --- |
| HIR, MIR, MIR via SSA, VM and four individual SSA passes (constant folding, copy elimination, SCCP and loop-invariant code motion) | Compare exit status, output and diagnostics with and without tracing for all six fixtures and all inputs. Each failing input runs separately. Check the original sample outputs and the marker 17 printed before each failing-update call. |
| [Saved IR and VM](../../docs/design/owned-routes.en.md) | Save all six programs, remove the driver sources and execute with `run-image`. Compare branches, returns and stops with HIR for each input. Add up to four successful calls at a time to fit the 64-node limit. Add each failing call on its own. |
| [Generated code tests](../../tests/execution_output_cli/trace.rs) | With their tools enabled, compare C, LLVM, QBE, WAT and Native (baseline and via SSA) output and traces with HIR. Cover all inputs for short circuits, the first for loop and all three while loops, and 0, 254 and 255 for the failing update. |

Three more tests change the rules or statements. Eager evaluation stops 128 at `value + 128` and changes the stop site for 254. Replacing `break` with `continue` makes the first loop return 6 for 0. The reverse change makes the failing update fixture return 254 for 254. The false claim that 128 returns 131 must also produce a counterexample with input 128, the `else` branch and result 130.

## Reproduce

Use K 7.1.337, Z3, Lean 4.34.1, the project's Rust toolchain and Python 3.10 or later on Linux. Run from the repository root. Set `CERUNE_TEST_LEAN` to select the Lean executable.

```sh
python3 experiments/k/verify.py --prove
```

On Windows, record with Rust, Lean and Python, then compare with Python, K and Z3 in the specified WSL distribution. Both environments need read and write access to the checkout.

```powershell
python experiments/k/verify.py --prove --wsl Ubuntu-24.04
```

Omit `--prove` for concrete comparisons only. Each fixture under `target/k-choose-*/` retains the exported term, final K configurations, Lean table and per-route JSON Lines. The `images/` directory in each fixture retains the saved instructions and embedded source. Proof runs also store the rules, instantiated claims, `kprove.txt`, `for-kprove.txt`, `while-kprove.txt` and `counterexample.txt` under `proof/`. [Linux workflow](../../.github/workflows/k-choose.yml) · [Original four-executor run](https://github.com/Cerune-Lang/Cerune/actions/runs/45371871146)
