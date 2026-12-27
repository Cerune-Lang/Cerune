# Read a decimal string as f32 or f64

[日本語](float-parsing.ja.md)

Import `"std:num::float" as num` and call `num::parse_f32(text)` or `num::parse_f64(text)`. Run the example with `cerune run examples/float_parsing/values.ceru`.

| Input | Type | Result |
| --- | --- | --- |
| `"-12.5e1"` | f64 | `Value { value: -125 }` |
| `"16777217"` | f32 | `Value { value: 16777216 }` |
| `"16777219"` | f32 | `Value { value: 16777220 }` |
| `"-0.0"` | f64 | Negative zero |
| `"1e309"` | f64 | `OutOfRange {}` |
| `"1.2.3"` | f32 | `InvalidFormat {}` |

## Read a number between separators

In development builds, `parse_f32_in(text, start, end)` and `parse_f64_in(text, start, end)` read the original string from byte `start` up to, but excluding, byte `end`. Both offsets are zero-based `i64` values. In `"星|1.5|-0.5|0.25"`, the first number starts at offset 4 because `星` takes three UTF-8 bytes and `|` takes one.

```cerune
import "std:num::float" as num;

line: = "星|1.5|-0.5|0.25";
print(num::parse_f64_in(line, 4, 7));
print(num::parse_f64_in(line, 8, 12));
print(num::parse_f32_in(line, 13, byte_len(line)));
```

[This example](../../examples/float_parsing/ranges.ceru) returns `1.5`, `-0.5` and `0.25` in successive `Value` results. Try it with zero additional capacity for dynamic arrays and strings.

```sh
cerune run examples/float_parsing/ranges.ceru --array-heap-limit 0 --string-heap-limit 0
```

Use `0 <= start < end <= byte_len(text)`. Empty, reversed or out-of-bounds ranges and offsets inside a UTF-8 character produce `InvalidFormat`. Selecting the first two bytes of `"1e+2"` reads just `"1e"`. The exponent needs a digit within the selected range, so this also gives `InvalidFormat`.

The same technique works for a row of model weights once you know the separator positions. Extracting a 256-byte field from a longer line with `std:string::slice` uses [2,048 bytes for a temporary array](strings.en.md) of 256 `u8` elements and 256 bytes for the substring. The range functions read digits directly from the line and use the same rounding calculation as the whole-string functions.

## Input and rounding

The ASCII grammar is `[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?`. It accepts `+.5`, `1.` and `1e-3`. Whitespace, line endings, NUL, non-ASCII digits, `NaN`, `inf` and digit separators produce a format error. An invalid suffix returns `InvalidFormat` even after very large digits.

Parsing chooses the nearest value of the requested type. At equal distances it chooses the significand whose last bit is zero. This rounds the first f32 example down and the second up. The same rule applies to subnormals. A value that rounds to zero keeps its sign. A value that would round to infinity returns `OutOfRange`. Match on `ParseF32` or `ParseF64` to handle format and range errors.

## Inspect the calculation

Use `emit-sources` to read the virtual source `std:num::float`. Use `emit-ir` to inspect its digit reads, integer arithmetic and rounding decisions. Programs that only parse integers can continue importing `std:num`.

1. Scan the complete grammar. Locate the first nonzero digit and combine the decimal point position with the exponent.
2. Convert the first 800 significant digits to an integer numerator and denominator. Record whether any later digit is nonzero. Each f64 midpoint is a product of an integer of at most 54 bits and a power of two. Its smallest binary exponent is −1075, giving at most 768 significant decimal digits. Keeping 800 digits distinguishes a midpoint from an input that crosses it in the remaining digits.
3. Align the leading bits and divide to obtain 24 significant bits for f32 or 53 for f64. Subnormal values have fewer significant bits. The next bit, the remainder and the trailing-digit flag determine the rounding. Each working integer fits in a fixed array of 128 words of 30 bits each.

[Bundled implementation](../../src/standard/num_float.ceru) · [Inputs and expectations used across routes](../../tests/program_arguments/float_parsing.rs)
