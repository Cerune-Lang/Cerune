# Changing block and declaration styles

[日本語](README.md)

Use the v0.14.0 `cerune` command from the repository root. For examples that save formatted files, create the `target` directory if needed and choose a new filename for `-o`.

## Convert indentation to braces

[blocks.ceru](blocks.ceru) checks buses with 0, 2 and 5 seats available and returns the index of the first bus that fits the entire group. It uses indentation for the bodies of the `bus` function, `for`, `while`, `if` and `else`.

```sh
cerune run examples/formatting/blocks.ceru
cerune fmt examples/formatting/blocks.ceru --blocks braces -o target/buses.ceru
cerune run target/buses.ceru
cerune fmt target/buses.ceru --blocks braces --check
cerune fmt target/buses.ceru --blocks indent
```

One person can take the bus at index 1. Groups of three and five can take the bus at index 2. A group of seven has to wait. Both files print the following lines.

```text
1
2
2
wait
```

The `--check` command exits with code 0. The last command previews conversion back to indentation. In `for (index:, free: in borrow seats):`, the two colons inside the parentheses belong to declarations. The final colon starts the body. See [which bodies can use braces or indentation](../../docs/design/syntax-profile.en.md#choosing-braces-or-indentation).

## Omit let in declarations

[bindings.ceru](bindings.ceru) uses `let` in variable declarations, `for` initializers and array iteration. Omitting the leading `let` keeps the colon and the `mut` keyword that allows updates.

```sh
cerune run examples/formatting/bindings.ceru
cerune fmt examples/formatting/bindings.ceru --let hide -o target/bindings.ceru
cerune run target/bindings.ceru
cerune fmt target/bindings.ceru --let hide --check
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
| `--let preserve` (default) | Keep the original choice for each declaration |
| `--let show` / `hide` | Add or omit a leading `let` while keeping identifiers named `let` |
| `--infer preserve` / `show` / `hide` | Keep, insert or omit the inference keyword |
| `--blocks preserve` / `braces` / `indent` | Keep each block’s spelling, use braces throughout or use indentation throughout where supported |
| No destination | Print formatted text to stdout |
| `--check` | Exit 0 for a formatted file or 1 when changes are needed. The file stays intact |
| `--write` / `-o <file>` | Update the input or save under a specified name |

The formatter reads the input file’s syntax and preserves comment and string contents. Compiling the formatted file gives diagnostics at positions in that file. See [comment placement and saving](../../docs/design/formatting.en.md).

## Preserve comments

[comments.ceru](comments.ceru) shares cards among players. Formatting preserves both the nested explanation and the inline note before the divisor. The program prints `4` and the literal string `/* text */`.

```sh
cerune fmt examples/formatting/comments.ceru
cerune run examples/formatting/comments.ceru
```

## Omitting infer

[infer.ceru](infer.ceru) uses `value: = expression;` in ordinary declarations and `for` initializers. `for (let i:, let mut value: in saved)` gives `i` type `i64` and `value` type `u8` in this example. Adding one to each copy leaves the original `4` for the next loop over `borrow saved[1..2]`. The example also exercises `u64`, floats, strings and short-circuit evaluation.

```sh
cerune run examples/formatting/infer.ceru
cerune fmt examples/formatting/infer.ceru --let show --infer show -o target/infer.ceru
cerune run target/infer.ceru
cerune emit-ir target/infer.ceru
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
