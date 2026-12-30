# Optional let and formatting

[日本語](README.md)

[bindings.ceru](bindings.ceru) uses `let` for ordinary declarations, for initializers and array iteration. Types, `mut`, evaluation order, short circuiting and array-copy semantics are unchanged. The colon remains required.

Run from the repository root.

```sh
cargo run --quiet -- run examples/formatting/bindings.ceru
cargo run --quiet -- fmt examples/formatting/bindings.ceru --let hide -o target/bindings.ceru
cargo run --quiet -- run target/bindings.ceru
cargo run --quiet -- fmt target/bindings.ceru --let hide --check
```

Both executions produce the same output.

```text
6
2
5
[9, 4]
[2, 4]
false
```

| Selection | Behavior |
| --- | --- |
| `--let preserve` (default) | Keep original prefix choices |
| `--let show` / `hide` | Add/remove declaration prefixes; keep identifiers named let |
| `--infer preserve` / `show` / `hide` | In development builds, keep, insert or omit the inference keyword while retaining type and variable names |
| No destination | Print formatted text to stdout |
| `--check` | Exit 1 when changes are needed; do not modify files |
| `--write` / `-o <file>` | Replace input/save to another file; mutually exclusive |

Comments and literals are retained. Formatting does not load imports or execute code. Compiling the result gives locations corresponding to the formatted source. See the [contract and limits](../../docs/design/formatting.en.md).

## Omitting infer

[comments.ceru](comments.ceru) shares cards among players. Formatting preserves both the nested explanation and the inline note before the divisor. The program prints `4` and the literal string `/* text */`.

```sh
cargo run --quiet -- fmt examples/formatting/comments.ceru
cargo run --quiet -- run examples/formatting/comments.ceru
```

[infer.ceru](infer.ceru) uses `value: = expression;` in ordinary declarations and `for` initializers. With the development compiler, `for (let i:, let mut value: in saved)` gives `i` type `i64` and `value` type `u8` in this example. Adding one to each copy leaves the original `4` for the next loop over `borrow saved[1..2]`. The example also exercises `u64`, floats, strings and short-circuit evaluation.

```sh
cargo run --quiet -- run examples/formatting/infer.ceru
cargo run --quiet -- fmt examples/formatting/infer.ceru --let show --infer show -o target/infer.ceru
cargo run --quiet -- run target/infer.ceru
cargo run --quiet -- emit-ir target/infer.ceru
```

Both executions produce the following output. IR displays the same resolved types as explicit inference.

```text
6
[9, 4]
[2, 4]
0
3
1
5
4
18446744073709551615
1.5
日本語
false
```

For v0.12.0, use `let i: infer, let mut value: infer in saved` and `value: infer in borrow saved[1..2]` for the two loops. `fmt --let` preserves the choice to write or omit `infer`. See [where inference applies and how to trace a value to its source](../../docs/design/infer-omission.en.md).
