# Formatting declarations and blocks

[日本語](formatting.ja.md)

## Try one file

Cerune v0.13.0 added `cerune fmt` options for the leading `let` and [`infer` at an inferred type](infer-omission.en.md). In v0.14.0 the formatter also converts between braces and indentation. You can use `--let`, `--infer` and `--blocks` once each. All three default to `preserve`, keeping the original spelling. Use `show` to include `let` or `infer` and `hide` to omit it.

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

## Checking project spelling

In the [counter walkthrough](project-core.en.md#use-indentation-in-the-counter), `Cerune.toml` sets `let`, `infer` and `blocks` in the `[syntax]` table. Both `cerune project fmt` and `cerune project lsp` read this table. To try the same formatting on a standalone file, combine the corresponding options in the last column.

| Key in `Cerune.toml` | Value | Standalone `cerune fmt` option |
| --- | --- | --- |
| `let` or `infer` | `"optional"` or omitted | `--let preserve` or `--infer preserve` |
| `let` or `infer` | `"required"` | `--let show` or `--infer show` |
| `let` or `infer` | `"forbidden"` | `--let hide` or `--infer hide` |
| `blocks` | `"either"` or omitted | `--blocks preserve` |
| `blocks` | `"braces"` | `--blocks braces` |
| `blocks` | `"indent"` | `--blocks indent` |

When checking a project, the compiler checks the entry and the project files it loads, reporting the first spelling violation after parsing. In `mut let: = 1;` the variable is named `let`. If both words are required, the first diagnostic points to `mut` and suggests adding `let`. Then add `infer` after the colon to get `let mut let: infer = 1;`. This check precedes type checking, execution, code generation and library packaging.

The `cerune project lsp` server checks the sources reached by the chosen target, including unsaved changes. When asked to format a file in the project's source directories, it also suggests edits for files the target has yet to import. Apply and save the edits in the editor. Restart the server after changing the settings.

Dependencies, their relative imports and bundled standard modules retain their spelling regardless of the consuming project’s settings. Files from dependencies and virtual documents receive single-document diagnostics and preserve each declaration and block spelling when formatted, just as with standalone `cerune lsp`. Open a dependency as a project to use that package’s own settings.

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

## Checking meaning and diagnostic positions

The [formatter](../../src/format.rs) uses the declaration positions in `BindingSyntax` and the paired opening and closing positions in `BlockSyntax` recorded by the parser. It changes the selected delimiters and carries the comments into the output. It then parses the output again and compares its tokens with the expected tokens after delimiter conversion, ignoring only `let` prefixes and inference keywords. The [conversion tests](../../src/format/blocks.rs) also check that a second pass with the same options gives the same result.

In the [division example](syntax-profile.en.md#how-to-verify-equivalent-spellings), adding `let` to the declaration on the same line shifts the error by four columns. Adding `infer` shifts it by six. Compile both versions to trace the failing expression to the `SourceId` and `Span` in each file. The `emit-sources` command shows the source as loaded.
