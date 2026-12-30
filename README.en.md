<div align="center">

<h1><img src="docs/images/assets/banner.png" alt="Cerune" width="960"></h1>

[日本語](README.md) | English

Cerune is an experimental, statically typed general-purpose language. Trace source expressions to instructions and compare results and failure locations across interpreters and generated code.

[![CI](https://github.com/Cerune-Lang/Cerune/actions/workflows/ci.yml/badge.svg)](https://github.com/Cerune-Lang/Cerune/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Cerune-Lang/Cerune?label=release)](https://github.com/Cerune-Lang/Cerune/releases/latest)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)
[![Prebuilt: Windows, Linux, macOS](https://img.shields.io/badge/prebuilt-Windows%20%7C%20Linux%20%7C%20macOS-555)](https://github.com/Cerune-Lang/Cerune/releases/latest)

[Examples by type and purpose](examples/README.en.md) · [Language](docs/reference/language.en.md) · [CLI](docs/reference/cli.en.md)  
[Design docs](docs/README.en.md) · [Experiments](experiments/README.en.md) · [Roadmap](docs/design/language-roadmap.en.md) · [Migrating from Primer](docs/design/naming.en.md)

</div>

## Supported and Recommended Environments

| Use case | Supported / recommended environment |
| --- | --- |
| Prebuilt release | Binaries for Windows x64, Linux x64 / ARM64, and macOS on Apple Silicon (ARM64). [v0.11.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0) is the last release for Intel Macs |
| Linux archives | Both x64 and ARM64 reference `GLIBC_2.34`. [Check before installing](docs/distribution/compiler/README.en.md#glibc-on-linux) |
| Basic execution (`run` / `run-mir` / `run-vm`) | Cerune prebuilt binary for your platform; Clang, Node.js, and WABT are not required |
| Building from source / development | Git and Rust / Cargo; this repository pins Rust 1.98.0 in `rust-toolchain.toml` |
| Compiling / running generated code | Route-dependent tools such as Clang / GCC, QBE 1.3, WABT, or an OS linker / SDK (see [External Tools](#external-tools)) |

These are release targets and task-specific recommendations, not guarantees about minimum OS versions, CPU specifications, or RAM. Supported targets differ by code generation backend.

## Installation

Follow the [v0.13.0 getting started guide](docs/getting-started.en.md) to verify the download and run your first app. [Changes and migration](docs/distribution/v0.13.0-notes.en.md)

| Platform | Install the compiler, GUI and examples |
| --- | --- |
| Windows x64 | Download [Setup](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/Cerune-0.13.0-Setup-x64.exe) and its [SHA-256](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/Cerune-0.13.0-Setup-x64.exe.sha256). Verify the file, run it and select the PATH option. |
| Linux x64 or ARM64 / macOS Apple Silicon | Extract the [matching kit](docs/getting-started.en.md#linux-and-macos) and run `./cerune-kit/cerune install --user --path` in Bash or Zsh. |

Open a new terminal and run `cerune --version` and `cerune doctor`. You can also [choose an installation directory or get only the compiler](docs/distribution/compiler/README.en.md).

### Build from source (latest master)

With Rust and Cargo, you can build and try the latest implementation from the `master` branch.

```sh
git clone https://github.com/Cerune-Lang/Cerune.git
cd Cerune
cargo run --quiet -- run examples/floating_point.ceru
```

To install from source:

```sh
cargo install --locked --path . --features sqlite,gpu
```

## Quick Start

After installation, create a file named `hello.ceru` in your working directory:

```cerune
print("Hello, Cerune!");
```

```sh
cerune run hello.ceru
```

You should see `Hello, Cerune!`. Basic IR, MIR, and VM execution does not require external tools such as a C compiler.

### Compare execution routes

The following commands use samples from the repository. Run them from a directory containing `examples/` (clone the repository using the instructions above if necessary).

```cerune
print("Hello, Cerune!");
a: f32 = 0.1 + 0.2;
b: f64 = 0.1 + 0.2;
print(a);
print(b);

limit: u8 = 255;
unused: u8 = limit + 1;
print(99);
```

```sh
cerune run examples/runtime_failures/hello_cerune.ceru
cerune run-mir examples/runtime_failures/hello_cerune.ceru
cerune run-mir examples/runtime_failures/hello_cerune.ceru --ssa
cerune run-vm examples/runtime_failures/hello_cerune.ceru
cerune emit-ir examples/runtime_failures/hello_cerune.ceru
```

The program first prints `Hello, Cerune!` and the results for two floating-point types. Every execution path then stops with `integer-overflow` at the unused `unused` assignment, before printing `99`.

[Compare output, diagnostics and traces](docs/design/runtime-diagnostics.en.md) to locate the expression that stopped execution.

During development, replace `cerune` with `cargo run --quiet --`.

### Project management

1. Run `cerune project init my-counter`, then `cd my-counter`.
2. Write your application in `fn main() -> void` in `src/main.ceru`. The `[targets.count]` table in `Cerune.toml` names the app and its entry file. `Cerune.test.toml` holds test inputs and expected results.

Try these commands in the new project. `--allow-read .` lets the compiler read project sources under the declared roots.

| Command | Purpose |
| --- | --- |
| `cerune project list --manifest Cerune.toml` | List registered targets and their entry files |
| `cerune project check --manifest Cerune.toml --allow-read .` | Check entries, imports and types for all targets. Add `--sources` to list loaded files and SHA-256 digests |
| `cerune project graph count --manifest Cerune.toml --allow-read .` | Follow imports from `count` to source files and standard modules |
| `cerune project plan count --manifest Cerune.toml` | Show the entry, source read permissions and execution route for `count` |
| `cerune project run count --manifest Cerune.toml --allow-read . -- -2` | Run `count` with `-2`. It prints `-1` |
| `cerune project build native count …` | Build the registered application. Preview its entry, target, linker and output with `--plan`. [Example](docs/design/project-core.en.md) |
| `cerune project test list --manifest Cerune.toml --tests Cerune.test.toml` | List test cases and their entry files |
| `cerune project test plan --manifest Cerune.toml --tests Cerune.test.toml` | Show arguments, stdin, routes and expected results for each test |
| `cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .` | Run the tests and check output, termination and expected stop locations |
| `cerune project release plan` → `verify` → `package` | Select an application, run its required tests and verify the executable again after extraction |

For projects that publish or consume libraries such as the [temperature library](examples/project_dependencies/packages/temperature/Cerune.toml), use these commands.

| Command | Purpose |
| --- | --- |
| `cerune project pack --manifest Cerune.toml --allow-read . -o lib.cerupkg` | Pack public libraries and the sources they import into one file |
| `cerune project catalog --allow-read . -o index.json lib.cerupkg` | List package names, versions and SHA-256 digests for version selection |
| `cerune project fetch --allow-registry <catalog-url> …` | Download a package by name and version range from an HTTPS catalog and verify its contents |
| `cerune project lock --manifest Cerune.toml --allow-read . -o Cerune.lock` | Record dependency versions and source SHA-256 hashes in a new lock file |

[Manifest fields and worked test cases](docs/design/project-core.en.md)

## Execution and Output

The frontend reads `value: i64 = 42;` and `let value: i64 = 42;` as the same declaration. Both use `:`. [Source formatting](docs/design/formatting.en.md) lets you choose how to write `let` and `infer`.

With either spelling, `emit-ir` shows the type and initial value. `run` executes that IR directly. The backends translate the common IR into bytecode, C, LLVM IR and other formats.

| Command | Result / artifact | Use / target |
| --- | --- | --- |
| `build ir` / `build vm` | Saved program including source | Use `--include-sources` and `-o`. See [supported programs](docs/design/owned-routes.en.md) |
| `run-image ir` / `run-image vm` | Execution of saved instructions | [Compare output with the source program](experiments/README.en.md) |
| `build native` | Executable and generation/link records | Explicit Windows/Linux target and Clang path |
| `release native` | Distribution directory, requirements and SHA-256 | Package a successful build without regeneration |
| `fmt` | Source formatting | Preserve comments and spelling, check for differences with `--check`, save with `--write` |
| `check` | Syntax and type checking | Validate Cerune source (`.ceru`) |
| `run` / `run-ir` | Direct IR execution | Execute Cerune source (`.ceru`) from common IR |
| `run-mir` | MIR execution | Compare lowered control flow; `--ssa` executes SSA directly |
| `run-vm` | VM execution | Run Cerune source (`.ceru`) |
| `emit-sources` | Source manifest (JSON) | Export loaded file names and contents |
| `emit-ir` | Cerune IR (`.ceir`) | Inspect types and operations |
| `observe` | Sources, HIR, MIR, annotated ASM, manifest | Save one compilation (explicit target required); `--ssa` includes the SSA path; `--lir` also saves LIR |
| `emit-mir` | MIR observation text | Inspect temporaries, control, ownership, and origins; `--ssa` shows original MIR and SSA |
| `emit-lir` | Native LIR observation text | Explicit target; instructions, frames, ABI, and origins; `--ssa` selects the SSA path |
| `emit-bytecode` | Bytecode text (`.cebc`) | Inspect instructions |
| `emit-c` | C (`.c`) | GCC, Clang, or another C compiler |
| `emit-llvm` | LLVM IR (`.ll`) | LLVM / Clang; Windows / Linux x86-64 |
| `emit-qbe` | QBE IR (`.ssa`) | QBE 1.3; Windows x64 / Linux x86-64 (explicit target) |
| `emit-wat` | WebAssembly Text (`.wat`) | WebAssembly tools and a host |
| `emit-asm` | Assembly (`.s`) | Windows / Linux x86-64; `--ssa` selects the SSA route |
| `emit-obj` | ELF / COFF object (`.o` / `.obj`) | External linker; requires `--target` and `-o`, supports `--ssa` |

Text goes to stdout; use `-o` to save it. LLVM / QBE require `--target`. WAT uses host functions for output and diagnostics.

## Capabilities

### Types

| Category | Types and uses |
| --- | --- |
| Signed integers | `i8`, `i16`, `i32`, `i64` |
| Unsigned integers | `u8`, `u16`, `u32`, `u64` |
| Floating point | `f32`, `f64` |
| Boolean | `bool` (`true` / `false`) |
| Strings | Immutable UTF-8 `string` values support printing, equality, concatenation with `concat`, byte lengths and Unicode scalar counts. Use `text[i]` to read one byte. |
| Arrays | `[u8; 4]` has a fixed length of four. A dynamic array `[u8]` can change length. |
| [Tuples](examples/tuple_bindings.ceru) | Return a quotient and the character code of the last digit together as `(i64, u8)`. |
| [Named product types](examples/generic_pairs.ceru) | `type Pair<T> { first: T, second: T }` names two fields. In `Pair<string>` both fields hold strings. |
| [Sum types](docs/design/sum-types.en.md) | Declare alternatives with `enum`. The standard `Option<T>` represents presence or absence and `Result<T, E>` represents success or failure. |
| [Function types](examples/count_matching.ceru) | `fn(i64) -> bool` accepts an integer and returns a Boolean. You can pass a named function or a closure. |
| [Type aliases](examples/parcel_types.ceru) (development build) | Write `type Mass = i64;` to call a weight `Mass`. It has the same type as `i64`. |

[Type and array length parameters](docs/design/generic-functions.en.md) let you reuse one function with several types or lengths. Use `borrow` for a read-only array parameter and `void` for a function that returns no value.

[Choosing types](docs/design/type-choices.en.md) shows how to catch a parcel ID passed in place of a warehouse ID at compile time.

### Syntax and Operations

| Feature | Support |
| --- | --- |
| Variables | Explicit types or inference with `infer` / `: =`; immutable by default, reassignable with `mut` |
| Operators | Arithmetic, remainder, comparisons, bit operations, logical negation, short-circuit evaluation; aggregate `==` / `!=` |
| Numeric conversion | `convert<T>(x)` / `T(x)` preserve values; float-to-integer conversions offer explicit rounding and saturation |
| Structs | Named types, field access and defaults, updates that create new values, nesting, value copies |
| Sum types | `enum` with type parameters, `std:option` and `std:result`, exhaustive `match` statements/expressions with `if` guards |
| Arrays | Fixed length (including named constants), element counts with `array_len`, nesting, element access and updates, value copies |
| Dynamic arrays | `[T]`, `array_copy`, `array_copy_range`, `array_repeat`, `array_append`, [reserve and retry](examples/dynamic_arrays/reserve_retry.ceru), independent copies, display, equality, borrowed range iteration |
| Functions | Typed parameters/results, `void`, `return`, type/array-length parameters, direct/mutual recursion; aggregate arguments and results, read-only array ranges with `borrow a[start .. end]` |
| Entry point | Top-level statements or `fn main() -> void` (not both) |
| Control flow | `if` / `else`, `while`, `for`, array `for … in`, `break` / `continue` |
| Constants | Typed `const`, compile-time evaluation, shared with `pub const` |
| Modules | Explicit imports, namespaces, `pub` visibility and `pub import` re-exports |
| Bytes and C functions (v0.8.0) | Borrow array fields and search with `std:bytes`. Call registered functions with `extern "C"` or `std:ffi` and inspect progress and release results. [Examples](docs/distribution/v0.8.0-notes.en.md) |
| External connections (v0.7.0) | Bind values to SQL and run SQLite transactions. Connect to a named TCP endpoint or listen and accept a peer. Select connections and permissions at startup. [SQLite](docs/design/sqlite.en.md) · [TCP](docs/design/tcp-client.en.md) |
| [TLS clients and HTTPS GET](docs/design/secure-clients.en.md) | Register an IP, certificate name and limits. Inspect outcomes and counts at the call site. Build from source with `tls`. |
| Standard operations | Line input in `std:io`, arguments in `std:env`, decimal parsing for all eight integer types in `std:num` and `f32`/`f64` in `std:num::float`, reads/new-file creation in `std:fs` (Windows/Linux, explicitly selected directory) |
| Output and diagnostics | `print(expr);` including aggregates, error reasons, source locations, output produced before failure |
| [Parallel computation](docs/design/compute.en.md) | Compute [color averages and heat transfer](examples/compute/cells.ceru) on CPU and GPU. Trace expressions to WGSL and compare results and failure positions. |
| [Graphics and GUI](examples/gui/README.en.md) | 2D and 3D graphics and input. The native GUI [compares CPU and GPU pixels](docs/design/gpu-rendering.en.md) and [renders RGB frames offline](docs/distribution/v0.9.2-notes.en.md). |
| [Asynchronous work](docs/design/async-io.en.md) | Start, cancel and collect child processes and TCP transfers on HIR, MIR, SSA and VM. The compiler can [save apps that read a child’s first line](docs/design/owned-routes.en.md#check-child-startup-in-a-saved-application). |

**Arithmetic rules:** No implicit numeric conversions. Integer overflow, invalid integer division, out-of-bounds access, failed exact conversions, and out-of-range rounded results stop execution. Explicit saturation clamps to the type's endpoints. Floating-point arithmetic rounds.

**Handling failures** Import `std:runtime` as `rt`. The `rt::attempt` operation takes a numeric or [boolean expression](examples/runtime_boolean.ceru) and reports the reason and location of failures in [integer arithmetic and shifts](examples/runtime_arithmetic.ceru), [division](examples/runtime_capture.ceru), [integer](examples/runtime_conversion.ceru) and [floating-point conversions](examples/runtime_float.ceru), and array [reads](examples/runtime_index.ceru), [writes](examples/runtime_assignment.ceru) and [slices](examples/runtime_slice.ceru).

### Examples by release

From the repository root, use `cerune run FILE` for the release or `cargo run --quiet -- run FILE` for the development compiler.

| Version | Example | What to watch for |
| --- | --- | --- |
| [v0.12.0](docs/distribution/v0.12.0-notes.en.md) | [Read a name from a packet](examples/packet_fields.ceru) | `binding-else` reports distinct reasons for a truncated name and a short header |
| v0.13.0 | [Tuple bindings](examples/tuple_bindings.ceru) and [`if` expressions](examples/value_selection.ceru) | Return a quotient and a final digit together. Skip division when capacity is zero |
| v0.13.0 | [Reserve and release](examples/scope_exit.ceru) | When the second reservation fails, `?` returns early and `defer` releases the first one |
| v0.13.0 | [Look up a name](examples/lookup_binding.ceru) | Pass a predicate to find the last matching position and value within a borrowed slice |
| v0.14.0 development | [Select parcels](examples/parcel_limits.ceru), [look up a name](examples/symbol_lookup.ceru) | Reuse a predicate and compare a search string with a record |
| v0.14.0 development | [Use indentation](examples/formatting/blocks.ceru), [move a point](examples/point_path.ceru), [weigh parcels](examples/parcel_totals.ceru) | Compare braces with indentation, nested calls with dot notation, and a loop with `map` and `fold` |
| v0.14.0 development | [Look up stock changes](examples/inventory_map.ceru) | Use a [map and a set](docs/design/collection-map-set.en.md) to distinguish missing records from a net change of zero |

## Examples and Development

| [▶ One Star · Concept film (28 s)](https://cerune.hokutaka.dev/en/examples/gallery/#one-star) | [▶ Flight past a ringed planet (15 s)](https://cerune.hokutaka.dev/en/examples/gallery/#rings) |
| --- | --- |
| [![A girl asleep on her arms beside a white cat and a tiny blue star](docs/images/assets/one-star-sleep.jpg)](https://cerune.hokutaka.dev/en/examples/gallery/#one-star) | [![A striped planet with its rings lit from the side](https://cerune.hokutaka.dev/films/rings.jpg)](https://cerune.hokutaka.dev/en/examples/gallery/#rings) |

The [gallery](examples/gallery/README.en.md) includes source and controls for particles, waves, a game and theme switching.

[Koi animation (APNG)](examples/gallery/images/koi-motion.png) · [Intersecting rings (3D)](examples/gallery/images/armillary.png) · [Studio interface](examples/gallery/images/studio.png) · [CPU-rendered planet (8K PNG)](https://github.com/Cerune-Lang/Cerune/releases/download/v0.9.1/cerune-planet-8k.png)

Run these commands from the repository root.

| Task | Command |
| --- | --- |
| Run all examples (PowerShell) | `.\scripts\run-examples.ps1` |
| Run all examples (WSL / Bash) | `bash scripts/run-examples.sh` |
| Filter examples | PowerShell: `-Pattern "matrix*.ceru"`; Bash: `--pattern 'matrix*.ceru'` |
| Check expected example output | `cargo test --test examples` |
| Run fmt, Clippy, and all tests (WSL / Bash) | `bash scripts/test.sh` |

WSL needs its own Rust installation. Shell scripts default to `target/unix` for builds.

## External Tools

These tools are used to compile, link, or execute generated code. They are not required for Cerune's direct IR, MIR, or VM execution.

| External tool | Used with |
| --- | --- |
| Rust / Cargo | Building and testing Cerune from source |
| GCC / Clang | `emit-c` |
| Clang (with LLVM IR support) | `emit-llvm` |
| [QBE 1.3](https://c9x.me/compile/releases.html) | `emit-qbe` |
| [WABT](https://github.com/WebAssembly/wabt) (`wat2wasm`) | `emit-wat` |
| Wasm runtime (with the required host functions) | Executing the output of `emit-wat` |
| Clang, target OS linker and development libraries | Linking `emit-asm` / `emit-obj` output; `build native` |
| Node.js | Tests using a JavaScript Wasm host |

Windows linking requires an MSVC toolchain and Windows SDK. Linux linking needs C runtime development libraries and related tools. `emit-obj` itself does not require an external assembler.

## About This Project

Cerune is an experimental personal project for learning about and exploring programming languages and compilers.

### Related Repositories

[Organization](https://github.com/Cerune-Lang) · [Project responsibilities](docs/design/ecosystem.en.md)

Please read the [Code of Conduct](translations/CODE_OF_CONDUCT.en.md) when participating. Report security concerns privately as described in the [Security Policy](translations/SECURITY.en.md).

## License

You can use the Cerune software under either license.

- [MIT License](LICENSE-MIT)
- [Apache License 2.0](LICENSE-APACHE)
