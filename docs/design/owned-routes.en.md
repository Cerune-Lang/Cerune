# Execution routes and build / release responsibilities

[日本語](owned-routes.ja.md) · [Issue #81](https://github.com/Cerune-Lang/Cerune/issues/81)

## Decision and status

IR, VM, and Native are the three routes for which Cerune defines completed artifacts and execution contracts.
`build` constructs an artifact usable by its route; `release` prepares it for distribution.
Neither operation selects an execution strategy or enables implicit optimization.

Current commands include `run` / `run-ir`, `run-mir`, `run-vm`, `emit-*`, and [`observe` for observation bundles](observation-bundle.en.md).
Use [Native build](native-build.en.md) to create an executable and [Native release](native-release.en.md) to distribute it. IR and VM images introduced in v0.12.0 support numbers, booleans, strings, arrays of up to eight dimensions, records and enums. [Cerune v0.13.0](../distribution/v0.13.0-notes.en.md) can save programs with standard modules and multiple files and [verify the contents when packaging and receiving them](#distribute-a-saved-program). [Lean and K exports](lean-k-verification.en.md) are experimental.
Dashed edges below are plans; language-feature coverage is tracked separately.
Dynamic arrays support IR/MIR/VM/C/LLVM/QBE/WAT, Windows/Linux ASM, and self-encoded objects. MIR generation and independent execution in the [stage design](ir-stages.en.md) are implemented; this does not establish another build/release distribution route.

## Available operations and proposals

The [follow-up list for #81](https://github.com/Cerune-Lang/Cerune/issues/81#issuecomment-8161266396) links to use cases and tests for each proposal.

| Operation | Role and status |
| --- | --- |
| `run`/`run-ir`, `run-mir` (including `--ssa`), `run-vm` | Implemented; independent executors evaluate the selected representation |
| `emit-*`/`observe` | Implemented; generate/save representations. observe itself does not execute |
| `show` | Proposal [#730](https://github.com/Cerune-Lang/Cerune/issues/730) would display types, evaluation order and stop conditions in a readable notation. |
| `run --via` | Proposal [#731](https://github.com/Cerune-Lang/Cerune/issues/731) would run generated output with an external tool and report the failing step or a language stop. |
| `backends` | [#732](https://github.com/Cerune-Lang/Cerune/issues/732) lists compiled generators, output formats, targets and the role of each external tool. |
| `build native` | Implemented; explicit target/Clang produce an executable and generation/link records |
| `release native` | Implemented; package a successful build with direct runtime requirements and SHA-256 |
| IR/VM `build`, `inspect-image`, `run-image` | Available for individual files and registered applications using numbers, booleans, strings, arrays of up to eight dimensions, records and enums. Cerune v0.13.0 also supports [tuples](#save-and-run-a-tuple), [calls through function values](#pass-and-call-a-function-value) and [recovery from division by zero with `attempt`](#recover-from-division-by-zero-and-continue). [Packaging and inspecting a release](#distribute-a-saved-program) |

Ownership of a route depends on Cerune managing conditions, artifacts, compatibility, failures, and execution, not on the absence of external tools. **Owned, implemented, available in this environment, buildable for the target, and executable here are separate states.** Route and artifact kind are also distinct.

Parsing, Semantics, Realization, and Execution classify responsibilities, not fixed stages visited exactly once. Additional backends still owe correct translations of common semantics. A Web UI alone does not require a JavaScript backend; first consider host connections and WASM.

## Route diagram

```mermaid
flowchart LR
    S["Cerune source"] --> F["Shared frontend<br/>names, types, generics, match, ownership"]
    F --> IR["Completed Cerune IR"]
    IR --> OIR["emit-ir"]
    subgraph Owned["Cerune-owned routes"]
        IR --> R["IR Executor<br/>run / run-ir"]
        IR --> IB["build ir → IR Image"]
        IB --> IL["verify / load → IR Executor"]
        IB --> IP["release ir → distribution"]
        IR --> BC["Bytecode"]
        BC --> VM["VM<br/>run-vm"]
        BC --> VB["build vm → Bytecode Image"]
        VB --> VL["verify / load → VM"]
        VB --> VP["release vm → distribution"]
        IR --> MIR["Non-SSA MIR"]
        MIR --> RMIR["MIR Executor<br/>run-mir"]
        MIR --> X["x86-64 LIR<br/>selection, layout, calling convention"]
        X --> A["Typed NativeProgram"]
        A --> E["SASHIMI encoder"]
        E --> OBJ["COFF / ELF Object"]
        OBJ --> NB["build native<br/>Clang link → executable"]
        NB --> NP["release native → distribution directory"]
    end
    MIR --> OMIR["emit-mir"]
    BC --> OBC["emit-bytecode"]
    A --> OA["emit-asm"]
    OBJ --> OO["emit-obj"]
    subgraph Emit["Emit-only: external build, execution, proof checking"]
        IR --> EXIST["C / LLVM / QBE / WAT"]
        EXIST --> OUT["emit-c / emit-llvm / emit-qbe / emit-wat"]
        IR -.-> FUT["Candidates: Rust / JavaScript"]
        FUT -.-> FUTOUT["emit-rust / emit-js"]
        IR -.-> PROOF["Verification experiments: Lean / K"]
        PROOF -.-> PROOFOUT["Proposed: emit-lean / emit-k"]
    end
```

Execution and Image construction branch independently: building does not run the program.
Assembly display and Object generation share the typed NativeProgram; neither Assembly text reparsing nor an external assembler is required.

## Operations and completed artifacts

| Operation | Contract |
| --- | --- |
| `emit-*` | Explicitly expose a representation at one stage for observation or downstream processing; it need not be a completed artifact |
| `build ir` / `build vm` | Save format and semantics versions, entry point, instructions, limits, locations and source in a new JSON file |
| `build native` | Explicit target/Clang produce an executable with generation/link records. [Contract](native-build.en.md) |
| `release native` | Save a successful build, direct runtime requirements, SHA-256 and usage guides; require system libraries from the target environment |
| `release ir` and `release vm` | Package the image, inventory and checksums for verification with `inspect-release` |

Use the `.ceir` and `.cebc` text from `emit-ir` and `emit-bytecode` to inspect the instructions. Pass the JSON file above to `run-image`.

IR and VM artifacts need compatible runtimes. Bundling a runtime versus requiring one from the environment must be an explicit distribution choice.
The initial Native completed artifact is an **executable**, linked by the explicit Clang driver and requiring the target system runtime. Library artifacts, alternate linkers, and a custom linker are outside this change.

## Running external tools and checking results

In [`cerune backends --json`](../reference/cli.en.md), `can_emit` tells you whether this compiler can generate the format. When `link` or `run` says `unchecked`, try your tools on the intended host. These four lines let you check each step after emission.

```cerune
import "std:env" as env;
print(7);
count: i64 = env::arg_count();
print(42 / count);
```

On Windows x64, a default build emitted C, LLVM, QBE and WAT with an empty search path. We then selected external tools explicitly.

| Operation | Observed result |
| --- | --- |
| Select a tool at a missing path | Launch returned `ENOENT`. There was no process exit code. |
| Require an undefined symbol when linking each object from C, LLVM and QBE | LLD exited with code 1 before producing an executable. |
| Link normally, assemble WAT to WebAssembly and run each program with one argument `x` | The VM and all four routes printed `7` then `42` and exited successfully. |
| Run again with no arguments | All printed `7` before `division-by-zero` at NodeId 20, bytes `72..82` in the LF source. |

The trial used Clang and LLD 22.1.8, QBE 1.3, WABT 1.0.39 and Node.js 26.8.1. Exit codes and the final diagnostic line ending varied by host tool. Compare prior output, reason and location, and record the exit status as well.

C, LLVM, QBE and WAT are currently emit-only. Users run the generated output with external tools. Cerune's development tests check **whether the output preserves IR semantics**. [#731](https://github.com/Cerune-Lang/Cerune/issues/731) considers adding `run --via` for routes with defined environments, artifacts, invocation and failure handling.

The [Lean and K experiments](lean-k-verification.en.md) invoke external tools through verification scripts. The proposed `emit-lean` and `emit-k` commands would save definitions and terms for those checks.

Native stays Cerune-owned when it uses an external linker. Cerune manages the explicit tool, arguments, target, ABI, required libraries, and completed-artifact contract.
The running OS must not silently determine the target or output behavior. Missing tools, link failure, and execution failure on the target are distinct results.

Development tests record known expectations, comparisons with IR and VM, and Native results on supported targets. Record any unexecuted routes explicitly.

## Save a program and run it later (#81)

The [sum example](../../experiments/images/triangular.ceru) prints 0 for an empty loop and 55 for the sum from 1 to 10. Choose fresh output paths.

```sh
cerune build ir experiments/images/triangular.ceru --include-sources -o sum.ir.json
cerune build vm experiments/images/triangular.ceru --include-sources -o sum.vm.json
cerune run-image ir sum.ir.json --trace ir.jsonl
cerune run-image vm sum.vm.json --trace vm.jsonl
```

```text
triangular.ceru → typed HIR ┬→ sum.ir.json → check bindings and expressions → IR executor
                            └→ bytecode → sum.vm.json → check jumps and stack → VM
```

`build` stops after writing the instructions. `run-image` executes the saved instructions even if the source has moved. Compare the two traces to check call order and locations. **Both files contain the full source text.** Specify `--include-sources` to include it for diagnostics. Run only images whose origin and contents you trust. Type checks cannot establish authorship or guarantee termination.

### Inspect instructions and sources before running

In Cerune v0.13.0, try the files you just saved.

```sh
cerune inspect-image ir sum.ir.json
cerune inspect-image vm sum.vm.json --json
```

The loader applies the same checks as `run-image`. For the sum example, the report lists `stdout.print` once. To see the actual values 0 and 55, run the image. Inspection needs only the saved file, even after you move the original sources.

| Question | Fields in the JSON report |
| --- | --- |
| Does the file match the publisher's record? | `image_bytes` and `image_sha256` cover the entire input including trailing whitespace. |
| Which runtime and versions does it use? | `route`, `format_version` and `semantics_version` identify the saved versions, including older formats. |
| Does it include the sources I checked? | Compare `sources.source_sha256` with `sources.<app>.source_sha256` from `cerune project check --manifest Cerune.toml --allow-read . --sources --json`. Each entry in `sources.files` gives the ID, name, kind, UTF-8 byte count and SHA-256. Standard modules include their name and version. |
| What limits did the builder choose? | `limits` holds the call depth and the byte limits for strings and arrays. |
| Which I/O operations occur in the code? | `operations` lists distinct names from the entry point and every function, including uncalled functions and branches that may never run. |

For example, when `file.read-text` appears in the [copy example](../../examples/project_permissions/src/copy.ceru), run `cerune project plan copy --manifest Cerune.toml` in `examples/project_permissions` to check the requested filenames. The operator grants file and child process access at launch. To provide input for `stdin.read-line`, start the image from a file and pass `--allow-stdin`.

Matching source digests establish which names and source texts the image contains. To detect replaced instructions, compare the **entire image SHA-256** with a digest from a trusted publisher. Check the dependency lock in the original project. The [CLI tests](../../tests/main_entry/inspect_image.rs) also check that inspection leaves the program's output and files untouched.

### Supported programs

The [v0.12.0 table](https://github.com/Cerune-Lang/Cerune/blob/v0.12.0/docs/design/owned-routes.en.md#supported-programs) covers formats through IR 26 and VM 21. That release accepts integer literals as constant initializers and allows up to 64 elements per fixed dimension, 16 KiB of source in total and 128 KiB of JSON. Cerune v0.13.0 can also save the text of imported standard modules.

| Item | What Cerune v0.13.0 can save and replay |
| --- | --- |
| Entry | One file with top-level statements or a parameterless `fn main() -> void`. Registered applications start at `main`. Rust callers can also load a file containing only functions. |
| Numbers | Signed and unsigned 8-, 16-, 32- and 64-bit integers, `f32` and `f64`. Same-type operands support arithmetic and comparison. Signed integers and floats support unary `-`. |
| Integer operations | Remainder `%`, bitwise `~`, `&`, `\|`, `^`, shifts `<<` and `>>`, `wrapping_add`, `wrapping_sub` and `wrapping_mul`. |
| Integer conversions | `u32(x)` and `convert<u32>(x)` stop at the conversion with `integer-conversion-out-of-range` if the value exceeds the target range. |
| Conversions involving floats | Exact conversions such as `f32(x)` and `convert<f32>(x)`, and explicit rounding such as `round_ties_even<i32>(x)`. Includes the conversions used by `std:num::float` to parse decimal numbers. |
| Booleans | `bool` supports negation `!` and comparisons `==` and `!=`. |
| Short-circuit evaluation | `&&` evaluates the right operand only when the left is `true`. For `\|\|`, the left must be `false`. |
| Strings | Literals, variables, function arguments and results, `concat`, `print`, `==`, `!=`, `byte_len`, byte indexing and UTF-8 decoding through `std:string`. |
| Fixed arrays | Each fixed dimension has 1 to 128 entries. Elements can be numbers, booleans, strings including concatenation results, or records. Supports reading and writing elements, `array_len`, copying, passing arguments and returning arrays. |
| Dynamic arrays | Arrays of numbers, booleans, strings or records. A record can itself contain dynamic arrays. Read and write elements, pass and return arrays, and use `array_len`, `array_copy`, `array_copy_range`, `array_append`, `array_capacity`, `array_reserve` and `array_try_push`. |
| Read-only slices | Pass all or part of an array with `borrow`. Keep selected elements with `array_copy`. |
| Statements | Declarations, reassignment, `print`, `if`, `while`, three-clause `for`, `break`, `continue`, calls and `return`. Functions return one of the values above or `void`. |
| [`defer`](../../src/ir/image/tests/defer.rs) | The call uses the argument values captured at registration. In the [reservation example](../../examples/scope_exit.ceru), an early return through `?` on the second reservation releases only the first. On success, the second reservation is released first. |
| I/O | Read lines and arguments. Read and create files with `std:fs` for text or `std:fs::bytes` for bytes. Run a child synchronously with `std:process::run`. Use `std:process::task` for asynchronous work and `std:process::session` for startup notifications. Supply connections and arguments at run time. |
| Nested arrays | Up to eight dimensions, mixing fixed and dynamic lengths. Each consecutive group of fixed lengths has a product of at most 4,096. Dynamic rows count against the runtime array heap limit, including [copies inside fixed arrays](#copy-dynamic-rows-inside-fixed-arrays). |
| Records declared with `type` | Construction, field defaults, copy and update with `..base`, field reads, parameters and return values. Up to eight levels of nesting and 4,096 elements per expanded value |
| [Tuples](#save-and-run-a-tuple) | Pairs such as `(1, true)`, singletons such as `(4,)`, nesting, function results and destructuring. Tuples and records together allow up to eight levels and 4,096 elements per expanded value. |
| `enum` and `match` | Up to 4,096 elements after expanding the tag and all variant payloads. Guards, `match` expressions, binding-else and printing records and enums. The compiler can also copy an enum whose `[string; 2]` field holds a `concat` result. |
| Storage and execution limits | Up to 64 files including the entry, dependencies and bundled modules. The compiler allows up to 192 KiB of user sources for [multi-file apps](#save-a-multi-file-application) and up to 32 KiB per bundled module, 64 KiB combined. The [format](#which-format-stores-65-print-statements) sets a JSON limit of up to 8 MiB. Call depth ranges from 1 to 128. Each image records file names, source text and resource limits. |
| Type and length arguments | Records, enums and functions specialized to supported types and operations. Includes explicit argument sites and expressions used for inference. |
| Constants | Integer literals, references to integer constants, conversions between integers, negation, arithmetic, remainder, bitwise operations, shifts and wrapping arithmetic. The image retains each declaration and its uses in array types. It also saves booleans, strings, floats, fixed arrays, records and enum values. Initializers can use simple `match` expressions on enums, `f64(5)`, `byte_len("ab")` and `array_len` on a named array constant or a literal such as `array_len([1, 2])`. |
| [Comparisons and branches in constants](#load-comparisons-and-branches-in-constants) | `==` and `!=` on fixed arrays, records and enum values, and `if` expressions. |
| [Arguments to constant functions](#pass-the-selected-integer-to-a-constant-function) | A constant initializer can pass the `i64` selected by a `match` on an enum value to a `const fn`. |
| [Constant functions that use strings](#reload-an-array-of-packet-labels) | Parameters and results can have types such as `string` and `[string; 2]`. Use `concat` to join strings and `byte_len` to count bytes in the function body. |
| [Constant functions that use records](#reload-a-packet-of-temperature-readings) | A function can take a record declared with `type`, read its fields and return a new record. |
| [Calling a function value](#pass-and-call-a-function-value) | Each function type used with `invoke` can have 1–16 named functions or closures. They may return a value or `void`. Closures can capture numbers, booleans or strings. Arguments and results can be numbers, booleans, strings, tuples, records or enums. The development compiler also supports borrowed records and slices. |
| [Read a result from `attempt`](#recover-from-division-by-zero-and-continue) | The compiler supports integer arithmetic, boolean expressions, array reads and floating-point to integer conversions. If a calculation fails in a condition or loop within a function, the caller can read the reason and the location of the expression. |
| Current limits | The writer rejects a `concat` result inside a two-dimensional enum field such as `[[string; 1]; 1]`. [#733](https://github.com/Cerune-Lang/Cerune/issues/733) covers network, database and C calls. |
| Bundled modules | The [`std:option` example](../../experiments/images/optional_byte.ceru) preserves the type declaration and its uses. Every loaded function must use instructions supported by the image format. |

### Compare aggregate values in a saved program

Cerune v0.13.0 can run [section.ceru](../../experiments/images/section.ceru), which compares `Option<Section>` values. A section records an offset and a size. From the repository root, run the commands below. Each route prints `true`, `false`, then `true`. The example compares identical sections, changes the offset, then checks that `Some` differs from `None`.

```sh
cerune build ir experiments/images/section.ceru --include-sources -o section.ir.json
cerune build vm experiments/images/section.ceru --include-sources -o section.vm.json
cerune run-image ir section.ir.json
cerune run-image vm section.vm.json
```

Search for `aggregate-equality` in `emit-ir` to follow each `==` or `!=` from its source span to the generated function. The program evaluates the left operand once, then the right operand once. It compares array lengths and elements, record fields, or enum tags and the selected payload. The first mismatch ends the comparison.

[Loader tests](../../src/ir/image/tests/equality.rs) check that both parameters have the same type, the result is `bool`, and the array loop resumes at the correct instruction. For `const SAME` in [the aggregate example](../../examples/aggregate_comparison.ceru), the loader checks the result using [the comparison stored in the constant declaration](#load-comparisons-and-branches-in-constants).

The [nested enum tests](../../src/ir/image/tests/enum_arrays.rs) copy the rows only when the plan loads successfully. The inactive array must have length zero. For a field such as `empty().rows`, the loader also checks that the program retains the array before releasing its parent.

The compiler can save the [nested arrays example](../../examples/dynamic_arrays/nested.ceru), which reads an array's length before replacing the array in a loop. Both loaders reject a read through an expired borrow on the next iteration or after the loop.

The [inference example](../../examples/formatting/infer.ceru) borrows part of a fixed array and then prints a string literal. The literal remains valid throughout execution. The [loader tests](../../src/ir/image/tests/owned.rs) also add a string allocated by `concat` and check that removing its release causes loading to fail.

[Paletta's list of exported functions](https://github.com/Cerune-Lang/Paletta/blob/6f7c8c565c9620c456c897316b583e01acd69889/lib/exports.ceru) stores each function's parameter types in a `[string]` field. When loading this program, the compiler checks both IR and VM images.

- On a read error the unused list has length zero. The temporary row used to build the empty list must also contain zero parameters.
- When `array_try_push` finds room, the copy retains the name and copies the entire parameter list. The loader checks which field each value came from and where it goes, catching substitutions even between fields of the same type.

The v0.14.0 development build also follows a copy through nested records. Suppose `Pair.left` and `Pair.right` each hold a `Row` with a dynamic array `values`. Copying the left array produces the left row, and copying the right array produces the right row. The loader checks that each completed row goes back into its own field. The [saved copy tests](../../src/ir/image/tests/enum_arrays.rs) include a pair with its two rows swapped.

To try this in [Luve](https://github.com/Cerune-Lang/Luve/tree/cb0c8cd7034e6da5be87bbb58fb1c9ebe8077b31), inspect the [launch plan](project-core.en.md#register-an-existing-application) for `luve-exports` and check that it lists `native.json` and `wat.json`. Run these commands from the Luve root to get eight replies to the test requests. Set `$pin` to the SHA-256 of the permissions file you reviewed.

```sh
cerune project build ir luve-exports --manifest Cerune.toml --allow-read . --include-sources -o exports.ir.json
cerune run-image ir exports.ir.json --manifest Cerune.toml --target luve-exports --permissions-sha256 "$pin" --file-root tests/exports --allow-stdin < tests/exports.jsonl
```

### Registering a function with a parameter list

In [Ribuné](https://github.com/Cerune-Lang/Ribune/blob/adf36e16ef26448f9a8507c361ab71e2ce01909a/src/model.ceru#L55-L65), `array_try_push(headers, header)` registers a function. Each `Binding` in `header.parameters` describes a parameter, including its name and type. If there is room, the operation copies the parameters in order. Reassigning the original `header` leaves the registered parameters intact. A full array returns `false` before the copy starts.

The v0.14.0 development build checks both IR and VM images to trace each element from the source array to the field that receives its copy.

| Field being copied | Work per element |
| --- | --- |
| `Header.parameters: [Binding]` | Copy the binding and retain the string that holds the parameter name. |
| `Body.code: [Instruction]` | Copy the [operation and its operands](https://github.com/Cerune-Lang/Ribune/blob/adf36e16ef26448f9a8507c361ab71e2ce01909a/src/ir.ceru#L13-L42) together. An instruction refers to a string literal by its position in the source. |

This form of saved push supports elements whose fields contain no further dynamic arrays. The [loader tests](../../src/ir/image/tests/enum_arrays.rs) also cover functions with no parameters and images that substitute another value of the same type.

### Grant file access to a saved application

Try [`copy`](../../examples/project_permissions/src/copy.ceru) on Windows or Linux. It reads `note.txt`, creates `copy.txt` and prints the byte count.

1. In `examples/project_permissions`, create empty directories named `data-ir` and `data-vm`. Put the same UTF-8 `note.txt` in each. For example, `桜` with no newline takes three bytes.
2. Run the first command and review the [permissions](../../examples/project_permissions/Cerune.permissions.toml). Check that the app can read `note.txt` and create `copy.txt`. Replace `<SHA-256>` below with the displayed `permissions-sha256` value.
3. Build and run both images. Each prints `3` and saves `桜` in its own directory. Running again in the same directory stops with `already-exists` and preserves the first copy.

```console
cerune project plan copy --manifest Cerune.toml
cerune project build ir copy --manifest Cerune.toml --allow-read . --include-sources -o copy.ir.json
cerune project build vm copy --manifest Cerune.toml --allow-read . --include-sources -o copy.vm.json
cerune run-image ir copy.ir.json --manifest Cerune.toml --target copy --permissions-sha256 <SHA-256> --file-root data-ir --diagnostic-format runtime-v1
cerune run-image vm copy.vm.json --manifest Cerune.toml --target copy --permissions-sha256 <SHA-256> --file-root data-vm --diagnostic-format runtime-v1
```

The builder reads sources under `--allow-read`. At run time you need the image, `Cerune.toml` and `Cerune.permissions.toml`. Choose a trusted image. The digest covers the entire permissions file. Checking the entry path helps catch selecting the wrong application.

| Run options | When and how they take effect |
| --- | --- |
| Omit all project options (including when using `--image-stdin`) or grant child process access only | The first file operation stops with `unconfigured` and preserves earlier output |
| Supply a permissions digest without either connection, omit another required option, change the entry or change the permissions file | The command stops before it runs the app |
| Supply all four options with matching entry and permissions | Each operation checks `file-read` or `file-create` in the selected directory. An unlisted name or operation stops with `permission-denied` |

`std:fs` handles UTF-8 and `std:fs::bytes` handles arbitrary bytes. [Loader tests](../../src/ir/image/tests/files.rs) check instruction locations and operand order. [Execution tests](../../tests/modules/project_image_files.rs) compare output, `file-v1` stop reasons and locations, traces and file contents with source execution, including empty files, invalid UTF-8 and size limits.

### Run a child process from a saved application

The compiler saves programs that import `std:process::run` starting with IR 44 and VM 38. For example, [Paletta](https://github.com/Cerune-Lang/Paletta) calls a compiler registered as `compiler` to compare test results. On Windows or Linux, follow Paletta’s instructions to prepare `target/process.json` and the inputs in `examples`. Review the operations in `project plan` and replace `<digest>` with the SHA-256 of the permissions file.

```text
cerune project build ir paletta --manifest Cerune.toml --allow-read . --include-sources -o paletta.ir.json
cerune project plan paletta --manifest Cerune.toml --json
cerune run-image ir paletta.ir.json --manifest Cerune.toml --target paletta --permissions-sha256 <digest> --file-root examples --process-config target/process.json -- list plan.json
```

Choose a trusted image and executable. `--permissions-sha256` detects changes to the permissions file. The image includes instructions and source text, including any literals in the program. The runtime reads executable paths, environment variables and process limits from the configuration supplied at launch.

| Launch options | Result of `run` |
| --- | --- |
| Omit `--process-config` | The caller receives `Unconfigured` and can continue |
| The application’s `process-targets` omit the registered name | The caller receives `Unregistered` |
| Both the policy and configuration list the name | Run within the configured limits and return exit status, stdout, stderr, byte counts and cleanup results |

A mismatched entry or permissions file stops execution before the configuration opens. Add `--file-root` for file access. `--image-stdin` runs without either connection.

Each connected run can launch the child again. The [six-route tests](../../src/runtime/process/tests/execution.rs) supply identical scripted replies and compare output, call sites, order and behavior after a timeout. The [loader tests](../../src/ir/image/tests/process.rs) change the bundled source, call site, request and outcome types and borrow flags to check rejection.

### Keep the screen responsive while Git runs

Support for saving programs that import `std:process::task` starts with IR 48 and VM 42 in Cerune v0.13.0. On the [Repolarium board](https://github.com/Cerune-Lang/Repolarium/blob/492f04ca2c40ce487e68d4460533c3ff7a2c1126/src/board.ceru#L257), you can select another repository while Git reads the first one. On a timer tick the board checks the ticket and updates the row that requested the result.

| Operation | What happens at run time |
| --- | --- |
| `start(request)` | Submit work to an approved target and return a ticket with its state. With no process connection the ticket has ID 0 and state `Unconfigured`. |
| `wait(id)` | Wait for completion and return the state. The result stays available for the next `poll`. |
| `cancel(id)` | Request cancellation. See [asynchronous operations](async-io.en.md) for the states before collection. |
| `poll(id)` | Check the state and collect a completed or cancelled result once. The same ID then returns `Unknown`. |

The image stores the program and its origins. Grant access [as for a synchronous call](#run-a-child-process-from-a-saved-application). Each run starts with an empty ticket table and can launch a fresh child at the call site.

Try the example without a connection from the repository root. To try the VM, use `vm` in both commands and a fresh output path.

```sh
cerune build ir examples/process_execution/async_registered.ceru --include-sources -o task.json
cerune run-image ir task.json
# before
# Unconfigured{}
```

[Loader tests](../../src/ir/image/tests/process.rs) change `wait` to `cancel`. Both functions have the same signature, but the new instruction conflicts with the recorded call site. [Execution tests](../../tests/modules/project_image_files.rs) compare output and traces against source execution for both approved and unapproved names.

### Check child startup in a saved application

Importing `std:process::session` requires at least IR 59 and VM 52 in Cerune v0.13.0. [This example](../../tests/process_cli/saved_session.ceru) reads the first line of the child’s stdout, closes its stdin and collects the final result.

```sh
cerune build ir tests/process_cli/saved_session.ceru --include-sources -o session.ir.json
cerune inspect-image ir session.ir.json
cerune run-image ir session.ir.json
```

`inspect-image` lists `session.start`, `session.wait_line` and `session.close_stdin` even in unused functions. The example tries to start a child twice with no process connection, so it prints `Unconfigured{}` twice. For the VM, replace `ir` with `vm` in all three commands.

To launch a child, supply the [process permissions and configuration](#run-a-child-process-from-a-saved-application) each time. Each run starts with an empty ticket table and applies the same [line length and startup time limits](async-io.en.md#check-the-first-line-while-the-child-is-running) as running from source.

[Loader tests](../../src/ir/image/tests/process.rs) detect a swap of the two `u64` arguments `line_limit` and `startup_ms`, edits to call sites and changes to the fields of `Notification`. [Execution tests](../../tests/modules/project_image_files.rs) compare output and task traces against source execution both when the first line arrives and when the child exits before writing a newline.

### Pass arguments to a saved program

Build the [number sequence](../../examples/arguments/seed.ceru) once with Cerune v0.13.0. The two runs start with the same seed and request different numbers of values. Use `vm` in both commands and file names to try the VM.

```sh
cerune build ir examples/arguments/seed.ceru --include-sources -o seed.ir.json
cerune run-image ir seed.ir.json -- 1337 3
cerune run-image ir seed.ir.json -- 1337 1
```

The first run prints `64538327`, `1478294467` and `18110394` on successive lines. The second prints only `64538327`. The image contains the instructions for reading and parsing arguments. Each run receives its own values and limits.

- Everything after the first `--` is a program argument, including another `--` or `--allow-stdin`. With no arguments, `arg_count()` returns zero. One empty string counts as one argument. This also works with `--image-stdin`.
- Set `--argument-count-limit` and `--argument-byte-limit` before `--`. Defaults are 4,096 arguments and 1,048,576 UTF-8 bytes in total. Exceeding either stops execution before the first instruction. A negative index or insufficient string storage stops at the lookup, preserving earlier output.
- In Rust, pass [`Arguments::capture`](../../src/runtime/arguments.rs) and the loaded program to `ir_executor::run_with_arguments` or `vm::run_with_arguments`. An unconfigured resource stops on first use. Pass an empty slice to capture zero arguments.

[Loader tests](../../src/ir/image/tests/arguments.rs) check the bundled source and call site, the index passed through the helper and the string returned inside `Argument::Value`. [CLI tests](../../tests/main_entry/image_pipe.rs) compare output, diagnostics and traces with source execution.

### Pass lines to a saved program

Build the [two-line example](../../examples/stdin/retained_lines.ceru) once and run it twice in a POSIX shell. Substitute `ir` for `vm` throughout to try the IR executor.

```sh
cerune build vm examples/stdin/retained_lines.ceru --include-sources -o lines.vm.json
printf 'sky\nsea' | cerune run-image vm lines.vm.json --allow-stdin
cerune run-image vm lines.vm.json --diagnostic-format runtime-v1
```

1. With `--allow-stdin`, the program prints `["sky\n"]` with its LF and then `["sea"]` for the final line without a newline.
2. Omit the flag and the first read stops with `io-v1`, `code=unconfigured` and `consumed=0`. The CLI rejects `--allow-stdin` with `--image-stdin` before execution because the latter needs stdin for the JSON.

The image stores instructions, sources and limits. The caller supplies the input at each run. In Rust, pass the loaded program and an [`Input`](standard-io.en.md) to `ir_executor::run_with_resources` or `run_bytecode_with_resources`.

The builder keeps unused functions. Importing `std:io` requires at least IR 36 or VM 31. Adding `std:env` or `std:num` requires at least IR 37 or VM 32. The count includes functions from bundled modules and compiler-generated helpers.

| IR | VM | Maximum functions |
| --- | --- | ---: |
| 36–42 | 31–36 | 1,024 |
| 43–46, 49, 58 | 37–40, 43, 51 | 2,048 |
| 47–48, 50–54, 56–57, 59 | 41–42, 44–50, 52 | 4,096 |
| 60–76 | 53–69 | 8,192 |

[Loader tests](../../src/ir/image/tests/input.rs) check the bundled version and text, the read location, the limit argument and the returned value. [Execution tests](../../tests/main_entry/image_pipe.rs) compare output, stop location, bytes consumed and traces against source execution for blank lines, EOF, CRLF, NUL, invalid UTF-8 and exhausted limits.

### Send a reply before waiting for input

The compiler saves programs containing `flush();` starting with IR 45 and VM 39. A flush sends pending output at that point, so a peer can read a reply before sending the next line.

```sh
cerune build vm examples/io_protocol/explicit_flush.ceru --include-sources -o prompt.vm.json
cerune run-image vm prompt.vm.json
```

[The example](../../examples/io_protocol/explicit_flush.ceru) flushes once in a function, twice in a loop and once after the final string. The image keeps the source span and node ID. [If a flush fails](../../src/ir/image/tests/flush.rs), execution stops at that statement. The runtime never resends earlier bytes.

[stelle](https://github.com/Cerune-Lang/stelle/blob/bcf0c22857e813acf9f5dfbb4fc96d189a3ffca3/src/browser_bridge.ceru) sends its initial screen before reading the first input. [Tocori](https://github.com/Cerune-Lang/Tocori/blob/f18dad38c112807717ef7dbdd7d04f7c404e9d23/src/mascot.ceru) replies with the mascot’s state after each event. The [pipe test](../../tests/stdin_routes.rs) checks that replies arrive while the input is still open.

### Where did the type and length come from?

In the [inference example](../../examples/generic_inference.ceru), `packet` has type `[u8; 3]`. Both calls share one saved function.

| Call | Where to find the evidence for `T = u8` and `N = 3` |
| --- | --- |
| `count(packet)` | Both arguments point to the expression `packet` |
| `count::<u8, 3>(packet)` | The type points to `u8` and the length points to `3` |

Starting with IR 25 and VM 20, images store the declaration site, constraints, resolved arguments and uses of each specialization in `generic_origins`. Inspect `generic_origin` on the IR declaration or call `generic_origin(concrete_name)` on the loaded VM image. Use `program()` to borrow the bytecode while retaining this table. Calling `into_program()` consumes the VM image and drops the table.

The readers [check declaration names, constraints, argument counts, file IDs and UTF-8 offsets](../../src/ir/image/tests/generics.rs). They execute the saved operations. To verify that the recorded source produced those operations, rebuild from trusted source and compare.

### Trace a length back to its constant

In the [type and length example](../../examples/generic_functions.ceru), `const PAIR: u8 = 2;` supplies the length of `[string; PAIR]`. Later, `first::<Label, 2>` receives two records. The prints that read the first label produce `保存` and `true`.

| What to inspect | Where to look |
| --- | --- |
| Declaration, initializer and frozen value | IR `program().constant_definitions` or VM `constants()` on the loaded image. Keep the VM image to inspect these locations. |
| Use of `PAIR` in the array type | Pass each span in `array_length_uses` to `sources().slice(span)`. The [project test](../../tests/modules/project_images.rs) follows a length from the application back to an imported file. |
| Size of an array of records | A point with two numeric fields counts as two items. 32 rows of 64 points use all 4,096 items. The [loader tests](../../src/ir/image/tests/static_data.rs) check the limit even on an unused function parameter. [Lean checks the counting rule](../../experiments/lean/ImageFields.lean). |

Here `COUNT` refers to `BASE` before its declaration.

```cerune
const COUNT: u64 = BASE + 1u64;
const BASE: u64 = 1;
values: [i64; COUNT] = [7, 8];
print(values[1]);
```

In the Rust API, inspect the `initializer` of `COUNT` to find the addition and the reference to `BASE`. Its `value` holds the computed integer `2`. The JSON file stores a single literal under `initializer` and an operation or reference under `expression`. Each expression retains its node ID and source location. The VM uses the values embedded in the saved instructions and prints `8`.

The loader recomputes the saved expression using the same integer operations as the executor and checks its type, value and location. For both `u8(n)` and `convert<u8>(n)`, the loader evaluates `n` in its original type and checks that the result lies between 0 and 255 inclusive. It also follows references to [catch cycles before execution](../../src/ir/image/tests/static_data.rs), even when all the constants in a cycle have the same value. The loader uses the saved expression for this check and the source text to look up locations.

In the [array length example](../../examples/array_length.ceru), `VALUES` holds `[2, 4, 6, 8]` and `COUNT` is `array_len(VALUES)`. Changing the first element of a copy to 100 gives a sum of 118. The original still sums to 20.

The compiler saves the initializer in `expression` and its computed integers in `array_value`. The loader recomputes each element from left to right and checks values, types, positions and length. Each IR `array_constant` records fresh node IDs for the array and its elements. Copied elements share the source range of that occurrence of `VALUES`. In the VM, the instructions that push the elements carry their origins.

In [the enum match example](../../examples/match_values.ceru), the constructor stores `2` in `Count::Some`. The guard `n > 0` succeeds, so the first arm supplies the length `2`. Starting with IR 54 and VM 48, the loader follows the saved helper IDs, checks the call locations and reads the tag tests, comparisons and results as data. It checks every arm and compares the selected integer with the frozen value before running the program.

For a saved constant, match directly on an enum with `i64` literals as fields. Bind at most one field per arm and use `_` for the others. A guard can compare that field with an `i64` literal. Return the field or an `i64` literal. Use nonnegative literals here because `-1` involves an additional operation.

In this example, VM 48 pushes the computed integer and prints it for `print(COUNT)`. The push instruction carries the value and source location but lacks a constant ID. The loader therefore checks the initializer against the stored declaration value. Compare output from source and from the saved VM to check the value printed at a use site.

### Check the original settings after editing a copy

In the [calibration example](../../examples/constants.ceru), `TUNED` changes just the gain of `BASE`. After setting the first offset in a local copy to 99, both settings still contain 10. The two characters in `LABEL` take six UTF-8 bytes. NUL, CR and LF bring the total to nine.

Formats IR 56 and VM 49 record the initializer in `expression` and the computed result in `frozen`. Integers and one-dimensional integer arrays keep their existing `value` and `array_value` fields. For instance, `byte_len(LABEL)` reads text, so the compiler selects the new format and stores the integer 9 in `value`.

The loader checks types and dependencies even in skipped operands. It evaluates only the selected operands, so it skips the division by zero in `SKIP`. When checking the computed result against the saved value, the loader checks record fields in declaration order and includes the tag and inactive fields of an enum.

| Where to look | What the loader checks |
| --- | --- |
| IR `data_constant` | The declaration supplies the value. The loader assigns `node_ids` in child-first order and gives each element and field the location of the use. |
| VM `constant_uses` | Each entry gives the final instruction index, declaration index and reference node ID. The loader checks each recorded sequence backwards against its declaration and rejects jumps into the middle. An `if` condition keeps the ID of the reference. |

The loader allows a total of 8 MiB for restored type and field names plus the text, float spellings and names copied at each reference. [Constant tests](../../src/ir/image/tests/data_constants.rs) change declarations and instructions. [Ownership tests](../../src/ir/image/tests/constant_owners.rs) remove string retains and releases.

### Copy a packet and update two fields

In the [packet example](../../examples/packet_counter.ceru), `Packet { ..packet, sequence: packet.sequence + 1, flags: packet.flags | 2 }` copies the received packet. The original flags remain 1 and the copy has flags 3. Both retain the Japanese text, NUL, CR and LF.

```sh
cerune build vm examples/packet_counter.ceru --include-sources -o packet.vm.json
cerune run-image vm packet.vm.json
```

The `records` table lists types and fields in declaration order. A `construct` evaluates the base copy first, then each initializer in source order. If the declaration lists `x, y` and the initializer reads `y: f(), x: g()`, replay calls `f()` first. [Both loaders](../../src/ir/image/tests/records.rs) detect cyclic types, duplicate or missing fields and type mismatches before execution.

Fields can hold numbers, booleans, strings, fixed arrays, records and enums. The [matrix example](../../examples/matrix_composition.ceru) stores a two-dimensional array. The element count expands each nested record and array. A string field in a `type` can hold a `concat` result. Programs that need only string literals and copies without ownership checks keep their earlier formats.

### When does a field default run?

In the [`Reading` example](../../examples/product_update_order.ceru), `label` defaults to `text("default")`. The function prints its argument before returning it, so the output shows when it runs.

```sh
cerune build vm examples/product_update_order.ceru --include-sources -o reading.vm.json
cerune run-image vm reading.vm.json
```

| Operation | First four lines of output |
| --- | --- |
| Enter `source()` to create the original value | `base` |
| Evaluate the omitted `label` in `Reading { value: 1 }` | `default` |
| Evaluate the new `label` for the copy | `replacement` |
| Evaluate the new `value` | `2` |

A fresh value evaluates explicit fields in written order, then omitted fields in declaration order. With `..base`, omitted fields keep their values from the original.

IR records the NodeId of the declaration expression and the distinct NodeIds of its uses. VM construction instructions mark the field numbers that use defaults. The [multi-file tests](../../tests/modules/project_images.rs) check that a failing default points to the type declaration and a failing explicit expression points to the caller.

### Check the order of `match` guards

In the [guard example](../../examples/match_guards.ceru), `subject(saved)` returns `Value { n: 7 }`.

```sh
cerune build ir examples/match_guards.ceru --include-sources -o guards.ir.json
cerune run-image ir guards.ir.json
```

| Output | What happened |
| --- | --- |
| `対象` | The program calls `subject` once and keeps its result for the match. |
| `負数?`, `正数?` | It skips the `Empty` guard and tests the two `Value` guards in source order. |
| `7`, `Empty{}` | The extracted `n` still holds 7 after reassignment. The program then prints the new `saved`. |
| `false`, `1` | The left operand of `&&` skips the match on the right. The final loop prints 1. |

The `variants` list in `records` assigns tags in declaration order. Here `Value` is 0 and `Empty` is 1. A constructor stores the tag, the selected initializers in source order, then zero values for the remaining fields. The [IR and VM loader tests](../../src/ir/image/tests/variants.rs) catch invalid tags, nonzero inactive fields, incorrect display names and wrong jump targets. Generated match and display functions take no source call depth. The loaders check for cycles consisting entirely of generated functions.

With `concat` or `array_copy`, the compiler introduces temporaries to track retain and release operations. If it stores the tag 1 for `Empty` in a temporary, the loader follows the assignment to verify the value. At a VM join, the value must agree on every incoming path.

Even 257 variants without payloads need just one tag per value. The [round-trip test](../../src/ir/image/tests/variants.rs) reads back the last tag, 256, and rejects 257 as out of range. The variant names count towards the source and JSON byte limits.

If a program declares 65 types with one integer each and reads the last one, its value holds one element. A single record with 65 integer fields holds 65 elements. The [format selection test](../../src/ir/image/tests/records.rs) saves both examples as IR 22 and VM 17. Reducing the count to 64 in either example keeps the previous IR 21 and VM 16 formats.

### Update a saved list of temperature readings

The [readings example](../../experiments/images/readings.ceru) copies the 8 a.m. reading, adds a noon reading to the original array and corrects the morning temperature. The updated array holds 15 and 19 degrees. The morning copy still holds 14. Replace both `vm` arguments with `ir` to try the IR route.

```sh
cerune build vm experiments/images/readings.ceru --array-heap-limit 48 --include-sources -o readings.vm.json
cerune run-image vm readings.vm.json --diagnostic-format runtime-v1
```

Both fields in `Reading` are `i64`. Each entry counts as 16 bytes towards the array limit. Two updated entries and the morning copy need 48 bytes.

| Array limit | Last observable action |
| --- | --- |
| 15 bytes | Stop at the first `array_copy`. |
| 31 bytes | Stop while copying the reading into `morning`. |
| 47 bytes | Print `14`, then stop at `array_reserve`. |
| 48 bytes | Append the reading and display the updated array and the morning copy. |

The [CLI tests](../../tests/main_entry/images.rs) compare the failing expression's NodeId and Span, prior output and execution trace with the source run. The loaders compute the bytes per entry from type declarations. The VM loader also checks the width stored in the reservation instruction.

### Read the morning forecast after an update

The [forecast example](../../experiments/images/forecast.ceru) copies `today` into `morning`, then changes the sky from 青空 (blue sky) to 夕焼け (sunset). It prints 青空 before the update, 夕焼け afterwards and 青空 from the morning copy.

```sh
cerune build ir experiments/images/forecast.ceru --string-heap-limit 15 --array-heap-limit 32 --include-sources -o forecast.ir.json
cerune run-image ir forecast.ir.json --diagnostic-format runtime-v1
```

| Change one limit | Where execution stops |
| --- | --- |
| Set the string limit to 14 bytes | Prints 青空 once and stops at `concat("夕", "焼け")`. The 6 bytes of 青空 and 9 bytes of 夕焼け must coexist. |
| Set the array limit to 31 bytes | Stops at `morning: = today;` before printing. Each array uses 16 bytes while the two records share the string contents. |

Both loaders derive the fields to retain from type declarations. A retain helper visits each field once in declaration order. Release visits them in reverse. The [loader tests](../../src/ir/image/tests/records.rs) catch swapped fields of the same type, missing releases and reads after the parent has been released.

### How many bytes does a copy of the readings need?

The [temperature example](../../experiments/images/series.ceru) uses `Series { ..today, hour: 9 }` to change the hour and copy the readings into `morning`. After updating `today`, the program can still read 14 from `morning.readings[1]`.

```sh
cerune build vm experiments/images/series.ceru --array-heap-limit 48 --include-sources -o series.vm.json
cerune run-image vm series.vm.json --diagnostic-format runtime-v1
```

Two `i64` readings take 16 bytes. The original array, the morning copy and the replacement are all live until the update completes.

| Array heap limit | Output in order | Result |
| --- | --- | --- |
| 31 bytes | Stops before output | The morning copy exceeds the limit. |
| 47 bytes | 9, 14 | The limit is exceeded at `array_copy([17, 19])`. |
| 48 bytes | 9, 14, 19, 14 | The morning reading survives the update. |

A field with a fixed outer length such as `[[i64]; 2]` stores two row descriptors in the record. Each row gets its own storage at runtime. The [Lean model](../../experiments/lean/ImageFields.lean) verifies the descriptor count. The compiler can save construction and reads of this field type.

### Trace a type to a bundled module

The [byte range example](../../experiments/images/optional_byte.ceru) imports `std:option`. It prints the value inside `Some` for 0 and 255, then prints `-1` for 256 because the conversion returns `None`. Replace both occurrences of `ir` with `vm` to try the VM.

```sh
cerune build ir experiments/images/optional_byte.ceru --include-sources -o byte.ir.json
cerune run-image ir byte.ir.json
```

Expressions that use `Option<u8>` refer to file 1. The declaration of `Option<T>` refers to file 2. Its record in `imports` holds `id`, `name` (`std:option`), `standard_version` (1) and `text` (the full source). A module counts once even when [two files import it under different aliases](../../tests/modules/project_images.rs).

The [loader](../../src/ir/image/sources.rs) compares each saved standard module with the [sources bundled with the compiler](../../src/modules.rs). When the name, version and text all match, it restores the module’s origin. The same check applies [after a compiler update](#run-saved-files-after-updating-the-compiler).

`build ir` and `build vm` read one source from a file or `--source-stdin` and resolve bundled standard modules. The builder checks every loaded function, including unused ones.

To save the [relative import example](../../examples/modules/main.ceru), keep the first `import` at file scope and move everything from `mut readings` onwards into `fn main() -> void`. Register the entry as an application and pass the permitted directory to `project build` as in the [temperature example](#locate-an-error-in-a-saved-application). Saving the original script before registration is under discussion in [#737](https://github.com/Cerune-Lang/Cerune/issues/737).

Try saving the [NUL search](../../experiments/images/byte_search.ceru) with Cerune v0.13.0. The file includes the functions from `std:bytes`.

```sh
cerune build ir experiments/images/byte_search.ceru --include-sources -o search.ir.json
cerune run-image ir search.ir.json
```

Replace both occurrences of `ir` with `vm` to try the VM. The slice `[1..4]` contains `[97, 98, 0]`. Its first two bytes match the prefix, so the first line is `true`. The NUL is at offset two from the start of the slice, giving `Some{value: 2}`. Excluding the last byte and searching an empty slice each give `None{}`.

### Replay clock readings in a saved application

[The sum example](../../examples/project_timing/src/main.ceru) reads the clock before and after the calculation. With Cerune v0.13.0, both saved programs print `sum`, `5550` and `77` on successive lines. Here 77 is the difference between the two supplied readings. Omit `--clock-samples-ns` to measure elapsed time on the host.

```sh
cerune project build ir measure --manifest examples/project_timing/Cerune.toml --allow-read examples/project_timing --include-sources -o measure.ir.json
cerune project build vm measure --manifest examples/project_timing/Cerune.toml --allow-read examples/project_timing --include-sources -o measure.vm.json
cerune run-image ir measure.ir.json --clock-samples-ns 0,77 -- elapsed
cerune run-image vm measure.vm.json --clock-samples-ns 0,77 -- elapsed
cerune run-image vm measure.vm.json --clock-samples-ns 0 --diagnostic-format runtime-v1
```

The last run prints `sum` and stops with `clock-samples-exhausted` at the [second read on line 16](../../examples/project_timing/src/main.ceru#L16). Each read reached during execution consumes one sample. Saving and loading leave the sequence untouched.

IR 57 and VM 50 store the `std:time` function and the call sites. Supply the readings for each run. The live clock starts at zero on its first read and then returns elapsed nanoseconds. The `operations()` list includes `time.monotonic_ns` even for unused functions. Each `clock` event in the trace gives the location and outcome of a read that actually ran.

### Read part of an array in a function

The [nested slice example](../../experiments/images/borrowed_slice.ceru) passes `[1..4]` of `[10, 20, 30, 40]` to `second`. Its first element is `20`. Passing `[1..2]` of that slice to `first` selects `30` at index 2 in the original array. Each range excludes its end.

```sh
cerune build ir experiments/images/borrowed_slice.ceru --include-sources -o window.ir.json
cerune run-image ir window.ir.json
```

Replace `ir` with `vm` in both commands to try the VM. The second part prints the snapshot `[20, 30]` saved by `array_copy` and the original dynamic array `[10, 99, 30, 40]` after the caller updates it.

IR keeps the source span of `borrow`. The VM marks the borrowed parameter slot. Both pass the backing array and a pair of start and end positions. [Loader tests](../../src/ir/image/tests/slices.rs) check the fixed length, the pairing of each borrowed argument with its range, and the order of the checks and their operands.

| Try changing the call | Where execution stops and why |
|---|---|
| `first(borrow fixed[1..1])` | An empty range is valid. Reading `values[0]` in the function stops with `array-index-out-of-bounds`. |
| `first(borrow fixed[1..5])` | The end exceeds the array length of 4. The caller stops with `array-range-out-of-bounds`. |

### Locate an error in a saved application

The [temperature example](../../examples/project_dependencies/Cerune.toml) calls a dependency to convert 20 degrees Celsius to Fahrenheit. Run these commands from the repository root. The saved VM instructions print `68`. Replace `vm` with `ir` in both commands to try IR.

```sh
cerune project build vm report --manifest examples/project_dependencies/Cerune.toml --allow-read examples/project_dependencies --include-sources -o report.vm.json
cerune run-image vm report.vm.json
```

| SourceId | Saved relative name | Function |
| --- | --- | --- |
| 1 | `src/main.ceru` | `main` |
| 2 | `packages/temperature/src/degrees.ceru` | `fahrenheit` |
| 3 | `packages/temperature/src/scale.ceru` | `to_fahrenheit` |

The builder uses the directory granted with `--allow-read` and the same checks as `project run`. **The image includes the full text of every file loaded for this application, including dependencies.** In this example the entry has ID 1. Each record in `imports` carries a consecutive ID starting at 2, a relative path or bundled module name and the text. The read grant applies only during the build.

If a diagnostic says `file=3`, look up its `bytes` range in the third file. The loader checks that the declaration, parameters and body of each function refer to the same file and that each range covers whole UTF-8 characters. The [failure test](../../tests/modules/project_images.rs) removes the project and compares prior output, overflow reason, expression ID, source location and trace.

### Use the same files from Rust

For multiple files, pass HIR, the application’s source map and the call depth to `save_ir_with_sources` or `save_vm_with_sources`. Both include every file in the map. Load just the selected application as in the [package test](../../src/ir/image/tests/sources.rs).

In `cerune_lang::ir::image`, `save_ir` and `save_vm` take the HIR, source and call depth and return JSON bytes. `load_ir` and `load_vm` accept a `Read` implementation and return a checked program. The [CLI and API tests](../../tests/main_entry/images.rs) compare bytes and load each other's output.

```rust
let file = std::fs::File::open("sum.vm.json").unwrap();
let image = cerune_lang::ir::image::load_vm(file).unwrap();
let output = cerune_lang::vm::run_with_call_limit(image.program(), image.call_depth_limit()).unwrap();
assert_eq!(output, "0\n55\n");
```

Use `sources()` to resolve a failure location. For the same file IDs as CLI file or stdin input, use `modules::parse_inline_with_sources(name, text)`. Plain input has ID 0. With bundled imports the entry has ID 1. Loading preserves these IDs.

### Repeated calls from a host

Select `sum` once in the `sum.vm.json` built above. Each call supplies a new argument and skips `main`.

```rust
use cerune_lang::embedding::{HostValue, invoke_function};

let image = cerune_lang::ir::image::load_vm(std::fs::File::open("sum.vm.json").unwrap()).unwrap();
let sum = image.resolve_function("sum").unwrap();
assert_eq!(sum.call_depth_limit(), Some(image.call_depth_limit()));
for (n, expected) in [(0, 0), (10, 55), (11, 66)] {
    let result = invoke_function(&sum, &[HostValue::I64(n)]).unwrap();
    assert_eq!(result.return_value(), Some(&HostValue::I64(expected)));
    assert!(result.output().is_empty());
}
```

For an IR file, use `load_ir` and select `image.resolve_function("sum", cerune_lang::embedding::IrRoute::Hir)`. MIR, SSA and individual SSA passes are available too. The first function entered by the host counts as depth one.

The [tests](../../src/ir/image/tests/machine.rs) use five nested calls with a saved limit of four. Read the first four functions' output with `error.output()` and the rejected fifth call with its stack through `error.call_failure()`. The first function has no Cerune caller location. Extracting the raw code with `into_program()` leaves the host responsible for the limit and source map.

### Save a program that uses strings

The [label example](../../experiments/images/label.ceru) copies a function result to `saved` and then assigns an empty string to the original variable.

```sh
cerune build ir experiments/images/label.ceru --include-sources -o label.ir.json
cerune run-image ir label.ir.json
```

`saved` retains all six bytes of 桜, NUL, CR and LF. Index 1 yields 161. The last comparison prints `false` because a combining sequence and a precomposed character have different bytes. Replace `ir` with `vm` in both commands to try bytecode.

```text
saved[1]  →  look up the byte  →  convert to u8
                lookup ID          conversion ID
                └──── same source span ────┘
```

[Loader tests](../../src/ir/image/tests/strings.rs) reject jumps directly into the conversion and mismatched spans. The image size limit includes literal bytes. Literals work with a zero dynamic string budget. Direct Rust calls with `HostValue` still take and return numbers and booleans.

### Reassign a string after making a copy

The [concatenation example](../../experiments/images/joined.ceru) saves a copy of `word` in `saved` before appending `!` to `word`. It prints `Cerune` and then `Cerune!`.

```sh
cerune build vm experiments/images/joined.ceru --include-sources --string-heap-limit 13 -o joined.vm.json
cerune run-image vm joined.vm.json --diagnostic-format runtime-v1
```

Both variables initially share the same six bytes. The right side of the assignment creates seven more bytes, so thirteen bytes must fit at once. Build a new file with a limit of twelve to see `allocation-limit-exceeded` at the second `concat` during execution. Substitute `ir` for `vm` in both commands to try IR.

IR format 13 and VM format 8 record temporary reads, `retain` for copies, `release` after use and transfers to functions. The loaders follow branches, loops and function exits to detect [missing retains, double releases and reads after release](../../src/ir/image/tests/owned.rs). Generated string management helpers do not count toward the call depth limit.

For `concat("a", "b")[0]`, the temporary string may be released between byte lookup and conversion to `u8`. Only the checked conversion at the same source span can read the raw result.

### Copy an array containing strings

The [sky labels example](../../experiments/images/labels.ceru) copies `labels` to `saved` before replacing `labels[1]`.

| Step | `labels` | `saved` |
| --- | --- | --- |
| After the copy | 青空, 雲 | 青空, 雲 |
| After the update | 青空, 青空! | 青空, 雲 |

`print(saved[1])` prints 雲 and `print(labels[1])` prints 青空!. The six bytes of 青空 and seven bytes of 青空! fit in thirteen bytes because the copy retains the same strings.

The [loader tests](../../src/ir/image/tests/arrays.rs) require the retain loop to visit every element once from the start and the release loop to visit each once in reverse. Replacing an element must release the old value and write the new one at the same checked index.

### How much space does a dynamic copy use?

The [sky example](../../experiments/images/sky.ceru) copies `sky` to `saved`, then sets `sky[0]` to 「雲」. It prints 「青空」, 「雲」 and 「青空」 on successive lines.

```sh
cerune build ir experiments/images/sky.ceru --array-heap-limit 32 --include-sources -o sky.ir.json
cerune run-image ir sky.ir.json
cerune build vm experiments/images/sky.ceru --array-heap-limit 31 --include-sources -o sky.vm.json
cerune run-image vm sky.vm.json --diagnostic-format runtime-v1
```

Each array holds a 16-byte reference to the string. Together they use 32 array bytes and share the six bytes of text in 「青空」. A 31-byte array limit stops either route with `allocation-limit-exceeded` at the right operand of the binding for `saved`.

The loader checks that the loop fills the allocated elements. For `array_append` it also checks the final write. The last owner releases strings in reverse order and then frees the array storage. The [loader tests](../../src/ir/image/tests/arrays.rs) change the loop count and the condition for freeing the array.

### Add another item to a full array

In the [reserve and retry example](../../examples/dynamic_arrays/reserve_retry.ceru), `values` and its copy `saved` each start with one slot. Each slot holds an eight-byte `i64`.

| Operation | `values` | Slots in use | Result |
| --- | --- | --- | --- |
| Push 20 | `[10]` | 1 / 1 | The array is full, so the call returns `false` |
| Reserve three slots in total | `[10]` | 1 / 3 | The array and its one-slot copy now use 32 bytes |
| Push 20 again | `[10, 20]` | 2 / 3 | The call returns `true`. The copy still holds `[10]` |

```sh
cerune build vm examples/dynamic_arrays/reserve_retry.ceru --array-heap-limit 32 --include-sources -o retry.vm.json
cerune run-image vm retry.vm.json --diagnostic-format runtime-v1
```

Build to a new file with a 31-byte limit. Replay prints the first `false` and stops at `array_reserve` on line 8 with `allocation-limit-exceeded`. Replace `vm` with `ir` in both commands to check the same stop site.

`array_try_push` evaluates the item once before checking the remaining space. The [loader checks](../../src/ir/image/tests/capacity.rs) follow generated helpers back to a mutable variable in the caller. The capacity check, slot opening and write must all refer to the same array.

### Recover two values from a 32-bit instruction

The [instruction example](../../experiments/images/instruction.ceru) places an 8-bit opcode in the high byte and a 16-bit operand in the low two bytes. It prints the word `16777729`, then recovers the opcode `1` and the operand `513`.

```sh
cerune build vm experiments/images/instruction.ceru --include-sources -o instruction.vm.json
cerune run-image vm instruction.vm.json --trace instruction.trace
```

IR preserves the spellings `u32(opcode)` and `convert<u32>(operand)`. The VM uses `convert_integer` for both and records the source and target types, node ID and span. A byte lookup such as `"AB"[0]` uses the dedicated `string_index` check. The [loader tests](../../src/ir/image/tests/conversions.rs) reject a file that replaces this check with an ordinary conversion.

From VM 26 onward, the writer records `if_condition` only for instructions with a condition ID. Writers for earlier formats keep the original `null` for instructions without one.

### When does a saved condition evaluate the right operand?

The [choose example](../../experiments/lean/branch.ceru) tests `value < 128 && value + 128 < 255` on a `u8`. For `choose(128)` the left comparison is false. The function skips the overflowing `128 + 128` and returns 130 through `128 + 2` in the `else` arm.

```sh
cerune build vm experiments/lean/branch.ceru --include-sources -o choose.vm.json
cerune run-image vm choose.vm.json
```

The output lines are 1, 127, 129, 130 and 255. The [test over all 256 inputs](../../src/ir/image/tests/machine.rs) checks that only 254 and 255 stop at `value + 2` in the `else` arm.

IR stores both operands. VM images label the conditional jump with `and_then` or `or_else` and record its target. The [loader tests](../../src/ir/image/tests/logical.rs) cover incorrect types and source positions even on a skipped arm, as well as jumps into the middle of an expression.

### Where does `continue` go after loading a loop?

In the [for example](../../experiments/lean/for_control.ceru), `continue` runs at index 0 and `break` at index 3. The body increments the argument twice. Adding the final index of 3 gives 5 for `advance(0)`.

```sh
cerune build ir experiments/lean/for_control.ceru --include-sources -o advance.ir.json
cerune run-image ir advance.ir.json --trace advance.jsonl
```

The four output lines are 5, 6, 254 and 255. To try the VM, replace `ir` with `vm` in both commands and choose fresh output paths.

| Last statement executed in the body | Next action in `for` | Next action in `while` |
| --- | --- | --- |
| `continue` | Run the entire update and test the condition | Test the condition from the start |
| `break` | Exit the innermost loop | Exit the innermost loop |

In the [failing update](../../experiments/lean/for_update_failure.ceru), inputs 0 through 254 overflow at `index + 2` after `continue`. Input 255 overflows at `current + 1` in the body. The [loader tests](../../src/ir/image/tests/loops.rs) reject transfers to an outer loop and references from the update to a body-local variable. The VM loader checks update types and references even when every path through the body ends in `break` or `return`.

### How the writer chooses an image format

The [temperature and counter example](../../experiments/images/levels.ceru) advances a `u8` counter to 255, compares two `f32` readings and prints the largest `u64`.

```sh
cerune build vm experiments/images/levels.ceru --include-sources -o levels.vm.json
cerune run-image vm levels.vm.json
```

The three output lines are `255`, `true` and `18446744073709551615`. The file stores the last value as an integer. Converting it to a double when inspecting the JSON loses the low bits.

Cerune v0.12.0 writes formats through IR 26 and VM 21. Cerune v0.13.0 supports formats through IR 71 and VM 64, and the v0.14.0 development build supports formats through IR 76 and VM 69. The compiler chooses a format according to the features and space a program needs.

| Features in the program | IR format | VM format |
| --- | --- | --- |
| Previously supported calculations, including an `i64` sum, an `f64` addition and a Boolean branch | 6 | 1 |
| Any other integer width, unsigned integers, `f32`, numeric negation or `<` on a numeric type other than `i64` | 7 | 2 |
| String type or value | 8 | 3 |
| Short-circuit expression | 9 | 4 |
| `for`, `break` or `continue` | 10 | 5 |
| Subtraction, multiplication, division, remainder, bitwise operations, shifts, `wrapping_*`, numeric comparisons other than `<`, boolean negation or comparison | 11 | 6 |
| Fixed array type or operation | 12 | 7 |
| `concat`, temporary borrows, string retain, release or ownership helpers | 13 | 8 |
| An instruction or expression has a NodeId from 64 through 127 | 14 | 9 |
| A helper retains or releases an array of strings | 15 | 10 |
| A dynamic array type or operation | 16 | 11 |
| Generated function for printing an entire one-dimensional array | 17 | 12 |
| `array_capacity`, `array_reserve` or `array_try_push` | 18 | 13 |
| Multiple files loaded by relative or `pkg:` imports | 19 | 14 |
| Nested array types, row copies and assignments with multiple indices | 20 | 15 |
| Record declarations, construction, copy updates and field reads | 21 | 16 |
| Enum declarations, guarded matches, printing records and enums, more than 64 types or more than 64 fields in one type | 22 | 17 |
| Declarations and uses of field defaults | 23 | 18 |
| The IDs, instruction count or JSON size exceed the format selected above, or one VM function needs more than 64 slots | 24 | 19 |
| Specialized declarations and the sites that supplied their types and lengths | 25 | 20 |
| Integer literal constants or fixed arrays of records | 26 | 21 |
| Integer constant initialized with an operation or a reference to another constant | 27 | 22 |
| Dynamic arrays of records or `print` of a whole array of records | 28 | 23 |
| A record declaration containing strings together with operations requiring runtime ownership checks | 29 | 24 |
| A type declaration containing dynamic array fields, including nested records, copies and retaining an array during an update | 30 | 25 |
| Integer-to-integer conversions or more than 16 KiB of source text in total | 31 | 26 |
| An import from the compiler's bundled modules | 32 | 27 |
| Read-only slice parameters and their range checks | 33 | 28 |
| At least 65 functions, a NodeId of 1,024 or higher, a binding ID of 256 or higher in IR, or JSON over 128 KiB | 34 | 29 |
| UTF-8 decoding in `std:string` or retaining and releasing strings by enum tag | 35 | 30 |
| Program containing the line input operation from `std:io` | 36 | 31 |
| Argument operations in `std:env` or decimal parsing with `std:num` | 37 | 32 |
| Reading and creating files with `std:fs` or `std:fs::bytes` | 38 | 33 |
| Runtime equality for arrays, records and enums | 39 | 34 |
| IR 36–39 exceeds 2 MiB and fits when the file lists node field names once | 40 | 31–34 according to the instructions |
| An enum variant directly holds a dynamic array | 41 | 35 |
| User sources and bundled modules each total at most 32 KiB, but together exceed 32 KiB | 42 | 36 |
| Compact declarations to fit in 2 MiB or larger IDs | 43 | 37 for larger function counts or node IDs |
| Synchronous `std:process::run` | 44 | 38 |
| Explicit `flush();` | 45 | 39 |
| User sources over 32 KiB through 64 KiB in total, up to 32 KiB each | 46 | 40 |
| At least two user files with one over 32 KiB or a total over 64 KiB | 47 | 41 |
| Starting, checking, waiting for, cancelling or collecting a child task with `std:process::task` | 48 | 42 |
| JSON over 2 MiB when encoded as IR 46 or VM 40 | 49 | 43 |
| Multi-file sources fitting IR 46 or VM 40, with more functions or higher IDs than that format allows | 50 | 44 |
| Bundled modules alone total over 32 KiB through 64 KiB, up to 32 KiB each | 51 | 45 |
| A fixed dimension has 65 to 128 entries or the program declares a one-dimensional integer array constant | 52 | 46 |
| Conversions involving floats | 53 | 47 |
| Direct enum match selecting an integer constant | 54 | 48 |
| JSON encoded as IR 35 exceeds 1 MiB and fits in 2 MiB | 55 | 30 (1 MiB limit) |
| Constant expressions using booleans, strings, floats, records, enum values or fixed arrays of these types | 56 | 49 |
| Elapsed time from `std:time` | 57 | 50 |
| [JSON encoded as IR 43 or VM 37 exceeds 2 MiB and fits in 8 MiB](#when-ir-43-or-vm-37-exceeds-2-mib) | 58 | 51 |
| [Check child startup with `std:process::session`](#check-child-startup-in-a-saved-application) | 59 | 52 |
| [At least 4,097 functions, a NodeId of 131,072 or higher, or an IR BindingId of 32,768 or higher](#when-function-counts-or-ids-grow) | 60 | 53 (function count or NodeId) |
| [IR 60 or VM 53 exceeds 8 MiB and the rows fit in 8 MiB](#when-ir-60-or-vm-53-exceeds-8-mib) | 61 | 54 |
| [`if` expression evaluated at runtime](../../examples/value_selection.ceru) | 62 | 55 |
| [A tuple in the type table](#save-and-run-a-tuple) | 63 | 56 |
| [Constant initializer with an `if` expression or an aggregate comparison (`==`, `!=`)](#load-comparisons-and-branches-in-constants) | 64 | 57 |
| [A program declaring `const fn`](#rechecking-a-table-computed-with-functions) | 65 | 58 |
| [A constant initializer passes an integer selected by `match` to a `const fn`](#pass-the-selected-integer-to-a-constant-function) | 66 | 59 |
| [A `const fn` uses a string or a fixed array of strings in a parameter, result or expression](#reload-an-array-of-packet-labels) | 67 | 60 |
| [A `const fn` uses a record declared with `type` in a parameter, result or expression](#reload-a-packet-of-temperature-readings) | 68 | 61 |
| [A `const fn` uses an enum, including one in an array or record](#count-the-missing-bytes-in-a-packet) | 69 | 62 |
| [An `invoke` helper copies the function value into a local variable](#pass-and-call-a-function-value) | 70 | 63 |
| [Use `attempt` to get a calculation result or an array element](#recover-from-division-by-zero-and-continue) | 71 | 64 |
| [Borrow a fixed array field](#borrow-a-fixed-array-field) (development build) | 72 | 65 |
| [Borrow a named record](#borrow-a-named-record) (development build) | 73 | 66 |
| [Take a function as a value with explicit type or length arguments, as in `fn id::<u8>`](#save-a-function-value-with-explicit-generic-arguments) (development build) | 74 | 67 |
| [Function values with borrowed inputs or a specialization with a `Record` constraint](#saving-function-values-with-borrowed-inputs) (development build) | 75 | 68 |
| [An `invoke` helper passes arguments directly to a single target with no captures](#when-there-is-one-target) (development build) | 76 | 69 |

The writer uses the last matching row. For example, a `for` loop that updates `i = i + 1` needs IR 10 or VM 5. Changing the update to `i = i - 1` requires IR 11 or VM 6. The reader must support that format. Select a format for each file from the data it retains. If a record array appears only in an unused field default, the IR keeps that expression (26). The VM retains just its declaration site (18).

[Bubble sort](../../examples/bubble_sort.ceru) uses IDs up to 69, so its images use IR 14 and VM 9. The [logistic map](../../examples/logistic_map.ceru) reaches 127. The writer preserves the original numbers even when lowering leaves gaps. The same ID identifies a failing expression in both source execution and replay.

### Saving large IR programs

When the JSON for IR 36–39 exceeds 2 MiB, the compiler retries with IR 40. This format writes `"node_fields":"id,file,start,end,op"` once near the start of the file and stores five values in that order for each expression and statement. The limit stays at 2 MiB.

For example, if the source starts with `print(7);`, the literal `7` has the following representations.

| Format | Literal |
| --- | --- |
| Field names on every node | `{"id":1,"file":0,"start":6,"end":7,"op":{"i64":7}}` |
| Field names in the header | `[1,0,6,7,{"i64":7}]` |

Both representations identify expression 1 in file 0 at UTF-8 byte offsets 6 through 7, exclusive of 7. The reader checks [field count, format, duplicate IDs and source positions](../../src/ir/image/tests/compact.rs). The writer reloads the instructions and compares them and their origins with the original program.

For [Symnexa’s `apply`](https://github.com/Cerune-Lang/Symnexa/blob/671a23c7cce8fbde841a1343f18150cc5bb68fa4/examples/pc32/apply.ceru), IR size fell from 2,556,078 to 1,955,583 bytes. Use a reader that supports format 40 to run that IR file. The `build vm` command checks the same IR first and writes 2,007,758 bytes in the existing VM 34 format for this example.

### Copying an array inside an enum

Try [packet.ceru](../../experiments/images/packet.ceru) with Cerune v0.13.0. A `Packet::Data` carries bytes. A `Packet::Missing` means the data has yet to arrive. The example copies the packet into `saved`, then assigns `Missing` to `current`. The function `first` returns 0 for `current` and the original first byte, 6, for `saved`.

```sh
cerune build ir experiments/images/packet.ceru --include-sources -o packet.ir.json
cerune build vm experiments/images/packet.ceru --include-sources -o packet.vm.json
cerune run-image ir packet.ir.json --trace packet.ir.jsonl
cerune run-image vm packet.vm.json --trace packet.vm.jsonl
```

For `Missing`, the loader checks that the unused byte array has length zero. A copy tests the original tag for each variant and transfers fresh arrays for the selected fields. The destination becomes readable once the matching branch has written its result. [Loader tests](../../src/ir/image/tests/enum_arrays.rs) change the length to one or introduce a jump past the write. The loader rejects both changes before execution.

[packets.ceru](../../experiments/images/packets.ceru) copies a dynamic array containing `Data` and `Missing`, then replaces the original first element with `Missing`. The copy keeps the first byte, 6.

```text
[Data{bytes: [6]}, Missing{}]
[Missing{}, Missing{}]
```

The loop that builds the array checks each element’s tag and copies only the selected payload. The loader checks that every variant writes to the same temporary before the loop stores the element. It rejects images that read the unfinished array or jump past a required write.

The [CLI test](../../tests/main_entry/images.rs) checks the point when both arrays are live. Each has two 24-byte elements and a payload with one `u8` in an 8-byte slot, for a total of 112 bytes. With `--array-heap-limit 112` the example prints both lines. At 111 bytes it stops at `rows` in `saved: = rows;`.

IR 41 follows the same node order as IR 40. VM 35 declares the instruction order once in `instruction_fields`. Each row contains `[[node ID, file ID, start byte, end byte], condition ID, operation]`. A missing origin or condition uses `null`. Sashimi’s `object-pair` took 2,034,285 bytes as IR and 1,461,887 bytes as VM instructions.

### Copy rows whose lengths can vary

Try [rows.ceru](../../experiments/images/rows.ceru) with Cerune v0.13.0. The type `[[i64]; 2]` fixes the number of rows at two. Each row can have its own length at run time. The binding `saved: = rows;` copies one row at a time. Writing 9 into the original leaves 2 in the first element of `saved`.

```sh
cerune build ir experiments/images/rows.ceru --include-sources --array-heap-limit 32 -o rows.ir.json
cerune build vm experiments/images/rows.ceru --include-sources --array-heap-limit 32 -o rows.vm.json
cerune run-image ir rows.ir.json --trace rows.ir.jsonl
cerune run-image vm rows.vm.json --trace rows.vm.jsonl
```

| Array heap limit in bytes | Result |
| --- | --- |
| 32 | Each of the two original rows and two copies uses eight bytes. The program prints `[[2], [3]]`, `[[2], [3]]`, then `[[9], [3]]`. |
| 31 | After printing `[[2], [3]]` once, the program runs out of room for the second copied row. It reports `allocation-limit-exceeded` at the right-hand side of `saved: = rows;`. |

The example uses IR 20 and VM 15 instructions. Each loader checks that a copy reads the entire row into a fresh array and writes it back at the same index before advancing. The [loading and execution tests](../../src/ir/image/tests/nested.rs) reject instructions that expose unfinished rows or change the index. They compare stop sites and output before and after saving, and check release counts in both executors.

In a record the array can come first or follow consecutive field reads from the same record, such as reading an integer. The current checks stop the build if copying earlier fields requires retaining a string or copying other rows.

### When bundled modules take the total over 32 KiB

[Symnexa’s `pair`](https://github.com/Cerune-Lang/Symnexa/blob/671a23c7cce8fbde841a1343f18150cc5bb68fa4/examples/pc32/pair.ceru) uses 20,413 bytes for the application and its libraries and 12,435 bytes for bundled modules. The total exceeds the previous limit by 80 bytes. The compiler selects IR 42 and VM 36 for this example.

| Files counted | UTF-8 limit | What the reader checks |
| --- | ---: | --- |
| Entry, relative imports and packages | 32 KiB in IR 42–45, 58 and VM 36–39, 51, 64 KiB in IR 46, 49 or 50 and VM 40, 43 or 44, 192 KiB in IR 47–48, 51–54, 56–57, 59–76 and VM 41–42, 45–50, 52–69 | File IDs, relative names and the start and end offsets of expressions |
| Bundled standard modules | 32 KiB each. Combined limit of 32 KiB for IR 42–50, 58 and VM 36–44, 51, 64 KiB for IR 51–54, 56–57, 59–76 and VM 45–50, 52–69 | Identifier, version and text against the compiler’s own copy |

Importing a module under several aliases adds its text only once. IR 42 declares `id,file,start,end,op;read=id,name,ty` in `node_fields`. The reader checks the ID, name and type of each variable read, such as `{"read":[0,"sea","i64"]}`, against its declaration. VM 36 uses the VM 35 instruction order.

With LF line endings, `pair` took 1,991,459 bytes in IR and 1,513,072 bytes in VM form. [Reader tests](../../src/ir/image/tests/sources.rs) check the exact limits, one byte over, altered source text and incorrect field order.

### When bundled modules alone exceed 32 KiB

The standard modules used by the [Repolarium board](https://github.com/Cerune-Lang/Repolarium) took 33,196 bytes with the updated `std:string`. The bundled modules alone exceeded 32 KiB (32,768 bytes) by 428 bytes, so the compiler selects IR 51 and VM 45. At exactly 32 KiB, the compiler still chooses an earlier format based on the features used and the size of the user sources.

IR 51 (`IR_WIDE_BUNDLE`) and VM 45 (`VM_WIDE_BUNDLE`) apply only when the bundled text exceeds 32 KiB and fits in 64 KiB. A single user file can contain up to 32 KiB. Two or more user files can contain up to 64 KiB each and 192 KiB combined. The limits on functions, [IDs](#which-format-stores-65-print-statements), instructions and JSON match IR 47 and VM 41. File access and child processes still require permissions at launch.

### Selecting a format by array length

For example, `[[i64;128];32]` holds 32 rows of 128 integers. Each row contains more than 64 entries, so the compiler selects IR 52 and VM 46. An integer array constant selects the same formats even for a single element. These formats also handle bundled modules totaling over 32 KiB and programs using `std:process::task`.

### Read a decimal and inspect the conversion

The [decimal example](../../examples/float_parsing/values.ceru) parses the text `"16777217"` as the nearest `f32`, 16777216. Starting with the integer instead, `convert<f32>(16777217)` stops with `conversion-inexact` because that value cannot be preserved.

When a conversion involves a float, the compiler requires at least IR 53 and VM 47. Both formats record the input and output types and the `mode`, such as `exact` or `trunc`. IR also retains the original spelling. Rounding applies to float-to-integer conversions. [Loader and execution tests](../../src/ir/image/tests/conversions.rs) cover modified types and rounding modes, the expression that stopped and its preceding output.

[Array tests](../../src/ir/image/tests/fixed.rs) check that the product of consecutive fixed lengths fits in 4,096 elements. Increasing the example to 33 rows gives 4,224 elements and stops the save. Arrays of records count the fields in each element as well. The loader checks even unused function parameters and fixed rows inside dynamic arrays when comparing the required format with the recorded version.

[Round-trip tests](../../src/ir/image/tests/bundled_sources.rs) check that a colour calculation prints `42` both with and without an import of `std:process::task`. The loader checks that the format matches the combined size of the bundled modules and compares each module's name, version and text with the compiler's own copy.

### Saving an application that traces machine code to the source

[Symnexa’s `origins`](https://github.com/Cerune-Lang/Symnexa/blob/671a23c7cce8fbde841a1343f18150cc5bb68fa4/examples/pc32/origins.ceru) reads names from an object file to match machine code offsets with source expressions and MIR instructions. It uses 1,141 functions including generated helpers. The builder preserves function, binding and node IDs so replay can follow the same locations.

IR 43 appends `;bind=id,name,ty,borrowed,mutable,value` to the IR 42 `node_fields` header. Each declaration stores the ID, name, type, borrow flag, mutability and initializer in that order. In `mut sea:=3;`, the borrow flag is `false` and the mutability flag is `true`. The header grows by 39 bytes. Each borrowed declaration saves 62 bytes and each other declaration saves 45.

| `origins` with LF line endings | Bytes |
| --- | ---: |
| Space needed for IR with named declarations | 2,442,348 |
| IR 43 with 7,127 ordered declarations | 2,077,370 |
| VM 37 for the same application | 1,859,274 |

Cerune v0.13.0 first selects a format from the operations and source size. It then counts all functions, including bundled modules and generated helpers, and checks the IDs of expressions and statements (NodeId) and variables (BindingId).

| Initial formats | When to use IR 43 or VM 37 | When only IR needs format 43 |
| --- | --- | --- |
| [IR 35 and VM 30](../../src/ir/image/tests/utf8.rs) | At least 513 functions or a NodeId of 16,384 or higher | BindingId of 4,096 or higher |
| [IR 36–42 and VM 31–36](../../src/ir/image/tests/bindings.rs) | At least 1,025 functions or a NodeId of 32,768 or higher | BindingId of 8,192 or higher |

The [UTF-8 test](../../src/ir/image/tests/utf8.rs) prints an enum with a string field. With 512 functions including helpers it uses IR 35 and VM 30. The 513th function moves it to IR 43 and VM 37. Both print `A{x: "sky"}`. Cerune v0.13.0 reads both formats.

Each route checks the IDs it stores. The VM checks NodeIds in constants and instruction origins. It uses slots local to each function, so a high IR BindingId alone keeps the earlier VM format. VM 37 keeps the VM 35 instruction order.

When the JSON for IR 36–39 exceeds 2 MiB, the builder tries ordered nodes first and then IR 43 if needed.

### When IR 43 or VM 37 exceeds 2 MiB

The compiler switches from IR 43 to IR 58 only when the IR 43 JSON exceeds 2 MiB. The same rule applies to VM 37 and VM 51. A file of exactly 2 MiB keeps its original format.

`build vm` saves and reloads the IR first. Once the IR passes validation, the compiler chooses the VM format by measuring the VM JSON. In these examples with LF line endings, both files exceeded 2 MiB for Paletta. Only the IR crossed that threshold for Symnexa.

| Application | IR format | IR bytes | VM format | VM bytes |
| --- | ---: | ---: | ---: | ---: |
| [Paletta `configure`](https://github.com/Cerune-Lang/Paletta/tree/87c9b57603bb1375181454158d67ec067d693c7e) | 58 | 2,431,588 | 51 | 2,158,033 |
| [Symnexa `origins`](https://github.com/Cerune-Lang/Symnexa/tree/1418332b40be7f65f8454fdf4bb66baa6eca8d6b) | 58 | 2,181,587 | 37 | 1,954,040 |

When loading IR 58 or VM 51, the reader measures the file and then counts the bytes after writing the decoded values as compact JSON using the compiler’s encoding. Both sizes must exceed 2 MiB and fit in 8 MiB, even after removing indentation and redundant escapes. The reader checks instructions, source locations, source sizes, function counts and IDs using the rules of IR 43 and VM 37 respectively.

### Save a multi-file application

In Cerune v0.13.0, `project build` counts the UTF-8 bytes of the entry and its dependencies. A single user file can contain up to 32 KiB. The table applies when bundled modules total at most 32 KiB and the [features used](#which-format-stores-65-print-statements) fit the formats shown. For example, keep each fixed dimension at 64 entries or fewer, use only scalar integer constants and convert only between integer types.

Importing `std:process::task` requires at least IR 48 and VM 42. [Bundled modules totaling over 32 KiB](#when-bundled-modules-alone-exceed-32-kib) require at least IR 51 and VM 45. Importing `std:process::session` requires at least IR 59 and VM 52. For any row below, [larger function counts or IDs](#when-function-counts-or-ids-grow) can require IR 60 or VM 53.

| Two or more user files | IR / VM | JSON limit |
| --- | --- | ---: |
| Up to 32 KiB total | [Depends on features used](#when-bundled-modules-take-the-total-over-32-kib) | 8 MiB for IR 58 and VM 51, up to 2 MiB for the other formats |
| Over 32 KiB through 64 KiB total, up to 32 KiB each | 46 / 40 | 2 MiB |
| Same source limits as above, with more than 2 MiB of JSON | 49 / 43 | 8 MiB |
| Same source limits, with more functions or larger IDs than IR 46 or VM 40 can hold | 50 / 44 | 8 MiB |
| One over 32 KiB or total over 64 KiB. Up to 64 KiB each and 192 KiB total | 47 / 41 | 8 MiB |

For example, files of 40 KiB and 8 KiB use IR 47 and VM 41. For two 24 KiB files whose functions and IDs fit IR 46 and VM 40, the builder first tries those formats. If only the IR exceeds 2 MiB, the pair is IR 49 and VM 40. If the VM JSON also exceeds 2 MiB, it uses VM 43.

The writer and loader limit the entry name to 128 KiB and each imported name to 16 KiB of UTF-8. The stored names identify source locations in diagnostics.

IR 49 and VM 43 retain the instructions and limits on source bytes, functions and IDs of IR 46 and VM 40. The loader checks that both the input and the compact JSON it writes from the decoded values exceed 2 MiB and fit in 8 MiB. [Round-trip tests](../../src/ir/image/tests/dense.rs) cover exactly 2 MiB, one byte more and small programs padded with whitespace or escapes.

Source length alone cannot predict the function count. For example, updating Paletta’s JSON reader increased the number of helpers that Luve needed for records and arrays. For files of up to 32 KiB each with a total over 32 KiB through 64 KiB, the compiler checks function counts and IDs before JSON size. A route storing 2,049–4,096 functions or a NodeId of 65,536–131,071 uses IR 50 or VM 44. IDs in constant expressions count too.

A BindingId of 16,384–32,767 also requires IR 50. The VM assigns slots per function and may still fit VM 40 or 43. [Round-trip tests](../../src/ir/image/tests/project_ids.rs) check both sides of the limits and reject images whose only change is a version number claiming more capacity than needed.

IR 46–54, 56–57 and 59–76 record a variable read as `{"read":3}`. The loader finds declaration 3, recovers its name and type, and checks how the expression uses it. Each node retains its ID, file and byte range. [Loader tests](../../src/ir/image/tests/sources.rs) reject unknown IDs, reads encoded for another version and inputs that would expand to more than 2 MiB of variable names. VM 40–63 keep the VM 39 instruction layout. VM 64 records a branch the compiler adds for `attempt` as `capture_check`.

Each [Luve](https://github.com/Cerune-Lang/Luve/tree/4858a6791583f1689fdff4943eb6ddfe12db34fd) application uses seven user files and seven bundled modules (12,889 bytes). These sizes in bytes were measured with `project build` and `--include-sources` on Windows.

| Application | User sources | IR 46 | VM 40 |
| --- | ---: | ---: | ---: |
| `luve` | 39,395 | 1,935,517 | 2,040,465 |
| `luve-check` | 39,551 | 1,945,112 | 2,050,604 |
| `luve-evidence` | 40,489 | 1,960,920 | 2,066,050 |

In a comparison build, repeating the name and type at every read brought the IR for `luve-evidence` to 2,260,870 bytes. Referencing declarations saved 299,950 bytes.

In the [version with scoped guide search](https://github.com/Cerune-Lang/Luve/blob/f9c662ee28f328d812aac283fc0a5cfadf6d2870/README.en.md), the JSON for all three servers exceeded 2 MiB, so they used IR 49 and VM 43. In the [version with Paletta #19](https://github.com/Cerune-Lang/Luve/blob/4c96835d9c723ef32d5b9dfabc901b767adc54d1/README.en.md#save-the-server-and-check-that-it-starts-development-build), the sources for `luve` totalled 63,555 bytes excluding bundled modules, within 64 KiB. The application had 2,062 functions including helpers. Its highest VM instruction NodeId was 66,294. These values exceeded the previous limits of 2,048 functions and NodeId 65,535, so the development compiler selected IR 50 and VM 44.

[Ribuné](https://github.com/Cerune-Lang/Ribune/tree/bedd5d17e3b82f3316b89f14ebe2eabb2c89a052) has 150,142 bytes in 21 user files and 10,901 bytes in five bundled modules. With 3,625 functions including generated helpers, IR 47 took 6,491,278 bytes and VM 41 took 6,556,408 bytes on Windows. The loader checks [helper calls](../../src/ir/image/functions.rs) by removing functions with no incoming calls from the graph. Any functions left at the end indicate a cycle, and loading stops before execution.

### When function counts or IDs grow

[Ribuné’s machine code checker](https://github.com/Cerune-Lang/Ribune/blob/c8c2e358bba7dd1663cd5d3d88dd10c34a413ba8/Cerune.bytes.toml) has 4,575 functions, including 4,374 generated helpers. Its IR reaches a NodeId of 147,390 and a BindingId of 37,159. The function count alone exceeds the previous limit of 4,096, so the compiler uses IR 60 and VM 53. Building from the same sources on Windows and in Docker on Ubuntu and Debian produced identical bytes per format across all three environments. The IR took 8,270,803 bytes and the VM image took 8,319,512 bytes.

The writer checks the function count and IDs stored in each image. The VM checks NodeIds on instructions, constant initializers and the expressions that read those constants. For example, if only the BindingId reaches 32,768, the compiler selects IR 60 and keeps the previous VM format.

The types, operations and source sizes determine which earlier formats the program could use. Both the writer and the loader use the limits below. Exceeding any maximum for that program selects IR 60. VM 53 uses only the function count and NodeIds.

| Earlier formats (examples) | Functions | Highest NodeId | Highest BindingId (IR) |
| --- | ---: | ---: | ---: |
| IR 34 / VM 29 | 128 | 4,095 | 1,023 |
| IR 43 / VM 37 | 2,048 | 65,535 | 16,383 |
| IR 50 / VM 44 | 4,096 | 131,071 | 32,767 |

In the [short source test](../../src/ir/image/tests/project_ids.rs), 21 functions each create a string and update an integer 100 times. With the generated helpers and the imported module, the compiler counts 2,168 functions. That exceeds the 2,048 supported by IR 43 and VM 37, so the compiler selects IR 60 and VM 53.

IR 60 and VM 53 each hold up to 8,192 functions. The writer reports `too many functions` at 8,193 or more. The JSON limit stays at 8 MiB. Source size limits and per-function limits on instructions and slots also stay the same.

### Save and run an if expression

The [division example](../../examples/value_selection.ceru) calls `divide` only when capacity is positive. Try these commands with Cerune v0.13.0.

```sh
cerune build ir examples/value_selection.ceru --include-sources -o division.ir.json
cerune run-image ir division.ir.json
cerune build vm examples/value_selection.ceru --include-sources -o division.vm.json
cerune run-image vm division.vm.json
```

Both print `divide`, `3`, `2`, `0` and `17` on successive lines. At zero capacity all `17` items remain.

IR 62 and VM 55 record the `if` expression in an `$if_value` helper so a trace can identify the condition and its result. Only the source call to `divide` adds a level of call depth. [Loader tests](../../src/ir/image/tests/selection.rs) check the branch location against the helper role and reject a rewritten format number.

### Save and run a tuple

Put `print((1, true));` in `pair.ceru` and run these commands with Cerune v0.13.0. Both images print `(1, true)`.

```sh
cerune build ir pair.ceru --include-sources -o pair.ir.json
cerune run-image ir pair.ir.json
cerune build vm pair.ceru --include-sources -o pair.vm.json
cerune run-image vm pair.vm.json
```

This example uses IR 63 and VM 56 because the type table contains a tuple. Adding a runtime `if` expression keeps those formats. Tuples with the same element types in the same order share one declaration. The first tuple type is `$tuple_0`, with fields `_0`, `_1` and so on. Both loaders check for duplicate types and verify element names, order and source positions.

The [round-trip tests](../../src/ir/image/tests/tuples.rs) check that `(a, b): = pair(3);` calls `pair` once and binds 3 to `a` and 4 to `b`. In `(mark(1), 2 / 0, mark(3))`, both routes print `1` and stop at `2 / 0` with `division-by-zero`.

### Load comparisons and branches in constants

The compiler uses IR 64 and VM 57 when a constant initializer contains an `if` expression or an aggregate comparison. The declarations below store the comparison for `T` and the branch for `V`.

```cerune
const T: bool = [1, 2] == [1, 2];
const V: i64 = if T { 3 } else { 1 / 0 };
print(V);
```

[Both loaders](../../src/ir/image/constants/evaluate.rs) check the types, source positions and references in the condition and both branches. Recomputing `T` from the stored operations gives `true`, so only the branch returning `3` runs for `V`. The loaders reject mismatched results and cyclic references before execution. At runtime the program uses the computed value and prints `3`.

The `==` and `!=` operators compare array elements or record fields. For enums they compare tags first and examine only the selected payload when the tags match. The rules from IR 54 and VM 48 still apply to [`match` expressions that select integers from enum values](#trace-a-length-back-to-its-constant).

### Rechecking a table computed with functions

The compiler uses IR 65 and VM 58 for the table computed with `const fn` in [packet_sizes.ceru](../../examples/packet_sizes.ceru). The image records the four calls, their source positions, the computed table and the instruction count for the whole initializer. The function declarations carry `is_const`. VM 58 also records which instructions copy an integer constant or an array of integers.

The [packet offset example](../../examples/packet_offsets.ceru) passes an array of sizes to `packet_offsets` and saves the five returned offsets and the initializer's instruction count. At runtime the program calls the function twice, first with the original sizes and then with a changed second size.

[Both readers](../../src/ir/image/constants/calls.rs) check the targets, argument types and dependencies even in skipped branches. They collect the constant functions and their checked conditional and array comparison helpers, then recompute each initializer with the recorded instruction count as its limit, up to 100,000. Array writes have the [same limit as during compilation](constants.en.md). A mismatched count or result stops loading before the program starts. These checks compare the records in the image. To verify the origin of a downloaded file, check its published digest as well.

### Pass the selected integer to a constant function

How many four-byte blocks does a nine-byte payload need? Here `match` reads `9` from the `bytes` field of `Payload::Data` and passes it to `blocks`. Two full blocks leave one byte for a third block, so `COUNT` is `3`.

```cerune
enum Payload { Data { bytes: i64 }, Empty }

const fn blocks(n: i64) -> i64 {
    return n / 4 + if n % 4 == 0 { 0 } else { 1 };
}
const COUNT: i64 = blocks(match (Payload::Data { bytes: 9 }) {
    Payload::Data { bytes: n } => n,
    Payload::Empty {} => 0,
});
print(COUNT);
```

[Write the enum value directly in the match](#trace-a-length-back-to-its-constant). Each arm returns a bound field or a nonnegative `i64` literal. Put the function call around the `match` expression, as in `blocks(match …)`.

The compiler saves this initializer in `match_expression` in IR 66 and VM 59. Each loader checks both arms, selects `9` and computes `blocks(9)` again. It checks that the saved value is `3` and that the instruction count for the whole initializer agrees with `evaluation_steps`.

A standalone `match` that selects an integer constant still uses IR 54 and VM 48. Selecting a constant `PICK` with `match` and calling `blocks(PICK)` in the next declaration still uses IR 65 and VM 58.

### Reload an array of packet labels

The compiler selects IR 67 and VM 60 when a `const fn` takes or returns a `string` or a fixed array such as `[string; 2]`. A string used only in the body also selects these formats. For example, `const fn size() -> i64 { return byte_len("東京"); }` uses a string in the body and returns an integer.

Save the [packet label example](../../experiments/images/packet_labels.ceru) in both formats and run each file.

```text
cerune build ir experiments/images/packet_labels.ceru --include-sources -o packet_labels.ir.json
cerune run-image ir packet_labels.ir.json
cerune build vm experiments/images/packet_labels.ceru --include-sources -o packet_labels.vm.json
cerune run-image vm packet_labels.vm.json
```

On loading, each reader evaluates `packet_labels(KINDS)` again and compares every byte of `["東京\0気温", "東京\0風"]`, including the bytes after NUL. It calls `label_bytes(LABELS)` to compute the total of 13 + 10 = 23 bytes. Execution starts after the reader checks the values and instruction counts.

Both runs print the [same five lines](constants.en.md#build-packet-labels-from-a-station-name-and-a-measurement). The third line, `true`, shows that the array built at runtime matches `LABELS`. The last two lines show rain (`雨`) in the copy and wind (`風`) in the original.

### Count the missing bytes in a packet

The [packet status example](../../experiments/images/packet_status.ceru) saves two stages of receiving an eight-byte packet. After five bytes, `packet_status(5)` returns `Need { bytes: 3 }`. After eight bytes, it returns `Complete {}`. The function `missing_bytes` uses `match` to get the remaining length. When loading the image, Cerune runs the constant functions again and checks the variant tag, field values, array `[3, 0]` and instruction count for each initializer.

```sh
cerune build ir experiments/images/packet_status.ceru --include-sources -o packet_status.ir.json
cerune run-image ir packet_status.ir.json
cerune build vm experiments/images/packet_status.ceru --include-sources -o packet_status.vm.json
cerune run-image vm packet_status.vm.json
```

### Reload a packet of temperature readings

In the [temperature example](../../experiments/images/packet_record.ceru), `next_packet` takes a `Packet` and returns a new `Packet`. The function passes both the label and the array of readings in one record, so the compiler selects IR 68 and VM 61. Use the following commands to save and run both files.

```text
cerune build ir experiments/images/packet_record.ceru --include-sources -o packet_record.ir.json
cerune run-image ir packet_record.ir.json
cerune build vm experiments/images/packet_record.ceru --include-sources -o packet_record.vm.json
cerune run-image vm packet_record.vm.json
```

Each reader evaluates `next_packet(FIRST, 21)` again and compares the number `8`, label `"東京\0気温"` and readings `[20, 21]` with the fields saved for `SECOND`. At runtime the program calls the same function to update `current`. The [second output line](constants.en.md#keep-the-last-two-temperatures-in-a-packet), `true`, confirms that `current` matches `SECOND`.

### Pass and call a function value

Use `fn first_line` to pass a function as a value. Call it with `invoke(fn first_line)`. This example passes the integer returned by `first_line` and the string `"add"` to `entry`, then prints `(7, "add")`.

```cerune
fn first_line() -> i64 { return 7; }
fn entry(line: i64, name: string) -> (i64, string) { return (line, name); }
print(invoke(fn entry, invoke(fn first_line), "add"));
```

In the [symbol table example](../../examples/symbol_order.ceru), `sort::stable_indices_by(borrow symbols, fn by_name)` returns the indices in name order. `by_name` takes two `Symbol` values and returns `true` when the first name comes before the second in UTF-8 byte order. Run these commands from the repository root with Cerune v0.13.0 or the v0.14.0 development build.

```sh
cerune build ir examples/symbol_order.ceru --include-sources -o symbols.ir.json
cerune build vm examples/symbol_order.ceru --include-sources -o symbols.vm.json
cerune run-image ir symbols.ir.json
cerune run-image vm symbols.vm.json
```

Both runs start with `(1, "add", 7)` and `(4, "add", 12)`. The two entries for `add` keep their original order at indices 1 and 4. The last line prints `symbols[0]`, showing that `size` from line 3 is still the first entry.

#### When there is one target

The compiler collects the functions used as values throughout the program and saves 1–16 targets per function type. Here `by_name` is the only target of type `fn(Symbol, Symbol) -> bool`. The helper `$invoke_0` passes both `Symbol` arguments to `by_name`. Use these commands to check `format_version` in each report.

```sh
cerune inspect-image ir symbols.ir.json --json
cerune inspect-image vm symbols.vm.json --json
```

The same symbol table produces different helper code and format numbers depending on which compiler saved it.

| Compiler used to save the file | IR | VM | What `$invoke_0` does |
| --- | --- | --- | --- |
| v0.13.0 | 70 | 63 | Copy the function value into a local variable whose name starts with `$match`, then call `by_name` |
| v0.14.0 development build | 76 | 69 | Pass both arguments directly to `by_name` and return its result |

The development build forwards arguments directly when there is just one target and it captures no values. The helper contains a single statement that returns the result of the call. For a `void` function the statement is just the call. This applies to named functions and to anonymous functions with an empty capture list, written `fn []`. Saving even one such helper selects IR 76 or VM 69 for the whole file.

Even with a single target, `invoke(choose(), mark(2), mark(3))` evaluates `choose()`, `mark(2)` and `mark(3)` once each, in that order. The helper and its target together account for one level of call depth. In the symbol table, the depth increases by one on entry to `by_name`.

Both arguments have type `Symbol`. Swapping them would still pass a type check, but would reverse the name order. Each reader checks that the helper calls the named function and passes all arguments in the order it received them. The [loader and execution tests](../../src/ir/image/tests/named_dispatch.rs) check that changing the target or reversing the arguments stops loading before execution.

#### Save a function value with explicit generic arguments

The first and last `print` statements call `id` directly. The middle one uses `invoke` to call the function stored in `f`. All three use one specialization of `id` for `u8` and print `1`, `2` and `3` in order.

```cerune
fn id<T>(x: T) -> T { return x; }
print(id::<u8>(1));
f: = fn id::<u8>;
print(invoke(f, 2));
print(id(3u8));
```

The v0.14.0 development build saves the first two lines alone as IR 25 and VM 20. Adding the third line takes `fn id::<u8>` as a value and selects IR 74 and VM 67. Extending those three lines with a direct call to a function that [borrows a named record](#borrow-a-named-record) keeps those formats. Line four adds `invoke(f, 2)`. Its only target is `id` specialized for `u8`, so the compiler selects IR 76 and VM 69. The fifth line keeps those formats.

In the saved JSON, `generic_origins` contains one entry for `id` with `T` set to `u8`. Its `calls` list shows where the program took the function as a value and where it called the function directly.

| Expression at `span` | `function_value` | `inferred` | Source at `argument_spans` |
| --- | --- | --- | --- |
| `id::<u8>(1)` | Omitted | `false` | `u8` |
| `fn id::<u8>` | `true` | `false` | `u8` |
| `id(3u8)` | Omitted | `true` | `3u8` |

[Each reader](../../src/ir/image/generics/references.rs) parses the saved source from `fn` through `>`. It checks the function name against the declaration and the locations of the type and length arguments against `argument_spans`. For a built-in type such as `u8` or a literal length, it also checks the saved type name or number.

When an enclosing function uses `fn id::<T>` with both `u8` and `string`, two entries in `generic_origins` point to that same expression. The table holds up to 256 type and function specializations combined. Each reader parses each distinct reference site once, with a combined limit of 256 KiB of reference text.

In `records`, the entry for a function type lists 1–16 candidate names in `variants`. Each function value stores the candidate’s index, starting at zero. The readers check parameter and return types and match the index to the reference site.

In the [round-trip tests](../../src/ir/image/tests/generic_function_values.rs), both `fn n::<u8, 2>` and `fn n::<u8, 9>` have type `fn(u8) -> i64` and return the specified length. Changing the first value’s index from `0` to `1` stops loading in both formats before execution. Deleting the reference’s `function_value` field, setting it to `false`, or changing only the version to IR 73 or VM 66 also stops loading.

#### Saving function values with borrowed inputs

The [parcel manifest](../../examples/borrowed_operations.ceru) stores a pair of functions in `BatchOps<T>` for each kind of shipment. Both have type `fn(borrow T) -> i64`. One counts the parcels and the other computes their total weight. The targets for `Batch<i64>` are `count::<i64>` and `sum_weights`. For `GroupedBatch` they are `count_boxes` and `weigh_lots`. In each case the helper uses the number in the function value to select one of the two targets. In the v0.14.0 development build, these commands print `(3, 900)` and `(5, 1200)` from both IR 75 and VM 68.

```sh
cerune build ir examples/borrowed_operations.ceru --include-sources --array-heap-limit 56 -o manifest.ir.json
cerune build vm examples/borrowed_operations.ceru --include-sources --array-heap-limit 56 -o manifest.vm.json
cerune run-image ir manifest.ir.json
cerune run-image vm manifest.vm.json
```

A function of type `fn(Batch<i64>) -> i64` receives a copy of the record. One of type `fn(borrow Batch<i64>) -> i64` reads the caller’s record. For each parameter, the reader checks whether it takes a value, a borrowed record or a borrowed slice. It checks this choice against both the candidate functions and the instructions that pass the arguments. A slice passes the original array and the range that the caller evaluated. The selected function uses that range directly.

A specialization that records a type argument for `T: Record` also uses these formats, even with direct calls alone. The reader checks the declaration of the named record. The [round-trip tests](../../src/ir/image/tests/borrowed_function_values.rs) include two different ranges of one array and files with altered borrow information.

#### Use one function body with two thresholds

In the [readings example](../../examples/thresholds.ceru), `above(18)` and `above(22)` create two function values. They share a single closure body, so the same `invoke` can call either one. The helper extracts `limit` from the function value and passes it before the reading. The development build still saves this example as IR 70 and VM 63.

```sh
cerune build ir examples/thresholds.ceru --include-sources -o thresholds.ir.json
cerune run-image ir thresholds.ir.json
cerune build vm examples/thresholds.ceru --include-sources -o thresholds.vm.json
cerune run-image vm thresholds.vm.json
```

Each run captures the two thresholds as it executes. It prints `4` for the number of readings above 18 and `2` for those above 22. The call to `count` uses the first level of call depth and the closure uses the second. A limit of one stops execution at `invoke` on line 10 before either count appears.

Both `limit` and the reading have type `i64`. Each loader checks that the helper extracts captures in declaration order and passes them before the arguments supplied by the caller. In the [library search example](../../examples/first_alert.ceru), the application declares the capture and the standard module contains `invoke`. The [tests for both formats](../../src/ir/image/tests/captured_dispatch.rs) also check that a changed declaration site, reordered values or a missing string release stops loading before execution.

The [test comparing a loop with a predicate](../../tests/support/generic_callbacks.rs) first checks `17` and `19` and stops at the matching index `1`. It compares the elements visited, their order and the number of predicate calls before and after saving to IR and VM.

#### Choose a function at run time

The [counting example](../../examples/count_matching.ceru) visits the same array twice. First `even` finds four even numbers. Then `positive` finds two positive numbers. The saved program runs `choose` and applies only the selected predicate to each element.

The compiler sorts the targets for each function type by name and numbers them from zero. Capturing different values in the same closure body still counts as one target. Both readers check the [mapping from numbers to targets](../../src/ir/image/tests/multiple_dispatch.rs) and verify that control returns to the caller after the selected function finishes. A branch that continues into the next candidate would run two functions for one call.

The [line printing example](../../examples/visit_lines.ceru) passes a `fn(i64, string) -> void` to `visit`. The first pass prints each line as written. The second adds a file name and line number, including line 2 for the empty string. The [output and failure tests](../../src/ir/image/tests/void_dispatch.rs) cover argument evaluation order, output before a stop and the order of string releases after a call.

The VM image allows up to 256 slots per function or entry body for arguments, local variables and temporary values. In the [test with 16 closures capturing the same string](../../src/ir/image/tests/multiple_slots.rs), creating all closures in the entry body takes 321 slots with the current compiler. Moving each creation into its own function reduces the entry to 49 slots. Both IR and VM then replay the lines `id-0` through `id-15`.

### Borrow a fixed array field

Use the v0.14.0 development build to save the [delivery routes example](../../examples/dynamic_arrays/borrowed_fields.ceru). The first two slots of `graph.edges` hold active routes. The third slot holds an old entry. The example passes `borrow graph.edges[0 .. graph.length]` to a loop and a search function.

```sh
cerune build ir examples/dynamic_arrays/borrowed_fields.ceru --include-sources -o links-ir.json
cerune build vm examples/dynamic_arrays/borrowed_fields.ceru --include-sources -o links-vm.json
cerune run-image ir links-ir.json
cerune run-image vm links-vm.json
```

Both images print `Some{value: 1}` twice. Looking for the deleted route produces `None{}` in the active range and `Some{value: 2}` across all three slots. The program reads `graph.length` at run time to find the end of the range.

In IR 72 and VM 65, `borrow_fixed_field` records the owner, the path from the owner to the array, the element type and the length. The [loader tests](../../src/ir/image/tests/slices.rs) check the declared types, field numbers and names, length and owner lifetime during the borrow. Use a development build that reads these formats. For v0.13.0, [bind the array to a local](slice-parameters.en.md) and rebuild from source.

### Borrow a named record

The v0.14.0 development build requires at least IR 73 and VM 66 when a saved function has a borrowed [named record](product-types.en.md) parameter such as `borrow batch: Batch<T>`. This includes functions the program never calls. Save and run the [readings example](../../examples/borrowed_record.ceru).

```sh
cerune build ir examples/borrowed_record.ceru --include-sources -o batch-ir.json
cerune build vm examples/borrowed_record.ceru --include-sources -o batch-vm.json
cerune run-image ir batch-ir.json
cerune run-image vm batch-vm.json
```

Both images print `2`, `12`, `9` and then `{name: "morning", readings: [12, 17]}`. The `snapshot` function returns a copy of the borrowed `batch`, so you can still read the morning measurements after replacing `report` with the evening data. The [example that looks up declarations by name](../../examples/symbol_index.ceru) uses the same formats because `hash::get` borrows the index.

A borrowed record occupies one parameter. A slice uses two, one for the array and one for the range. The [loader tests](../../src/ir/image/tests/borrowed_records.rs) check the parameter name and the presence of `borrow` against the saved source and verify the record declaration. In the same tests, passing a record by value to `read(r: Row)` still uses IR 21 and VM 16.

### Recover from division by zero and continue

In the [division example](../../examples/runtime_capture.ceru), `rt::attempt::<i64>(divide(8, 0))` returns an `Err` with the reason and the location of `n / d` inside `divide`. A `match` prints the reason and the program continues. Calling `divide(8, 0)` directly stops the program at `n / d`.

The following `attempt` examples use IR 71 and VM 64. Start with the division and loop examples. Run these commands from the repository root with new output names.

```sh
cerune build ir examples/runtime_capture.ceru --include-sources --call-depth-limit 1 -o capture.ir.json
cerune run-image ir capture.ir.json
cerune build vm examples/runtime_conditions.ceru --include-sources --call-depth-limit 3 -o conditions.vm.json
cerune run-image vm conditions.vm.json --trace conditions.jsonl
```

The first example prints `4` for `8 / 2`, `division-by-zero` for `8 / 0`, then `continued`, each on its own line.

The [conditions and loop example](../../examples/runtime_conditions.ceru) prints `0`, `8`, `4`, `2`, `8`, `4`, `division-by-zero` and `continued` in that order. In `report(0, 2)` the left side of the condition determines the result. In the last call, `report(8, 0)`, the loop runs `divide(i, d)` after `continue`. This prints `4` before returning the division error.

The calls to `report`, `inspect` and `divide` use depths 1, 2 and 3. Rebuild with `--call-depth-limit 2` and the program prints `0`, then reaches the limit at the call to `divide(n, d)` on line 9. Exceeding the depth limit stops the whole program, even inside `attempt`.

When an `if` condition finishes, the [trace](../../src/ir/image/tests/runtime_attempt.rs) records a branch at the original expression ID and location. The trace omits checks the compiler adds for binary integer operations such as addition, subtraction, multiplication, division, remainder and shifts.

To try integer overflow and short-circuit evaluation, replace `examples/runtime_capture.ceru` in the first command with either file below. Choose a new output name and pass the same name to `run-image`.

- In the [integer arithmetic example](../../examples/runtime_arithmetic.ceru), `packet_size(3, 4)` adds 8 bytes to a 12-byte payload and returns `20`. The program prints `integer-overflow` when multiplication or addition exceeds the `u64` maximum. It prints `invalid-shift-count` for `1u64 << 64`.
- In the [boolean example](../../examples/runtime_boolean.ceru), the left operand determines the result of `false && positive(0)` and `true || positive(0)`. The program prints `false` and `true`. The next call, `positive(0)`, prints `0` before the division fails. The caller prints `division-by-zero`. The final call to `positive(3)` produces `3` and `true`.

For an `i64` variable `n`, you can also save `rt::attempt::<i64>(-n)` to apply unary negation. The [integer conversion example](../../examples/runtime_conversion.ceru) tries to convert `-1`, `0`, `255` and `256` to `u8` in that order. It receives `integer-conversion-out-of-range` for the first and last values, continues execution and prints `continued`.

#### Read array elements by index

The [index example](../../examples/runtime_index.ceru) copies two elements from the fixed array `fixed` into the dynamic array `values`. Both `fixed[-1]` and `values[array_len(values)]` return `array-index-out-of-bounds`. Between them, `values[1]` yields `20`. After `values[1] = 30`, the program prints `[10, 30]` and then `[10, 20]`.

Here `attempt` borrows the existing array and evaluates the index once. The [loader tests](../../src/ir/image/tests/runtime_guards_ir.rs) check that the bounds test and the read use the same array and index. Both readers reject images that substitute capacity for length or change the stop code or expression ID.

#### Convert floating-point values to integers

The compiler can save `attempt` expressions that convert `f32` or `f64` values to integers. In the [conversion tests](../../src/ir/image/tests/runtime_attempt/float.rs), `convert<u8>(42.5)` produces `conversion-inexact`, `round<u8>(255.5)` produces `conversion-out-of-range` and `saturating_round<u8>(255.5)` yields `255`. Both readers check the bounds for the input type and the rounding mode.

#### Which values keep their precision?

The v0.14.0 development build can save and replay the entire [floating-point example](../../examples/runtime_float.ceru). After reporting these three results, the caller prints `continued`.

| Expression passed to `attempt` | Result | Reason |
| --- | --- | --- |
| `f32(0.5)` | `0.5` | One half has an exact binary representation. |
| `f32(0.0 / 0.0)` | `conversion-nan` | The check detects NaN before changing the width. |
| `f32(16777217)` | `conversion-inexact` | In this range, adjacent `f32` integers are two apart, from 16777216 to 16777218. |

Both readers check that the conversion uses the tested operand. They also check the constants for each type, the order of the checks, the failure reason and its source location. The last three calls require a development reader.

Swap `ir` and `vm` in the commands to try the same example in both formats.

#### Check the length of a borrowed range before reading

The v0.14.0 development build also saves and replays the [slice example](../../examples/runtime_slice.ceru) and the [assignment example](../../examples/runtime_assignment.ceru) in IR 71 and VM 64. Try these commands from the repository root.

```sh
cerune build ir examples/runtime_slice.ceru --include-sources -o slice.ir.json
cerune run-image ir slice.ir.json
cerune build vm examples/runtime_assignment.ceru --array-heap-limit 32 --include-sources -o assignment.vm.json
cerune run-image vm assignment.vm.json
```

The array `values` contains `[10, 20, 30, 40]`. The view `borrow values[1 .. 3]` contains `20` and `30`. First, `read` checks the index relative to the start of this view. For a valid index, it adds the starting offset 1 to find the element in the original array.

| Operation | Output | Explanation |
| --- | --- | --- |
| Read index 0 in the view | `20` | This is index 1 in the original array. |
| Read index 2 in the view | `array-index-out-of-bounds` | The valid indices in this view are 0 and 1. |
| Borrow `values[1 .. 5]` | `array-range-out-of-bounds` | The end position 5 exceeds the original length 4. |
| Read index 3 in the original array | `40` | The caller can still read the original array after handling both errors. |

#### Check the row and column before writing

Each call to `update` builds two rows of two `i64` values. In `rows[row][column(col)] = replacement(divisor)`, evaluating the column prints `column` and evaluating the right side prints `value`. The output shows how far each call gets.

| Call | Lines before the result | Result |
| --- | --- | --- |
| `update(2, 0, 0)` | None | `array-index-out-of-bounds` |
| `update(0, -1, 0)` | `column` | `array-index-out-of-bounds` |
| `update(0, 1, 0)` | `column`, `value` | `division-by-zero` |
| `update(0, 1, 3)` | `column`, `value` | `8` |

On success, the program writes `24 / 3` at the checked row and column, then reads `8` from `rows[0][1]`. The 32-byte limit in the command holds one set of four elements. Each call releases the array before returning, so the next call can run within the same limit.

The [replay tests](../../src/ir/image/tests/runtime_attempt/arrays.rs) compare output, call order, branches and failure locations with source execution. The readers also check the range comparisons, the indices used by the write, the stop code and where the array is released.

#### Choose a Cerune build for saving and replay

We tested nine programs from `examples` on Windows. Both the v0.13.0 release and the v0.14.0 development build reported `cerune 0.13.0` for `cerune --version` and wrote IR 71 and VM 64.

| Examples | Saved with the release and run with the development build | Saved with the development build and run with the release |
| --- | --- | --- |
| `runtime_capture`, `runtime_conditions`, `runtime_arithmetic`, `runtime_boolean`, `runtime_conversion`, `runtime_index` | All six matched the output from source | All six matched the output from source |
| `runtime_float`, `runtime_slice`, `runtime_assignment` | The release reported an error while saving | The release reported a load error before any program output |

For the last three examples, use the path to the development executable for both `build` and `run-image`. Both formats then matched the output from source. The development build also reads the [symbol table example with `invoke`](../../examples/symbol_order.ceru) saved by v0.13.0 in IR 70 and VM 63.

### Copy dynamic rows inside fixed arrays

The existing formats support this copy with two fixed outer dimensions and a dynamic inner row.

```cerune
mut a: [[[i64]; 1]; 1] = [[array_copy([2])]];
print(a);
b: = a;
a[0][0][0] = 9;
print(b);
print(a);
```

At `b: = a;`, the original row and its copy each need eight bytes. [CLI tests](../../tests/main_entry/images.rs) compare output and failure locations across source execution and both saved routes.

| `--array-heap-limit` | Result |
| --- | --- |
| `15` | Prints `[[[2]]]` and stops with `allocation-limit-exceeded` while copying into `b`. |
| `16` | Prints `[[[2]]]`, `[[[2]]]`, then `[[[9]]]`. Updating `a` leaves `b` unchanged. |

The compiler can copy a string alongside a row, or several rows of the same type. For example, in `type P { t: [[i64]; 1], s: [[i64]; 1] }`, the original rows need 16 bytes and the copies need another 16. With a 31-byte limit, execution stops while copying the second row. The loader checks which field each row came from and whether the loop copies every element.

An enum with a `[string; 2]` field containing two literals still uses IR 22 and VM 17 in the literal-only example. [Building the first string with `concat`](../../src/ir/image/tests/enum_arrays.rs) uses IR 35 and VM 30 to record the retain and release operations for the active variant.

Try the [packet queue](../../experiments/images/packet_queue.ceru) to see fixed and dynamic arrays in the same record. In the initializer for `FIRST`, `match` takes the number `7` from `Transfer::Resume { next: 7 }` and `array_len(AB)` supplies the length `2`. The IR 66 and VM 59 readers [repeat the selection and call `header` to reconstruct `[7, 2]`](#pass-the-selected-integer-to-a-constant-function). Save the IR and run it from the file. To use the VM, replace `ir` with `vm` in both commands.

```sh
cerune build ir experiments/images/packet_queue.ceru --include-sources -o queue.json
cerune run-image ir queue.json
```

```text
true
false
[{header: [7, 2], payload: [65, 66]}]
```

The queue has room for one packet. The first push copies the two bytes of `header` (packet number and payload length) by value and copies each byte of `payload` into a new array. The next push returns `false` and leaves the first packet in the queue. The [loader tests](../../src/ir/image/tests/enum_arrays.rs) also check that swapping two fields of the same type causes rejection before execution.

### When IR 60 or VM 53 exceeds 8 MiB

The thousands of helpers in Ribuné repeat the same field names for each parameter and VM slot. The compiler can write those names once in the header and store each row as a JSON array. It tries this on each route independently, only if IR 60 or VM 53 would exceed 8 MiB. Images that fit, including at exactly 8 MiB, keep their original bytes.

| Format | Header field and column order | Example for `count: i64` |
| --- | --- | --- |
| IR 61 | `"parameter_fields":"borrow,id,name,ty,span"` | `[null,3,"count","i64",[1,12,22]]` |
| VM 54 | `"slot_fields":"name,ty,borrowed,mutable"` | `["count","i64",false,false]` |

In IR, `id` is the BindingId. Both `span` and the location of the `borrow` keyword use `[file,start,end]` with UTF-8 byte offsets and an exclusive end. Without `borrow`, the first column is `null`. VM slots always include both flags, even when false.

The loader checks the header and every row, then counts the bytes it would take to write IR 60 or VM 53 with named fields. That count must exceed 8 MiB and the file itself must fit in 8 MiB. The function, ID and source limits stay the same.

### Which format stores 65 print statements?

Each `print(1);` has one ID for the statement and another for the value. With 64 statements the last ID is 127, which fits IR 14 and VM 9. With 65 it is 129, so the writer uses IR 24 and VM 19. The [loader tests](../../src/ir/image/tests/origins.rs) also change just the version numbers back to IR 14 and VM 9 and check that both readers reject the images before replay.

| IR | VM | NodeId | BindingId (IR) |
| --- | --- | --- | --- |
| 1–13 | 1–8 | 0–63 | 0–63 |
| 14 | 9 | 0–127 | 0–63 |
| 15 | 10 | 0–255 | 0–63 |
| 16 | 11 | 0–511 | 0–63 |
| 17–19 | 12–14 | 0–511 | 0–127 |
| 20–33 | 15–28 | 0–1,023 | 0–255 |
| 34 | 29 | 0–4,095 | 0–1,023 |
| 35, 55 | 30 | 0–16,383 | 0–4,095 |
| 36–42 | 31–36 | 0–32,767 | 0–8,191 |
| 43–46, 49, 58 | 37–40, 43, 51 | 0–65,535 | 0–16,383 |
| 47–48, 50–54, 56–57, 59 | 41–42, 44–50, 52 | 0–131,071 | 0–32,767 |
| 60–76 | 53–69 | 0–262,143 | 0–65,535 |

IR assigns binding IDs across the entire program. The VM counts parameters, local variables and compiler temporaries for each function and for the entry code. VM formats through 18 allow 64 slots each. VM 19 and later allow 256.

The [binding tests](../../src/ir/image/tests/origins.rs) spread 65 parameters across 17 functions taking at most four parameters each. This program uses IR 24 and VM 1. A single function with 65 slots requires VM 19. Where branches join, a read is valid only if every incoming path initialized that slot.

JSON limits are 8 MiB for IR 47–54, 56–76 and VM 41–69, 2 MiB for IR 36–46, IR 55 and VM 31–40, 1 MiB for IR 35 and VM 30, and 512 KiB for IR 34 and VM 29. Earlier formats allow 16 KiB of JSON by default, 32 KiB for dynamic arrays, 64 KiB for displaying a whole one-dimensional array and 128 KiB for nested arrays or records. IR 24 and VM 19 allow up to 128 KiB when extra instructions such as those that retain and release [copied strings](../../examples/ir_stages/owned_values.ceru) push an image past its previous limit. Readers enforce the limits of the recorded version.

The [sample window](../../examples/sample_window.ceru) has 57 functions including bundled modules and generated helpers. Its node IDs exceed 1,023, so it uses IR 34 and VM 29. The [capacity tests](../../src/ir/image/tests/large.rs) cover the increase from 64 to 128 functions and up to 512 KiB of JSON. Each VM body, including the entry, still fits within 2,050 instructions and 256 slots.

### Decode a selected range of bytes

The [UTF-8 example](../../experiments/images/utf8_slice.ceru) puts `255` at both ends of an array and reads the bytes for 海 and NUL between them. IR 35 and VM 30 allow up to 512 functions including standard modules and generated helpers, and up to 1 MiB of JSON.

| Argument | Result of `try_from_utf8_slice` | Meaning |
| --- | --- | --- |
| `field[1..5]` | `Ok{text: "海\0"}` | The three bytes of 海 and one NUL byte |
| `field[1..3]` | `Invalid{offset: 0}` | The truncated character starts at byte zero of the selected range |
| `field[5..5]` | `Ok{text: ""}` | Equal endpoints give an empty string |

The reader checks the decoder's location in the bundled `std:string` and verifies that both endpoints describe one array or one borrowed range. `Ok` holds a string to release. `Invalid` holds only an integer. The [loader tests](../../src/ir/image/tests/utf8.rs) check that swapping the endpoints or changing which tag releases a string fails before execution.

In the [packet reader](../../examples/packet_fields.ceru) and [path parser](../../examples/path_record.ceru), including the standard module functions pushes only the IR image over 1 MiB. The compiler selects IR 55 and VM 30. IR 55 keeps the instructions, source limits, function and ID limits, and origin checks of IR 35.

The IR 55 loader checks both the input JSON and the JSON it writes from the decoded values using the same encoding as the compiler. Each must exceed 1 MiB and fit in 2 MiB. The loader rejects an IR 55 file if only whitespace or escape sequences push it over 1 MiB.

The [matrix update](../../examples/runtime_failures/array_update.ceru) prints `4` before reaching `matrix[1][2] = replacement();`.

| Order | Source | Result |
| --- | --- | --- |
| 1 | Row `[1]` | Select the second row. |
| 2 | Column `[2]` | The row has two columns. Report `array-index-out-of-bounds` at this subscript. |
| 3 | Right-hand side `replacement()` | Execution has already stopped before the call. |

IR records the expression and source span of each index. VM instructions record the target slot and the number of indices checked so far. Each row type lists its leaf type and lengths from the outside in. For example, `[[i64; 3]]` has a dynamic outer dimension and rows of type `{"leaf":"i64","dimensions":[3]}`. A dynamic row uses `null` for its length.

When copying dynamic rows, the inner loop fills one row before the outer loop stores it. The [loader tests](../../src/ir/image/tests/nested.rs) reject jumps into that loop and attempts to release a column other than the one checked. Only the outer display writes a newline, so `print([[1], [2]]);` produces one line.

In the [shopping example](../../examples/shopping_total.ceru), `for (price: u64 in prices)` takes a snapshot and adds 120, 250 and 80 in order. It prints 450 for the total and 50 for the change. The generated length lookup, cursor initialization, test and update all point to the same loop header. The VM uses the instruction sequence together with that location to check that `continue` advances to the next item.

In the [array copy example](../../experiments/images/changed.ceru), the function adds 3 to the first element of a copy. It prints the original first element `37`, then the two elements of the copy, `40` and `-21`.

The [whole-array example](../../experiments/images/display.ceru) copies an array before changing the original. `print(saved)` writes `["月曜", "火曜"]` and `print(days)` writes `["月曜", "風\n雨"]`. A newline within a string appears as the two characters `\n`.

The generated function borrows the array and writes the opening bracket, separators and elements, closing bracket and newline. Saved IR and VM instructions retain source locations and quoting flags for these writes. [Both readers](../../src/ir/image/tests/display.rs) reject fragment writes outside a display function and quoted non-string elements.

In `items[i] = rhs();`, an out-of-range index stops execution at the subscript before the call to `rhs`. The VM keeps the checked index on the stack below the operands of the right-hand side. The [loader tests](../../src/ir/image/tests/fixed.rs) cover mismatched array slots and NodeIds between the check and the write, as well as instructions that would consume the index too early.

The [channel example](../../experiments/images/channel.ceru) saves `(header >> 4u8) & 7u8`. The input 214 is `11010110` in binary. Shifting right by four gives `1101`. Keeping the low three bits gives `101`, or 5. The [test for all 256 bytes](../../src/ir/image/tests/machine.rs) checks the loaded function against a calculation using integer division and remainder, `(header / 16) % 8`.

For example, the image stores the type name and value of `255u8`. The loader checks the range 0 through 255. The executor checks addition for overflow at that width. An IR image preserves the numeric text of an `f32` literal. A VM image stores the 32 bits after rounding.

The [VM verifier](../../src/ir/image/machine/verify.rs) starts at instruction zero and follows both branches of each conditional, including [paths skipped by short-circuit evaluation](../../src/ir/image/tests/logical.rs). It records the incoming operand types and initialized slots for each instruction so it can compare them when another path or loop reaches the same instruction. At a join it checks the number and types of operands, then keeps only slots initialized on every incoming path. When a loop removes a slot from that set, the verifier revisits its successors. Invalid jumps, type errors and uninitialized reads fail before the first `print`.

The verifier steps through one instruction on a working copy of its record. It checks the result against any existing record at each successor. To create a new record, it copies the working state only if more successors remain. For the last successor, it trims spare stack capacity and transfers the working state directly.

The [IR reader](../../src/ir/image.rs) also accepts earlier experimental formats 1 through 5. Format 6 adds `f64`, `while`, `void` functions and source ID 0. Both routes use semantics version 1. The following programs illustrate earlier formats.

| Source calculation | Expected before and after loading |
| --- | --- |
| `print(7);` followed by `print(40 + 2);` | Print `7`, then `42`, and finish |
| `value: i64 = 40; print(value + 2);` | Read the declared `value` and print `42`. The declaration and read retain their IDs, types and source locations. |
| `mut value: i64 = 40; value = value + 2; print(value);` | Read the previous value `40` on the right-hand side and print the updated value `42`. |
| Call `fn next(value: i64) -> i64 { return value + 1; }` from `print(next(41));` | Print `42`. Keep source locations for the definition, parameter, call and returned expression. |
| Print `7`, then evaluate `9223372036854775807 + 1` | Keep `7\n` on stdout. Match `integer-overflow` and the addition's NodeId and Span. Resolve the saved source to line 3, column 7 of `sum.ceru`. |

The reader checks format and semantics versions, entry kind, typed operations, unique NodeIds, SourceId, and UTF-8 byte ranges in the embedded source. The size and NodeId limits are in the table above. It restores and checks the string and array budgets and the call depth limit. It uses the source text to locate diagnostics. Changing only the embedded text to `10 + 1` still gives `42` when the saved IR executes `40 + 2`. [Implementation and rejection tests](../../src/ir/image/tests.rs)

The reader checks the initializer's type before registering the declaration's BindingId, name and type. At each read, it looks up the ID and checks the recorded name and type. For example, the reader rejects a bool variable used as the left operand of i64 addition. Tests also cover self-references, forward references and duplicate IDs.

Format 3 stores the target ID, name, type and right-hand expression for each assignment. The reader checks the original declaration for `mut` and checks the type of the expression. If addition on the right overflows during execution, the program stops at that addition and retains prior output. The reader also accepts format 1 integer prints and additions and format 2 declarations and reads.

Format 4 supports source-defined functions with `i64` or `bool` parameters and a straight-line body ending in a scalar return. The reader checks all function IDs, names, ordered parameter types and result types before validating the bodies and top-level calls. Each function can reference its own parameters and local bindings.

When the sample prints `7` and calls `next(9223372036854775807)`, both executions retain `7\n` and stop with `integer-overflow` at `value + 1` inside the function (line 2, column 12). The tests also compare left-to-right argument evaluation and recursive calls at the saved call depth limit.

Format 5 records the condition and both arms of an `if`. The reader checks that the condition has type `bool`, that each referenced variable is in scope, and that every path through a value-returning function reaches a `return`. When only one arm returns, the reader also checks the statements after the `if`.

For example, one arm prints `1` and returns `n + 1`, and the other prints `2` and returns `1 + n`. With the largest `i64` as `n`, both the original and reloaded IR print the selected number and stop at the addition in that arm. [Branch tests](../../src/ir/image/tests/branches.rs)

Use `cargo test --lib ir::image::` for migration, round trips and malformed files. Run `cargo test --test main_entry images::` for CLI results and traces.

## Distribute a saved program

Try [the division example](../../examples/runtime_capture.ceru). The recipient needs a Cerune build that can read the image. Check the names and operations with `inspect-image` first. The image includes full source text. Review the files, including literals and comments, before confirming publication with `--include-sources`.

```sh
cerune build ir examples/runtime_capture.ceru --include-sources -o capture.ir.json
cerune inspect-image ir capture.ir.json
cerune release ir capture.ir.json --include-sources -o capture-kit
cerune inspect-release ir capture-kit --json
cerune run-image ir capture-kit/program.ir.json
```

`release` writes three files to a new directory. The recipient can move just that directory and inspect it. Only the final `run-image` command runs the application. It prints `4`, `division-by-zero` and `continued` on successive lines.

| File | Contents |
| --- | --- |
| `program.ir.json` or `program.vm.json` | The original image bytes, including sources and instructions |
| `release.json` | Format and semantics versions, call depth and allocation limits, source inventory, operations, and the version and executable SHA-256 of the reader used at packaging time |
| `SHA256SUMS` | SHA-256 of each of the two files above |

`inspect-release` loads the instructions with the current reader and checks its findings against the inventory, file names and digests. Missing, extra or mismatched files and unsupported formats fail inspection. The bundled checksums detect accidental damage in transit. If the publisher supplies `release_sha256` through a trusted channel, add `--release-sha256 <digest>` to verify the inventory itself.

For a [registered application](../../examples/project/Cerune.toml), you can record the project, target and entry, plus the requested names and permissions file digest when present. This example prints `5` with no arguments.

```sh
cerune project build vm count --manifest examples/project/Cerune.toml --allow-read examples/project --include-sources -o count.vm.json
cerune release vm count.vm.json --manifest examples/project/Cerune.toml --target count --include-sources -o count-kit
cerune inspect-release vm count-kit --manifest examples/project/Cerune.toml --target count --json
cerune run-image vm count-kit/program.vm.json
```

Select the application whose entry name matches the saved entry. Recipients can pass `--manifest` and `--target` to compare their local declarations with the recorded ones. The recipient grants access and connects resources at run time. Keep credentials on the recipient's machine.

In `--json` output, `release_sha256_checked` and `project_checked` show whether inspection compared a supplied digest or project. When upgrading, compare `release.reader_at_release` with `reader`. Development builds with the same version label can support different instructions. If loading fails, use the reader tested at packaging time or rebuild from source with the local version and compare outcomes.

### Check which readers can run a package

At packaging time Cerune checks the entry file name. If several projects use the same entry name, compare each source digest in `inspect-image` with the local files before choosing the application. If the publisher supplies a signature, verify it with a trusted key to authenticate the publisher.

These checks moved the directory to another location on Windows x86-64. A reader must support both the file format and the file size.

| File after the move | Development reader | v0.12.0 reader using the same bytes |
| --- | --- | --- |
| Earlier formats below (IR 6 and VM 1) | Prints `7` and stops with `integer-overflow` | Same output, reason, NodeId and byte range |
| IR 71 and VM 64 for `runtime_capture.ceru` | `4`, `division-by-zero`, `continued` | Fails to load the unsupported format before execution |
| Registered `count` application | `5` | Both files exceed the earlier 128 KiB limit and fail to load |

Cerune v0.11.0 predates `run-image`. Use source files to test that reader.

## Run saved files after updating the compiler

The v0.14.0 development build reads earlier formats through IR 75 and VM 68 according to the version in each file. For example, the helper in the [symbol table saved by v0.13.0](#when-there-is-one-target) copies the function value into a local variable. The [tests for the earlier formats](../../src/ir/image/tests/legacy_dispatch.rs) check that the loader verifies this copy and that the program runs as saved.

You can reuse an earlier file if it uses no standard modules or if every standard module it uses matches the compiler’s bundled copy in name, version and text. The [check includes indirect imports](../../tests/modules/upgrade_v013.rs).

For example, the [layer connection check](../../examples/layer_chain.ceru) uses `try_fold_rows` from `std:collections::transform`. The file stores the entire module. If you saved the program before the addition of `map_rows`, both `inspect-image` and `run-image` report a difference in the module text with the current compiler.

Use the compiler you intend to run and rebuild from the original trusted sources with `build ir` or `build vm` and `--include-sources`. The current development build selects IR 76 and VM 69 for the layer example because `connect` is the only target and it captures no values.

### Check the output and stop site of earlier files

Use the [IR format 6](../../tests/fixtures/images/next.ir6.json) and [VM format 1](../../tests/fixtures/images/next.vm1.json) files written by [development commit 13ef31b1](https://github.com/Cerune-Lang/Cerune/commit/13ef31b16904cf2863776e8b85264db6f6b0bbab). The first field identifies the format. Both files use semantics version 1.

```sh
cerune run-image ir tests/fixtures/images/next.ir6.json --diagnostic-format runtime-v1
cerune run-image vm tests/fixtures/images/next.vm1.json --diagnostic-format runtime-v1
```

| Call | Expected result |
| --- | --- |
| `next(6)` | Prints `7` |
| `next(9223372036854775807)` | Stops at `n + 1` with `integer-overflow` and exit code 1. NodeId 1 spans bytes `55..60` from the start of the source. |

The [regression test](../../tests/main_entry/images.rs) runs both images with and without tracing in a directory without the original `.ceru` file. Both runs must preserve the earlier output and the diagnostic. With tracing enabled, the call, return and stop events must also match [the original trace](../../tests/fixtures/images/next.jsonl) byte for byte.

The loader checks types, references, source positions and the call limit. Verify the origin of a file before running it. Future distribution work includes how to package sources, identify runtime requirements and record instructions and their origins before and after optimization.

## Dependencies and implementation order

Each emitter consumes IR from the shared frontend and follows Cerune's evaluation rules. The CLI selects the emitter. Decide how to split crates and define a plugin ABI when an emitter needs independent distribution.

| Route | Current checks | Next checks |
| --- | --- | --- |
| IR and VM | Compare output, calls and stop sites through the CLI and Rust API for IR formats 6–76 and VM formats 1–69 | Check copies through multiple fixed dimensions and review which sources to distribute |
| Native | Link with `build` and check package contents, runtime requirements and origins with `release` | When adding I/O, update library dependencies and manifests and compare output and diagnostics on failure. |
| [Lean and K experiments](lean-k-verification.en.md) | Compare results and stop sites against traces of branches and loops | Cover each new instruction with a working example and a case that detects an incorrect rule. |

The [roadmap](language-roadmap.en.md) sets priorities.

## Open decisions

Native uses Clang to link an executable against the target system runtime. Open questions include bundling dependencies, how long to support each IR and VM format, and how to migrate saved programs.
