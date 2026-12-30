# Formatting `let` and `infer` in declarations

[日本語](formatting.ja.md)

## Try one file

In development builds, `cerune fmt` lets you choose how to write the leading `let` and [`infer` at an inferred type](infer-omission.en.md). You can specify `--let` and `--infer` once each. Both default to `preserve`, which keeps each original spelling. Use `show` to include the word and `hide` to omit it.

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

## Checking project spelling

In the [counter walkthrough](project-core.en.md#choose-a-let-spelling-for-a-project), the `[syntax]` table in `Cerune.toml` controls `let` and `infer`. This table shows how to try the formatting used by `cerune project fmt` and `cerune project lsp` with standalone `cerune fmt`.

| Project setting | Value for `--let` or `--infer` | Example |
| --- | --- | --- |
| `"optional"` or omitted | `preserve` | Keep each original spelling, even in a file that mixes them. |
| `"required"` | `show` | For `infer`, turn `n: = 1;` into `n: infer = 1;`. |
| `"forbidden"` | `hide` | For `let`, turn `let mut n: = 1;` into `mut n: = 1;`. |

When checking a project, the compiler checks the entry and the project files it loads, reporting the first spelling violation after parsing. In `mut let: = 1;` the variable is named `let`. If both words are required, the first diagnostic points to `mut` and suggests adding `let`. Then add `infer` after the colon to get `let mut let: infer = 1;`. This check precedes type checking, execution, code generation and library packaging.

The `cerune project lsp` server checks the sources reached by the chosen target, including unsaved changes. When asked to format a file in the project's source directories, it also suggests edits for files the target has yet to import. Apply and save the edits in the editor. Restart the server after changing the settings.

Dependencies, their relative imports and bundled standard modules retain their spelling regardless of the consuming project’s settings. Files from dependencies and virtual documents receive single-document diagnostics and keep both spelling choices when formatted, just as with standalone `cerune lsp`. Open a dependency as a project to use that package’s own settings.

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

## Semantics and origins

The [formatter](../../src/format.rs) finds binding prefixes and inferred types using the `BindingSyntax` returned by `parse_module_with_syntax`. It preserves comments between tokens, then lexes and parses the output again. It compares the two token streams after excluding only the `let` prefixes and the `infer` keywords that indicate type inference.

In the [division example](syntax-profile.en.md#how-to-verify-equivalent-spellings), adding `let` to the declaration on the same line shifts the error by four columns. Adding `infer` shifts it by six. Compile both versions to trace the failing expression to the `SourceId` and `Span` in each file. The `emit-sources` command shows the source as loaded.
