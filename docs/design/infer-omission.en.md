# Omitting `infer` in bindings

[日本語](infer-omission.ja.md)

## Where you can omit the type

The [Syntax Profile table](syntax-profile.en.md) shows all four combinations of `let` and `infer`. In development builds, setting `let = "required"` and `infer = "forbidden"` under `[syntax]` in `Cerune.toml` selects the spelling in the example below.

Both `value: = 1;` and `value: infer = 1;` infer the type from the initial value `1`. The colon introduces a new binding. Use `value = 2;` to assign a new value to an existing mutable variable.

```cerune
let mut value: = 1;
value = 2;
print(value);
```

Run the [example](../../examples/formatting/infer.ceru) to explore numeric and array types, assignment after a copy, and short-circuit evaluation. The table below shows spellings accepted by the grammar.

| Position | Example | How Cerune determines the type |
| --- | --- | --- |
| Ordinary binding at the top level, in a function or in a block | `let mut value: = 1;` | The initializer determines the type. The leading `let` is optional. Use `mut` to allow reassignment. |
| Tuple destructuring | `(a, (_, b)): = (1, (false, 2));` | The initializer supplies the type of the whole tuple. Write `infer` just once, after the colon following the outermost `)`. |
| `for` initializer | `for (mut i: = 0; i < 3; i = i + 1) {}` | The initializer is `0`. The update clause assigns to the existing variable. |
| [Array iteration](array-iteration.en.md) | `for (i:, value: in values) {}` | The index is `i64`. The array supplies the element type. Development builds allow either occurrence of `infer` to be omitted. |
| Constants, parameters, return types and fields | `fn twice(value: i64) -> i64 { return value * 2; }` | Specify the type in the declaration. |

In the [`binding-else` statement](error-handling.en.md) `E::A { x: n } = v else { return; };`, the pattern `x: n` binds the value of field `x` to the name `n`. Here `syntax.let` controls the prefix of the statement, and `x: n` stays the same under every `syntax.infer` setting.

After a colon, `=` introduces the initializer. Inside an array loop, `,` ends the index binding and `in` ends the element binding. A type can appear in either position, as in `for (i: i64, value: in readings)` or `for (i:, value: u8 in readings)`. With v0.12.0, write `infer` or the type after both colons.

`for (value: = in readings)` is a syntax error because `=` requires an initializer expression. `for (value in readings)` lacks the colon required for a declaration.

## Following types and source locations

The parser produces `TypeSpec::Infer` for either spelling. The token after an omitted type belongs to the initializer or the loop. For example, in `for (i:, v: in a)` the bindings span `i:` and `v:`. Type resolution, HIR, MIR, SSA, the VM and the code generators use the existing inference and iteration rules.

- Use `emit-sources` to see the original spelling and `emit-ir` to inspect resolved types and node IDs. Both spellings preserve default integer types, numeric suffixes, aggregates, evaluation order, short circuiting, copying, mutability and type errors.
- With standalone [`cerune fmt`](formatting.en.md), `--infer show` produces `value: infer = 1;`, `--infer hide` produces `value: = 1;` and the default `--infer preserve` keeps the original spelling. The `--let` option controls the leading `let`. An explicit type such as `value: i64 = 1;` stays the same with every `--infer` option.
- Formatting can change byte offsets. Use the `NodeId` and `Span` from each compilation to find the expression where execution stopped.

## Verification

These tests cover diagnostics and execution across the spellings.

1. The [project tests](../../tests/modules/project_let.rs) change one spelling at a time in a tuple, a `for` initializer, an array index and an element binding. They check that `infer = "required"` points to the colon and `"forbidden"` points to `infer`. The accepted program uses a variable named `infer` and prints `5`.
2. The [formatter tests](../../src/format/tests.rs) align the start and end of each binding using spaces, then compare the complete AST and IR. [Iteration tests](../../tests/array_iteration.rs) check the expression and output before a stop in each spelling.
3. Use the [example](../../examples/formatting/infer.ceru), its explicit counterpart and the formatted versions as [shared test cases](../../tests/formatting/routes.rs) across HIR, MIR, SSA, VM, C, LLVM, QBE, WAT, ASM and Object. Also check invalid positions, type errors, stop reasons, prior output, diagnostic locations, comment preservation and the result of formatting twice with the same settings.

## Choosing an initial value

Alongside the [`else if` statement](../../examples/else_if.ceru) discussed in [#105](https://github.com/Cerune-Lang/Cerune/issues/105), development builds support an [`if` expression](../../examples/value_selection.ceru) as an initializer. In `count: = if ready { 1u8 } else { 0 };`, the first branch gives both `count` and `0` the type `u8`, just as it would with `count: infer =`.

An expression uses the same `if` and `else if` as a statement. Reading the conditions in order shows which value wins. The alternative `?:` would need an additional rule for grouping nested expressions. A trailing `?` signals a possible early return to the caller.

In `if ready { 1 } else { 2u8 }` with no expected type, the first arm defaults to `i64` and the type checker reports a mismatch at `2u8`. This also applies inside a tuple. Writing `count: u8 = if ready { 1 } else { 2u8 };` supplies `u8` for both arms.
