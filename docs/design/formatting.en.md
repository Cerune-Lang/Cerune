# Formatting declarations and blocks

[日本語](formatting.ja.md)

## Try one file

Cerune v0.13.0 added `cerune fmt` options for the leading `let` and [`infer` at an inferred type](infer-omission.en.md). The v0.14.0 development compiler can also change block delimiters, condition parentheses and single-expression function bodies. You can use `--let`, `--infer`, `--blocks`, `--conditions` and `--function-bodies` once each. All five default to `preserve`, keeping the original spelling. Use `show` to include `let` or `infer` and `hide` to omit it.

The first two commands preview the formatted source on stdout. The third checks whether the file needs changes. The last saves them.

```sh
cerune fmt src/main.ceru --infer show
cerune fmt src/main.ceru --let show --infer hide
cerune fmt src/main.ceru --let show --infer hide --check
cerune fmt src/main.ceru --let show --infer hide --write
```

The table shows the part of each line containing the declaration.

| Input | Options | Formatted source |
| --- | --- | --- |
| `for (i:, v: in a)` | `--let show` | `for (let i:, let v: in a)` |
| `for (i:, v: in a)` | `--infer show` | `for (i: infer, v: infer in a)` |
| `for (i:, v: in a)` | `--let show --infer show` | `for (let i: infer, let v: infer in a)` |
| `let mut n: infer = 1;` | `--let hide --infer hide` | `mut n: = 1;` |
| `(x, (_, y)): = pair;` | `--let show --infer show` | `let (x, (_, y)): infer = pair;` |
| `infer: infer = 1;` | `--infer hide` | `infer: = 1;` |
| `let: i64 = 1;` | `--let show --infer show` | `let let: i64 = 1;` |

The prefix `let` goes before `mut` and at the start of the outer declaration for a tuple. In a `for` loop, the formatter handles the initializer, index and element declarations individually and keeps the assignment in the update clause. Type names, variable names, calls like `let(...)` and assignments like `let = ...` stay intact. Constants, parameters and fields keep their declared types.

For [`binding-else`](error-handling.en.md), `--let show` adds a leading `let` to `E::A { x: n } = v else { return; };`. The option `--let hide` removes only that prefix. The pattern `x: n` matches a field to a variable name, so it stays the same with every `--infer` option. The parser reads both spellings as `StmtKind::BindingElse`.

## Converting braces and indentation

Save the following example as `show.ceru`. The function prints `value` for a positive argument and always prints `0` at the end.

```cerune
fn show(n: i64) -> void {
    if n > 0 { // positive
        value: = if n == 1 { 10 } else { 20 };
        print(value); // result
    } // end of test
    print(0);
}

fn main() -> void {
    show(1);
}
```

```sh
cerune fmt show.ceru --blocks indent
cerune fmt show.ceru --blocks indent -o indented.ceru
cerune fmt indented.ceru --blocks indent --check
cerune fmt indented.ceru --blocks braces
```

The first command previews the following text. The second saves it to `indented.ceru`. The third exits with code 0. The last previews conversion back to braces.

```cerune
fn show(n: i64) -> void:
    if n > 0: // positive
        value: = if n == 1 { 10 } else { 20 };
        print(value); // result
    // end of test
    print(0);

fn main() -> void:
    show(1);
```

The function body and the `if` statement now use indentation. The `if` expression that chooses a value keeps its braces. Run either file with `cerune run` to see `10` followed by `0`.

The `// positive` comment stays at the end of the header and `// result` stays after the call. The `// end of test` comment following the closing brace moves to its own line outside the `if` statement. It stays on its own line when you convert back to braces.

Use `--blocks preserve` to keep each block’s spelling in a file that uses both. See [eligible bodies and nested examples](syntax-profile.en.md#choosing-braces-or-indentation) to check which `if` owns an `else`.

Use the v0.14.0 development build to convert the `binding-else` in the [numeric row example](error-handling.en.md#sum-numeric-rows-with-binding-else). Choose a new filename for the output.

```sh
cerune fmt examples/modules/total.ceru --blocks indent -o total-indented.ceru
cerune run total-indented.ceru
cerune fmt total-indented.ceru --blocks braces
```

`--blocks indent` changes `else {` to `else:` and removes the closing `};`. It keeps `{ value: n } =` and `continue;` intact. The program prints `skipped` twice, followed by `7`. The last command previews the result with `else {` and `};` restored.

## Converting condition parentheses

Use `show.ceru` above to change both the `if` statement and the `if` expression that selects a value. Choose a fresh output filename.

```sh
cerune fmt show.ceru --blocks indent --conditions parenthesized -o wrapped.ceru
cerune fmt wrapped.ceru --conditions parenthesized --check
cerune fmt wrapped.ceru --conditions bare
```

In `wrapped.ceru`, the two lines now read `if (n > 0): // positive` and `value: = if (n == 1) { 10 } else { 20 };`. The second command exits with status 0. The final preview restores `if n > 0:` and `if n == 1` while keeping indentation and comments.

`--conditions parenthesized` keeps any existing pairs around the whole condition. `--conditions bare` turns `while ((n > 0))` into `while n > 0` in one pass. [Parentheses around part of an expression or required by a constructor](syntax-profile.en.md#choosing-parentheses-around-conditions) stay in place. If adding parentheses would exceed the syntax nesting limit, the formatter reports the reason and leaves the destination intact.

## Converting function bodies

Save the [two warehouse movements](syntax-profile.en.md#writing-a-function-as-an-expression) as `stock.ceru`. Start with the version of `record` that returns a value after `=>`.

```sh
cerune fmt stock.ceru --function-bodies block --blocks indent -o stock-long.ceru
cerune run stock-long.ceru
cerune fmt stock-long.ceru --function-bodies expression
cerune fmt examples/inventory/stock.ceru --function-bodies expression
```

The first command writes this definition to `stock-long.ceru`. Running the file prints `(2, 0)`, the same result as the original.

```cerune
fn record(total: Total, change: i64) -> Total:
    return Total { rows: total.rows + 1, net: total.net + change };
```

The third command previews the conversion back to `=> Total { rows: total.rows + 1, net: total.net + change };`. Run the fourth command at the repository root. In the [module used by the inventory examples](../../examples/inventory/stock.ceru), `const fn movement` and `pub fn record` become expression bodies. The multiple statements in `show` keep their block.

When expanding an arrow with `--function-bodies block`, choose `--blocks indent` for indentation. Use `--blocks preserve` or `--blocks braces` to enclose the new block in braces. Existing blocks keep their own spelling with `--blocks preserve`. Setting only `--blocks` keeps expression bodies intact. The [conversion tests](../../src/format/function_bodies.rs) also check comments around `return` and the arrows in `match` arms.

## Checking project spelling

In the [counter walkthrough](project-core.en.md#use-indentation-in-the-counter), `Cerune.toml` sets `let`, `infer` and `blocks` in the `[syntax]` table. Add `conditions` to choose how to write conditions and `function_bodies` to choose how to return a single expression. Both `cerune project fmt` and `cerune project lsp` read this table. To try the same formatting on a standalone file, combine the corresponding options in the last column.

| Key in `Cerune.toml` | Value | Standalone `cerune fmt` option |
| --- | --- | --- |
| `let` or `infer` | `"optional"` or omitted | `--let preserve` or `--infer preserve` |
| `let` or `infer` | `"required"` | `--let show` or `--infer show` |
| `let` or `infer` | `"forbidden"` | `--let hide` or `--infer hide` |
| `blocks` | `"either"` or omitted | `--blocks preserve` |
| `blocks` | `"braces"` | `--blocks braces` |
| `blocks` | `"indent"` | `--blocks indent` |
| `conditions` | `"either"` or omitted | `--conditions preserve` |
| `conditions` | `"parenthesized"` | `--conditions parenthesized` |
| `conditions` | `"bare"` | `--conditions bare` |
| `function_bodies` | `"either"` or omitted | `--function-bodies preserve` |
| `function_bodies` | `"block"` | `--function-bodies block` |
| `function_bodies` | `"expression"` | `--function-bodies expression` |

When checking a project, the compiler checks the entry and the project files it loads, reporting the first spelling violation after parsing. In `mut let: = 1;` the variable is named `let`. If both words are required, the first diagnostic points to `mut` and suggests adding `let`. Then add `infer` after the colon to get `let mut let: infer = 1;`. This check precedes type checking, execution, code generation and library packaging.

The `cerune project lsp` server checks the sources reached by the chosen target, including unsaved changes. When asked to format a file in the project's source directories, it also suggests edits for files the target has yet to import. Apply and save the edits in the editor. Restart the server after changing the settings.

Dependencies, their relative imports and bundled standard modules retain their spelling regardless of the consuming project’s settings. Files from dependencies and virtual documents receive single-document diagnostics and preserve the spelling of each declaration, block, condition and function when formatted, just as with standalone `cerune lsp`. Open a dependency as a project to use that package’s own settings.

## Output and saving

Standalone `cerune fmt` uses its command-line options even with a nearby `Cerune.toml`. It accepts one UTF-8 file up to 8 MiB and checks syntax only. You can format a file before fetching dependencies, checking types or running the program. Choose one output mode.

| Option | Behavior |
| --- | --- |
| Omitted | Preview the formatted source on stdout. |
| `--check` | Exit 0 if the file matches. Otherwise report that formatting is needed on stderr and exit 1. Stdout stays empty and the file stays intact. |
| `--write` | Update the specified input file if it needs changes. |
| `-o <file>` | Save to the specified output file. |

After checking syntax, UTF-8, size and options, the formatter saves through a temporary file in the destination directory. It can replace a regular, writable file. Trying to replace a symbolic link produces an error.

## Whitespace and comments

The formatter uses four spaces per indentation level and standardizes spacing around punctuation and operators, line breaks in blocks and the final newline. It keeps at most one blank line. Empty input stays empty. The formatter determines line breaks and retains `import` order. It keeps constructors, `match` patterns and enum payloads compact and distinguishes type-argument angle brackets from comparison operators. It preserves `else if` and keeps each branch of an [`if` expression](../../examples/value_selection.ceru) on the same line as its braces, as in `x: = if ready { 1 } else { 0 };`.

The formatter copies comments and string and numeric literals from the source. Japanese text, escapes, NUL and CR/LF inside strings remain intact. Code uses LF line endings. The formatter preserves line-comment text and treats a terminal CR as a line ending.

The formatter copies [block comments](../../examples/formatting/comments.ceru) from `/*` through the matching `*/`, including indentation and line endings. Both the lexer and the formatter count nested pairs in one loop. Each opening consumes two input bytes, so the file size limit also bounds the depth. A `//` inside a block comment is part of its text.

### Array literal layout

In the v0.14.0 development build, a line break between `[` and the first element asks the formatter to put each element on its own line. The closing `]` aligns with the declaration. In the [parcel example](../../examples/parcel_columns.ceru) each batch has its own line, with the weights of the boxes side by side.

```cerune
batches: = [
    Batch { weights: array_copy([250, 250]) },
    Batch { weights: array_copy([550]) },
    Batch { weights: array_copy([250, 250]) },
];
```

The inner array `[250, 250]` stays compact because `[` and the first `250` share a line. This also works with indented function bodies. Array types such as `[i64]`, indices such as `rows[i]` and closure capture lists retain their usual formatting.

When constructing `SourceSyntax` field by field with the Rust API, include the new `array_literals` field for the opening brackets. Use `SourceSyntax::default()` to start with an empty record.

## Checking meaning and diagnostic positions

The [formatter](../../src/format.rs) uses the parser’s declaration positions in `BindingSyntax`, block delimiters in `BlockSyntax`, conditions in `ConditionSyntax`, and function body openers and semicolons in `FunctionBodySyntax`. It changes the selected delimiters and carries the comments into the output. It then parses the output again and compares its tokens with the expected tokens after delimiter conversion, ignoring only `let` prefixes, inference keywords and [optional parentheses around whole conditions](../../src/format/conditions.rs). The [conversion tests](../../src/format/blocks.rs) also check that a second pass with the same options gives the same result.

In the [division example](syntax-profile.en.md#how-to-verify-equivalent-spellings), adding `let` to the declaration on the same line shifts the error by four columns. Adding `infer` shifts it by six. Compile both versions to trace the failing expression to the `SourceId` and `Span` in each file. The `emit-sources` command shows the source as loaded.
