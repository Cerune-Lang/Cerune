# Fixed array design

[日本語](fixed-arrays.ja.md)

Status: Implemented

This document records design decisions and observable information for Cerune fixed arrays. Current syntax is defined by the [language reference](../reference/language.en.md).

## What is available

```cerune
values: [i64; 4] = [2, 4, 6, 8];
print(values[2]);
```

`[i64; 4]` is an array containing four `i64` values. `values[2]` reads the third value because indexing starts at zero.

The current fixed-array feature supports:

- grouping a known number of values of one type;
- using a fixed array as a product-type field;
- nesting fixed arrays directly;
- reading one element with an `i64` index;
- copying a complete array into another binding;
- reassigning a complete array to a compatible `mut` binding;
- updating one element or a nested element through a `mut` binding;
- using arrays as function parameters and results;
- aggregation and linear search with loops.

Dynamic lengths are outside the current scope.

## Design decisions

### Constants in type lengths

`[T; COUNT]` and `[T; settings::COUNT]` accept integer constants. Equal resolved numbers produce the same type as literal lengths. Cyclic type/constant dependencies and invalid lengths are diagnosed. The shared aggregate limit is 100,000 expanded scalar units and type-computation depth 128, also applying to literals and `infer`. See [details and observation](constant-array-lengths.en.md).

### Length is part of the type

`[i64; 3]` and `[i64; 4]` are different types. Storage size is therefore known during compilation, and assigning arrays with different lengths is rejected before execution.

### Querying the element count

`array_len(values)` evaluates its argument once and returns the outermost length from its type as `i64`. Matching the index type allows `i < array_len(values)` without conversions. Strings use `byte_len`; distinct names keep the units explicit.

Preserve evaluation as well as the result: `array_len([f(), g()])` executes `f` then `g` once each, with ordinary failure and short-circuit rules. C uses a comma expression that evaluates the argument before the constant length, rather than unevaluated `sizeof`. Other routes also lower the argument before returning the length. Copies may be optimized away while preserving output, failures, and order.

Cerune IR retains `array_len`, its argument, and both NodeIds/Spans. The `array_len [T; N]` bytecode instruction checks the evaluated array's type and length. No dynamic allocation or hidden runtime metadata is added for the length. Constant expressions evaluate the argument and retain the result.

The [aggregation/type example](../../examples/array_length.ceru) and [evaluation-order example](../../examples/array_length_order.ceru) are compared with known output on the VM, C, LLVM, QBE, WAT, Windows/Linux ASM, and internal COFF/ELF. C/LLVM are tested with and without optimization; failure cases also compare prior output, reasons, and original source locations. The [observation fixture](../../tests/fixtures/observation/array-length/) records IR, bytecode, and generated representations of the same small input.

### Arrays are values

Putting an array into another binding copies the whole value. Two bindings do not silently share one hidden mutable region.

This is the same language-level rule as named product types. Physical instructions and memory copies differ by backend without changing Cerune semantics.

Updating an element of a `mut` array changes only the value held by that binding. An array copied to another binding before the update remains unchanged. Element assignment does not introduce shared mutable storage.

### Fixed-size values compose

A named product type may be an array element, and a fixed array may be a field of a product type.

```cerune
type Point {
    x: i64,
    y: i64,
}

type Path {
    points: [Point; 4],
}
```

Arrays and product types still copy as independent values when combined. The frontend rejects a type such as `type Node { children: [Node; 1], }` because its size would be infinite even though the cycle passes through an array.

Fixed arrays may also be nested directly.

```cerune
matrix: [[i64; 3]; 2] = [[1, 2, 3], [4, 5, 6]];
print(matrix[1][2]);
```

An inner array is also one value. Copying or reassigning the complete array copies every level. In `matrix[row][column]`, the outer and inner indices are checked separately.

### Every index is checked

Valid indices range from `0` through `length - 1`. Negative indices and indices greater than or equal to `length` are out of bounds.

The Cerune VM and every generated route perform the check: C, LLVM IR, QBE IR, WebAssembly Text, and Windows x86-64 assembly. Silently removing the check as an optimization would change current language semantics.

For element assignment, indices are evaluated one at a time from left to right and each level is bounds-checked immediately. The right-hand side is evaluated only after every index is valid, followed by one write. A failed check leaves the array unchanged and does not evaluate the right-hand side.

## Observable information

| Stage | Preserved information |
| --- | --- |
| AST | Element type syntax, length, elements, index expressions, assignment root and index path, and spans |
| Cerune IR | Resolved `[element; length]`, `array[...]`, `index(...)`, and typed assignment targets |
| Bytecode | `array.new`, `array.get`, `array.check`, `array.assign`, and instruction origin |
| Cerune VM | Array value, element type, length, failing index, and instruction position |
| Backend IR | Recursive types, placement, copies, each bounds check, element-address calculation, and load, store, or aggregate copy |
| Artifact | Backend-specific array representation and executable bounds checks |

The type carries the length. For example, `[i64; 4]` has four elements at every stage.

### Reading a table of numbers

The [packet benchmark](../../experiments/timing/packet_sizes.ceru) reads a string from the command line. Its `from_table` function only reads four integers. The development [compiler](../../src/ir/ownership.rs) checks a function's parameters, return type, intermediate values and operations. If the calculation uses only numbers, booleans and read-only local fixed arrays of those values, it can omit helpers for retaining and releasing references.

Run `cerune emit-ir experiments/timing/packet_sizes.ceru` and look for `from_table`. The `add.i64` that updates the sum contains an `index` expression. The [regression test](../../src/ir/image/tests/fixed.rs) checks that the index function runs once and that an invalid index stops at the failing expression with all prior output intact. A second test fills a table with a concatenated string and checks that the next call can use the same memory allowance.

Replaying a saved file preserves the recorded instruction IDs. Rebuilding with a different number of helpers can change generated `NodeId` values. Compare source locations, operation order and values across compiler builds.

## Backend representation

| Backend | Array | Bounds check |
| --- | --- | --- |
| C | A dedicated `struct` containing a C array | `cerune_array_get_*` / `cerune_array_at_*` helpers per used type and length |
| LLVM IR | `[N x element]` | Internal get/set helpers per used type and length; failure calls `llvm.trap` |
| QBE IR | Stack storage with 8-byte scalar units and product stride derived from fields | Comparisons and branches; failure calls `abort` |
| WebAssembly Text | Linear memory with 8-byte scalar units and product stride derived from fields | `i64.lt_s` / `i64.ge_s`; failure executes `unreachable` |
| Windows x86-64 | One stack slot per scalar and multiple field-derived slots per product value | Negative and upper-bound comparisons; failure reports diagnostics then fast-fails |
| Cerune bytecode | A typed array value | The VM checks `array.get` and `array.check` |

QBE, WebAssembly, and Windows x86-64 currently reserve 8-byte units even for 4-byte scalar values. A product or array element uses the storage required by the complete value as its stride. This simple, observable layout is a backend-lowering choice, not part of the Cerune type meaning.

## Information visible to observers

The read-only observation API exposes array types, lengths, binding IDs, instruction numbers and memory addresses. An out-of-range index stops the program before it can read or write that element.

Artifacts and observations can contain array values. Use shareable inputs for tests you plan to publish.

## Iteration

`for (value: infer in values)` visits elements in order. It copies the subject once on entry and passes each element by value. See [array iteration](array-iteration.en.md) for index bindings, `mut`, loop control, and observation.

## Current limits

- Element types are `bool`, any integer kind (including `u64`), `f32`, `f64`, `string`, named product types, sum types, or fixed arrays.
- Length is a positive integer.
- Empty array literals are unavailable.
- Whole-array `==` / `!=` and `print` follow the shared [ordering and display rules](aggregate-values.en.md).

Unsupported forms are diagnosed in the frontend instead of acquiring different behavior in different backends.
