# Compile-time constants

[日本語](constants.ja.md)

**Status: implemented**

## Syntax and purpose

Share settings, calibration values, and fixed data between files.

```cerune
const STEP: u64 = 64;
const LIMIT: u64 = STEP * 2;
fn capacity() -> u64 { return LIMIT; }
print(capacity()); // 128
```

Declare a constant at file scope with an explicit type and an initializer. Functions, expressions and field defaults can refer to constants declared later in the same file.

The Rust API `compile(&str)` accepts the example above. To share a constant across files, write `pub const LIMIT: u64 = 128;` and refer to it as `settings::LIMIT` from the importing file. For declarations with `pub`, load the entry file with `modules::load`.

| Area | Syntax and behavior |
| --- | --- |
| Values | All integer types, `f32`, `f64`, `bool`, `string`, fixed arrays, tuples, structs, enums and combinations of these |
| Expressions | Literals, constants, arithmetic, comparisons, bitwise operations, explicit conversions, short circuiting, `if` expressions (development compiler), `match` expressions, `byte_len`, `array_len`, `concat`, array construction and indexing, field initialization, updates and access |
| Runtime operations | Read runtime variables, call ordinary functions and produce output in functions or executable statements |
| Names | No assignment. Collisions with types, functions, aliases, variables, or parameters in the same file are diagnosed |
| Visibility | File-private by default. A `pub const` type cannot contain private types; its initializer may use private constants |

An ordinary immutable binding evaluates its initializer at runtime. A constant evaluates at compilation and supplies that result at each use. It adds no shared runtime variable or initialization function. Mutating an array or struct copied from a constant leaves the constant and other copies independent. Strings retain exact UTF-8, NUL, CR, and LF bytes without normalization.

## Compare a constant table with a runtime calculation

Running [packet_sizes.ceru](../../examples/packet_sizes.ceru) with the development compiler prints `[4, 4, 4, 8]` followed by `true`. Add a two-byte header to a payload of zero to three bytes, then pad the packet to a multiple of four bytes. Each `if` expression in `TABLE` selects 4 if the total fits in one block and 8 otherwise. At runtime, `packet_size` rounds up the block count to compute the padded length. The loop checks all four results against the table.

For an enum, see `COUNT` in [match_values.ceru](../../examples/match_values.ceru). The `match` expression tries patterns in order and evaluates a guard only when its pattern matches. A positive value inside `Some` supplies the array length. The other cases give 1. The example uses 2.

## Evaluation and diagnostics

Evaluation uses the VM's numeric operations, conversions, and bounds checks. Integer overflow fails; floating-point operations round at their declared precision. Negative zero, infinities, and NaN remain values. NaN payloads and physical layout are not guaranteed.

`const SIZE: i64 = if true { 4 } else { 1 / 0 };` gives 4. Both `if` and `match` evaluate only the selected result, and `false && (1 / 0 == 0)` skips the right operand. The compiler checks types, names, cycles and allowed operations throughout the expression. Add this declaration to `packet_sizes.ceru` and replace `1 / 0` with `packet_size(3)` to trigger a diagnostic for an ordinary function call even in the skipped branch. Each referenced constant is also evaluated independently.

Change only `true` to `false` in the original `SIZE` declaration and the compiler reports `division-by-zero` at `1 / 0` even if `SIZE` is unused. These checks run before program output or writes to the destination file. They also cover integer overflow, invalid conversions and out-of-range indices. If an operation inside a function fails at runtime, the diagnostic points to that operation and earlier output remains visible.

Constants containing string expressions retain the existing explicit-target and byte-output rules after evaluation.

Dependencies need not follow declaration order. Cycles are rejected, and traversal through unevaluated dependencies is limited to 128 levels. Expansion of each constant expression, including defaults, is limited to 100,000 nodes. Struct constants evaluate only the defaults they use. Explicit fields and update expressions do not re-evaluate omitted defaults.

## Representation and implementation

1. Register types and constant names; type-check all declarations.
2. Resolve dependencies and pass only effect-free IR to the VM evaluator.
3. Keep each declaration's type, initializer, evaluated value, and Span in Cerune IR. Uses retain a constant ID and independent NodeId/Span.
4. Lower evaluated values through every route, without re-running initializer arithmetic at runtime.

Run `cerune emit-ir examples/packet_sizes.ceru` and find `TABLE`. Its initializer is followed by the computed array and `[compile-time]`. At each use, `const %name@ID => value` identifies the declaration. Bytecode and generated artifacts use the evaluated value. The names preserved in debug information depend on the target format.

Support for calling ordinary functions in constant expressions is under discussion in [#678](https://github.com/Cerune-Lang/Cerune/issues/678). Integer constants can specify lengths such as `[i64; LIMIT]`. See [array lengths and constant dependencies](constant-array-lengths.en.md).

## Examples and validation

- [constants.ceru](../../examples/constants.ceru): typed constants, forward references, functions, struct updates, independent copies, and short circuiting.
- [modules/constant_settings.ceru](../../examples/modules/constant_settings.ceru): public settings and a private calibration constant.
- [modules/constants.ceru](../../examples/modules/constants.ceru): consume imported constants and construct independent values.

Known output is compared across VM, C, LLVM, QBE, WAT, Windows/Linux assembly, and internal objects. C/LLVM run with and without optimization; special floating-point values and runtime failures at constant use sites are covered. Separate tests check compilation failures, visibility, diamond dependencies, unused constants, and IR origins.
