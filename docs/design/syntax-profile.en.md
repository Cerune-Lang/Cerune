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

[Indented blocks](https://github.com/Cerune-Lang/Cerune/issues/306) are a proposal. Decide the grammar and meaning of a new spelling before considering a project setting. Features such as [conditional expressions](https://github.com/Cerune-Lang/Cerune/issues/105) require the language to specify which expression runs and when.
