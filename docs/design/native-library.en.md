# Calling Cerune functions from C on Linux x86-64

[日本語](native-library.ja.md)

To measure a numeric function repeatedly, load a shared library once and vary the arguments. The [example](../../experiments/host_calls/README.en.md) calls addition and subtraction from C and shows a successful subtraction immediately after an overflow.

## Select and generate functions

The [experimental Rust API](../../src/codegen/x86_64/library.rs) takes an explicit target, calling convention and export list. It currently supports `x86_64-unknown-linux-gnu`. The host supplies the shared link step. [build native](native-build.en.md) continues to produce executables.

```rust
use cerune_lang::{
    codegen::x86_64::{Target, library::{Abi, Options, emit_library}},
    modules,
};

let source = "pub fn contrast(x: i32, y: i32) -> i32 { return x - y; }";
let compilation = modules::from_source(source).unwrap();
let options = Options::new(Target::X86_64UnknownLinuxGnu, Abi::Checked);
let library = emit_library(&compilation, &["contrast"], options).unwrap();
let header = library.c_header();
let manifest = library.export_manifest();
let asm = library.native_program().render_asm().unwrap();
let object = library.native_program().assemble().unwrap().object;
```

As with [WAT exports](wat-library.en.md), select named `pub fn` declarations from the entry module. The compiler checks the full module and emits the selected bodies, required constants and diagnostics. An entry `main` or top-level execution produces a generation error.

- Use ASCII letters, digits and underscores in names. Pass arguments by value and return one scalar. Supported types are `bool`, signed and unsigned 8-, 16-, 32- and 64-bit integers, `f32` and `f64`.
- Bodies can use arithmetic, comparisons and branches. Calls, I/O, allocation, borrows, aggregates, external declarations and direct export of generic functions are out of scope. Each invocation uses local stack storage and requires no library startup or teardown.

## Return results and failures to C

Include the generated C11 header. One generation request selects a convention for all its functions.

| Mode | Example C declaration | Result |
| --- | --- | --- |
| `Abi::Direct` | `double cerune_export_add(double, double);` | Returns the value directly. If the emitted code includes a runtime diagnostic path, generation points to the operation and suggests `Checked`. |
| `Abi::Checked` | `const char *cerune_checked_contrast(int32_t, int32_t, int32_t *);` | Success writes through the final pointer and returns `NULL`. Failure preserves the previous value and returns a diagnostic. |

For example, `INT32_MIN - 1` returns a `runtime-v1` record with the reason, node, file and byte range. The read-only UTF-8 string ends in a newline and a NUL. It remains valid across subsequent calls while the library is loaded. Copy it before unloading if you need to keep it.

Provide writable storage aligned for the result type until the call returns. A `NULL` output pointer returns `cerune: Native result pointer is null` before evaluation. The C caller guarantees the validity of any other address. Use this API for trusted in-process code. Apply process limits where infinite loops or physical stack exhaustion are a concern.

Arguments follow the [System V AMD64 rules](https://gitlab.com/x86-psABIs/x86-64-ABI/-/merge_requests/61/commits). The entry code sign- or zero-extends narrow integers from their declared width. Use the default SSE environment for floating-point comparisons with round-to-nearest ties-to-even, preserved subnormals and masked exceptions.

## Inspect the generated code

`program()` retains the full HIR before selection. The `cerune-native-library-v1` document from `export_manifest()` records each name, symbol, parameter and result types, HIR function ID and declaration name's file ID and half-open byte range in selection order. A runtime failure points to the operation.

`ssa` enables the SSA round trip, `reuse_loads` enables load reuse and `annotate_origins` adds origin annotations to ASM. All default to `false`. The manifest records the settings. Inspect [instruction origins](native-encoder.en.md) through `native_program().origins()`.

The tests for [#682](https://github.com/Cerune-Lang/Cerune/issues/682) cover [selection and origins](../../tests/support/native_library.rs) and [calls from C](../../tests/support/native_exports.rs). The latter link the ASM and Object independently, check floating-point bits and stack arguments, compare diagnostics with the VM and call again after failure.

## Try one SSA optimization

Set `options.ssa = true` and choose one pass for `emit_library_with_pass`. The compiler first lowers the unoptimized SSA to MIR and checks whether it can export the functions under the selected calling convention. It applies the pass and repeats the checks on the transformed code.

Compare `before` and `after` in this example. Constant folding replaces `2 + 3` with `5` and leaves the addition to `x` in place.

```rust
use cerune_lang::{
    codegen::x86_64::{Target, library::{Abi, Options, emit_library_with_pass}},
    mir::ssa, modules,
};

let source = "pub fn offset(x: i64) -> i64 { return x + (2 + 3); }";
let compilation = modules::from_source(source).unwrap();
let mut options = Options::new(Target::X86_64UnknownLinuxGnu, Abi::Checked);
options.ssa = true;
let result = emit_library_with_pass(&compilation, &["offset"], options, ssa::Pass::ConstFold).unwrap();
let before = ssa::text::emit(&result.before).unwrap();
let pass = result.after.pass();
let after = ssa::text::emit_optimized(result.after.program(), pass).unwrap();
let manifest = result.library.export_manifest();
let record = result.after.record();
```

The returned `OptimizedLibrary` provides `library` for retrieving the header and object as in the first example. Here `pass.name()` returns `ssa-const-fold-v1`. The export manifest keeps the existing `cerune-native-library-v1` format. To track which instructions changed, save the JSON in `record` alongside `manifest` in the calling application.

For example, a function containing `if false { print(x); }` fails the export check at `print` before SCCP can remove that branch. The `before` and `after` programs and the transformation record can contain computations or constants from functions outside the export list. Check names, constants and source locations before sharing these files.

For a comparison in Whitebase or another benchmark, build a second version with `emit_library` using the same inputs and options. For each version, record generation and validation time, then load the shared library and time only the function calls.
