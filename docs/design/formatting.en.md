# Optional let and source formatting

[日本語](formatting.ja.md)

## Scope and contract

The optional `let` prefix marks ordinary declarations, `for` initializers and each index and element binding. Place it before `mut` when present. In development builds, `fmt --let show` formats `for (i:, v: in a)` as `for (let i:, let v: in a)`. It preserves the colons and the [choice to write or omit `infer`](infer-omission.en.md).

`fmt` preserves `else if`. In development builds, it keeps each expression inside its braces on the same line, as in `x: = if ready { 1 } else { 0 };`. The `--let show` option adds `let` at the start of this declaration. See the [example](../../examples/value_selection.ceru).

`let` is contextual, not reserved: at a binding position it is a prefix only when followed by an identifier or `mut`. Existing identifiers in `let: i64 = 1;`, `let(...)` and `let = ...` remain valid; `let let: i64 = 1;` is valid too. Update clauses, constants, parameters and fields do not accept the prefix.

[`binding-else`](error-handling.en.md) follows the same policy. For `E::A { x: n } = v else { return; };`, `--let show` adds a leading `let` and `--let hide` removes only that prefix. Both spellings produce `StmtKind::BindingElse`. The `BindingSyntax` returned by `parse_module_with_syntax` records the original prefix and its location.

## Checking project spelling

The `[syntax]` setting in the [counter walkthrough](project-core.en.md#choose-a-let-spelling-for-a-project) uses the parser’s `BindingSyntax` for each declaration, `for` initializer, index and value in array iteration, and `binding-else`. In `mut let: = 1;`, the variable is named `let`. With `required`, the diagnostic points to `mut` so you can write `let mut let: = 1;`. With `forbidden`, it highlights just the prefix to remove.

When parsing the entry and its relative imports, the loader reports the first violation with its file ID and position. This happens before type checking, execution, code generation and library packaging. The setting applies to files owned by the selected project. Relative imports inside a dependency belong to that dependency. Bundled modules keep their original spelling.

`cerune fmt` and `cerune lsp` work on individual documents. When you request formatting from `cerune project lsp`, you get suggested edits for the project's spelling. You decide whether to apply and save them.

## Initial formatter

Use `cerune fmt <file> [--let preserve|show|hide] [--check | --write | -o <file>]` on one file.

| Selection | Behavior |
| --- | --- |
| Default | Write formatted source to stdout without changing the input |
| `--let preserve` | Keep original prefix choices (default) |
| `--let show` / `hide` | Add/remove binding prefixes; never change identifiers named let |
| `--check` | Exit 1 if formatting differs, without changing files or stdout |
| `--write` | Replace the explicitly named input |
| `-o` | Save to the chosen output; incompatible with check/write |

The first version standardizes four-space indentation, spacing around punctuation/operators, block line breaks and a final newline. Keep constructors, match patterns and enum payloads compact; distinguish type-argument angle brackets from comparison operators. Empty input stays empty. It offers no line-width selection, configuration files, import sorting or recursive formatting. Preserve at most one blank line.

Comments and string/numeric literal spellings are copied from source. Japanese text, escapes, NUL and CR/LF inside strings are unchanged. Code uses LF line endings. Line-comment contents are preserved. A terminal CR is treated as a line ending.

The formatter copies [block comments](../../examples/formatting/comments.ceru) from `/*` through the matching `*/`, including indentation and line endings. Both the lexer and the formatter count nested pairs in one loop. Each opening consumes two input bytes, so the file size limit also bounds the depth. A `//` inside a block comment is part of its text.

Formatting validates syntax only: it does not read imports, infer types or execute code. Files with unavailable dependencies can be formatted. Invalid syntax/UTF-8, excessive input and invalid options do not write output files. File input uses the existing loader default per-file limit (8 MiB). Saving uses a temporary file in the same directory and refuses to replace symbolic links.

## Semantics and origins

The formatter preserves comments from the gaps between tokens. It lexes and parses its output again and checks that the token streams match after excluding only binding prefixes.

In the [Syntax Profile division example](syntax-profile.en.md#how-to-verify-equivalent-spellings), adding `let` shifts the error four columns. Compile both versions to trace the failing expression to the `SourceId` and `Span` in each file. The read-only `emit-sources` command shows the source as loaded.
