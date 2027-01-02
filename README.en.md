<div align="center">

<h1><img src="docs/images/assets/banner.png" alt="Cerune" width="960"></h1>

[日本語](README.md) | English

Cerune is a statically typed, general-purpose programming language. You can trace a source expression to the instructions it produces and see the order in which they run.

[![CI](https://github.com/Cerune-Lang/Cerune/actions/workflows/ci.yml/badge.svg)](https://github.com/Cerune-Lang/Cerune/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Cerune-Lang/Cerune?label=release)](https://github.com/Cerune-Lang/Cerune/releases/latest)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)
[![Prebuilt: Windows, Linux, macOS](https://img.shields.io/badge/prebuilt-Windows%20%7C%20Linux%20%7C%20macOS-555)](https://github.com/Cerune-Lang/Cerune/releases/latest)

[Website](https://cerune.hokutaka.dev/en/) · [Getting started](https://cerune.hokutaka.dev/en/guide/getting-started/) · [How Programming Languages Work](https://cerune.hokutaka.dev/en/how/overview/) · [Language Implementation Index](https://cerune.hokutaka.dev/en/internals/components/)

[Examples](examples/README.en.md) · [Language specification](docs/reference/language.en.md) · [CLI](docs/reference/cli.en.md) · [Design docs](docs/README.en.md) · [Experiments](experiments/README.en.md) · [Roadmap](docs/design/language-roadmap.en.md)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/divider.dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/readme/divider.light.svg">
  <img alt="" src="docs/images/readme/divider.light.svg">
</picture>

## Design and execution

Cerune aims to give the same result for the same input across execution routes. The compiler resolves names, determines expression types and establishes evaluation order. It records these decisions in a shared intermediate representation, **Cerune IR (HIR)**.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/pipeline.en.dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/readme/pipeline.en.light.svg">
  <img alt="Three-layer diagram of the Cerune compiler: Frontend (source .ceru, lexing and parsing, semantics and type checking), Middle-end (Cerune IR HIR, MIR, SSA), and Backend (direct HIR execution and images, bytecode VM, C/LLVM/QBE/WAT codegen, direct MIR, x86-64 Native, direct SSA, and CPU/GPU array compute), with read-only observability across all layers" src="docs/images/readme/pipeline.en.light.svg">
</picture>

<details>
<summary>Execution routes (text diagram)</summary>

```text
Source (.ceru)
  └─ Lexing and parsing → AST → name resolution and type checking
      └─ Cerune IR (HIR)
          ├─ Direct execution (run)
          ├─ MIR ─┬─ Direct execution (run-mir)
          │       ├─ SSA ─┬─ Direct execution (run-mir … --ssa)
          │       │       └─ Array compute (compute / emit-wgsl)
          │       └─ x86-64 LIR → object file → linking
          ├─ Bytecode → VM (run-vm)
          └─ C / LLVM IR / QBE IL / WAT → external tools
```

</details>

You choose numeric conversions and optimization passes explicitly. Read-only observation APIs let you trace execution back to the original expressions. When comparing routes, you can check the output and, if execution stops early, the reason and source location.

[Compiler design](docs/design/architecture.en.md) · [Execution traces](docs/design/observability.en.md) · [Diagnostics and stop conditions](docs/design/runtime-diagnostics.en.md)

## Supported and Recommended Environments

| Use case | Supported / recommended environment |
| --- | --- |
| Prebuilt release | Binaries for Windows x64, Linux x64 / ARM64, and macOS on Apple Silicon (ARM64). [v0.11.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0) is the last release for Intel Macs |
| Linux archives | Both x64 and ARM64 reference `GLIBC_2.34`. [Check before installing](docs/distribution/compiler/README.en.md#glibc-on-linux) |
| Basic execution (`run` / `run-mir` / `run-vm`) | The Cerune binary for your platform is sufficient |
| Building from source / development | Git and Rust / Cargo. This repository pins Rust 1.98.0 in `rust-toolchain.toml` |
| Compiling / running generated code | Route-dependent tools such as Clang / GCC, QBE 1.3, WABT, or an OS linker / SDK (see [External Tools](#external-tools)) |

The table lists distribution targets and recommended tools for each task. Minimum OS, CPU and memory requirements are unspecified. Supported targets vary by backend.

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
cargo run --locked --quiet -- run examples/floating_point.ceru
```

To install the development build with SQLite and GPU support, run the following command.

```sh
cargo install --locked --path . --features sqlite,gpu
```

## Quick Start

### Running a file

Save these two lines in `hello.ceru`.

```cerune
message: = "Hello, Cerune!";
print(message);
```

```sh
cerune run hello.ceru
```

The program prints `Hello, Cerune!`. Run `cerune emit-ir hello.ceru` to see that the compiler inferred `string` for `message`. Both `cerune run-mir hello.ceru --ssa` and `cerune run-vm hello.ceru` print the same string.

### Project management

A project registers applications and their entry files in `Cerune.toml`. Tests specify inputs and expected outcomes in `Cerune.test.toml`. Create a project from the counter template and enter its directory.

```sh
cerune project init my-counter
cd my-counter
```

A registered application starts at `fn main() -> void`. For `count`, this function lives in `src/main.ceru`. The `--allow-read .` option lets the compiler read project sources under the current directory.

| Command | Purpose |
| --- | --- |
| `cerune project list --manifest Cerune.toml` | List registered names and entry files |
| `cerune project check --manifest Cerune.toml --allow-read .` | Check application entries, imports and types |
| `cerune project run count --manifest Cerune.toml --allow-read . -- -2` | Pass `-2` to `count`. It prints `-1` |
| `cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .` | Run the registered tests and compare the results with expectations |

The [project guide](docs/design/project-core.en.md) covers dependency inspection, libraries, builds and distribution.

## Execution and Output

`run` executes a program. Each `emit-*` command shows the representation at a particular stage. `build` produces files for later execution and `release` packages them for distribution.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/trace-hello.en.dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/readme/trace-hello.en.light.svg">
  <img alt="Diagram tracing count + additional in examples/hello.ceru through Cerune IR (HIR) node #5 add.i64 into MIR/SSA, VM bytecode, Native, and external codegen while preserving NodeId and source Span" src="docs/images/readme/trace-hello.en.light.svg">
</picture>

| Command after `cerune` | Result |
| --- | --- |
| `check` / `fmt` | Syntax and type diagnostics / formatted source |
| `run` (`run-ir`) / `run-mir` / `run-mir <file> --ssa` / `run-vm` | Results from the HIR, MIR, SSA or bytecode interpreter |
| `emit-ir` / `emit-mir` / `emit-bytecode` | Human-readable HIR, MIR control flow or VM instructions |
| `observe` | Sources, HIR, MIR, annotated assembly and a manifest from one compilation |
| `emit-c` / `emit-llvm` / `emit-qbe` / `emit-wat` | C source, LLVM IR, QBE IL or WebAssembly text |
| `compute` / `emit-wgsl` | Results of applying a function at each array index / the shader for that computation |
| `emit-lir` / `emit-asm` / `emit-obj` | Low-level IR, assembly or an object file for x86-64 |
| `build ir` / `build vm` | Use `--include-sources` and `-o` to save instructions and sources as JSON for `run-image ir` or `run-image vm` |
| `build native` | An executable for the selected target and a record of compilation and linking |
| `release ir` / `release vm` / `release native` | A distribution directory with SHA-256 digests |

See [execution routes and artifacts](docs/design/owned-routes.en.md) for saving and loading programs and [output targets](docs/design/targets.en.md) for `--target` options and required tools.

## Capabilities

### Types

The [type system](https://cerune.hokutaka.dev/en/types/overview/) determines what values an expression can produce and which operations apply to them. For example, to convert an `i64` value to `f64` exactly, request a conversion with `convert<f64>(value)`.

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

[Type and array length parameters](docs/design/generic-functions.en.md) let you reuse one function with several types or lengths. Use `void` for a function that returns no value. With `borrow`, a function can read the caller’s array. The development build also lets you [borrow a record](docs/design/borrowed-records.en.md) containing arrays for repeated [hash table lookups](docs/design/collection-hash.en.md).

[Choosing types](docs/design/type-choices.en.md) shows how to catch a parcel ID passed in place of a warehouse ID at compile time.

### Syntax profiles

When a declaration has several spellings, a project can choose which ones to accept in the `[syntax]` table of `Cerune.toml`. The same typing and evaluation rules apply to each spelling.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/syntax-profile.en.dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/readme/syntax-profile.en.light.svg">
  <img alt="Diagram of Cerune syntax profiles showing independent per-rule settings in Cerune.toml [syntax] (let, infer, plus development rules conditions, blocks, and function_bodies) combining into example spellings that all lower to a single Cerune IR (HIR)" src="docs/images/readme/syntax-profile.en.light.svg">
</picture>

In `hello.ceru`, you can also write `message: = "Hello, Cerune!";` as `let message: infer = "Hello, Cerune!";`. The keyword `let` introduces a declaration and `infer` requests type inference. The colon stays in place even when you omit both keywords. In a registered app, put this declaration inside `main`.

```toml
[syntax]
let = "required"
infer = "forbidden"
```

This profile accepts `let message: = "Hello, Cerune!";`. Both settings default to `optional`. For a single file, preview the same spelling with `cerune fmt hello.ceru --let show --infer hide`.

The release accepts both `if ready` and `if (ready)`. The development build also lets projects choose parentheses, braces or indentation for blocks, and how to write a function with a single return. For example, `fn double(n: i64) -> i64 => n * 2;` returns the same value as a block containing `return n * 2;`. See [syntax profiles and formatting](https://cerune.hokutaka.dev/en/syntax/overview/).

### Programming paradigms

A programming paradigm is a way of organizing computation and data. Cerune supports several paradigms in the same program. For example, a loop can call a function passed as an argument, so you can change the test while keeping the loop.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/paradigms-bento.en.dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/readme/paradigms-bento.en.light.svg">
  <img alt="Overview cards for the six programming paradigms in Cerune: imperative and procedural, functional and expression-oriented, object-oriented design, data-oriented, declarative queries, and concurrency and parallelism" src="docs/images/readme/paradigms-bento.en.light.svg">
</picture>

| Approach | How Cerune expresses it | Example |
| --- | --- | --- |
| Imperative and procedural | Update a `mut` binding in a loop and group steps into a function | [Summing in a loop](examples/for_sum.ceru) |
| Functional and expression-oriented | Pass functions or closures as arguments and select values with `if` or `match` expressions | [Predicate functions](examples/count_matching.ceru) · [`if` expressions](examples/value_selection.ceru) |
| Object-oriented design | Give data a named type and define functions that take that value. The development build also accepts dot notation for the same calls | [Moving a point (development build)](examples/point_path.ceru) |
| Data-oriented | Keep columns in arrays and read a range with `borrow` | [Warehouse IDs and stock movements](examples/lookup_field.ceru) |
| Declarative queries | Use `std:db` to send SQLite a query specifying the rows you want and their order | [Counting tables](examples/sqlite/app/table_count.ceru) |
| Concurrency and parallelism | Start a network operation and collect its result later. Apply one function to independent elements in parallel | [Cancelling a receive](examples/network/scoped_receive.ceru) · [Parallel color mixing](https://cerune.hokutaka.dev/en/guide/compute/) |

[Combining paradigms](https://cerune.hokutaka.dev/en/paradigms/overview/) compares evaluation order and memory use across solutions to the same problem. In the development build, [five inventory programs](docs/design/inventory-paradigms.en.md) distinguish a warehouse with no entries from one with zero net change.

### Syntax and Operations

| Area | Capabilities |
| --- | --- |
| Variables and control flow | Type annotations and inference, reassignment with `mut`, branching, loops and pattern matching |
| Operations | Arithmetic, comparisons, bitwise operations, short-circuit evaluation, exact conversions, explicit rounding and saturation |
| Functions and modules | Recursion, generics, `const fn`, imports and public names with `pub` |
| Values and errors | Propagate failures with `?`, schedule cleanup with `defer` and use `attempt` from `std:runtime` to receive failures from supported operations as values |
| [Standard library](docs/design/standard-library.en.md) | String and array operations, files, child processes, networking and calls to C functions. The development build also includes [maps and sets](examples/inventory_map.ceru) |
| [Graphics and GUI](examples/gui/README.en.md) | 2D and 3D drawing, input events and comparison of CPU and GPU output |

[Changes by version](docs/README.en.md#changes-by-version) · [Development features and examples](https://cerune.hokutaka.dev/en/reference/development/)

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

Use these tools when building Cerune from source or compiling, linking and running generated code.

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

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/divider.dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/readme/divider.light.svg">
  <img alt="" src="docs/images/readme/divider.light.svg">
</picture>

## About This Project

Cerune is an experimental language developed as a personal project.

### Related Repositories

[Organization](https://github.com/Cerune-Lang) · [Project responsibilities](docs/design/ecosystem.en.md)

Please read the [Code of Conduct](translations/CODE_OF_CONDUCT.en.md) when participating. Report security concerns privately as described in the [Security Policy](translations/SECURITY.en.md).

## License

You can use the Cerune software under either license.

- [MIT License](LICENSE-MIT)
- [Apache License 2.0](LICENSE-APACHE)
