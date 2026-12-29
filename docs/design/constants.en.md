# Compile-time constants

[日本語](constants.ja.md)

## Name a value and use it in an expression

Declare a constant at file scope with `const`, a name, a type and an initializer. The compiler computes the value. Functions, expressions and field defaults can refer to constants declared later in the same file.

```cerune
const STEP: u64 = 64;
const LIMIT: u64 = STEP * 2;
fn capacity() -> u64 { return LIMIT; }
print(capacity()); // 128
```

The Rust API `compile(&str)` accepts the example above. To share a constant across files, write `pub const LIMIT: u64 = 128;` and refer to it as `settings::LIMIT` from the importing file. For declarations with `pub`, load the entry file with `modules::load`.

| Area | Syntax and behavior |
| --- | --- |
| Values | All integer types, `f32`, `f64`, `bool`, `string`, fixed arrays, tuples, structs, enums and combinations of these |
| Initializers | Literals, constants, arithmetic, comparisons, bitwise operations, explicit conversions, short circuiting, `match` expressions, `byte_len`, `array_len`, `concat`, array construction and indexing, field initialization, updates and access. The development compiler also accepts `if` expressions and calls to `const fn` functions. |
| Runtime operations | Read runtime variables, call ordinary functions and produce output in functions or executable statements. |
| Names | The declaration fixes the value. The compiler reports names that collide with types, functions, aliases, variables or parameters in the same file. |
| Visibility | Constants are private to their file by default. A `pub const` uses public types. Its initializer may use private constants. |

An ordinary immutable binding evaluates its initializer at runtime. Each use of a constant receives the value calculated during compilation. Mutating an array or record copied from a constant affects only that copy. Strings retain their exact UTF-8 bytes, including NUL, CR and LF.

## Compute an array length with a function (development compiler)

Use `const fn` to write a calculation that you can call both in a constant initializer and at runtime. In this example each row needs two slots, plus one spare slot for the whole array if requested. The call `slots(1, true)` returns 3. Name that result `COUNT` to use it in the array type `[i64; COUNT]`.

```cerune
const fn slots(rows: i64, spare: bool) -> i64 {
    let pairs: i64 = rows * 2;
    return if spare { pairs + 1 } else { pairs };
}

const COUNT: i64 = slots(1, true);
values: [i64; COUNT] = [10, 20, 30];
print(array_len(values)); // 3
```

The development compiler supports the following operations in [`const fn` declarations (#678)](https://github.com/Cerune-Lang/Cerune/issues/678).

| Purpose | Syntax |
| --- | --- |
| Accept arguments and return a result | Use integers, `f32`, `f64` or `bool` for parameters, the return value and every expression in the body. Use `return` to supply the result. |
| Remember an intermediate result | Declare a local with `let pairs: i64 = rows * 2;`. The `let` prefix is optional. Mark the local `mut` to assign a new value later. |
| Choose a branch or repeat a calculation | Use `if` statements and expressions, `while`, a `for` loop with an initializer, condition and update, `break` and `continue`. |
| Share calculations | Read numeric or Boolean constants and call other `const fn` functions directly by name. Use `pub const fn` to make a function available to other files. |

An array length must be a positive integer. See [array lengths and constant dependencies](constant-array-lengths.en.md) for accepted values and the checks the compiler makes when resolving a type.

## Build a constant table and check it with the same function at runtime

[packet_sizes.ceru](../../examples/packet_sizes.ceru) adds a two-byte header to each payload and pads the packet to a multiple of four bytes. The function `packet_size` divides the total by four and passes the quotient and a Boolean indicating whether there is a remainder to `block_count`. A remainder requires one more block.

| Payload (bytes) | Including header (bytes) | Blocks | Packet size (bytes) |
| ---: | ---: | ---: | ---: |
| 0 | 2 | 1 | 4 |
| 1 | 3 | 1 | 4 |
| 2 | 4 | 1 | 4 |
| 3 | 5 | 2 | 8 |

Run `cerune run examples/packet_sizes.ceru`. The first line shows the value of `TABLE` computed at compile time, `[4, 4, 4, 8]`. The runtime loop calls the same `packet_size` function four times and prints `true` on the next line when all four results match the table.

For an enum, see `COUNT` in [match_values.ceru](../../examples/match_values.ceru). The `match` expression tries patterns in order and evaluates a guard only when its pattern matches. A positive value inside `Some` supplies the array length. The other cases give 1. The example uses 2.

## Which expressions does the compiler check and which does it evaluate?

`const SIZE: i64 = if true { 4 } else { 1 / 0 };` gives 4. Both `if` and `match` evaluate only the selected result, and `false && (1 / 0 == 0)` skips the right operand. The compiler checks names, types, permitted operations and cycles throughout the expression, including skipped branches. For example, replacing `1 / 0` with `SIZE` creates a cycle because the initializer refers back to itself. The compiler also reports cycles between functions declared with `const fn`.

Change only `true` to `false` in the original declaration. The compiler reports `division-by-zero` at `1 / 0` even if `SIZE` is unused. It evaluates each constant independently and checks integer overflow, invalid conversions and out-of-range indices before program output or writes to a destination file. For a failure at runtime, the diagnostic points to the failing operation and earlier output remains visible.

Evaluation uses the VM's numeric operations, conversions and bounds checks. Floating-point operations round at their declared precision. Negative zero, infinities and NaN remain values. NaN payloads and memory layout depend on the implementation. Constants containing strings retain the explicit-target and byte-output rules after evaluation.

### How much work can one initializer perform?

| What the compiler counts | Current limit in the development compiler |
| --- | --- |
| Longest chain of constant and `const fn` declarations, including any previously evaluated part of the chain | 128 levels |
| Nodes in an expanded expression, including defaults | 100,000 per declaration. A record expands only the field defaults it uses. |
| Bytecode instructions executed for an initializer containing a `const fn` call | 100,000 per initializer. The total includes instructions executed in called functions and each repetition of a loop. |

For `TABLE`, a single count covers the construction of all four elements and every call to `packet_size` and `block_count`. Evaluation can finish on instruction 100,000. If it needs another instruction, the compiler stops at that instruction. A runtime call to the same function runs as an ordinary function call.

To inspect the call sequence, make a copy of `packet_sizes.ceru` and replace the `return` statement in `block_count` with `return full / 0;`. Evaluation fails on the first element of `TABLE`, and the `division-by-zero` diagnostic points to `full / 0`. The diagnostic gives the constant name, failure reason, function and instruction count, followed by the call sites. Each `call` entry identifies a file by its `source` number and a byte range by `bytes`. Follow the entries in order from `packet_size(0)` to `block_count(…)`.

## Read the calculation recorded by the compiler

Run `cerune emit-ir examples/packet_sizes.ceru` to inspect the expressions and their computed values.

| Output | What to look for |
| --- | --- |
| `const %TABLE@` | The initializer followed by the computed array and `[compile-time]`. |
| `evaluation steps=` | The number of instructions executed for an initializer containing a `const fn` call. In the development build used for this example, `TABLE` produced `evaluation steps=120`. |
| `const fn %packet_size@` | A function available to constant expressions. The number after its name matches the target number at its call sites. |
| `const %name@ID => value` | The declaration and computed value associated with a use of a constant. |

The compiler registers names and types, checks declarations and evaluates the required expressions and functions in the VM. Cerune IR records each constant's type, initializer, value and source span. Each use has the constant ID and its own `NodeId` and `Span`. Bytecode and generated artifacts use the computed value. The names preserved in debug information depend on the target format.

## Examples and validation

- [constants.ceru](../../examples/constants.ceru) covers typed constants, forward references, functions, record updates, independent copies and short circuiting.
- [modules/constant_settings.ceru](../../examples/modules/constant_settings.ceru) publishes settings and keeps a calibration constant private.
- [modules/constants.ceru](../../examples/modules/constants.ceru) uses imported constants to construct new values.

Tests compare known output across the VM, C, LLVM, QBE, WAT, Windows and Linux assembly and internal objects. The checks cover C and LLVM with and without optimization, special floating-point values and runtime failures at constant use sites. Other tests check compilation failures, visibility, shared dependencies, unused constants and the source locations recorded in IR.
