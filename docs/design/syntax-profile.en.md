# Choosing project spellings with a Syntax Profile

[日本語](syntax-profile.ja.md)

A [**Syntax Profile**](https://github.com/Cerune-Lang/Cerune/issues/654) selects which spellings from the [language grammar](../reference/language.en.md#grammar) a project accepts. The [counter walkthrough](project-core.en.md#choose-a-let-spelling-for-a-project) puts these choices in the `[syntax]` table of `Cerune.toml`. Cerune v0.13.0 introduced the `let` and `infer` settings for declarations. The v0.14.0 development compiler adds choices for block delimiters, parentheses around conditions and how to write a function that returns a single expression. You can also save all five settings for your own [REPL sessions](../reference/cli.en.md#choose-spellings-for-the-prompt).

```toml
[syntax]
let = "required"
infer = "forbidden"
blocks = "either"
conditions = "either"
function_bodies = "either"
```

## Choosing words in declarations

Each declaration below binds an immutable `x` and infers `i64` from the initializer `0`. The third row, `let x: = 0;`, matches the settings above. Use `required` to include a word and `forbidden` to omit it. Both `let` and `infer` default to `optional`, which accepts either spelling.

| Declaration | Accepted values for `syntax.let` | Accepted values for `syntax.infer` |
| --- | --- | --- |
| `x: = 0;` | `optional`, `forbidden` | `optional`, `forbidden` |
| `x: infer = 0;` | `optional`, `forbidden` | `optional`, `required` |
| `let x: = 0;` | `optional`, `required` | `optional`, `forbidden` |
| `let x: infer = 0;` | `optional`, `required` | `optional`, `required` |

For an explicit type such as `let x: i64 = 0;`, only the `let` setting applies. In `for (let i:, let v: in a)`, the compiler [infers the types of both the index and the element](infer-omission.en.md) and checks each declaration against both settings.

## Choosing braces or indentation

| `syntax.blocks` | Accepted spelling | Try the same formatting on one file |
| --- | --- | --- |
| `"either"` or omitted | Choose per block. Formatting preserves each choice | `cerune fmt file.ceru --blocks preserve` |
| `"braces"` | Enclose the body in `{` and `}` | `cerune fmt file.ceru --blocks braces` |
| `"indent"` | Put a colon at the end of the header and indent the body on the following lines | `cerune fmt file.ceru --blocks indent` |

These settings apply to nonempty bodies of named functions (`fn` and `const fn`), branches of an `if` statement (`if`, `else if` and `else`), `for` and `while` loops, and the [`else` branch of a pattern binding](error-handling.en.md#sum-numeric-rows-with-binding-else). Save the following program as `file.ceru` and try `cerune run file.ceru`.

```cerune
const fn next(n: i64) -> i64:
    return n + 1;

fn count(limit: i64) -> i64:
    let mut total: = 0;
    for (let mut i: = 0; i < limit; i = next(i)):
        if i == 0:
            total = 1;
        else if i == 1:
            total = total + 2;
        else:
            total = total + 3;
    return total;

fn main() -> void:
    let mut remaining: = count(3);
    while remaining > 0:
        print(remaining);
        remaining = remaining - 2;
```

The loop in `count(3)` adds 1, 2 and 3 for `i` equal to 0, 1 and 2. The sum is 6. The `while` loop prints the remaining count before subtracting 2, so you see `6`, `4` and `2` on successive lines.

- A line comment may follow the colon. Skip blank lines and lines containing only comments. The first statement in the body sets its indentation. Use spaces for indentation. The [formatter](formatting.en.md) uses four spaces per level.
- Align statements at the same level. Returning to the indentation of the header ends the body. A partial return produces a diagnostic with the expected indentation.
- When the value in a binding spans several lines, measure the fallback indentation from the start of the binding. For example, if `let` starts after four spaces, you can use eight spaces for `return;` under `else:`.
- Keep the semicolon after an assignment, a call or a `return`. Expressions can continue across lines. In the `for` loop, `i: =` inside the parentheses declares a variable. The colon after the parentheses starts the body.
- Use `{}` for an empty body. Keep braces around the branches of an [`if` expression](../../src/parser/selection.rs), the body of a closure, and a `match` and its arms. For example, `let sign: = if n > 0 { 1 } else { 0 };` supplies one value in each branch.

### Which if does an else belong to?

Both programs below start with `x` equal to 0, so the outer condition is true and the program declares `n`. Since `n` is 0, the inner `else` runs. The final `print(x);` displays `7`.

```cerune
fn main() -> void {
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
}
```

```cerune
fn main() -> void:
    let mut x: = 0;
    if x == 0:
        let n: = 0;
        if n == 1:
            x = 42;
        else:
            x = 7;
    print(x);
```

Align `else` with the `if` it belongs to. Here the `else` and its assignment have moved one level to the left. The outer condition is true, so the program skips its `else` and `x` keeps its initial value of `0`.

```cerune
fn main() -> void:
    let mut x: = 0;
    if x == 0:
        let n: = 0;
        if n == 1:
            x = 42;
    else:
        x = 7;
    print(x);
```

| Initial `x` | Initial `n` | `else` belongs to `if n == 1` | `else` belongs to `if x == 0` |
| --- | --- | --- | --- |
| 0 | 0 | 7 | 0 |
| 0 | 1 | 42 | 42 |
| 1 | Declaration skipped | 1 | 7 |

The scope of `n` ends with the body of the outer `if`. In each of the first two examples, add `print(n);` on the line after `print(x);` at the same indentation. The diagnostic points to `n` on line 12, column 11 for braces and line 10, column 11 for indentation. The [nesting tests](../../src/format/blocks.rs) also cover indented blocks inside braces and braced blocks inside indentation.

## Choosing parentheses around conditions

`conditions` applies to `if` statements, `if` expressions, their `else if` branches and `while` loops. For example, with `conditions = "parenthesized"` the counter above uses `if (i == 0):`, `else if (i == 1):` and `while (remaining > 0):`. The `blocks` setting controls how to write the bodies.

| `syntax.conditions` | Accepted spelling | Formatting a standalone file |
| --- | --- | --- |
| `"either"` or omitted | Choose for each condition | `--conditions preserve` |
| `"parenthesized"` | Enclose the entire condition in at least one pair of parentheses | `--conditions parenthesized` |
| `"bare"` | Omit optional parentheses around the entire condition | `--conditions bare` |

In `if (a || b) && c`, the parentheses group `a || b` so that it is tested first. Use this spelling with `bare` and `if ((a || b) && c)` with `parenthesized`. The formatter keeps the original parentheses in `for` headers, `match` subjects and guards.

In `if (Gate { open: true }.open) { print(1); }`, the parentheses tell the parser that the first `{` starts a value. Every setting accepts this required pair. In `if check(Gate { open: true })`, the call already encloses the value, so the condition is bare. [Try both styles with the formatter](formatting.en.md#converting-condition-parentheses).

## Writing a function as an expression

In the [warehouse example](../../examples/inventory/stock.ceru), `record` counts one more movement in `rows` and adds its change to `net`. Both the [loop](../../examples/inventory/loop.ceru) and the [function passed to `fold`](../../examples/inventory/fold.ceru) use this calculation. Save this program as `stock.ceru` and run `cerune run stock.ceru`.

```cerune
type Total { rows: i64, net: i64 }

fn record(total: Total, change: i64) -> Total =>
    Total { rows: total.rows + 1, net: total.net + change };

start: = Total { rows: 0, net: 0 };
end: = record(record(start, 2), -2);
print((end.rows, end.net));
```

The inner call counts one movement and adds 2. The outer call counts a second movement and brings the net change back to 0. The program prints `(2, 0)`. Replacing `record` with this definition produces values of the same type in the same order.

```cerune
fn record(total: Total, change: i64) -> Total {
    return Total { rows: total.rows + 1, net: total.net + change };
}
```

| `syntax.function_bodies` | Function with one `return expression;` statement | Standalone formatting |
| --- | --- | --- |
| `"either"` or omitted | Choose per function | `--function-bodies preserve` |
| `"block"` | Use `return expression;` in the body | `--function-bodies block` |
| `"expression"` | Write `=> expression;` after the return type | `--function-bodies expression` |

The choice applies to named `fn` and `const fn` definitions with a value return type and a body consisting of one `return expression;` statement. The expression can include `if` or `match`. In `fn charge(n: i64) -> i64 => if n > 0 { n } else { 0 };`, `conditions` controls the parentheses around `n > 0`. Each call evaluates the returned expression once.

Functions with multiple statements and functions returning `void` use blocks. Closures use braces. With `function_bodies = "expression"` and `blocks = "indent"`, write `record` with `=>` and indent a multi-statement `main`. With `function_bodies = "block"`, `record` follows `blocks` too. [Try converting a file](formatting.en.md#converting-function-bodies).

## Which files does the setting cover?

The command and the project that owns the file determine which settings apply.

| Operation | Applicable setting |
| --- | --- |
| `cerune run file.ceru` and `cerune run --source-stdin` | Accept all valid combinations, even with a nearby `Cerune.toml`. |
| `cerune repl` | Check submitted programs against the REPL settings read at startup. The default, Freeform, accepts all valid spellings. |
| `project check`, `project run`, `project build` and `project pack` | Apply the selected project’s settings to files it owns and the operation loads. |
| A `pkg:` dependency and its relative imports | Accept the dependency’s own spellings of declarations, blocks, conditions and functions when loading it from a consumer. Select the dependency’s own `Cerune.toml` to check it against its own settings. |
| Bundled standard modules | Use the source supplied with the compiler. |

For example, a project can set `blocks = "braces"` in `Cerune.toml`. Even in that directory, `cerune repl syntax set --blocks indent` selects indentation for your next REPL session. `cerune project check` continues to require braces as specified in `Cerune.toml`.

An application can require indentation while its library uses braces. [`project lock`](../../src/project/dependencies/lock.rs) reads the dependency libraries. `project check` and `project run` check the application’s spelling when they read its entry file. The [project tests](../../tests/modules/project_let.rs) include an example of running with a lock.

`project lsp` diagnoses files reached from the chosen target, including unsaved edits. Formatting requests also use project settings for documents in its source directories that the target has yet to import. Dependency files and virtual documents receive single-document diagnostics and formatting. [Restart the server after changing the settings](formatting.en.md#checking-project-spelling).

## How the compiler checks a spelling

1. The [parser](../../src/parser.rs) records each binding’s start and any prefix in `BindingSyntax`. For an inferred type it also records the colon and any `infer` keyword. In `let: i64 = 1;`, the variable is named `let`. Adding a prefix gives `let let: i64 = 1;`. For each nonempty block with a choice of spelling, `BlockSyntax` records the opening and closing positions and whether indentation was used. In the Rust API, `parser::BlockSyntax` gains a field `pub binding_else: bool`. It is `true` for the body following `else` in a pattern binding. `ConditionSyntax` records the condition span, the positions of removable parentheses and whether construction of a value requires a pair. For each named function that can use an expression body, `FunctionBodySyntax` records the opening `{`, `:` or `=>`, the semicolon after the value and whether the function uses `=>`.
2. The [source loader](../../src/modules.rs) selects the setting using [file ownership](../../src/project/dependencies.rs). After checking the file’s syntax and module rules, it reports the first spelling violation with the file ID and position. Checking and building leave the source intact. At the prompt, `modules::from_repl_source` applies the same rules and points to the line and column of the first spelling violation in the submitted program.
3. Accepted programs share name resolution, type checking and Cerune IR generation. The language determines scope, mutability, evaluation order and stop conditions across executors and code generators.

## Reading the diagnostics

Change the [counter settings](project-core.en.md#use-indentation-in-the-counter) to `blocks = "indent"`. The diagnostic points at the opening `{` of the function and suggests `--blocks indent`. With `blocks = "braces"`, the diagnostic points at the colon that starts an indented body and suggests `--blocks braces`. If several spellings need a change, the compiler reports the earliest position in the file. For example, a declaration in a `for` header comes before the delimiter that opens its body.

The [example that sets all five REPL options](../reference/cli.en.md#choose-spellings-for-the-prompt) requires `let` in declarations. Change line 2 to `value: = next(6);` to see `cerune: REPL requires 'let' before this binding at 2:1`. Restore `let value: = next(6);` and submit the whole program again to print `7`.

If your project used `blocks = "indent"` with an earlier development build, the updated compiler also checks the opening brace in `else {` after a pattern binding. Follow the [project formatting steps](../reference/cli.en.md#apply-project-settings) to convert it to `else:`. The braces in the pattern `Value { value: n }` stay in place.

Set `blocks` back to `"either"`. Set both `let` and `infer` to `"required"` under `[syntax]`. Try one line at a time as the body of `fn main() -> void`. Use the default `preserve` settings for the standalone command `cerune fmt src/main.ceru --check`.

| Line in the function | `project check` | Standalone `fmt --check` | How to fix it |
| --- | --- | --- | --- |
| `let x: = ;` | Syntax error | Syntax error | Add an initial value after `=`. |
| `x: = 1;` | Missing `let` at `x` | Formatted | Add both words with `--let show --infer show`. |
| `let x: = 1;` | Missing `infer` at `:` | Formatted | Apply `--infer show` to get `let x: infer = 1;`. |
| `let x: i64 = true;` | Type error | Formatted | Match the type and the initial value. |
| `let x:infer=1;` | Passes | Needs formatting | Insert spaces to get `let x: infer = 1;`. |

Within a declaration it checks `let` first. A required prefix prompts a `--let show` hint at the start of the declaration. A forbidden prefix prompts a `--let hide` hint at the prefix itself.

When `infer` is required, the diagnostic points to the colon in `let x: = 1;` and suggests a fix.

```text
project requires 'infer' after ':' for an inferred type. Use cerune fmt <file> --infer show
```

With `infer = "forbidden"`, the diagnostic highlights the five letters to remove in `let x: infer = 1;`.

```text
project forbids 'infer' for an inferred type. Use cerune fmt <file> --infer hide
```

## How to verify equivalent spellings

The [project formatting test](../../tests/modules/project_fmt.rs) formats the same program twice with each of the 243 combinations of five settings. It checks that the passes agree and that the calls, including one inside a condition, print `1`, `2`, `1`, `3` and `4` in order. The [division test](../../tests/formatting/cli.rs) checks that braces, indentation and `=>` each print `7` before stopping at `9 / n`, with the reported position pointing to that expression in the corresponding source.

The [inventory overflow test](../../tests/modules/project_fmt.rs) sets the two changes for warehouse 12 to `9223372036854775807` and `1`. Their sum exceeds the `i64` maximum. Both the loop and `fold` print the results for warehouses 10, 4 and 11 before stopping at `total.net + change` in `stock.ceru`. The test locates this addition in each version of `record`, one indented and one with `=>`.

Try the following example as a standalone file first. Keeping `print(7);` and the division on the declaration line shows how its length affects the diagnostic column.

```cerune
fn main() -> void {
    x: = 0; print(7); print(1 / x); print(99);
}
```

The [project tests](../../tests/modules/project_let.rs) try the four declarations in the opening table with all nine combinations of settings. Each accepted spelling prints `7` once and stops with `division-by-zero` at `1 / x` before reaching `print(99)`. In table order the division starts at column 29, 35, 33 or 39 on line 2. For a spelling violation, the compiler points to the relevant part of the declaration before execution and stdout stays empty.

In the first two nested examples above, replace `x = 7;` with `print(7); x = 1 / n;`. Both programs print `7` and stop at `1 / n` on line 8, column 27. After changing a spelling, check both the output and the position in the new file.

| Question | What to test |
| --- | --- |
| Which combinations are valid? | Use [project tests](../../tests/modules/project_let.rs) for mixed spellings, omitted options and accepted or rejected forms. Trigger a grammar error, a spelling violation and a type error individually. |
| What runs and in what order? | Check types, scope, mutability, argument order, short-circuiting and values after a copy. Compare each executor and generated program with the expected results of [the examples](../../tests/formatting/routes.rs). |
| Where did execution stop? | Check [prior output and the failing expression](../../tests/formatting/cli.rs). Map each file ID, node and range back to its own source. Different source lengths can change bytes in artifacts that include positions. |
| What does formatting preserve? | Check [comments and tokens](../../src/format/blocks.rs). Format twice with the same options and expect no changes on the second pass. |

## Continuing an if with else at the prompt

Start `cerune repl` with the v0.14.0 development compiler and try the [nested example](#which-if-does-an-else-belong-to) above. The default Freeform mode accepts both braces and indentation. Press Enter to add each line. Once the program is complete, enter `:run` on the next line. For the braced example, include the final `}` that closes `main`. Blank lines and comments can precede `else`, and you can put `else` on the line after `}`.

The prompt collects one program until `:run` or end of input (EOF). The parser pairs each `else` with the same `if` as it would in a file containing the source lines. Attach `else` to the inner `if` to print `7`, or to the outer `if` to print `0`. The [prompt tests](../../tests/formatting/repl.rs) also compare mixtures of braces and indentation from [issue #306](https://github.com/Cerune-Lang/Cerune/issues/306).

Each run starts with fresh variables and functions. Enter declarations and their uses in one submission. See [how to clear the input or exit](../reference/cli.en.md#run-programs-at-the-prompt).
