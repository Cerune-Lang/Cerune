# Language, file and format names

[日本語](naming.ja.md) | English

The name Cerune comes from *cerulean*, a shade of blue. The language uses the name Cerune and the command is `cerune`. The [Cargo package](../../Cargo.toml) is `cerune-lang`. Rust code refers to the crate as `cerune_lang`.

## Source files and instruction listings

| Extension | Contents | Purpose |
| --- | --- | --- |
| `.ceru` | Cerune source | Write programs and import modules by relative path |
| `.ceir` | Text representation of Cerune IR (HIR) | Inspect resolved names and expression types |
| `.cebc` | Bytecode listing | Inspect VM instructions and execution order |

These commands write HIR and bytecode listings for the same source. The argument after `-o` names the output file.

```sh
cerune emit-ir examples/modules/main.ceru -o main.ceir
cerune emit-bytecode examples/modules/main.ceru -o main.cebc
```

To save instructions for later execution, create a JSON image with [`build ir` or `build vm`](owned-routes.en.md). See [output routes and targets](targets.en.md) for the extensions used by C, LLVM IR, QBE IL, WAT and Native.

## Names used by tools

| Interface | Name |
| --- | --- |
| JSON from `cerune emit-sources <file>` | `cerune-sources-v1` |
| JSON from the [native observation script](../../scripts/observe-native.cjs) | `cerune-native-observation-v1` |
| Module supplying host imports to WAT | `cerune` |
| Option selecting the [runtime diagnostic format](runtime-diagnostics.en.md) | `--diagnostic-format runtime-v1` |

The output of `emit-sources` includes file paths and complete source text. Review it before sharing.
