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
| Constant type | Any integer type from `i8` through `u64`, with a positive value at most `i64::MAX` |
| Computation | Write arithmetic or a function call on the right of `=` in a `const` declaration. Use the result's name in the array type, as in `[T; COUNT]`. |
| Type identity | Compare resolved lengths. If `COUNT` is 3, `[T; COUNT]` and `[T; 3]` are the same type. |
| Locations | Variables, constants, parameters, return types, record and enum fields, nested arrays and iteration element types |
| Visibility | Mark a constant `pub` to use its name in another file. A private constant may determine a public type's length in the same file. |

The element type and the resolved length determine an array's type. Indices and the result of `array_len` have type `i64` even when a `u64` constant supplies the length.

With the development compiler you can compute a length with [`const fn`](constants.en.md). Add `const fn next(n: i64) -> i64 { return n + 1; }` to the opening example and change the initializer for `COUNT` to `next(BASE)`. The result is 3, so `total` still accepts a three-element array and the sum is 6.

## Allocate one reading per active channel (development compiler)

Suppose the first and third of three channels are active. Pass the fixed array `[true, false, true]` to `active_count`. Counting the `true` entries gives the length of the array that holds the readings.

```cerune
const CHANNELS: i64 = 3;

const fn active_count(enabled: [bool; CHANNELS]) -> i64 {
    mut count: i64 = 0;
    for (active: infer in enabled) {
        if active {
            count = count + 1;
        }
    }
    return count;
}

const ACTIVE: i64 = active_count([true, false, true]);
readings: [i64; ACTIVE] = [18, 21];
print(array_len(readings)); // 2
```

The compiler uses `CHANNELS` to resolve the parameter type to `[bool; 3]`. The `for` loop in `active_count` reads each element in order into `active`. Two elements are `true`, so `ACTIVE` is 2 and `readings` has type `[i64; 2]`. Change every flag to `false` and `ACTIVE` becomes 0. The compiler points to `ACTIVE` in `[i64; ACTIVE]` because the length must be positive.

Changing the parameter type to `[bool; ACTIVE]` creates a cycle. Computing `ACTIVE` requires a call to `active_count`, whose parameter type now depends on `ACTIVE`. The compiler reports the cycle. It also follows named lengths in return types and local variables.

## Size an array for the rest of a packet (development compiler)

In [packet_status.ceru](../../experiments/images/packet_status.ceru), `PARTIAL` is the enum value for an eight-byte packet after five bytes have arrived. Append these three lines to the example to store the last three bytes in an array.

```cerune
const N: i64 = missing_bytes(PARTIAL);
tail: [u8; N] = [6, 7, 8];
print(array_len(tail)); // 3
```

The `match` expression in `missing_bytes` selects `PacketStatus::Need { bytes: n } => n`. The arm binds the field to the local name `n`. The constant `N` holds the function's result, 3. Change `PARTIAL` to `COMPLETE` and the function returns 0. The compiler points to `N` in `[u8; N]` because the length must be positive.

Restore `missing_bytes(PARTIAL)` and change `PacketStatus::Complete {} => 0` in the function to `PacketStatus::Complete {} => N`. The compiler checks references in every guard and result expression, including those in skipped arms. It reports the cycle `N` → `missing_bytes` → `N`.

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

After resolving names, the compiler follows the constants and types needed to compute each length. Arithmetic, conversions, `byte_len`, `array_len` and reads from records and arrays follow the VM's rules. A type may use a constant declared later in the file, and several types may share a constant.

For example, in `const N: i64 = array_len(DATA); const DATA: [i64; N] = [1];` the compiler resolves the array type before checking the initializer `[1]`. That type already needs `N`, so the compiler reports the cycle `N` → `DATA` → `N`. It checks references and permitted operations even in short-circuited operands.

When a length calculation constructs a record, it evaluates only the field defaults it uses. For an enum, the compiler resolves array lengths in the fields of every variant. The development compiler also follows constants and calls in each `const fn` body. Reading `COUNT` inside `next`, for example, creates the cycle `COUNT` → `next` → `COUNT`. The compiler checks and evaluates unused constants too.

A public type can use a private length constant in the same file because the type carries the resolved number. The constant's name remains private. Arrays exposed to other files use public element types.

## Diagnostics and compiler limits

For a zero, negative, noninteger or out-of-range length, the diagnostic points to the length in the type. If evaluating a constant fails, the diagnostic points to the failing expression in its definition. Compilation stops before runtime statements execute and preserves existing output files. At runtime, a bounds error points to the expression that read or wrote the indexed element.

| What the compiler checks | Limits in the development compiler |
| --- | --- |
| Types and expressions | The dependency chain through types, constants and functions, the depth of type computation and the depth of an expression each have a limit of 128. An expanded length expression may use 100,000 nodes per declaration. |
| One aggregate type | At most 100,000 scalar units after expansion. For an array, multiply the scalar count of one element by the length. For `[[i64; 3]; 2]`, this gives `3 × 2 = 6`. Records add field counts, with an empty record counting as one. Enums include the tag and storage for all variants. Each string counts as one regardless of byte length. |
| One value used by a `const fn` | Up to 100,000 record fields, enum fields and fixed array elements in total across all levels. Both variants of `PacketStatus` count as two fields, the tag and `bytes`. For `[[i64; 3]; 2]`, two rows and six inner elements give eight. The [temperature `Packet`](constants.en.md#keep-the-last-two-temperatures-in-a-packet) has three fields and two elements in the readings array, for a total of five. |
| One initializer that calls a `const fn` | At most 100,000 bytecode instructions, including those in called functions. The sum of array lengths along the indices of all element assignments also has a limit of 100,000. For `a` of type `[[i64; 3]; 2]`, each `a[i][j] = x;` adds `2 + 3 = 5`. |

The same type limits apply to named constants, literals and `infer`. These counts bound the compiler's work on types. Runtime memory usage is measured in bytes. The [packet examples](constants.en.md#how-much-work-can-one-initializer-perform) show how to count array updates, record and enum fields constructed or copied, and instructions.

The original AST retains the constant name and source `Span`. Along with each constant's initializer and result, Cerune IR shows the position of `COUNT` in a type as `array-length %COUNT@ID => 3 [source=… bytes=…]`. Every executor and code generator uses the length computed at compile time. This information provides a read-only view of the calculation.

## Examples and validation

The [fixed-size aggregation example](../../examples/constant_array_lengths.ceru) covers forward references, nesting, numbers/strings/enums, functions, and copies. The [shared-dimensions example](../../examples/modules/constant_array_lengths.ceru) combines public constants with private implementation sizes.

Known outputs are compared across VM, C, LLVM, QBE, WAT, Windows/Linux ASM, and native objects. The [observation fixture](../../tests/fixtures/observation/constant-array-lengths/) fixes each representation. Tests also cover integer kinds, type identity, cycles, invalid lengths, visibility, resource limits, original files/locations, and prior output.
