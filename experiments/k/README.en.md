# Checking short-circuit evaluation with K

[日本語](README.md) · [Comparing Lean, K and Cerune execution](../../docs/design/lean-k-verification.en.md)

[choose](../lean/branch.ceru) tests `value < 128 && value + 128 < 255`. Evaluating the right operand would overflow for any input from 128 onward. K records `enteredRight` each time evaluation enters that operand.

| Input | Right operand evaluations | Branch | Outcome |
| --- | ---: | --- | --- |
| 0–126 | 1 | then | Input + 1 |
| 127 | 1 | else | 129 because `255 < 255` is false |
| 128–253 | 0 | else | Input + 2 |
| 254–255 | 0 | else | `integer-overflow` at `value + 2` |

## Proving properties of a single call

The [exporter](main.rs) translates the completed HIR body of `choose` to a K term. [CHOOSE-CALL](choose.k) handles argument lookup, addition, comparison, short circuits, branches and returns. A return or overflow reaches `advance` with the complete record for that call. The `CHOOSE` module drives iteration over the inputs.

The [four claims](choose-spec.k.in) correspond to the rows above. For each input condition, `kprove` checks the exact sequence of right-operand entries, branch choices and returns or stops. Expected sites come from the HIR executor trace. They carry a node ID, source ID and byte range. The script also checks that each range selects the intended expression in the source file.

Success requires exit code 0 and `#Top`. The false claim that 128 returns 131 must produce a counterexample with input 128, the else branch and return value 130. Each proof invocation has a 300-second timeout. The proofs concern the exported function and its evaluation rules. Compiler correctness and termination of arbitrary loops remain outside their scope.

## Comparing all 256 concrete inputs

The [comparison script](verify.py) matches the return value or stop reason and site from `krun` against the [specification function](../lean/BranchProperties.lean) verified in Lean. It checks right-operand entry count and order before matching the shared branch, return and stop events against Cerune's `trace-v1`.

Eight runs cover HIR, MIR, MIR via SSA, the VM, and each of constant folding, copy elimination, SCCP and loop-invariant code motion individually. Each run must agree with its untraced counterpart on exit status, stdout and diagnostics. Inputs 254 and 255 have separate runs so the script can check all five original outputs before each stop.

A copy of the rules evaluates the right operand even when the left operand is false. Input 128 now stops at `value + 128` instead of returning 130. Input 254 still overflows, but the site moves from `value + 2` to `value + 128`.

## Reproduce

Use K 7.1.337, Z3, Lean 4.34.1, the project's Rust toolchain and Python 3.10 or later on Linux. Run from the repository root. Set `CERUNE_TEST_LEAN` to select a Lean executable.

```sh
python3 experiments/k/verify.py --prove
```

Omit `--prove` for just the concrete comparison. Each run leaves the exported term, final K configurations, Lean table and per-route JSON Lines under `target/k-choose-*`. Proof runs also save the rules, instantiated claims, `kprove.txt` and `counterexample.txt` under `proof/`. [Linux workflow](../../.github/workflows/k-choose.yml) · [Original four-executor run](https://github.com/Cerune-Lang/Cerune/actions/runs/45371871146)
