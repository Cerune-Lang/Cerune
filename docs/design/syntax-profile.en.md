# Choosing project spellings with a Syntax Profile

[日本語](syntax-profile.ja.md)

Here are four ways to declare the same variable. Each infers `i64` from the initial value `0` and binds an immutable `x`.

| Declaration | Standalone, omitted setting or `optional` | `required` | `forbidden` |
| --- | --- | --- | --- |
| `x: = 0;` | Accepted | Add prefix | Accepted |
| `x: infer = 0;` | Accepted | Add prefix | Accepted |
| `let x: = 0;` | Accepted | Accepted | Remove prefix |
| `let x: infer = 0;` | Accepted | Accepted | Remove prefix |

A **Syntax Profile** selects the spellings a project accepts from the [language grammar](../reference/language.en.md#grammar). The development compiler supports [`[syntax].let` in `Cerune.toml`](project-core.en.md#choose-a-let-spelling-for-a-project). Both ways to write an inferred type follow the same inference rules. Every project requires a type specification in [positions such as the binding before `in` in array iteration](infer-omission.en.md).

## Which files does the setting cover?

| Operation | Applicable setting |
| --- | --- |
| Standalone Mode, for example `cerune run file.ceru` | Accept all valid combinations, even with a nearby `Cerune.toml`. A file may mix both spellings. |
| Project Mode, including `project check`, `project run`, `project build` and `project pack` | Apply the selected project’s settings to files it owns and the operation loads. Each unspecified option accepts every spelling the grammar allows. |
| A `pkg:` dependency and its relative imports | Accept both spellings when loading it from a consumer. Select the dependency’s own `Cerune.toml` to check it against its own settings. |
| Bundled standard modules | Use the source supplied with the compiler. |

For example, an application can require `let` while a library it uses forbids it. When working on the library, select it as the project. Opening a dependency file in the application’s editor session gives it single-document diagnostics and formatting.

## How the compiler checks a spelling

1. The [parser](../../src/parser.rs) records each binding’s start and the range of any prefix in `BindingSyntax`. In `let: i64 = 1;`, the variable is named `let`. The spelling with a required prefix is `let let: i64 = 1;`.
2. The [source loader](../../src/modules.rs) selects the setting using [file ownership](../../src/project/dependencies.rs). After checking the file’s syntax and module rules, it reports the first spelling violation with the file ID and position. Checking and building leave the source intact.
3. Accepted programs share name resolution, type checking and Cerune IR generation. The language determines scope, mutability, evaluation order and stop conditions across executors and code generators.

See [formatting and diagnostics](../reference/cli.en.md#source-formatting) for migration commands. `project lsp` diagnoses files reached from the selected target. A formatting request also uses the project setting for a document in its source directories that the target has yet to import. Restart the server after changing the setting.

## Reading the diagnostics

Set `let = "required"` under `[syntax]`. Try one line at a time as the body of `fn main() -> void`. Use the default `preserve` setting for `fmt --check`.

| Line in the function | `project check` | `fmt --check` | How to fix it |
| --- | --- | --- | --- |
| `let x: = ;` | Syntax error | Syntax error | Add an initial value after `=`. |
| `x: = 1;` | Missing prefix | Formatted | Add the prefix with `--let show`. |
| `let x: i64 = true;` | Type error | Formatted | Match the type and the initial value. |
| `let x:=1;` | Passes | Needs formatting | Insert spaces to get `let x: = 1;`. |

## How to verify equivalent spellings

```cerune
fn main() -> void {
    x: = 0; print(7); print(1 / x); print(99);
}
```

Substitute each declaration in the opening table. An accepted spelling prints `7` once and stops with `division-by-zero` at `1 / x`, before printing `99`. Adding the prefix moves the expression from column 29 to column 33 on line 2. Check that each location points to the division in its own file. A spelling violation instead points to the start of the declaration and leaves stdout empty.

For each new spelling, decide what the examples should do before comparing routes. Multiple routes can share the same mistake.

| Question | What to test |
| --- | --- |
| Which combinations are valid? | Use [project tests](../../tests/modules/project_let.rs) for mixed spellings, omitted options and accepted or rejected forms. Trigger a grammar error, a spelling violation and a type error individually. |
| What runs and in what order? | Check types, scope, mutability, argument order, short-circuiting and values after a copy. Compare each executor and generated program with the expected results of [the examples](../../tests/formatting/routes.rs). |
| Where did execution stop? | Check [prior output and the failing expression](../../tests/formatting/cli.rs). Map each file ID, node and range back to its own source. Different source lengths can change bytes in artifacts that include positions. |
| What does formatting preserve? | Check [comments and tokens](../../src/format/tests.rs). Format twice with the same options and expect no changes on the second pass. |

[Indented blocks](https://github.com/Cerune-Lang/Cerune/issues/306) are a proposal. Decide the grammar and meaning of a new spelling before considering a project setting. Features such as [conditional expressions](https://github.com/Cerune-Lang/Cerune/issues/105) require the language to specify which expression runs and when.
