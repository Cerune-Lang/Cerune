# Choosing project spellings with a Syntax Profile

[日本語](syntax-profile.ja.md)

Each declaration below binds an immutable `x` and infers `i64` from the initializer `0`. In the development compiler, the `[syntax]` table in [`Cerune.toml`](project-core.en.md#choose-a-let-spelling-for-a-project) controls the leading `let` and the `infer` keyword at an inferred type.

```toml
[syntax]
let = "required"
infer = "forbidden"
```

The third row, `let x: = 0;`, matches this example. Use `required` to include a word, `forbidden` to omit it, or `optional` to accept either spelling. Each omitted setting defaults to `optional`.

| Declaration | Accepted values for `syntax.let` | Accepted values for `syntax.infer` |
| --- | --- | --- |
| `x: = 0;` | `optional`, `forbidden` | `optional`, `forbidden` |
| `x: infer = 0;` | `optional`, `forbidden` | `optional`, `required` |
| `let x: = 0;` | `optional`, `required` | `optional`, `forbidden` |
| `let x: infer = 0;` | `optional`, `required` | `optional`, `required` |

A **Syntax Profile** selects the spellings a project accepts from the [language grammar](../reference/language.en.md#grammar). For an explicit type such as `let x: i64 = 0;`, only the `let` setting applies. In `for (let i:, let v: in a)`, the compiler [infers the types of both the index and the element](infer-omission.en.md) and checks each declaration against both settings.

## Which files does the setting cover?

The command and the project that owns the file determine which settings apply.

| Operation | Applicable setting |
| --- | --- |
| Standalone commands such as `cerune run file.ceru` | Accept all valid combinations, even with a nearby `Cerune.toml`. |
| `project check`, `project run`, `project build` and `project pack` | Apply the selected project’s settings to files it owns and the operation loads. |
| A `pkg:` dependency and its relative imports | Accept all four spellings when loading it from a consumer. Select the dependency’s own `Cerune.toml` to check it against its own settings. |
| Bundled standard modules | Use the source supplied with the compiler. |

For example, an application may require `infer` while its library omits it. In the application’s `project lsp` session, dependency files and virtual documents receive single-document diagnostics and formatting. Open the library as a project to get edits based on its own settings.

## How the compiler checks a spelling

1. The [parser](../../src/parser.rs) records each binding’s start and any prefix in `BindingSyntax`. For an inferred type it also records the colon and any `infer` keyword. In `let: i64 = 1;`, the variable is named `let`. Adding a prefix gives `let let: i64 = 1;`.
2. The [source loader](../../src/modules.rs) selects the setting using [file ownership](../../src/project/dependencies.rs). After checking the file’s syntax and module rules, it reports the first spelling violation with the file ID and position. Checking and building leave the source intact.
3. Accepted programs share name resolution, type checking and Cerune IR generation. The language determines scope, mutability, evaluation order and stop conditions across executors and code generators.

See [formatting and diagnostics](../reference/cli.en.md#source-formatting) for migration commands. `project lsp` diagnoses files reached from the selected target. A formatting request also uses the project setting for a document in its source directories that the target has yet to import. Restart the server after changing the setting.

## Reading the diagnostics

Set both `let` and `infer` to `"required"` under `[syntax]`. Try one line at a time as the body of `fn main() -> void`. Use the default `preserve` settings for the standalone command `cerune fmt src/main.ceru --check`.

| Line in the function | `project check` | Standalone `fmt --check` | How to fix it |
| --- | --- | --- | --- |
| `let x: = ;` | Syntax error | Syntax error | Add an initial value after `=`. |
| `x: = 1;` | Missing `let` at `x` | Formatted | Add both words with `--let show --infer show`. |
| `let x: = 1;` | Missing `infer` at `:` | Formatted | Apply `--infer show` to get `let x: infer = 1;`. |
| `let x: i64 = true;` | Type error | Formatted | Match the type and the initial value. |
| `let x:infer=1;` | Passes | Needs formatting | Insert spaces to get `let x: infer = 1;`. |

The compiler checks declarations in source order and reports the first violation in a file. Within a declaration it checks `let` first. A required prefix prompts a `--let show` hint at the start of the declaration. A forbidden prefix prompts a `--let hide` hint at the prefix itself.

When `infer` is required, the diagnostic points to the colon in `let x: = 1;` and suggests a fix.

```text
project requires 'infer' after ':' for an inferred type. Use cerune fmt <file> --infer show
```

With `infer = "forbidden"`, the diagnostic highlights the five letters to remove in `let x: infer = 1;`.

```text
project forbids 'infer' for an inferred type. Use cerune fmt <file> --infer hide
```

## How to verify equivalent spellings

```cerune
fn main() -> void {
    x: = 0; print(7); print(1 / x); print(99);
}
```

The [project tests](../../tests/modules/project_let.rs) try the four declarations in the opening table with all nine combinations of settings. Each accepted spelling prints `7` once and stops with `division-by-zero` at `1 / x` before reaching `print(99)`. In table order the division starts at column 29, 35, 33 or 39 on line 2. For a spelling violation, the compiler points to the relevant part of the declaration before execution and stdout stays empty.

For each new spelling, decide what the examples should do before comparing routes. Multiple routes can share the same mistake.

| Question | What to test |
| --- | --- |
| Which combinations are valid? | Use [project tests](../../tests/modules/project_let.rs) for mixed spellings, omitted options and accepted or rejected forms. Trigger a grammar error, a spelling violation and a type error individually. |
| What runs and in what order? | Check types, scope, mutability, argument order, short-circuiting and values after a copy. Compare each executor and generated program with the expected results of [the examples](../../tests/formatting/routes.rs). |
| Where did execution stop? | Check [prior output and the failing expression](../../tests/formatting/cli.rs). Map each file ID, node and range back to its own source. Different source lengths can change bytes in artifacts that include positions. |
| What does formatting preserve? | Check [comments and tokens](../../src/format/tests.rs). Format twice with the same options and expect no changes on the second pass. |

## Evaluating the proposal for indented blocks

**We recommend deferring a project setting for now.** [#306](https://github.com/Cerune-Lang/Cerune/issues/306) proposes indented blocks in both ordinary `.ceru` files and a future interactive prompt (REPL). Changing which `if` an `else` belongs to can change the assignment that runs. First settle the grammar and check that equivalent braced and indented programs execute the same statements in the same order.

The current [lexer](../../src/lexer.rs) skips whitespace and line breaks. The [parser](../../src/parser.rs) uses `{` and `}` to group statements. Both `if x == 0 {` and `if (x == 0) {` work today. A `for` header goes in parentheses. The [`[syntax]` table](../../src/project.rs) accepts `let` and `infer`. The proposal uses Minimal, Classic and Freeform as names for spelling choices.

### A working example and a proposed test input

This example runs in Cerune today. Both `x` and `n` have type `i64`. The `mut` keyword allows reassignment to `x`. The outer condition is true, so the program declares `n`. The inner condition is false, so the program assigns `7` to `x`.

```cerune
let mut x: = 0;
if x == 0 {
    let n: = 0;
    if n == 1 {
        x = 42;
    } else {
        x = 7;
    }
}
print(x);
```

The next example is **proposed syntax, currently unsupported**. This test uses `:` at the end of each `if` and `else` header and keeps the `;` at the end of each statement. The current compiler reports `expected LeftBrace, found Colon` at line 2, column 10. Both the colon and the option to end statements with a line break remain open questions.

```text
let mut x: = 0;
if x == 0:
    let n: = 0;
    if n == 1:
        x = 42;
    else:
        x = 7;
print(x);
```

Try matching `else` to the preceding `if` at the same indentation level. In the braced example, close the inner `if` with `}` first to attach `else` to the outer one. The table shows what `print(x)` should display in each case.

| Initial `x` | Initial `n` | `else` belongs to `if n == 1` | `else` belongs to `if x == 0` |
| --- | --- | --- | --- |
| 0 | 0 | 7 | 0 |
| 0 | 1 | 42 | 42 |
| 1 | Declaration skipped | 1 | 7 |

For the first row, moving `else` and its assignment one level to the left in the proposed syntax changes the output from `7` to `0`. The scope of `n` ends when the outer `if` ends. Appending `print(n);` to the braced example produces a diagnostic at `n` on line 11, column 7.

### Checks before adoption

For each input, first write down which lines belong to each block. Then work through these checks.

1. **Decide how to read lines.** Try different indentation widths, tabs, a partial dedent, blank lines, comment-only lines, multiline expressions and files with and without a final newline. In `for (i:, v: in a)`, distinguish the colons in the declarations from the proposed colon at the start of a block. Check which condition owns an `else if` inside an indented block nested in braces and in the reverse arrangement. Decide which combinations to accept and where to point out errors.
2. **Compare interactive and file input.** For a future REPL, decide when to wait for more input or an `else` after a newline and how to submit a complete input. Saving the same input as a `.ceru` file should give the same result. The [`if` expression](../../src/parser/selection.rs) introduced in [#105](https://github.com/Cerune-Lang/Cerune/issues/105) requires an `else` and one expression per branch. Include [value-producing examples](../../tests/support/value_selection.rs) alongside statements.
3. **Run under the same conditions.** Include or omit both `let` prefixes and try both choices with and without `infer` after the two colons in the declarations. On HIR, MIR, SSA, the VM and each generated target, compare the table results, types, mutability, condition evaluation counts and order. In the original example, replace `x = 7;` with `print(7); x = 1 / n;`. Expect `7` before the division by zero at line 7, column 23 in the braced example. Check that the diagnostic and trace point to `1 / n` in each source.
4. **Preserve project checks and formatting.** Compare diagnostics across [all nine pairs of settings](../../tests/modules/project_let.rs) and check [unsaved revisions and dependencies](../../tests/support/editor_project.rs). Verify that `fmt --let` and `fmt --infer` each control their own word while retaining the block spelling and [comments](../../src/format/tests.rs). [`project fmt`](../../tests/modules/project_fmt.rs) should leave the original intact for previews and `--check` and save just the named file with `--write`. Check that syntax errors leave the file intact and that a second formatting pass with the same options produces zero changes.

Following the [Syntax Profile principles](https://github.com/Cerune-Lang/Cerune/issues/654), consider a project setting once standalone files and projects with omitted settings accept the same grammar. At that point, evaluate conversion between braces and indentation as an operation users can explicitly request.
