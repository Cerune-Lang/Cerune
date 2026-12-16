# Checking short-circuit evaluation with Lean and K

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

## What the experiments establish

```text
branch.ceru → Cerune resolves names and types → HIR
  ├─ Export HIR and the resulting MIR to Lean → prove agreement with the specification
  ├─ Export the HIR function body to K        → apply rules and record branches and outcomes
  └─ Execute in Cerune                        → capture stdout and trace-v1
```

| Check | Evidence |
| --- | --- |
| [Lean theorems](../../experiments/lean/BranchProperties.lean) | For every `x : Fin 256`, `branch_expected` shows that the HIR evaluation agrees with a handwritten specification. `mir_branch_expected` shows that MIR evaluation completes with the same outcome. The outcome includes the site of any overflow. |
| [K rules](../../experiments/k/choose.k) | `andThen` evaluates the left operand first and discards the right operand if the left is false. The [comparison script](../../experiments/k/verify.py) executes all 256 inputs in K and checks the return value or stop reason and site against the Lean specification function. It also detects the faulty short-circuit rule at 128. |
| [Cerune traces](../../tests/execution_output_cli/trace.rs) | The comparison checks output, branch choices, and branch, return and stop sites from HIR, MIR, MIR via SSA and the VM against K. Each site carries a node ID, source ID and byte range. Regression tests compare generated C, LLVM, QBE, WAT and Native (baseline and via SSA) with HIR when their tools are enabled. |

The theorems cover the exported body of `choose`. The caller's `print` and the compiler as a whole fall outside the proof. Execution tests check output before a stop. The [SSA proof tests](../../tests/lean_ssa.rs) cover instructions and results before and after SSA conversion.

Follow the [Lean instructions](../../experiments/lean/README.en.md) and the [K and four-executor comparison](../../experiments/k/README.en.md) to reproduce the experiments.

## Where does the work of a Lean elaborator happen in K?

A Lean [elaborator](https://lean-lang.org/doc/reference/latest/Notations-and-Macros/Elaborators/) uses syntax and context such as an expected type to construct a Lean term. Ordinary generated `.lean` files already go through elaboration. A custom `elab` could help proof authors write Cerune values or expressions more concisely.

K uses `syntax` to describe terms and [`macro`](https://kframework.org/k-distribution/k-tutorial/2_intermediate/01_macros/) to expand shorthand when needed. For `choose`, the [exporter](../../experiments/k/main.rs) constructs terms such as `andThen` directly from HIR. The `rule` declarations determine evaluation order. Both experiments use the names and types resolved by Cerune.

For example, `value < 128` becomes `lt(argument, num(128))`. When it evaluates to false, this rule applies. The operand matched by `_` disappears from the result, so evaluation skips the addition.

```k
rule andThen(truth(false), _) => truth(false)
```

## Proposed experiments in order

1. **Verify one call in K.** Factor one call out of the current 256-input loop. Use [`claim` and `kprove`](https://kframework.org/k-distribution/k-tutorial/1_basic/22_proofs/) to check that 128–253 take `else` and return `x + 2`, while 254–255 stop at that addition. Record each step into the right operand and check that breaking short-circuit evaluation yields a counterexample at 128. Report timeouts and open obligations. Any termination claim needs its own justification.
2. **Try a Lean notation for values.** Prove the same property of [increment](../../experiments/lean/increment.ceru) using ordinary Lean and a custom `elab` over the same definition. Input 254 returns 255, 255 stops at the addition, and the expression checker must reject input 256. Lean 4.34.1 evaluates `#eval (256 : Fin 256).val` to 0, so check the `u8` range before constructing a `Fin`. Keep the notation if it helps locate mistakes or makes the proof easier to read.
3. **Extend to loops and optimization.** Use `advance` from the [Lean experiments](lean-verification.en.md) to track how often `continue` reaches the update and where overflow occurs in K. Keep the original instructions when comparing optimizations. Check that enabling observation preserves output, stop reasons and sites.

The [compiler research plan](compiler-roadmap.en.md) uses these experiments to evaluate two potential commands. `emit-lean` would export Lean definitions. `emit-k` would export a K term and identify the rule version it requires. Both commands are proposals. Retain source and IR identifiers, origin maps, tool versions, verification conditions, outcomes and counterexamples for reproduction.
