# Modules, namespaces, and visibility

[日本語](modules.ja.md)

## Purpose

Moving types and functions into another file must preserve values, evaluation order, independent copies, and failure reasons, while retaining the definition file's origin. Modules resolve names at compile time; they introduce no shared runtime state or external mutation interface.

```cerune
import "values.ceru" as values;
item: values::Reading = values::reading(18446744073709551615);
print(item.amount);
```

```cerune
// values.ceru
pub type Reading { amount: u64, }
pub fn reading(amount: u64) -> Reading {
    return Reading { amount: amount };
}
```

## Names and visibility

- Write `import "relative/path.ceru" as alias;` before definitions and statements. An alias is required. `import`, `as`, and `pub` are keywords.
- Access external types, functions, and constants with `alias::name`. Local definitions use unqualified names. Definitions in separate files may have the same name.
- Definitions are private to their file by default. Use `pub fn`, `pub type`, `pub enum` or `pub const` to expose each definition independently. In Cerune v0.13.0, exporting a function with [`pub const fn`](constants.en.md) lets an importing file call it in a constant initializer such as `const N: i64 = sizes::size(2);`.
- `pub type Parcel { grams: i64 }` exposes every record field and default. Use public types in public parameters, results and fields, including the element types of arrays.
- The development compiler can export [a type alias](type-aliases.en.md) with `pub type Batch<T> = [T];`. After `import "./ship.ceru" as ship;`, `ship` names the file and `ship::Batch<ship::Parcel>` names the same type as `[ship::Parcel]`. Find the declaration and uses in `type_aliases` in the output of `emit-sources`.
- Public function bodies may call private helpers in the same file. Importers cannot call those helpers directly.
- Duplicate aliases and collisions between aliases and definitions, bindings, or parameters are diagnosed. Built-in type names, `infer`, `convert`, `byte_len`, and `array_len` cannot be aliases.
- Multiple aliases may refer to one file. Diamond imports register that physical file once and preserve nominal type identity.

An ordinary import alias is local to its declaring file. With `pub import "readings.ceru" as readings;`, callers can use `api::readings::state`. Each forwarded alias must be public, as must the final definition. Direct and re-exported paths to the same type share its identity. A runtime stop retains the location of the original definition. A public enum variant can be named `api::readings::State::Frozen`.

## Loading and execution

Resolve `std:` identifiers first as [virtual standard modules](standard-modules.en.md). `std:io`, `std:env`, `std:num` and `std:fs` are recognized; unknown identifiers fail without filesystem fallback.

Relative paths resolve against the importing file's directory, with no fallback to the process working directory or environment search paths. Import paths use forward slashes and end in `.ceru`. Parent-directory `..` references are allowed; absolute paths, drive prefixes, backslashes, and control characters are rejected. The entry CLI argument accepts ordinary OS paths.

Canonical physical paths identify duplicate files and cycles. Imports through symbolic links resolve relative to the target directory. Hard links with distinct canonical paths are separate modules. File IDs follow entry-first, depth-first traversal in import declaration order. Cycles are diagnosed and import nesting is limited to 128 levels. Files are read as UTF-8 without Unicode or CR/LF normalization.

**Imported files may contain only imports, types, functions, and constants.** Top-level bindings and executable statements are diagnosed even in unused dependencies. Put initialization in a function and call it explicitly from the entry. Imported functions named `main` are ordinary functions and never run automatically. The entry retains the existing choice of top-level statements or a parameterless `void` main, not both.

Unused definitions are still checked and generated. Modules do not bypass existing type, parameter-count, recursion, or target restrictions. Numeric and string semantics remain shared by every route.

## Compiler pipeline and observation

`modules::load(entry)` parses files and resolves imports and visibility into a common AST with distinct names. Existing semantic analysis, common IR, and lowering remain shared. Backends do not reinterpret modules. Internal names are `module_<file ID>_<definition name>`, except entry function `main`. [File-aware spans](source-files.en.md) retain original spelling and byte ranges.

`compile(&str)` and `compile_to_ir(&str)` resolve in-memory source and virtual standard imports without file I/O. File imports require `modules::load`; `modules::from_source` also returns the SourceMap including standard sources. CLI inputs without import/pub preserve existing artifacts and diagnostics. Module inputs assign numeric file IDs, including the entry, and failure records include `file=N`.

```sh
cerune emit-sources examples/modules/main.ceru -o sources.json
```

This explicitly outputs JSON with schema `cerune-sources-v1` and a registration-ordered `files` array containing `id`, `name`, and `text`. It exposes exact source contents, not running memory or a mutation interface. Interpret `file`, `node`, and `bytes` with the matching contents and compiler version; IDs are not persistent across edits.

`observe-native.cjs` compiles from the original entry and saves/hashes `sources.json`. It rejects changes to the inventory or contents detected between observation's start and end. It does not lock the filesystem across CLI calls; keep inputs unchanged during observation.

## Verification and remaining scope

The [module examples](../../examples/modules/README.en.md) contain modular and single-file normal programs and a callee-failure example. `tests/source_files.rs` executes CLI-generated C, LLVM, QBE, WAT, assembly, and internal objects against VM values, prior output, reasons, and definition-file spans. C/LLVM run with and without optimization on the supported Windows/Linux targets.

`tests/modules.rs` covers diamond imports, same-named private helpers, nominal identity, private types leaking through public signatures, cycle/syntax/type/path errors, preserving output files after compilation failures, and exact source contents. Existing single-source observation fixtures remain unchanged.

[Compile-time constants](constants.en.md) are implemented. Public constants cannot expose private types, and unused constants are evaluated before execution. Constants introduce no shared mutable globals.

[Project commands](project-core.en.md) package libraries with `project pack` and select and retrieve versions with `project fetch`. Separate compilation, dynamic loading and mutable module globals remain unsupported. The parameter-count limit has been lifted. Product updates, sum types, `array_len` and [array iteration](array-iteration.en.md) are available.

Array type lengths accept public integer constants through `alias::COUNT`. A local private constant may also determine a public type length: the public type carries a resolved number without exposing the private name. See [constant array lengths](constant-array-lengths.en.md).


## Compiler input limits

Syntax/expression depth and per-file, total-byte, and file-count budgets are checked. Excess stops compilation with a diagnostic and preserves existing artifacts. See [compiler input limits](frontend-limits.en.md) for defaults and Rust API configuration.
