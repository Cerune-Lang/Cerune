# Omitting `infer` in bindings

[日本語](infer-omission.ja.md)

## Where you can omit the type

The [Syntax Profile table](syntax-profile.en.md) shows all four combinations of `let` and `infer`. The development compiler’s `[syntax].let` checks only the leading `let`.

Both `value: = 1;` and `value: infer = 1;` infer the type from the initial value `1`. The colon introduces a new binding. Use `value = 2;` to assign a new value to an existing mutable variable.

```cerune
let mut value: = 1;
value = 2;
print(value);
```

Run the [example](../../examples/formatting/infer.ceru) to explore numeric and array types, assignment after a copy, and short-circuit evaluation.

| Position | Example | How Cerune determines the type |
| --- | --- | --- |
| Ordinary binding at the top level, in a function or in a block | `let mut value: = 1;` | The initializer determines the type. The leading `let` is optional. Use `mut` to allow reassignment. |
| `for` initializer | `for (mut i: = 0; i < 3; i = i + 1) {}` | The initializer is `0`. The update clause assigns to the existing variable. |
| [Array iteration](../../examples/array_iteration.ceru) | `for (value: infer in values) {}` | Cerune uses the element type. Write `infer` or a type name before `in`. |
| Constants, parameters, return types and fields | `fn twice(value: i64) -> i64 { return value * 2; }` | Specify the type in the declaration. |

Ordinary bindings and `for` initializers both use `name: type = expression`. Cerune infers the type when the next token after the colon is `=`. An array iteration has no initializer, so `value: in` and `value: = in` are syntax errors.

## Following types and source locations

The parser returns `TypeSpec::Infer` for the omitted type and leaves `=` for the initializer parser. It records spans for the actual source text. Type resolution, HIR, MIR, SSA, the VM and the code generators use the same rules as for an explicit `infer`.

- Use `emit-sources` to see the original spelling and `emit-ir` to inspect resolved types and node IDs. Both spellings preserve default integer types, numeric suffixes, aggregates, evaluation order, short circuiting, copying, mutability and type errors.
- [`fmt --let`](formatting.en.md) adjusts the leading `let` and preserves the spelling of `infer`. An `--infer` option and writing resolved types back to source remain unimplemented.
- Formatting can change byte offsets. Use the NodeId and Span from each compilation to find the expression where execution stopped.

## Verification

1. The [formatter tests](../../src/format/tests.rs) replace `infer` with equal-width spaces to keep offsets stable and compare the entire AST and IR.
2. Compare the [example](../../examples/formatting/infer.ceru), its explicit counterpart and each formatting policy across HIR, MIR, SSA, VM, C, LLVM, QBE, WAT, ASM and Object.
3. Check invalid positions, type errors, stop reasons, prior output, diagnostic locations in each source, comment preservation and the result of formatting twice with the same settings.

## Related proposals

Cerune supports the [`else if` statement](../../examples/else_if.ceru) discussed in [#105](https://github.com/Cerune-Lang/Cerune/issues/105). Omitting `infer` in array iteration and choosing a value with a conditional expression remain proposals.
