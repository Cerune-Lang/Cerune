# Explicit integer parsing

[日本語](integer-parsing.ja.md)

## Public contract

Import the reserved virtual standard module with `import "std:num" as num;` and call `num::parse_i64(text)`. The result uses the existing enum facility: `num::ParseI64`.

| Result | Meaning |
| --- | --- |
| `Value { value: i64 }` | Success |
| `InvalidFormat {}` | The complete input does not match ASCII `-?[0-9]+` |
| `OutOfRange {}` | Valid syntax, outside the i64 range |

- Leading zeros are accepted; `-0` is zero. The range is -9223372036854775808 through 9223372036854775807.
- Empty input, lone signs, `+`, whitespace, CR/LF, NUL, non-ASCII digits, fractions, exponents, separators and radix prefixes are rejected. No trimming or Unicode normalization occurs.
- Complete syntax validation precedes range checking. Even an enormous digit sequence ending in `x` returns `InvalidFormat`.
- Parsing does not mutate its input, perform I/O, allocate additional strings or retry. Invalid input returns a value; existing resource-limit failures remain execution failures.

`num::parse_u64(text)` reads the same decimal grammar and returns `num::ParseU64`. `Value { value: u64 }` ranges from 0 to 18446744073709551615. `-000` yields zero. A negative nonzero value yields `OutOfRange {}`. Syntax checking continues after the first out-of-range digit.

The 8-, 16- and 32-bit parsers use the same decimal grammar. Each checks the value returned by `parse_i64` against the limits below before converting it to the integer type carried by `Value`.

| Function | Result type | Inclusive range for `Value` |
| --- | --- | --- |
| `parse_i8` | `ParseI8` | −128 … 127 |
| `parse_u8` | `ParseU8` | 0 … 255 |
| `parse_i16` | `ParseI16` | −32768 … 32767 |
| `parse_u16` | `ParseU16` | 0 … 65535 |
| `parse_i32` | `ParseI32` | −2147483648 … 2147483647 |
| `parse_u32` | `ParseU32` | 0 … 4294967295 |

## Reading an integer field in place (development compiler)

Use `import "std:num::range" as field;` and pass the original string with a start byte offset and an exclusive end offset. Try the [sensor example](../../examples/integer_parsing/range.ceru).

| Call | Field | Result |
| --- | --- | --- |
| `field::parse_i64("海,-42,", 4, 7)` | `-42` | `Value{value: -42}` |
| `field::parse_u64("海,-42,", 4, 7)` | `-42` | `OutOfRange{}` |
| `field::parse_i64("海,-42,", 4, 8)` | `-42,` | `InvalidFormat{}` |

Offsets must satisfy `0 <= start < end <= byte_len(text)`. Empty, reversed and out-of-bounds fields and offsets inside a UTF-8 character return `InvalidFormat`. Syntax errors take precedence over overflow. The results use the same `num::ParseI64` and `num::ParseU64` types as the whole-string functions.

[The field parser](../../src/standard/num_range.ceru) scans the original bytes. It needs 0 B of additional array and string space and two call levels for the public function and its helper `magnitude`. If constructing the input stops execution, the diagnostic identifies the original expression and the program retains earlier output.

## Implementation and observation

The whole-string functions check syntax and range in [`src/standard/num.ceru`](../../src/standard/num.ceru). The normal frontend processes this module, leaving its loops, comparisons, arithmetic and enum construction visible from HIR onward. Negative accumulation with checks before multiplication and subtraction accommodates i64::MIN without intermediate overflow.

`std:num` is a version-1 virtual source. Aliased imports share its type identity and SourceId within a compilation. Existing source observation APIs expose the body and distinguish its origin from user sources. Relative imports are unchanged; APIs such as `compile(&str)` do not search files or environment variables. SourceIds identify sources within a compilation, not persistent fixed numbers.

The only new common IR primitive is internal, pure `StringByteAt(value, index)`.

| Property | Contract |
| --- | --- |
| Arguments | string and i64, evaluated once each in that order |
| In range | Return one UTF-8 byte as i64 in 0..255 |
| Out of range | Negative or length-or-greater indices return -1 without a memory read |
| String | Raw bytes including NUL; no decoding, normalization, mutation or allocation |
| Origin | Preserve call NodeId/Span through HIR, MIR, SSA, Bytecode, LIR and code generation |

The bundled `std:num`, `std:num::float` and `std:string` modules resolve `__cerune_string_byte_at` to this operation. User programs can read a byte with `text[i]` or handle an out-of-range index as a value with `try_byte_at` in `std:string`. Executors and generated routes implement byte access, not separate numeric grammars or range algorithms. They do not call libc integer parsers. WAT needs no public memory or new host contract. Observation does not change input or execution state.

## Verification and examples

Independent ASCII grammar checks and Rust i64 parsing supply expected values for HIR, MIR, SSA, VM, C, LLVM, QBE, WAT and Native ASM/Object comparisons. Cases cover bounds, long leading zeros, invalid grammar, UTF-8 bytes, negative/large indices, short circuiting, single argument evaluation, array copies and repeated calls under a small string limit. Native is checked from both MIR and SSA. Existing tool-required CI executes external toolchains.

- [Basic example](../../examples/integer_parsing/README.en.md): success, invalid syntax and range errors.
- [Seed argument example](../../examples/arguments/README.en.md): integer parsing followed by domain checks.

The seed example restricts seeds to 0..2147483646 and counts to 0..100. These are application constraints, not limits of `parse_i64`. Its diagnostics do not automatically echo argument contents.
