# Checking short circuits and loop control with Lean and K

[日本語](lean-k-verification.ja.md)

What happens when the right operand would overflow but the left operand is false? [choose](../../experiments/lean/branch.ceru) lets us answer that question with one function.

```ceru
fn choose(value: u8) -> u8 {
    if value < 128 && value + 128 < 255 {
        return value + 1;
    } else {
        return value + 2;
    }
}
```

| Input | Right operand of `&&` | Outcome |
| --- | --- | --- |
| 0–126 | True | Return `value + 1` |
| 127 | `255 < 255` is false | Return 129 |
| 128–253 | Skipped | Return `value + 2`, giving 130 for 128 |
| 254–255 | Skipped | Stop with `integer-overflow` at `value + 2` in `else` |

The pair 128 and 254 exposes an evaluation order bug. Change the K rule to always evaluate the right operand and 128 overflows at `value + 128`. For 254, even the faulty rule gives the expected stop reason. Checking **which addition stopped** catches the error.

## Can the same addition fail on different iterations?

The [first advance](../../experiments/lean/for_control.ceru) takes `continue` at index 0 and `break` at index 3. Inputs 254 and 255 both stop at `current + 1` in the body. The K record shows which addition failed.

```text
254 → continue → update → body reaches 255 → update → overflow in body
255 → continue → update → overflow in body
```

The [second advance](../../experiments/lean/for_update_failure.ceru) adds 2 to 254 in the update. Input 254 takes `continue` and stops in the update. Input 255 stops in the body before getting there.

K records `enteredUpdate` just before evaluating the update. Cerune's `trace-v1` gives the `if` choices and sites of returns and stops. We compare the shared events and check update order in the K claims.

## Which loop does break leave?

The [nested while example](../../experiments/lean/nested_loop_control.ceru) runs the outer loop twice. Each iteration resets `inner` to zero. The inner loop continues when `inner < 2` is true. When it is false, the loop adds one and breaks.

```text
Input 254    true → false → 255    true → false → overflow
Input 255    true → false → overflow
```

Both calls stop at `current + 1`. The decisions show that the second addition failed for 254 and the first failed for 255. Changing one K rule at a time to target the outer loop makes input 254 return 254 for a misplaced `continue` or 255 for a misplaced `break`.

## What the experiments establish

```text
Each .ceru → Cerune resolves names and types → HIR
  ├─ Export HIR and the resulting MIR to Lean → prove agreement with the specification
  ├─ Export the HIR function body to K        → apply rules and record branches and outcomes
  └─ Execute in Cerune                        → capture stdout and trace-v1
```

| Check | Evidence |
| --- | --- |
| [Lean theorems](../../experiments/lean/BranchProperties.lean) | For every `x : Fin 256`, `branch_expected` shows that the HIR evaluation agrees with a handwritten specification. `mir_branch_expected` shows that MIR evaluation completes with the same outcome. The outcome includes the site of any overflow. |
| [K rules](../../experiments/k/choose.k) | [Four claims](../../experiments/k/choose-spec.k.in) check right-operand entry count and order, branch choice, and return or stop. The [comparison script](../../experiments/k/verify.py) checks all 256 inputs against the Lean specification and detects the faulty short-circuit rule at 128 and 254. |
| [Cerune traces](../../tests/execution_output_cli/trace.rs) | The comparison checks output, branch choices, and branch, return and stop sites from HIR, MIR, MIR via SSA, the VM and four individual SSA passes against K. Each site carries a node ID, source ID and byte range. Regression tests compare generated C, LLVM, QBE, WAT and Native (baseline and via SSA) with HIR when their tools are enabled. |

The [IR and VM image tests](owned-routes.en.md) execute all 256 inputs for each of the same six programs. They compare branch order, return values, stop reasons and source positions with the HIR traces checked against K.

The theorems cover the exported bodies of `choose` and five versions of `advance`. The caller's `print` and the compiler as a whole fall outside the proof. Execution tests check output before a stop. The [SSA proof tests](../../tests/lean_ssa.rs) cover instructions and results before and after SSA conversion.

Follow the [Lean instructions](../../experiments/lean/README.en.md) and the [K proofs, eight execution variants and saved images](../../experiments/k/README.en.md) to reproduce the experiments.

## Where does the work of a Lean elaborator happen in K?

A Lean [elaborator](https://lean-lang.org/doc/reference/latest/Notations-and-Macros/Elaborators/) uses syntax and context such as an expected type to construct a Lean term. Ordinary generated `.lean` files already go through elaboration. Our custom `elab` checks `u8` numerals in handwritten proofs.

K uses `syntax` to describe terms and [`macro`](https://kframework.org/k-distribution/k-tutorial/2_intermediate/01_macros/) to expand shorthand when needed. For `choose`, the [exporter](../../experiments/k/main.rs) constructs terms such as `andThen` directly from HIR. The `rule` declarations determine evaluation order. Both experiments use the names and types resolved by Cerune.

For example, `value < 128` becomes `lt(argument, num(128))`. When it evaluates to false, this rule applies. The operand matched by `_` disappears from the result, so evaluation skips the addition.

```k
rule andThen(truth(false), _) => truth(false)
```

## Progress and next experiments

1. **Verified a single call in K.** [`claim` and `kprove`](https://kframework.org/k-distribution/k-tutorial/1_basic/22_proofs/) checked the four conditions for `choose`. The false claim that 128 returns 131 yielded a counterexample that takes `else` and returns 130.
2. **Caught an invalid input in Lean.** The [proof notation](../../experiments/lean/README.en.md) `ceru8%` lets us apply the existing theorems for [increment](../../experiments/lean/increment.ceru) to check the result at 254 and the overflow site at 255. At 256 the [elaborator](../../experiments/lean/U8Literals.lean) points to the offending digits. Only handwritten proofs use this notation.
3. **Verified for-loop updates.** [Six claims](../../experiments/k/for-spec.k.in) check the order of updates and distinguish overflow in the body, update or return.
4. **Verified while loops.** [Nine claims](../../experiments/k/while-spec.k.in) check four repeated additions, early loop exit and the decisions and outcomes of nested loops.

The [compiler research plan](compiler-roadmap.en.md) uses these experiments to evaluate two potential commands. `emit-lean` would export Lean definitions. `emit-k` would export a K term and identify the rule version it requires. Both commands are proposals. Retain source and IR identifiers, origin maps, tool versions, verification conditions, outcomes and counterexamples for reproduction.
