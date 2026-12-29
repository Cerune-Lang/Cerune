# Integer parsing

[日本語](README.md)

A basic example of `import "std:num" as num;` and `num::parse_i64`.

`values.ceru` parses `0042`, i64::MIN, an out-of-range value and invalid syntax. Complete syntax validation means a huge digit sequence ending in a letter is still invalid syntax.

Run: `cargo run -- run examples/integer_parsing/values.ceru`

Results are `Value { value }`, `InvalidFormat {}` and `OutOfRange {}`. Invalid input is a value that can be handled with `match`.

In the development compiler, [range.ceru](range.ceru) reads fields of `海,-42,18446744073709551615` in place. The label occupies three UTF-8 bytes and the comma takes one, so the temperature starts at byte 4 and ends just before byte 7.

```sh
cargo run -- run examples/integer_parsing/range.ceru --array-heap-limit 0 --string-heap-limit 0
```

[Contract](../../docs/design/integer-parsing.en.md) / [CLI arguments and seed](../arguments/README.en.md)

Run `cargo run -- run examples/integer_parsing/unsigned.ceru` to try signed zero, a value above i64 maximum, u64 maximum, the next integer, a negative value and an invalid suffix.

Run `cargo run -- run examples/integer_parsing/widths.ceru` to extract a signed `i8` with `match` and try the range and syntax checks for the other five narrow types.
