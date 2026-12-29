# 整数読取り

[English](README.en.md)

`import "std:num" as num;` と `num::parse_i64` の基本例です。

`values.ceru` は `0042`・i64最小値・範囲外・書式不正を順に読み取ります。全文を検査するため、巨大な数字列の末尾に文字があっても書式不正になります。

実行：`cargo run -- run examples/integer_parsing/values.ceru`

結果は `Value { value }`・`InvalidFormat {}`・`OutOfRange {}`。不正な入力も値なので、`match` で分岐できます。

`cargo run -- run examples/integer_parsing/unsigned.ceru` では、`-0`、i64 の上限を超える値、u64 の最大値、その次の値、負数、末尾が不正な入力を順に試せます。

開発版では [range.ceru](range.ceru) で `海,-42,18446744073709551615` の一部を直接読みます。`海` は UTF-8 で3バイト、コンマは1バイトなので、温度は位置4から7の手前までです。

```sh
cargo run -- run examples/integer_parsing/range.ceru --array-heap-limit 0 --string-heap-limit 0
```

[詳細契約](../../docs/design/integer-parsing.ja.md) / [CLI引数とseed](../arguments/README.md)

`cargo run -- run examples/integer_parsing/widths.ceru` では、温度のように負値を取る `i8` の値を `match` で取り出し、ほかの5型でも範囲と書式を試せます。
