# Constants in array type lengths

[日本語](constant-array-lengths.ja.md)

## Syntax and types

```cerune
const COUNT: i64 = BASE + 1;
const BASE: i64 = 2;
fn total(values: [i64; COUNT]) -> i64 {
    mut sum: i64 = 0;
    for (value: infer in values) { sum = sum + value; }
    return sum;
}
values: [i64; 3] = [1, 2, 3];
print(total(values)); // 6
```

| Area | Rule |
| --- | --- |
| Length syntax | Positive integer literal, constant name, or `alias::COUNT` |
| Constant type | Any integer type from `i8` through `u64`; value positive and at most `i64::MAX` |
| Computation | Write arithmetic or a function call on the right of `=` in a `const` declaration. Use the result's name in the array type, as in `[T; COUNT]`. |
| Type identity | Compare resolved values; if COUNT is 3, `[T; COUNT]` and `[T; 3]` are the same type |
| Locations | Variables, constants, parameters, returns, product/enum fields, nested arrays, iteration element types |
| Visibility | Imported constants require `pub`; a local private constant may determine a public type's length |

Length syntax does not change index types. A `u64` length constant still produces arrays indexed with `i64`, and `array_len` still returns `i64`. The original constant's name and integer width do not participate in array type identity.

With the development compiler you can compute a length with [`const fn`](constants.en.md). Add `const fn next(n: i64) -> i64 { return n + 1; }` to the opening example and change the initializer for `COUNT` to `next(BASE)`. The result is 3, so `total` still accepts a three-element array and the sum is 6.

## Size an array of label counts

The [label count example](../../tests/constants/origin_counts.ceru) models a 21-byte instruction sequence of the kind Symnexa processes. It records the number of labels pointing to each byte offset from 0 through 20 and to offset 21, just past the final byte.

| Calculation | Result | Reason |
| --- | ---: | --- |
| `BITS = bit_width(ROWS)` | 3 | Three bits hold counts from 0 through 7, including the case where all seven labels point to the same offset. |
| `PER_WORD = 64 / BITS` | 21 | One `u64` holds 21 three-bit counts. |
| `WORDS = word_index(CODE_BYTES) + 1` | 2 | Offsets 0 through 20 fit in the first `u64`. Offset 21 uses the second. |

Run `cerune run tests/constants/origin_counts.ceru`. The first line shows `[3, 21, 2]`. The last number, 2, is the length of `[u64; WORDS]`. Next, `pack` counts the seven labels and `hits` reads the counts at offsets 0, 20 and 21. The first input yields `[2, 3, 2]`. When all seven labels point to offset 20, the result is `[0, 7, 0]`.

The [test that counts function calls](../../tests/constant_array_lengths.rs) expects zero runtime calls to `bit_width` because the compiler has already computed the width. Each input calls `word_index` for seven writes and three reads, giving 20 calls across both inputs.

## Evaluation and dependencies

After name resolution, follow the required constants and types and use the existing constant evaluator to determine lengths. Arithmetic, conversions, `byte_len`, `array_len`, and array/product accesses retain the VM's rules. Forward/shared dependencies are allowed; cycles through types are diagnosed.

For example, `const N: i64 = array_len(DATA); const DATA: [i64; N] = [1];` is cyclic because determining DATA's type already requires N. The compiler does not infer N backwards from the initializer. References and constant-expression eligibility are checked even in short-circuited operands.

When a length calculation constructs a record or enum value, it evaluates only the field defaults it uses. The development compiler also follows constants and calls in each `const fn` body. Reading `COUNT` inside `next`, for example, creates the cycle `COUNT` → `next` → `COUNT`. The compiler checks and evaluates unused constants too.

A public type may use a local private length constant because the resulting type carries a resolved number. This grants no access to that private name from another module and does not permit private element types to leak through public signatures.

## Diagnostics, resources, and observation

- Zero, negative, noninteger, and out-of-range lengths point to the reference in the type. Failures during constant evaluation point to the failing expression in its definition.
- The compiler follows up to 128 levels of type, constant and function dependencies. It allows 100,000 expanded expression nodes per declaration and an expression depth of 128. In the development compiler, an initializer containing a `const fn` call can execute up to 100,000 bytecode instructions, including instructions in the functions it calls.
- A value's expanded aggregate type is limited to 100,000 scalar units and type-computation depth 128. Arrays multiply by length, products sum fields, and enums include the tag and all variant storage. Empty products count as one.
- The limits apply equally to constants, literals, and `infer`. They bound compiler resources, not physical bytes or total program memory. A string counts as one scalar unit regardless of its byte length.
- Compilation failures execute no runtime statements and preserve existing output artifacts. Runtime bounds failures point to the access, rather than the length definition.

The original AST retains the name and Span; code-generation types use resolved numeric lengths. Cerune IR preserves constant definitions/results and adds `array-length %COUNT@ID => 3 [source=… bytes=…]` records for type references. Lengths are not recomputed at runtime; every route receives existing fixed-array operations. Observation metadata grants no interface for modifying constants or running arrays.

## Examples and validation

The [fixed-size aggregation example](../../examples/constant_array_lengths.ceru) covers forward references, nesting, numbers/strings/enums, functions, and copies. The [shared-dimensions example](../../examples/modules/constant_array_lengths.ceru) combines public constants with private implementation sizes.

Known outputs are compared across VM, C, LLVM, QBE, WAT, Windows/Linux ASM, and native objects. The [observation fixture](../../tests/fixtures/observation/constant-array-lengths/) fixes each representation. Tests also cover integer kinds, type identity, cycles, invalid lengths, visibility, resource limits, original files/locations, and prior output.
