# Sum types and exhaustive branching

[日本語](sum-types.ja.md)

**Status: implemented**

## Purpose and syntax

Represent a found value and a missing entry as alternatives of one type. Success values and failure reasons can likewise use distinct variants.

```cerune
enum Lookup { Found { text: string }, Missing, }
fn lookup(key: string) -> Lookup {
    if key == "sky" { return Lookup::Found { text: "空" }; }
    return Lookup::Missing {};
}
match lookup("sky") {
    Lookup::Found { text: value } => { print(value); },
    Lookup::Missing {} => { print("未登録"); },
}
```

| Item | Contract |
| --- | --- |
| Type | Nominal value type declared with `enum`; at least one variant |
| Construction | `Enum::Variant { field: value }`; empty variants still require `{}` |
| Payloads | Named, explicitly typed fields containing numbers, bools, strings, arrays, products, or sums |
| Branching | `match` statements/expressions with `if` guards; each variant needs an unguarded arm; bind each field or discard it with `field: _` |
| Bindings | Immutable copies scoped to the arm. Cerune v0.13.0 accepts `value: (x, _)` to extract the [first tuple element](product-types.en.md) directly |
| Values | Supported in variables, arguments, returns, arrays, products, and constants |
| Modules | `pub enum` exposes all variants and fields; importers use `alias::Enum::Variant` |

Constructors evaluate supplied fields once in source order. Enum payload fields cannot declare defaults. An explicitly constructed product payload follows the ordinary product-default rules.

A match evaluates and copies its subject once and executes only the selected arm. Reassigning the original mutable binding inside an arm does not change extracted values. A return exits its function; break and continue target the enclosing loop. Return analysis accepts a match whose every arm guarantees a return.

Parenthesize constructors used directly as subjects: `match (Lookup::Missing {}) { ... }`. This uses the existing block-condition disambiguation rule.

## Checks and failures

Variants missing an unguarded arm, unreachable patterns after that arm, mixed enum types, subject/pattern type mismatches, and missing, duplicate, or incorrectly typed fields are compile errors. Public enum payloads cannot contain private types. Recursive value types are rejected because their size would be infinite.

Programs can return a value such as `Error { ... }` to represent a recoverable failure. Match does not catch runtime stops such as overflow or division by zero. Failure while evaluating a subject or payload prevents subsequent evaluation and preserves the existing reason, expression span, and prior output.

You can print or compare whole enum values and use guards in [`match` expressions](aggregate-values.en.md). In Cerune v0.13.0, `Hit { row: (_, (_, n)) }` unpacks a nested tuple in one field. For a field containing another enum, bind the field to a name and inspect it with a second `match`. Direct field access, product updates on enums, whole-arm wildcards and implicit error propagation remain open proposals.

## Generic enums

Declare alternatives once, for example `enum Maybe<T> { None, Some { value: T } }`. Write the type as `Maybe<i64>`. Construct a value with `Maybe::<i64>::Some { value: 42 }` and use the same variant spelling in each match arm. The definition and its ordered type arguments identify a concrete type. Imports of the same definition share it. A different definition or payload type produces a different type. Type arguments can themselves be enums, arrays, or named products.

The compiler bundles two Cerune modules. Import `std:option` for `Option<T>` (`None`, `Some { value: T }`) or `std:result` for `Result<T, E>` (`Ok { value: T }`, `Err { error: E }`). Functions can return these values and callers can branch with an exhaustive `match`. A failed operation such as division by zero still stops at its source position. [Example with both modules](../../examples/modules/option_result.ceru)

In `n: i64 = decimal(text)?;`, `Ok` binds the value to `n` and `Err` returns immediately from the function. The corresponding variants of `Option` are `Some` and `None`. [Declarations with `?` and selecting one variant with `binding-else`](error-handling.en.md)

Before constructing IR, the compiler substitutes the concrete payload types and applies the ordinary enum copy, comparison and match rules. `emit-ir` lists the enum template, its concrete type arguments, its definition span and each use span. A function or enum specialization counts towards the shared 256-instance limit and the expansion depth limit of 64.

## Shared representation and observation

After module name resolution, the shared frontend expands enums into tagged products. Every route consumes the same typed IR.

- `emit-ir` shows variant/tag mappings such as `enum %Lookup@0 tags [Found=0, Missing=1]`.
- Internal `$tag` and `$Found$text` storage, subject copies, tag comparisons, and branches remain visible. Source identifiers cannot contain `$`, preventing user-name collisions.
- IR/bytecode mark tag and inactive initialization fields as `[generated]`/`generated`, distinct from explicit source fields and defaults. Fields materialized from evaluated constants are also marked generated.
- Types, fields, constructor values, subject expressions, pattern bindings, and arm operations retain source positions. Generated comparisons use their pattern's location. Observation exposes no API for externally changing tags or values.
- The current layout stores an `i64` tag followed by space for every variant's payload. All variants contribute to the total size. The layout and tag values may change in future versions.
- Inactive storage receives typed zero values. In the development build a dynamic array uses `array_empty::<T>()`. For example, `None` in `Option<Map<u64, (i64, i64)>>` has space for an empty map. This requires neither a key nor a value and runs no user defaults or functions. Patterns expose the active payload only. Expansion is limited to 100,000 nodes per constructor, with a diagnostic at a named-type traversal depth of 128.

Overlapping payload storage is a possible later optimization after validating copies, lifetimes, target layouts, and observation mappings. The current representation prioritizes traceability and identical value semantics across routes.

## Examples and validation

| Example | Coverage |
| --- | --- |
| [sum_lookup.ceru](../../examples/sum_lookup.ceru) | Present/absent values, string/u64, constants, arrays, functions |
| [sum_divide.ceru](../../examples/sum_divide.ceru) | Return success/zero-divisor/overflow alternatives and continue after handling them |
| [sum_values.ceru](../../examples/sum_values.ceru) | Product/array copies, constructor order, reassignment during an arm, no inactive defaults |
| [modules/sum_lookup.ceru](../../examples/modules/sum_lookup.ceru) | Public enum/constants/functions; construction and branching by an importer |

Known output is compared through the VM, unoptimized/optimized C and LLVM, QBE, WAT, Windows/Linux ASM, and the native object encoder. Tests cover nested matches, returning arms, loop control, short circuiting, NUL/CR/LF, unnormalized Unicode, and failure in selected arms or subject evaluation.
