# Cerune CLI reference

[日本語](cli.ja.md)

This guide covers the Cerune v0.13.0 CLI. Run `cerune --version` to check the installed version.

[Native build](../design/native-build.en.md) and [Native release](../design/native-release.en.md) are available. Cerune v0.12.0 can [save and run images](../design/owned-routes.en.md) through IR 26 and VM 21. Version 0.13.0 extends support through IR 71 and VM 64, and the v0.14.0 development build through IR 76 and VM 69. [Lean output](../design/lean-verification.en.md) remains experimental.

`emit-lir` displays Native LIR with an explicit target and optional `--ssa`. See [LIR observation and validation](../design/lir-observation.en.md). `run-lir` is deferred; independent execution covers HIR, MIR, SSA, and Bytecode.

## Inspect code generators

`cerune backends` lists C, LLVM, QBE and WAT formats, extensions, targets and example tools. For example, writing QBE IL only needs a compiler built with the QBE generator.

```sh
cerune backends --json
cerune emit-qbe examples/hello.ceru --target x86_64-unknown-linux-gnu -o hello.ssa
```

In `cerune-backends-v1`, `implemented` reports whether this build includes the generator and `can_emit` reports command availability. Generation checks the actual input and target. The list reads compiled data only.

The tools appear in the order you would use them after emission. Each tool's role appears in parentheses in the text output and in `tools[].role` in JSON. Each `ci_version` is an example from CI.

| Generator | Tool | `role` | Step |
| --- | --- | --- | --- |
| C | `cc` | `compile/link` | Compile C source and link an executable |
| LLVM | `clang` | `compile/link` | Compile LLVM IR and link an executable |
| QBE | `qbe` | `lower` | Translate QBE IL to assembly |
| QBE | `clang` | `assemble/link` | Assemble the generated code and link an executable |
| WAT | `wat2wasm` | `assemble` | Convert WebAssembly text to binary |
| WAT | `node` | `run` | Run the WebAssembly module through a JavaScript host |

For `link` and `run`, `unchecked` means the step still needs testing on your machine. The WAT example lists `link` as `not-applicable` because the host loads the converted module directly.

See [how to select generators](../design/architecture.en.md#selecting-code-generators) and [how to obtain QBE](../../.github/vendor/qbe/README.en.md).

## Save observations together

`observe` saves full sources, HIR, MIR, annotated assembly and `manifest.json` in one compilation. Specify the target with `--target` and a new directory with `-o`. Both heap limits are available. The compiler stops before program execution, external tools or linking.

Repeat `--emit` to add `bytecode`, `c`, `llvm`, `qbe`, `wat` or `asm`. For example, `--emit bytecode --emit llvm` saves bytecode with an instruction-to-source map and both plain and annotated LLVM IR. Missing, duplicate or unknown names are errors.

To include `program.o`, choose one of the following options. The object reflects your choice of `--ssa`, `--pass` and `--reuse-registers`.

| Option | Files added to the base observation |
| --- | --- |
| `--emit obj` | Plain object file |
| `--emit obj-origins` | Object file with origin symbols |
| `--object` | Object file with origin symbols, LIR, machine listing, origin records and object map |

In a Cerune checkout, save local runs under the Git-ignored `target/` directory. Create `target/` first, then choose a fresh name such as `-o target/observe-demo` for each run. See [saved files and sharing checks](../design/observation-bundle.en.md).

## Call depth

Normal execution, generated routes, and Native build accept `--call-depth-limit N`: default 128, public range 1–128. A call at the limit is allowed; the next source-function entry stops after left-to-right argument evaluation.

| Operation | Configuration |
| --- | --- |
| run / run-ir / run-mir (including SSA) / run-vm | Pass the same limit alongside I/O and program arguments. runtime-v1 diagnostic mode emits complete call-v1 records for depth failures |
| emit-c / emit-llvm / emit-qbe / emit-wat | Retain the limit and checks in generated artifacts. LLVM/QBE require an explicit target even for scalar-only programs |
| emit-lir / emit-asm / emit-obj / build native | Generate from the same limited LIR. LIR records the value; ASM/Object retain checks and the diagnostic limit. Build manifests record call_depth_limit |
| observe | Record the limit in the manifest and apply it to Native and any selected C, LLVM, QBE and WAT outputs. Bytecode takes its limit at execution time |
| release native | Preserve the build setting unchanged. Older builds without a recorded limit remain unchanged; the release field is null (unknown) |
| check / fmt / emit-sources / emit-ir / emit-mir / emit-bytecode | Reject this execution setting; source, common IR, and bytecode representations do not embed it |

**1–128 is the public semantic configuration range, not a physical stack/memory safety guarantee.** Large locals, aggregates, and generated helpers consume physical resources. Detected allocation failures remain allocation-failed; OS/engine stack exhaustion remains a separate failure and is never relabeled depth-limit. General physical exhaustion is not guaranteed to produce a common diagnostic. Range extensions require a separate change based on validation across routes.

[Recursion and call storage](../design/recursion.en.md) documents APIs, compatibility changes, and physical resource limits.

## Subprocess connections

Run commands accept `--process-config <JSON file>` to explicitly register Windows/Linux targets, environments, working directories, and limits. Omission leaves the connection unconfigured. Invalid configuration fails before execution; child failures and nonzero exits return values. Tokens after `--` remain program arguments. See the [contract and configuration example](../design/subprocess-cli.en.md).

## Replay clock readings

`cerune run examples/time/elapsed.ceru --clock-samples-ns 0,19` returns 0 and then 19 ns. This also works with `run-ir`, `run-mir` (including SSA), `run-vm` and the [WAT host](../../experiments/wat_host/README.en.md). Version 0.13.0 also accepts the same sequence with `run-image`. The default is a live clock.

Use `program --cerune-runtime-v1 --clock-samples-ns 0,19 --` for a compiled program. Arguments after `--` reach the program. For LLVM, QBE, ASM and Object programs that read the clock, link the C11 file from `cerune emit-clock-runtime`. Pass `--with-trace` to this command too when instrumenting a program. The file then supplies both the clock and tracing. [Build and run](../../experiments/timing/README.en.md)

Supply 1 to 10,000 nondecreasing decimal `u64` readings starting at zero. Reading past the last value stops at the call site with `clock-samples-exhausted`. [Live timing example](../../experiments/timing/README.en.md)

## Commands

Use `cerune --help` to check the installed version. Replace values in `<…>`. Items in `[…]` are optional.

### Install and verify

See [Getting started](../getting-started.en.md) for the Windows x64 installer and steps for each OS.

On Linux and macOS, extract the [kit](../distribution/compiler/README.en.md) containing the CLI and GUI, then use its `cerune` command to install for the current user.

```text
cerune install --user [--path]
cerune uninstall --user
```

`./cerune-kit/cerune install --user --path` installs the kit in `$HOME/.local/share/cerune` and adds a `PATH` entry to your Bash or Zsh startup files. Open a new terminal to use `cerune` and `cerune-gui`. If you omit `--path`, run `$HOME/.local/share/cerune/bin/cerune`. The `uninstall --user` command removes this installation and the `PATH` entry it added.

On all platforms, use the following form to install the kit in a new directory. Run `doctor` with the installed `cerune` to check the SHA-256 hashes in `cerune-kit.json` and list the installed components.

```text
cerune install <new-directory> [--without-gui] [--without-process-runtime]
cerune doctor
```

### Check and run a file

```text
cerune lsp
cerune repl
cerune repl syntax show
cerune repl syntax set [--let optional|required|forbidden] [--infer optional|required|forbidden] [--blocks either|braces|indent] [--conditions either|parenthesized|bare] [--function-bodies either|block|expression]
cerune repl syntax reset
cerune debug-trace <trace.jsonl> [--event <number> | --dap]
cerune check <file>
cerune fmt <file> [--let preserve|show|hide] [--infer preserve|show|hide] [--blocks preserve|braces|indent] [--conditions preserve|parenthesized|bare] [--function-bodies preserve|block|expression] [--check | --write | -o <file>]
cerune run <file> [--trace <new-file> [--trace-db] [--trace-tcp]] [--db-config <json>] [--tcp-config <json>] [--ffi-config <json>] [--trace-event-limit <count>] [--trace-byte-limit <bytes>] [--file-root <directory>] [--process-config <json>] [--diagnostic-format runtime-v1] [-- <arguments...>]
cerune run-ir <file> [--trace <new-file> [--trace-db] [--trace-tcp]] [--db-config <json>] [--tcp-config <json>] [--ffi-config <json>] [--trace-event-limit <count>] [--trace-byte-limit <bytes>] [--file-root <directory>] [--process-config <json>] [--diagnostic-format runtime-v1] [-- <arguments...>]
cerune run-mir <file> [--ssa [--pass <name>]] [--db-config <json>] [--tcp-config <json>] [--ffi-config <json>] [--trace <new-file> [--trace-db] [--trace-tcp]] [--trace-event-limit <count>] [--trace-byte-limit <bytes>] [--file-root <directory>] [--process-config <json>] [--diagnostic-format runtime-v1] [-- <arguments...>]
cerune run-vm <file> [--db-config <json>] [--tcp-config <json>] [--ffi-config <json>] [--trace <new-file> [--trace-db] [--trace-tcp]] [--trace-event-limit <count>] [--trace-byte-limit <bytes>] [--file-root <directory>] [--process-config <json>] [--diagnostic-format runtime-v1] [-- <arguments...>]
cerune --version
cerune digest (--stdin | --compiler)
```

Arguments after the first `--` go to the program. Use `--file-root` for files, `--db-config` for [SQLite](../design/sqlite.en.md) and `--tcp-config` for [TCP](../design/tcp-client.en.md). SQLite requires Cerune built with the `sqlite` feature.

For [TLS and HTTPS GET](../design/secure-clients.en.md), enable the `tls` feature on the runtime and supply v3 settings with `--tcp-config`.

`--ffi-config` registers trusted C libraries and their function signatures. See [calls and traces](../design/c-ffi.en.md) for `extern "C"` and `std:ffi`.

### Set up and run a project

The [counter guide](../design/project-core.en.md) covers target names, source read permissions and saved grants.

For an [existing application](../design/project-core.en.md#register-an-existing-application), pass options to `project run` in this order. Start with `<name> --manifest <path> --allow-read <directory>`, then select the route and any SHA-256 checks. Supply runtime inputs such as `--file-root` or `--process-config` next. Everything after `--` goes to the application.

Use `--route` with `hir` (default), `mir`, `ssa`, `vm` or a pass name such as `ssa-sccp-v1`. [Replay clock readings](../design/project-core.en.md#replay-the-same-readings-before-and-after-optimization) to compare output and stop locations before and after optimization.

```text
cerune project plan <name> --manifest <path> [--route <route>] [--json]
cerune project grant create <name> --manifest <path> --target <app> --route <route> --allow-read <directory> --file-root <directory> --permissions-sha256 <digest> --valid-for <seconds>
cerune project grant <show|revoke> <name>
cerune project run <name> --manifest <path> --allow-read <project-directory> [--route <route>] [--source-sha256 <digest>] [--dependency-lock-sha256 <digest>] [--permissions-sha256 <digest> | --saved-grant <name>] [run options] [-- <arguments...>]
cerune project init <new-directory>
cerune project lsp <name> --manifest <path> --allow-read <project-directory>
cerune project graph <name> --manifest <path> --allow-read <project-directory> [--json]
cerune project list --manifest <path> [--json]
cerune project fmt <relative-source> --manifest <path> --allow-read <project-directory> [--check | --write]
cerune project check --manifest <path> --allow-read <project-directory> [--sources] [--json]
```

To [call C from an application](../../examples/ffi/README.en.md), declare the names in `ffi-targets` and pass `--permissions-sha256` and `--ffi-config` to `project run`.

### Package and retrieve libraries

```text
cerune project fetch (--allow-git <https-url> | --mirror <repository> --url <https-url>) [--subdir <directory>] --rev <commit> --git <git-path> -o <new-tar>
cerune project fetch --allow-registry <https-catalog-url> --package <name> --require <range> --curl <curl-path> [--ca-file <pem>] -o <new-package>
cerune project catalog --allow-read <package-directory> -o <new-catalog> <relative-package-file>...
cerune project pack --manifest <path> --allow-read <project-directory> -o <new-file>
cerune project lock --manifest <path> --allow-read <project-directory> -o <new-file>
cerune project lock --manifest <path> --allow-read <project-directory> (--check | --diff) [--json]
```

### Test, build and distribute

`project test` runs registered cases. In addition to the `--case <name>` and `--route <route>` filters in v0.12.0, v0.13.0 accepts `--target <name>` to select a registered target.

Review the selection with `project test preview`. Use `--plan-sha256` to check the declarations of the entire suite before execution. For names beginning with `-`, use `--case=-edge` or `--target=-demo`. See [registering tests](../design/project-core.en.md#add-tests-to-an-existing-project) and [previewing a selection](../design/project-core.en.md#preview-a-selection).

In `Cerune.test.toml`, choose one of `stdout`, `stdout_lines` or `stdout_file` under `[tests.<case>.expect]` to specify expected output. See [multiple lines of expected output](../design/project-core.en.md#specify-multiple-lines-of-expected-output) for examples with LF and with no final newline. The `expect.stdout` field in `project test plan --json` includes the full expected text, including the contents of any specified output file.

The `[native build options]` in `project build native` accept the same library options as `build native`. Supply the static libraries for the operations the program uses, such as subprocesses, SQLite or TCP.

```text
cerune project test --manifest <path> --tests <path> --allow-read <project-directory> [--target <name> | --target=<name>] [--case <name> | --case=<name>] [--route <route>] [--plan-sha256 <digest>] [--json]
cerune project test preview --manifest <path> --tests <path> [--target <name> | --target=<name>] [--case <name> | --case=<name>] [--route <route>] [--json]
cerune project matrix <plan|run> --manifest <path> --tests <path> --matrix <path> [--allow-read <project-directory> [--plan-sha256 <digest>]] [--json]
cerune project test <list|plan> --manifest <path> --tests <path> [--json]
cerune project release plan --manifest <path> --tests <path> --release <path> --target <triple> [--json]
cerune project release verify --manifest <path> --tests <path> --release <path> --target <triple> --allow-read <project-directory> --build <directory> --receipt <new-file> [--json]
cerune project release package --receipt <candidate.json> --build <directory> --archive <new-file.tar.gz> [--json]
cerune project build (ir|vm) <name> --manifest <path> [--source-sha256 <digest>] [--dependency-lock-sha256 <digest>] --allow-read <project-directory> --include-sources -o <new-file> [--call-depth-limit <1..128>] [--string-heap-limit <bytes>] [--array-heap-limit <bytes>]
cerune project build native <name> --manifest <path> [--profile <name>] [--source-sha256 <digest>] [--dependency-lock-sha256 <digest>] (--plan | --allow-read <project-directory>) --target <triple> --linker <clang-path> -o <new-directory> [native build options]
cerune build (ir|vm) <file> --include-sources -o <new-file> [--call-depth-limit <1..128>] [--string-heap-limit <bytes>] [--array-heap-limit <bytes>]
cerune build (ir|vm) --source-stdin --include-sources --stdout [--call-depth-limit <1..128>] [--string-heap-limit <bytes>] [--array-heap-limit <bytes>]
cerune inspect-image (ir|vm) (<file>|--image-stdin) [--json]
cerune release (ir|vm) <image-file> --include-sources -o <new-directory> [--manifest <path> --target <app>]
cerune inspect-release (ir|vm) <directory> [--manifest <path> --target <app>] [--release-sha256 <digest>] [--json]
cerune run-image (ir|vm) (<file> [--allow-stdin] [--manifest <path> --target <app> --permissions-sha256 <digest> [--file-root <directory>] [--process-config <json>]]|--image-stdin) [--clock-samples-ns <0,...>] [--trace <new-file>] [--diagnostic-format runtime-v1] [--argument-count-limit <count>] [--argument-byte-limit <bytes>] [-- <arguments...>]
cerune build native <file> --target <triple> --linker <clang-path> -o <new-directory> [--process-runtime <archive>] [--db-runtime <archive>] [--tcp-runtime <archive>] [--ssa] [--include-sources]
cerune release native <build-directory> -o <new-directory>
```

### Inspect intermediate stages and generate code

```text
cerune emit-sources <file> [-o <sources.json>]
cerune emit-ir <file> [-o <output.ceir>]
cerune emit-c <file> [--with-trace] [--target <triple>] [-o <output.c>]
cerune emit-clock-runtime [--with-trace] [-o <runtime.c>]
cerune emit-trace-runtime [-o <runtime.c>]
cerune emit-llvm <file> [--with-trace] --target <triple> [--annotate-origins] [-o <output.ll>]
cerune emit-wat <file> [--with-trace] [-o <output.wat>]
cerune emit-wat-library <file> --export <name> [--export <name> ...] [--include-sources] -o <new-directory>
cerune emit-qbe <file> [--with-trace] --target <triple> [-o <output.ssa>]
cerune emit-lir <file> [--ssa] --target <triple> [-o <output.lir.txt>]
cerune emit-asm <file> [--with-trace] [--ssa] [--reuse-registers] [--target <triple>] [--annotate-origins] [-o <output.s>]
cerune emit-obj <file> [--with-trace] [--ssa] [--reuse-registers] --target <triple> [--annotate-origins] -o <output.o>
cerune observe <file> [--ssa [--pass <name>]] [--emit <name>]... [--reuse-registers] [--lir] [--object] --target <triple> -o <new-directory>
cerune emit-mir <file> [--ssa [--pass <name>]] [-o <output.txt>]
cerune emit-bytecode <file> [-o <output.cebc>]
```

### Parallel computation

Use `--ssa --pass <name>` to select one transformation. Plain `--ssa` keeps the original SSA.

- `ssa-const-fold-v1` [Local constant folding](../design/ssa-constant-folding.en.md)
- `ssa-copy-elim-v1` [Integer and boolean copy elimination](../design/ssa-copy-elimination.en.md)
- `ssa-sccp-v1` [Conditional constant propagation and branch simplification](../design/ssa-sccp.en.md)
- `ssa-licm-v1` [Loop-invariant code motion](../design/ssa-licm.en.md) for loops in `run-mir` or Native code.

For `emit-asm`, `emit-obj` and `observe`, select [register reuse](../design/native-encoder.en.md) with `--reuse-registers`.

The following commands select a function from SSA. [Column inputs and SIMD and GPU comparisons](../design/compute.en.md)

```text
cerune emit-wgsl <file> --function <name> [-o <shader.wgsl>] [--ssa --pass <name>]
cerune compute <file> --function <name> --input <columns.json> [--backend cpu|gpu|compare|simd|compare-simd] [--workers <1..64>] [--gpu-api vulkan|dx12|metal --gpu-device hardware|software] [--atol <n>] [--rtol <n>] [--ssa --pass <name>] [--observe <new-directory>]
```

## Run a saved program

`inspect-image` validates the file and lists [bundled sources and operations](../design/owned-routes.en.md#inspect-instructions-and-sources-before-running) without starting the program. Output uses tabs by default. Pass `--json` for `cerune-image-inspection-v1` or `--image-stdin` to read the image from a pipe or redirected file. An invalid format or reference yields a diagnostic on stderr and exit code 1.

`release ir` and `release vm` write the source-bearing image and its inventory into a new directory. Use `inspect-release` to verify the files. See [Packaging and inspecting a release](../design/owned-routes.en.md#distribute-a-saved-program) for commands.

Build the [sum example](../../experiments/images/triangular.ceru) with `cerune build vm experiments/images/triangular.ceru --include-sources -o sum.vm.json`. Running `cerune run-image vm sum.vm.json` prints 0 and 55. Substitute `ir` for `vm` in both commands to try IR. **The file includes the full source text.** This feature covers [small calculations](../design/owned-routes.en.md) using integers, floating-point numbers, Booleans, string concatenation, fixed and dynamic arrays of up to eight dimensions, [record copies and updates](../../examples/packet_counter.ceru), [field defaults](../../examples/product_update_order.ceru) and [enums with guarded matches](../../examples/match_guards.ceru).

File and stdin builds can also save the [bundled `std:option` example](../../experiments/images/optional_byte.ceru). Loading checks the bundled name, version and text. For relative paths follow the [registered application example](../design/owned-routes.en.md#locate-an-error-in-a-saved-application). The input file or stdin can contain up to 32 KiB. For a file or stdin, `build` reads at most 32,769 bytes and checks UTF-8 if the input fits. See [image formats and limits](../design/owned-routes.en.md#when-bundled-modules-take-the-total-over-32-kib).

In a POSIX shell, try the [array example](../../experiments/images/display.ceru) with the pipeline below. The source limit counts UTF-8 bytes. Its output includes the full source, so redirect `--stdout` to a file or pipe. Verification tools should check the build exit status and stderr before forwarding a successful image ([up to 8 MiB depending on the image format](../design/owned-routes.en.md#which-format-stores-65-print-statements)) to the next process. The loaded program has no stdin connection.

```sh
cerune build vm --source-stdin --include-sources --stdout < experiments/images/display.ceru |
  cerune run-image vm --image-stdin
```

`cerune run-image ir seed.ir.json -- 1337 3` passes two arguments to the [saved number sequence](../design/owned-routes.en.md#pass-arguments-to-a-saved-program). Use `--argument-count-limit` and `--argument-byte-limit` before `--` to set limits for this run.

To let the program read lines, load the image from a file with `cerune run-image vm lines.vm.json --allow-stdin`. Try the [two-line example](../design/owned-routes.en.md#pass-lines-to-a-saved-program) with and without the flag.

Cerune also saves [programs containing `flush();`](../design/owned-routes.en.md#send-a-reply-before-waiting-for-input). Use it to send a reply before reading the next line.

For [multi-file applications](../design/owned-routes.en.md#save-a-multi-file-application), `project build` accepts up to 64 files including the entry, dependencies and bundled modules. A single user file can contain up to 32 KiB. With at least two user files, the limits are 64 KiB each and 192 KiB combined.

Bundled standard modules can contain up to 32 KiB each and 64 KiB combined. The loader checks each module's name, version and text. File access and child processes require permissions supplied at launch.

Run the [distance example](../../examples/ffi/hypot.ceru) from source with an [FFI configuration](../design/c-ffi.en.md). If saving an IR or VM image reports `images do not support extern "C" declarations`, check for `extern "C"` declarations in the entry file and imported modules.

`build vm` and `project build vm` count VM instructions and storage slots for parameters, locals and temporary values per function. If either count exceeds the image format's limit, the CLI reports the function name (`entry` for top-level code), counts and limits. For example, if you see `function "summarize" has 257 slots (limit 256)`, move some of the work in `summarize` into a smaller function.

Read the table from the top and use the first matching row. Start at `attempt` for v0.13.0 and at the first row for the v0.14.0 development build. A `const fn` builds an array of integers in the [packet size example](../../examples/packet_sizes.ceru) (IR 65 and VM 58) and an array of strings in the [packet label example](../../experiments/images/packet_labels.ceru) (IR 67 and VM 60). The [temperature example](../../experiments/images/packet_record.ceru) uses a record to hold both a label and an array of readings, so the compiler selects IR 68 and VM 61.

| Feature | IR | VM |
| --- | --- | --- |
| [An `invoke` has a single target for its function type, and that target captures no values](../design/owned-routes.en.md#when-there-is-one-target) (development build) | 76 | 69 |
| [Function values with borrowed inputs or a specialization with a `Record` constraint](../design/owned-routes.en.md#saving-function-values-with-borrowed-inputs) (development build) | 75 | 68 |
| [Take a function as a value with explicit type or length arguments, as in `fn id::<u8>`](../design/owned-routes.en.md#save-a-function-value-with-explicit-generic-arguments) (development build) | 74 | 67 |
| [Borrow a named record](../design/owned-routes.en.md#borrow-a-named-record) (development build) | 73 | 66 |
| [Borrow a fixed array field](../design/owned-routes.en.md#borrow-a-fixed-array-field) (development build) | 72 | 65 |
| [Use `attempt` to read a calculation result or an array element](../design/owned-routes.en.md#recover-from-division-by-zero-and-continue) | 71 | 64 |
| Call a function value with `invoke`, as in the examples with [a captured threshold](../../examples/thresholds.ceru) or [two targets](../../examples/visit_lines.ceru) | 70 | 63 |
| [A `const fn` uses an enum, including one in an array or record](../design/owned-routes.en.md#count-the-missing-bytes-in-a-packet) | 69 | 62 |
| [A `const fn` uses a record declared with `type` in a parameter, result or expression](../design/owned-routes.en.md#reload-a-packet-of-temperature-readings) | 68 | 61 |
| [A `const fn` uses a string or a fixed array of strings in a parameter, result or expression](../design/owned-routes.en.md#reload-an-array-of-packet-labels) | 67 | 60 |
| [A constant initializer passes an integer selected by `match` to a `const fn`](../design/owned-routes.en.md#pass-the-selected-integer-to-a-constant-function) | 66 | 59 |
| [A `const fn` declaration](../design/owned-routes.en.md#rechecking-a-table-computed-with-functions) | 65 | 58 |
| [An `if` expression or an array, tuple, record or enum comparison (`==`, `!=`) in a constant initializer](../design/owned-routes.en.md#load-comparisons-and-branches-in-constants) | 64 | 57 |
| [A tuple such as `(1, true)`](../design/owned-routes.en.md#save-and-run-a-tuple) | 63 | 56 |
| [An `if` expression evaluated at runtime](../../examples/value_selection.ceru) | 62 | 55 |
| [Read a child’s first line with `std:process::session`](../design/owned-routes.en.md#check-child-startup-in-a-saved-application) | 59 | 52 |
| [Clock reads in a saved application](../design/owned-routes.en.md#replay-clock-readings-in-a-saved-application) | 57 | 50 |
| [Constant expressions using strings, booleans, floats, records or enum values](../design/owned-routes.en.md#check-the-original-settings-after-editing-a-copy) | 56 | 49 |
| An `i64` constant selected by an enum `match` ([supported expressions](../design/owned-routes.en.md#trace-a-length-back-to-its-constant)) | 54 | 48 |
| Conversions involving floats, including those in `std:num::float` | 53 | 47 |
| One-dimensional integer array constants or a fixed dimension with 65 to 128 entries | 52 | 46 |
| Bundled modules totaling over 32 KiB | 51 | 45 |
| Only the IR 35 JSON exceeds 1 MiB and fits in 2 MiB, as in the [packet reader](../design/owned-routes.en.md#decode-a-selected-range-of-bytes) | 55 | 30 (1 MiB limit) |

Cerune can save 1 to 16 targets for each function type used with `invoke`. Count each function definition used as a value of that type once across the program. The function type includes the parameter types in order, whether each parameter is passed by value or borrowed, and the return type. A function can take zero arguments or a mix of argument types and can return a value or `void`. If any `invoke` meets the first row’s condition, the development build uses IR 76 and VM 69 for the whole image.

In the [sort by name example](../../examples/symbol_order.ceru), `sort::stable_indices_by` takes a comparison function of type `fn(Symbol, Symbol) -> bool`. Its only target, `fn by_name`, captures no values. Check the `format_version` row in `inspect-image`. Version 0.13.0 saves IR 70 and VM 63, and the v0.14.0 development build saves IR 76 and VM 69. Both `run-image` commands print the two `"add"` entries in their original order, line 7 followed by line 12.

```sh
cerune build ir examples/symbol_order.ceru --include-sources -o symbol_order.ir.json
cerune inspect-image ir symbol_order.ir.json
cerune run-image ir symbol_order.ir.json
cerune build vm examples/symbol_order.ceru --include-sources -o symbol_order.vm.json
cerune inspect-image vm symbol_order.vm.json
cerune run-image vm symbol_order.vm.json
```

To capture numbers, booleans or strings in an anonymous function, list each variable by name and type in `[]`. Each function definition counts as one target even when it captures different values. Replace every occurrence of `symbol_order` in the commands above with `thresholds` or `visit_lines` to try these examples. Both v0.13.0 and the v0.14.0 development build save these two examples as IR 70 and VM 63.

- In the [readings example](../../examples/thresholds.ceru), `above(18)` and `above(22)` use the same anonymous function with different thresholds. The program prints the number of readings above each threshold, `4` followed by `2`.
- In the [line printing example](../../examples/visit_lines.ceru), `fn(i64, string) -> void` has two targets. `plain` prints each line as text. `numbered` includes the captured file name and the line number, printing `("ops.txt", 2, "")` for the blank line.

With the v0.14.0 development build, replace every occurrence of `symbol_order` with `symbol_keys_by_type` to try the [declaration lookup example](../../examples/symbol_keys_by_type.ceru). For `Import`, `Header` and `Constant`, `lookup` receives `fn import_key`, `fn key::<Header>` and `fn key::<Constant>` respectively. It calls each with `invoke(key_of, row)`. Each function type has one target that captures no values, so `format_version` shows IR 76 and VM 69.

Replace the name with `borrowed_operations` to save the [parcel manifest](../../examples/borrowed_operations.ceru) as IR 75 and VM 68. Two functions borrow each shipment’s parcel list. One counts the parcels and the other totals their weight. For `fn(borrow Batch<i64>) -> i64`, the targets are `fn count::<i64>` and `fn sum_weights`.

Cerune v0.13.0 saves programs that use `attempt` from `std:runtime` with binary integer operations, unary negation (`-n`) and boolean expressions in IR 71 and VM 64. The [examples](../design/owned-routes.en.md#recover-from-division-by-zero-and-continue) also cover function calls, conditions and loops.

Replace every `symbol_order` in the commands above with `runtime_capture` to try the [division example](../../examples/runtime_capture.ceru). Both formats print `4`, `division-by-zero` and `continued`, each on its own line. Run `cerune inspect-image vm runtime_capture.vm.json` to see `64` in the `format_version` row.

In the [integer conversion example](../../examples/runtime_conversion.ceru), `convert<u8>(value)` accepts `0` and `255` and reports `-1` and `256` as out of range. You can also save [array reads](../../examples/runtime_index.ceru) and [floating-point to integer conversions](../design/owned-routes.en.md#convert-floating-point-values-to-integers) inside `attempt`.

The v0.14.0 development build saves and replays all nine `attempt` examples in IR 71 and VM 64. In addition to the six examples supported in v0.13.0, you can now [convert to `f32`](../design/owned-routes.en.md#which-values-keep-their-precision), [read a borrowed range](../design/owned-routes.en.md#check-the-length-of-a-borrowed-range-before-reading) and [write to a row and column](../design/owned-routes.en.md#check-the-row-and-column-before-writing). Use the development build for both `build` and `run-image` on these three examples.

Save the packet example with `cerune build vm examples/packet_sizes.ceru --include-sources -o packet.vm.json`. Run `cerune inspect-image vm packet.vm.json` and look for `58` in the `format_version` row.

Each `constant_evaluation` row gives the constant ID followed by the instruction count for its initializer, separated by tabs. For ID `2`, run `cerune emit-ir examples/packet_sizes.ceru` on the same source and compare the count with `evaluation steps=` under `const %TABLE@2`. With `--json`, look for `id` and `evaluation_steps` in the `constant_evaluations` array. Both IR and VM reports list only constants with recorded counts, in declaration order. When there are none, the report omits these rows and the JSON field.

The compiler measures the IR and VM JSON independently. Above 2 MiB, IR 43 becomes IR 58 and VM 37 becomes VM 51. In the [Symnexa example](../design/owned-routes.en.md#when-ir-43-or-vm-37-exceeds-2-mib), only the IR exceeds 2 MiB, so the compiler writes IR 58 and VM 37.

When the compiler tries IR 46 or VM 40 and the function count or an ID exceeds the limit, it uses IR 50 or VM 44 respectively. If the functions and IDs fit but the JSON exceeds 2 MiB, it uses IR 49 or VM 43. IR 60 applies at 4,097 functions, a NodeId of 131,072 or a BindingId of 32,768. VM 53 uses the same function and NodeId thresholds, counting IDs on instructions and constants.

Generated helpers can trigger IR 60 and VM 53 even for small sources. For example, a program using operations supported by IR 43 and VM 37 switches at 2,049 functions. See [function and ID limits](../design/owned-routes.en.md#when-function-counts-or-ids-grow).

IR 47–54, 56–76 and VM 41–69 allow up to 8 MiB of JSON. If IR 60 exceeds that limit, the compiler tries IR 61. If VM 53 exceeds it, the compiler tries VM 54. Both formats [store column names once per image](../design/owned-routes.en.md#when-ir-60-or-vm-53-exceeds-8-mib). If the result still exceeds 8 MiB, the build stops with `image too large`. Use a compiler that reads the selected format for replay.

For an oversized file, the CLI reports its ID, name, byte count and limit after `source too large`. It lists the first such file and any totals over their limits. For example, `bundled modules total 65537 bytes (limit 65536)` means the bundled standard modules exceed their combined limit by one byte.

To [grant file access](../design/owned-routes.en.md#grant-file-access-to-a-saved-application), choose a trusted image file. Select the app with `--manifest` and `--target`. Pass the digest of the permissions file you reviewed in `project plan` with `--permissions-sha256` and choose the working directory with `--file-root`. If you omit all four options, the first file operation stops with `unconfigured`.

To [run a child process](../design/owned-routes.en.md#run-a-child-process-from-a-saved-application), pass `--process-config <json>` with the same manifest, target and digest. Supply at least one of `--file-root` and `--process-config`. You can use both.

Formats IR 48, 51–54, 56–57, 59–76 and VM 42, 45–50, 52–69 accept the same options for [asynchronous child processes](../design/owned-routes.en.md#keep-the-screen-responsive-while-git-runs). With `--trace`, check ticket IDs and state changes. The `received` field of `session.wait_line` gives the notification size in bytes.

## Run programs at the prompt

The v0.14.0 development compiler starts `cerune repl` in Freeform mode on first use. Freeform accepts any combination of spellings allowed by the grammar. Run `cerune repl syntax show` in your shell to check the [current settings](#choose-spellings-for-the-prompt).

Start `cerune repl` in Freeform mode and enter the lines below. The program prints `7` when you submit it with `:run`.

```text
mut x: = 0;
if x == 0:
    if false {
        x = 42;
    }

    // x is still 0 here.
    else {
        x = 7;
    }
print(x);
:run
:quit
```

Press Enter to add a line. You can continue after `}`, blank lines or comments. Here `else` belongs to the inner `if false`. Try [changing the indentation to attach it to the outer condition](../design/syntax-profile.en.md#continuing-an-if-with-else-at-the-prompt).

| Input | Action |
| --- | --- |
| `:run` on its own line | Run the current program once, then start a new program. |
| `:reset` on its own line | Clear the current program and keep the spelling settings. |
| `:quit` on its own line | Discard the current program and exit. |
| End of input (EOF) | Run any remaining program once and exit. |

On a terminal, `cerune>` marks the first line and `...` marks subsequent lines. Define variables and functions in each program. Use `print` to show results. Diagnostics count lines from the start of the current program. Commands inside block comments remain part of the comment.

Each program accepts up to 1 MiB of UTF-8 including line endings. Imports can use bundled standard modules. The running program starts with stdin at EOF and zero arguments. File, process, database, TCP and FFI connections are unconfigured.

With input from a pipe or file, the CLI omits prompts, sends program output to stdout and diagnostics to stderr, and continues after an error in a submitted program. A piped or redirected session exits with status 0 when all programs succeed and 1 if any fail.

### Choose spellings for the prompt

Run `cerune repl syntax show` in your shell to see all five [Syntax Profile](../design/syntax-profile.en.md) settings. On first use, the output is as follows.

```toml
[syntax]
let = "optional"
infer = "optional"
blocks = "either"
conditions = "either"
function_bodies = "either"
```

To use the same spellings in a project, copy the five settings into the `[syntax]` table of `Cerune.toml`. You can pass one to five options to `cerune repl syntax set`. It updates just those options for your REPL sessions. Before trying the example, keep a copy of the `show` output so you can restore the previous values with `set`.

```sh
cerune repl syntax set --let required --infer forbidden --blocks indent --conditions bare --function-bodies expression
cerune repl
```

With these settings, write the return value after `=>`, start the declaration with `let` and omit `infer`. Leave off the parentheses around the whole condition and indent the body of the `if`. This program prints `7` both with these settings and in Freeform mode.

```text
fn next(n: i64) -> i64 => n + 1;
let value: = next(6);
if value > 0:
    print(value);
:run
:quit
```

Back in your shell, run `cerune repl syntax set --blocks either` to allow both braces and indentation while keeping the other four settings. The default is `optional` for `let` and `infer`, and `either` for the other three options. The `--function-bodies` option appears as `function_bodies` in the output.

The `set` command creates the settings file automatically. `cerune repl` reads it once at startup and checks each program when you enter `:run` or reach the end of input.

| OS | Settings file |
| --- | --- |
| Windows | `%LOCALAPPDATA%\cerune\repl-syntax.toml` |
| macOS and Linux | `$XDG_CONFIG_HOME/cerune/repl-syntax.toml` if `XDG_CONFIG_HOME` is an absolute path. Otherwise, `$HOME/.config/cerune/repl-syntax.toml`. |

Run `cerune repl syntax reset` in your shell to restore all five Freeform defaults. Invalid settings or a file larger than 4,096 bytes cause an error before any input runs. Keep a copy of any settings you want to restore, use `reset` to remove the file, then reapply the settings with `set`.

## Run source from standard input

```sh
cerune digest --compiler
cerune digest --stdin < example.ceru
cerune run-vm --source-stdin --diagnostic-format runtime-v1 < example.ceru
```

The first two commands print SHA-256 for the compiler file and every byte of stdin. The third runs the source. These examples use a POSIX shell. On Windows use a pipe or file that preserves the bytes. For comparisons, retain the reviewed bytes and send a copy to each invocation.

Replace the filename with `--source-stdin` in `run`, `run-ir`, `run-mir` (including `--ssa`) or `run-vm`. The compiler reads through EOF, accepts up to 1 MiB of UTF-8 and resolves only bundled standard modules in memory. Line input starts at EOF. File, subprocess, database, TCP and FFI connection options are rejected at startup. Protect operator-selected trace files and diagnostics according to the sensitivity of the input.

## Native release

`release native <build-directory> -o <new-directory>` preserves the executable and all prescribed build records, adding direct runtime requirements, SHA-256 and bilingual usage guides. It starts no external tools or programs. Target, SSA, limits and source inclusion come from the saved build and cannot be changed by release. Reject existing destinations and output inside the input.

[Contract, limits and failures](../design/native-release.en.md) · [Example](../../examples/build_native/README.en.md). The initial format is a directory requiring the target system runtime; archives, installers, bundled dependencies and certified deployment compatibility are outside this change.

## Native build

`build native` links a self-generated Object through an explicitly selected Clang driver. The output directory contains `program` (Linux) or `program.exe` (Windows), unoptimized HIR/MIR, selected LIR/instructions/Object, origins and link logs. It does not run the result.

The route, `--target`, `--linker` and `-o` are required. Use an actual driver path; no PATH search or implicit host target. Reject existing output and require its parent directory. `--ssa` retains baseline MIR; `--include-sources` adds exact source contents. `--link-timeout-seconds` is 1–3600 (default 60) for each tool phase. The four existing heap/argument limits are supported; program arguments after `--` are not.

A failed link retains records with failed status. Generation failure creates no output directory. A successful build is not proof of executability on the host or portability to another OS/runtime version. [Contract](../design/native-build.en.md) · [Example](../../examples/build_native/README.en.md).

## Source formatting

Standalone `cerune fmt <file>` reads one file's syntax and prints the result to stdout. It uses four spaces and LF, retaining comments, literal spellings and import order. Use `project check` to check types and dependencies.

| Selection | Behavior |
| --- | --- |
| `--let preserve` / `show` / `hide` | Keep, insert or omit the declaration prefix |
| `--infer preserve` / `show` / `hide` | Keep, insert or omit the inference keyword. Explicit types and identifiers named `infer` stay intact |
| `--blocks preserve` / `braces` / `indent` | Keep each block’s spelling, use braces, or indent after `:`. Applies to nonempty blocks of named functions, `if` statement branches, loops and the `else` clause of a `binding-else`. Expression bodies keep their arrows. Closures keep their braces. |
| `--conditions preserve` / `parenthesized` / `bare` | Keep, add or remove optional parentheses around the whole condition of `if`, `else if` and `while`. Applies to both `if` statements and `if` expressions. |
| `--function-bodies preserve` / `block` / `expression` | [Named functions returning a single expression](../design/formatting.en.md#converting-function-bodies) can keep their spelling, use a `return` block or use `=> expression;`. |
| `--check` | Exit 0 for formatted input, 1 for differences including spaces and line endings |
| `--write` / `-o <file>` | Replace the input or save to a named file. Choose one output action, including `--check` |

The v0.14.0 development compiler adds `--blocks`, `--conditions` and `--function-bodies`. All five spelling options default to `preserve`. For example, `cerune fmt file.ceru --let hide --infer show` turns `let n: = 1;` into `n: infer = 1;`. Input is limited to 8 MiB. Syntax, UTF-8 and save errors also exit 1.

```sh
cerune fmt examples/formatting/blocks.ceru --blocks braces --conditions parenthesized
```

This example changes `if free >= group:` to `if (free >= group) {`. Use `--conditions bare` to remove optional parentheses around the entire condition. The formatter keeps [parentheses needed for grouping or constructing a value](../design/syntax-profile.en.md#choosing-parentheses-around-conditions) and those in a `for` header.

### Apply project settings

Set the [Syntax Profile](../design/syntax-profile.en.md) in [the `[syntax]` table in `Cerune.toml`](../design/project-core.en.md#choose-a-let-spelling-for-a-project). With `[syntax]` present, `cerune project list --manifest Cerune.toml --json` shows all five settings, including defaults, under `syntax`.

The `blocks`, `conditions` and `function_bodies` settings default to `"either"`. With this setting, `project check` accepts either spelling and formatting keeps the original choice. To require a particular style, set `blocks` to `"braces"` or `"indent"`, `conditions` to `"parenthesized"` or `"bare"`, and `function_bodies` to `"block"` or `"expression"`. In the [counter example](../design/project-core.en.md#return-the-counter-value-with-an-expression), `function_bodies = "expression"` converts `return value + 1;` to `=> value + 1;`. Choose a value for each of `let` and `infer` from this table.

| Value | `project check` | `project fmt` and editor formatting |
| --- | --- | --- |
| Omitted or `"optional"` | Accept either spelling | Keep the original spelling |
| `"required"` | Mark the binding start for a missing `let` or the colon for a missing `infer` | Supply the required word |
| `"forbidden"` | Point to the word to omit | Remove the word |

If your project used `blocks = "indent"` with an earlier development build, the updated compiler also flags `else {` in a `binding-else`. Run the commands below from the directory containing `Cerune.toml`. Replace `src/main.ceru` with the path named in the diagnostic. See [how the formatter changes the body after `else:`](../design/formatting.en.md#converting-braces-and-indentation).

```sh
cerune project fmt src/main.ceru --manifest Cerune.toml --allow-read .
cerune project fmt src/main.ceru --manifest Cerune.toml --allow-read . --write
cerune project fmt src/main.ceru --manifest Cerune.toml --allow-read . --check
cerune project check --manifest Cerune.toml --allow-read .
```

The first three commands preview, apply and check an edit to one file under the project's source roots. The last command checks the project. Use slash-separated paths relative to the manifest directory. Select a dependency's own manifest to edit its sources. Writing requires a regular file. The formatter checks the original identity and contents again before replacing the file with a prepared sibling.

See the [example](../../examples/formatting/README.en.md) and [design](../design/formatting.en.md) for semantic and origin checks.


## Standard output during execution

`run`, `run-ir`, `run-mir` (including `--ssa`), and `run-vm` deliver output during execution. Destination buffering still applies; this does not guarantee delivery of every byte before program termination. Unless the connection failed, the CLI flushes at both normal completion and language failure, without printing prior output again.

Write/flush failures produce diagnostics and exit code 1. If both language execution and the final flush fail, both are reported. Source `flush();` flushes at that point and stops later execution on failure. Read stdin through std:io read_line. Synchronous Windows/Linux pipes and files are supported; Windows console stops with unsupported-connection. See the [input contract and runnable fixture](../design/stdin-connections.en.md). See the [output connection contract](../design/standard-io.en.md) for APIs and coverage.

`--diagnostic-format runtime-v1` retains `runtime-v1` for language failures and uses `io-v1` for write/flush failures. I/O records contain the operation, requested/accepted counts, and NodeId/Span; final host flushing uses `origin=host`. Zero flush counts do not measure bytes delivered to the OS.

## Dynamic string budget

`observe`, `run`, `run-ir`, `run-mir`, `run-vm`, `emit-ir`, `emit-mir`, `emit-bytecode`, `emit-c`, `emit-llvm`, `emit-qbe`, `emit-wat`, `emit-asm`, `emit-obj`, and `build native` accept `--string-heap-limit <bytes>`. The default is 67108864 (64 MiB). Values are decimal integers from 0 through 9223372036854775807; missing, duplicate, and negative values are rejected. `fmt`, `check` and `emit-sources` do not accept this option.

The budget counts live dynamic string payload, shared allocations once, and static strings never. Old and new values both count while reassignment keeps them alive. Compile-time evaluation has an independent 64 MiB budget unaffected by this setting. This is not a physical-memory cap. Generated artifacts fix the value; no API changes it during execution.

```sh
cerune run examples/string_concat.ceru --string-heap-limit 1024
cerune emit-llvm examples/string_concat.ceru --target x86_64-unknown-linux-gnu --string-heap-limit 1024 -o concat.ll
```

## Dynamic array budget

The same commands also accept `--array-heap-limit <bytes>`, with the same default and numeric syntax as the string option. The budgets are independent. Array accounting measures live element storage using logical widths, not total physical memory. `fmt`, `check` and `emit-sources` reject this option.

Dynamic arrays support `run` / `run-ir` / `run-mir` / `run-vm` and IR/MIR/bytecode/C/LLVM/QBE/WAT/ASM/native-object output. Each artifact records the array budget in use. LLVM and QBE require `--target`, including unused array types. Select a target for ASM and objects, then link externally. `emit-asm` retains its fixed Windows default.

```sh
cerune run examples/dynamic_arrays/copy.ceru --array-heap-limit 1024
cerune run-vm examples/dynamic_arrays/copy.ceru --array-heap-limit 1024
```

## Validation

Except for `fmt`, `<file>` is the entry file for each command. [Module imports](../design/modules.en.md) resolve from the declaring file's directory, and all dependencies are checked. Changing the CLI working directory does not change resolution. Existing backend `--target` requirements remain in effect.

### Observing dependency sources

```sh
cerune emit-sources examples/modules/main.ceru -o sources.json
```

With the development compiler, pass the [parcel example](../../examples/parcel_types.ceru) to the same command. Its optional `type_aliases` list contains `Mass`, `Predicate` and `Batch`. Each entry gives the [source locations](../design/type-aliases.en.md) of the name (`definition`), the right-hand side (`target`) and direct references (`uses`). The list appears when aliases are present.

This explicitly outputs names and source contents. JSON schema `cerune-sources-v1` contains a registration-ordered `files` array with `id`, `name`, and `text`. JSON escaping preserves the exact UTF-8 text without normalization. Inputs without import/pub retain anonymous source ID 0; module inputs start with entry ID 1. Resolve runtime `file` and file-local `bytes` against these contents. This does not embed source text in generated programs. Without `-o`, the JSON goes to stdout.

Default `run`, `run-ir`, and `run-vm` diagnostics show the dependency filename, line, and column. `--diagnostic-format runtime-v1` emits numeric file IDs. Compilation failures do not replace output artifacts.

### Check a document while editing

Configure an [LSP 3.17](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/) client to launch `cerune lsp` over standard input and output for `*.ceru` with language ID `cerune`. Send the version and full text when opening or changing a document.

| Editor action | Server response |
| --- | --- |
| Open or change | The first syntax or type error, or an empty list for a corrected revision. |
| Show document symbols | Names and locations of functions declared in the open document. The development compiler also lists records, enums and type aliases in declaration order. |
| Go to Definition or Find References on a type alias (development build) | Jump to the declaration or list the places that use the alias directly. |
| Format document | `cerune lsp` preserves the spelling of declarations, blocks, conditions and functions. For files in the project’s source directories, `project lsp` suggests edits using [all five `[syntax]` settings](../design/formatting.en.md#checking-project-spelling). The editor applies and saves the edits. |
| Close | Release the text and clear the diagnostics. |

For example, in `print("青🌙");print(missing);` the underline covers `missing`, from offset 19 up to but excluding 26 in zero-based UTF-16 units. A late notification carrying an older revision leaves the newer text in place.

Open the [parcel example](../../examples/parcel_types.ceru) and look at `Batch<Mass>` in the parameters of `count_heavy`. Use Go to Definition on `Batch` to reach the name in `type Batch<T> = [T];` or on `Mass` to reach `type Mass = i64;`. Find References on `Batch` locates the parameter and the annotation on `selected`. Including the declaration gives three locations.

With `project lsp`, navigation covers open source files reached from the registered entry point. To look up `units::Mass`, open both the caller and the declaring file. The server uses the text that passed the latest check. An error clears the locations until the corrected text passes.

Use `cerune lsp` to check the supplied text with bundled standard modules. To follow imports, choose an existing target and its source directory when launching the server. From [the counter project](../../examples/project/Cerune.toml), use this command in your editor.

```sh
cerune project lsp count --manifest Cerune.toml --allow-read .
```

Open `src/main.ceru` and `src/counter.ceru`. Rename `next` in the latter without saving. The diagnostic appears at the first call to `counter::next` in `main.ceru`. Undo the edit or close the edited file without saving to clear it.

| Input | Text used for the selected target |
| --- | --- |
| Open project source | Latest full text for its local `file:` URI, after the loader validates the existing file |
| Closed source | Saved text at the next check |
| `pkg:` import | The dependency selected by the manifest, checked against `Cerune.lock` when enabled |
| Other URI | A standalone document, checked against bundled modules only |

A session selects one target. Opening, editing or closing a project source checks its reachable files and reports the first error. If its file is closed, the diagnostic at the start of an open document names the source and UTF-8 byte offset when available. Restart after editing the manifest. Use `project check` to check all saved targets. The server never runs the program.

Limits are 8 MiB per document, 1,024 open documents, and 64 MiB of text and URIs in total. Each message allows 8 KiB of headers and a 16 MiB JSON body. After a partial update or a document limit error, reopen the document with full text within the limits.

### Syntax and type validation

```text
cerune check <file>
```

`cerune check` parses the input source file and performs semantic validation and type checking.

A successful `check` does not guarantee that every output route supports the program. Strings work through every route. LLVM/QBE CLI generation always requires an explicit target. Omission produces a configuration diagnostic without an artifact. This diagnostic also leaves an existing file specified by `-o` unchanged.

## Direct Cerune IR execution

```sh
cerune project plan count --manifest examples/project/Cerune.toml
cerune project run count --manifest examples/project/Cerune.toml --allow-read examples/project -- -2
cerune run examples/ir_execution.ceru
cerune run-ir examples/modules/failure.ceru --diagnostic-format runtime-v1
```

`run` builds common IR from source (`.ceru`) and directly executes its statements and expressions. `run-ir` is an alias with identical behavior and options. It supports current language features without lowering to Bytecode or delegating to the VM. It does not parse textual `.ceir` files or accept `--target` or `-o`.

Successful output goes to stdout. Failures preserve prior output, write a diagnostic to stderr, and exit with code 1. Default diagnostics report the reason and source location; `runtime-v1` uses the same FailureCode, NodeId, and Span as other routes. There is no instruction index.

Update scripts and performance measurements that used the previous VM behavior of `run` to use `run-vm`. Language output and failure records are shared, but only the VM route includes bytecode instruction indices in default diagnostics.

Rust callers use `run_ir(source)` or `ir_executor::run(&program)` for completed IR. `IrRunError` distinguishes construction and execution failures; execution errors expose `output()`, `origin()`, and `runtime_failure()`. For imports, use `modules::load(path)?.to_ir()`. See [responsibilities and limits](../design/ir-executor.en.md).

### Save and compare execution traces

```sh
cerune run examples/recursion/factorial.ceru --trace factorial.jsonl
cerune run-mir examples/recursion/factorial.ceru --trace factorial-mir.jsonl
cerune run-mir examples/recursion/factorial.ceru --ssa --trace factorial-ssa.jsonl
cerune run-vm examples/recursion/factorial.ceru --trace factorial-vm.jsonl
```

The program prints `120` and `1`. After execution and the final stdout flush, the CLI saves 18 events and an end record to a new file. Each command runs the example once. All four files contain the same bytes. The HIR alias `run-ir` also accepts these options.

| Option | Default | What it counts |
| --- | --- | --- |
| `--trace-event-limit N` | 4096 events | Zero or more calls, branches, returns and stops in execution order |
| `--trace-byte-limit N` | 1048576 bytes | At least 65. Counts each UTF-8 line, its LF, and the end record. The longest end record occupies 65 bytes |

Use these limits with `--trace <new-file>`. Each JSON Lines event carries `schema: "trace-v1"`, a one-based `seq`, an `event`, the HIR `node`, the source ID `file`, and a UTF-8 byte range `[start, end)`. A `call` or `return` gives the function name, a `branch` gives the boolean decision, and a `stop` gives the failure `code`. An implicit site has a `null` node. [Event positions](../design/observability.en.md)

Read the final `stop` in `debug-trace` to find the operation and reason. These examples apply to the executors and generated programs built with tracing.

| What happened | `operation` | `code` |
| --- | --- | --- |
| The next call would exceed the depth limit | `call` | `depth-limit` |
| The program requested a zero-byte line limit | `read-line` | `invalid-limit` |
| The input line contained invalid UTF-8 | `read-line` | `invalid-utf8` |
| The input line exceeded its byte limit | `read-line` | `limit-exceeded` |
| Writing to standard output failed | `write` | `write-failed` |
| `flush();` failed | `flush` | `flush-failed` |
| A byte read had no file root | `read-bytes` | `unconfigured` |
| A byte read requested a missing file | `read-bytes` | `not-found` |
| A text file contained invalid UTF-8 | `read-text` | `invalid-utf8` |
| A file with the requested name already existed | `write-new` or `write-bytes-new` | `already-exists` |

File stops record the operation, reason and source location. The `file-v1` diagnostic reports the byte count, creation and cleanup results. Both omit file names and contents. Use the same Cerune version for generation and for `emit-trace-runtime` (LLVM, QBE and Native) or the WAT reference host. An older WAT host can omit `operation` when saving a trace.

A line-input stop records the source location and omits the input text. On output failure, the `io-v1` diagnostic reports requested and accepted byte counts. For example, `print(12345);` with standard output connected to a read-only file requests six bytes including the newline and stops with zero accepted.

The end record describes the trace. Its `status` is `complete` when all captured events fit, including any recorded runtime stop. An event cap yields `event-limit`, a file size cap yields `byte-limit`, and an allocation failure during event capture yields `allocation-failed`. A capped file retains the prefix of whole events that fits. The program continues normally.

Choose an unused filename. An existing destination or a write failure produces a `trace-v1` diagnostic on stderr. The CLI preserves the program's exit status and its execution diagnostic. A write failure can leave a partial line, so readers should check for the end record.

### Work backwards from a stop

```sh
cerune run examples/recursion/factorial.ceru --trace factorial.jsonl
cerune debug-trace factorial.jsonl --event 6
```

Event 6 is the branch in the third call to `factorial`. Its `taken` field is `false`, so the function makes another recursive call.

| Field in `cerune-debug-trace-v1` | Meaning |
| --- | --- |
| `event` | The selected one-based event. The default is the first `stop`, the last event if there is no stop, or `null` for an empty recording. |
| `calls` | Active calls, innermost first. Both the call and return rows include that function. |
| `count`, `recording` | Number of recorded events and footer status. A trace ending in division by zero can be `complete`. |

In Rust, pass a file or byte slice to `cerune_lang::runtime::trace::file::History::read` and inspect the same event with `at(6)` and `calls_at(6)`. The reader accepts up to 16 MiB and 65,536 events. It checks sequence numbers, ordered byte ranges, matching call and return names, and the end marker.

For [Debug Adapter Protocol](https://microsoft.github.io/debug-adapter-protocol/overview) clients, launch `cerune debug-trace factorial.jsonl --dap` over standard input and output and select `attach`. The adapter stops at the first event after configuration.

- The virtual document `events.jsonl` shows one event per line. Set a line breakpoint and navigate with `continue` and `reverseContinue`. Each `next`, `stepIn` or `stepBack` moves by one event.
- Select a caller in the stack and inspect `node`, `file`, `start` and `end` in the `Recorded event` scope. Use the original revision of the source to interpret byte ranges.
- Only the read position in the recording moves. Live variable access and expression evaluation are unavailable.

### Recording the same execution in generated C

`--with-trace` emits C that accepts a trace destination at launch. On Linux or macOS the example prints `120` and `1`. Its 18 events and end record are byte-for-byte identical to the file from `run --trace` on the same source.

```sh
cerune emit-c examples/recursion/factorial.ceru --with-trace -o factorial.c
clang -std=c11 -O2 factorial.c -o factorial
./factorial --cerune-runtime-v1 --trace factorial-c.jsonl --
```

On Windows, launch the compiled program as `.\factorial.exe`. A relative trace path starts in the program's working directory. Put the event and byte limits above and any supported `--file-root` or `--process-config` settings inside the same runtime marker. Arguments following `--` go to the program. The writer creates the trace file after execution. If the program has just created a file at that path, the writer preserves it and reports the save failure on stderr.

Add `--trace-tcp` to record the caller, requested and transferred counts, EOF and status for each socket operation. Use it with `--trace-db` to follow a transaction and its reply. [TCP trace example](../design/tcp-client.en.md#read-the-order-and-source-location-of-socket-operations) Successful `claim` and `transfer` calls in `std:net::tcp::lease` record the issued number in `lease`.

To include SQLite statements and transaction outcomes in generated C, LLVM, QBE or Native traces, add `--trace-db --db-config db.json` alongside `--trace <new-file>` at launch. [Database configuration and example records](../design/sqlite.en.md#follow-successive-database-calls)

### Recording the same execution in generated LLVM IR

This example targets x86-64 Linux. The first command emits LLVM IR containing the event calls. The second writes the C11 source that saves the trace. Pass both files to Clang to build the executable.

```sh
cerune emit-llvm examples/recursion/factorial.ceru --target x86_64-unknown-linux-gnu --with-trace -o factorial.ll
cerune emit-trace-runtime -o trace-runtime.c
clang --target=x86_64-unknown-linux-gnu -O2 factorial.ll trace-runtime.c -o factorial
./factorial --cerune-runtime-v1 --trace factorial-llvm.jsonl --
```

The program prints `120` and `1` and records the same 18 events and end record as HIR. On x64 Windows use `x86_64-pc-windows-msvc` in both target options. Generated C and LLVM programs accept the same trace path, event cap and byte cap at launch. If the program uses subprocesses, also link the subprocess runtime for that target.

### Recording the same execution in generated QBE IL

On x86-64 Linux, emit the factorial example with its event calls and use QBE 1.3 to translate the IL to assembly. Link the assembly with the same trace runtime used by the LLVM route.

```sh
cerune emit-qbe examples/recursion/factorial.ceru --target x86_64-unknown-linux-gnu --with-trace -o factorial.ssa
qbe -t amd64_sysv -o factorial.s factorial.ssa
cerune emit-trace-runtime -o trace-runtime.c
clang --target=x86_64-unknown-linux-gnu -O2 factorial.s trace-runtime.c -o factorial
./factorial --cerune-runtime-v1 --trace factorial-qbe.jsonl --
```

The program prints `120` and `1` and writes the same 18 events and end record as HIR. On x64 Windows, select `x86_64-pc-windows-msvc` in Cerune and Clang and `amd64_win` in QBE. Supply the trace destination, event limit and byte limit when launching the executable.

### Recording factorial calls in generated WAT

Run these commands from the repository root. The reference host prints `120` and `1` and saves 18 events and an end record to a new file.

~~~sh
cerune emit-wat examples/recursion/factorial.ceru --with-trace -o factorial.wat
cargo run --manifest-path experiments/wat_host/Cargo.toml --locked -- factorial.wat --trace factorial-wat.jsonl --
~~~

Pass `--trace-event-limit` and `--trace-byte-limit` before the host's `--`. To run the binary, convert it with `wat2wasm --enable-annotations factorial.wat -o factorial.wasm` and pass `factorial.wasm` to the host.

### Comparing factorial traces from the Native Object

On x86-64 Linux, link the Cerune object with the trace writer. Both programs print `120` and `1`. The final command compares the 18 events and end record.

~~~sh
cerune run examples/recursion/factorial.ceru --trace factorial-hir.jsonl
cerune emit-obj examples/recursion/factorial.ceru --target x86_64-unknown-linux-gnu --with-trace -o factorial.o
cerune emit-trace-runtime -o trace-runtime.c
clang --target=x86_64-unknown-linux-gnu factorial.o trace-runtime.c -lm -o factorial
./factorial --cerune-runtime-v1 --trace factorial-native.jsonl --
cmp factorial-hir.jsonl factorial-native.jsonl
~~~

On x64 Windows use `x86_64-pc-windows-msvc` for both targets, omit `-lm` and link `factorial.exe`. Add `--ssa` to `emit-obj` to compare the path through SSA. Use `emit-asm --with-trace` to inspect the same instructions as assembly.

## Cerune IR emission

```text
cerune emit-ir <file> [-o <output.ceir>]
```

`cerune emit-ir` emits the backend-independent Cerune IR after semantic and type resolution.

## Independent MIR execution

`run-mir` lowers the source through HIR to MIR, validates the result and executes the blocks and instructions directly. Put `--ssa` after the file name to execute SSA. To try one transformation, supply its name with `--pass`.

```sh
cerune run-mir examples/ir_stages/owned_values.ceru
cerune run-mir examples/ir_stages/ssa_values.ceru --ssa
cerune run-mir examples/ir_stages/ssa_values.ceru --ssa --pass ssa-const-fold-v1
cerune run-mir examples/dynamic_arrays/lowering_order.ceru --array-heap-limit 47 --diagnostic-format runtime-v1
```

Use `--string-heap-limit` and `--array-heap-limit` to set limits for strings and arrays. Success exits with code 0 and failure with code 1. If the program stops at runtime, `--diagnostic-format runtime-v1` reports the reason and source location. Earlier standard output remains available. Cerune distinguishes MIR validation and internal errors from runtime failures in the program. See the [MIR executor](../design/mir-executor.en.md) and [direct SSA execution](../design/mir-ssa.en.md).

## Observing MIR

By default, `emit-mir` prints unoptimized MIR to standard output. Use `-o` to save the listing to a file. With `--ssa`, the output includes the original MIR in `original-mir` and the resulting SSA form in `ssa`.

```sh
cerune emit-mir examples/ir_stages/control_flow.ceru -o control_flow.mir.txt
cerune emit-mir examples/ir_stages/ssa_values.ceru --ssa
```

`Cerune MIR v0.1` includes typed locals, evaluation order, basic blocks and their edges, ownership operations, string and array limits, and the originating `NodeId`, `SourceId` and `Span`. When sharing output, remember that it includes identifiers and string literals from the program. See [IR stages and validation](../design/ir-stages.en.md).

## Output artifact emission

```text
cerune emit-c <file> [--with-trace] [--target <triple>] [-o <output.c>]
cerune emit-llvm <file> --target <triple> [--with-trace] [--annotate-origins] [-o <output.ll>]
cerune emit-clock-runtime [--with-trace] [-o <runtime.c>]
cerune emit-trace-runtime [-o <runtime.c>]
cerune emit-qbe <file> --target <triple> [--with-trace] [-o <output.ssa>]
cerune emit-wat <file> [--with-trace] [-o <output.wat>]
cerune emit-wat-library <file> --export <name> [--export <name> ...] [--include-sources] -o <new-directory>
cerune emit-asm <file> [--with-trace] [--ssa] [--reuse-registers] [--target <triple>] [--annotate-origins] [-o <output.s>]
cerune emit-obj <file> [--with-trace] [--ssa] [--reuse-registers] --target <triple> [--annotate-origins] -o <output.o>
cerune emit-bytecode <file> [-o <output.cebc>]
```

Each command emits the following artifact:

| Command | Output route | Current target | Artifact |
| --- | --- | --- | --- |
| `emit-c` | C | `--target` required for subprocess execution, SQLite operations and TCP communication | `.c` |
| `emit-llvm` | LLVM IR | explicit Windows x64 / Linux x86-64 | `.ll` |
| `emit-qbe` | QBE IL | explicit Windows x64 / Linux x86-64 | `.ssa` |
| `emit-wat` | WebAssembly Text | WebAssembly | `.wat` |
| `emit-wat-library` | [WAT exports, JS, types and origins](../design/wat-library.en.md) | WebAssembly | New directory |
| `emit-asm` | native assembly | x86-64, Windows / Linux, respective calling conventions | `.s` |
| `emit-obj` | Native object encoded by Cerune | explicit Windows x64 / Linux x86-64 | `.obj` / `.o` |
| `emit-bytecode` | Bytecode listing | Cerune VM | `.cebc` |

Text-producing `emit-*` commands write their observations to standard output by default. With `-o`, the caller chooses the output path. Use `-o` for the object file with `emit-obj` and for a new output directory with `emit-wat-library`.

`cerune emit-asm <file> --target x86_64-unknown-linux-gnu` generates Linux assembly. Use `--target x86_64-pc-windows-msvc` for Windows. The default target is Windows x64 on every host. Use `--annotate-origins` for source comments and labels. See [native code observation](../design/native-code.en.md).

### LLVM target selection

`--target` accepts `x86_64-unknown-linux-gnu` or `x86_64-pc-windows-msvc`. The CLI requires it for every program to select the connection for depth-failure diagnostics. The host OS never supplies a default. `--target` and `-o` (also `--output`) may appear in either order; duplicate options, missing values, and unsupported targets are errors.

On Linux x86-64:

```sh
cerune emit-llvm examples/string_lookup.ceru --target x86_64-unknown-linux-gnu -o target/string_lookup.ll
clang --target=x86_64-unknown-linux-gnu target/string_lookup.ll -o target/string_lookup
./target/string_lookup
```

On Windows x64 with the MSVC CRT and linker available:

```powershell
cerune emit-llvm examples/string_lookup.ceru --target x86_64-pc-windows-msvc -o target/string_lookup.ll
clang --target=x86_64-pc-windows-msvc target/string_lookup.ll -o target/string_lookup.exe
.\target\string_lookup.exe
```

Cerune only generates LLVM; it does not launch Clang or the executable. Selection is recorded in `target triple`. Pass the same target to downstream tools. Windows programs also initialize numeric-only standard output in binary mode to preserve NUL, CR, and LF. See [string design](../design/strings.en.md#llvm-representation-and-targets).

Library callers can use `compile_to_llvm_with_target(source, Some(codegen::llvm::Target::X86_64UnknownLinuxGnu))`, or `X86_64PcWindowsMsvc`. Existing `compile_to_llvm(source)` remains the unspecified-target API.

### QBE target selection

QBE accepts `--target x86_64-unknown-linux-gnu` or `x86_64-pc-windows-msvc`. The CLI requires a target for every program to select the connection for depth-failure diagnostics. Missing or unsupported targets and duplicate options produce diagnostics without changing existing output files. Never infer it from the OS running Cerune.

```sh
cerune emit-qbe examples/string_lookup.ceru --target x86_64-unknown-linux-gnu -o target/string_lookup.ssa
qbe -t amd64_sysv -o target/string_lookup.s target/string_lookup.ssa
cc target/string_lookup.s -o target/string_lookup
./target/string_lookup
```

On Windows x64, install QBE 1.3, Clang, and the MSVC CRT and linker.

```powershell
cerune emit-qbe examples/function_arguments.ceru --target x86_64-pc-windows-msvc -o target/function_arguments.ssa
qbe -t amd64_win -o target/function_arguments.s target/function_arguments.ssa
clang --target=x86_64-pc-windows-msvc target/function_arguments.s -o target/function_arguments.exe
./target/function_arguments.exe
```

For Linux x86-64, Cerune emits the diagnostic bytes in `.rodata` and address tables for function calls and database operations in `.data.rel.ro`. The loader can update these addresses before applying read-only protection with RELRO. Use `-pie -Wl,-z,text` when linking to catch dynamic relocations in read-only sections. Windows x64 stores both in `.rdata`.

The artifact records the target and QBE `-t` option in a comment. Invoking QBE and the linker belongs to the consumer. Library callers use `compile_to_qbe_with_target(source, Some(codegen::qbe::Target::X86_64UnknownLinuxGnu))`, or `X86_64PcWindowsMsvc`. See [Windows ABI and validation](../design/qbe-windows.en.md).

### WAT and direct assembly strings

`emit-wat-library` selects one entry-module `pub fn` per `--export`. The parent of `-o` must exist. In addition to the four default files, `--include-sources` saves IR, bytecode, plain WAT and source text and paths including imports.

`emit-wat` remains fixed to WebAssembly. `emit-asm` accepts explicit Windows/Linux selection and preserves Windows as its default.

WAT with ordinary output imports `cerune.write_stdout_v1(i64, i32) -> i32`, exchanging up to eight bytes by value and acceptance/failure responses without exposing memory. Hosts implement the [versioned output contract](../design/wat-output-host.en.md). `emit-wat` does not launch a host.

WAT containing argument operations requires the [versioned argument host contract](../design/wat-arguments-host.en.md). Use `emit-wat --argument-count-limit <count> --argument-byte-limit <bytes>` to emit explicit startup limits; inject execution argument values separately through the host.

Float display also requires `format_f32_v1` or `format_f64_v1`. WAT receives the complete length and bytes into private formatting storage, then uses the common write connection. Old hosts missing required imports fail instantiation.

WAT with runtime checks or ordinary output also imports `cerune.write_error_byte(i32) -> void`. Hosts write these ASCII diagnostics to stderr and preserve previous stdout when `unreachable` traps. See the [runtime diagnostic contract](../design/runtime-diagnostics.en.md).

Generate Windows x64 direct assembly with `cerune emit-asm examples/string_lookup.ceru -o target/string_lookup.s` and build it with `clang --target=x86_64-pc-windows-msvc target/string_lookup.s -o target/string_lookup.exe`. Programs using strings switch standard output to binary mode before output.

## Native input and origins

`emit-asm` / `emit-obj` generate through HIR→MIR→x86-64 LIR. `--annotate-origins` retains original NodeId/source byte ranges and adds MIR block/instruction-to-LIR correspondence. Objects retain corresponding symbols. See [Native lowering from MIR](../design/native-mir.en.md). Existing target selection and artifact formats are retained.

## VM execution

```text
cerune run-vm <file> [--process-config <json>]
```

`cerune run-vm` lowers the program to Cerune bytecode and executes the resulting `BytecodeProgram` in the Cerune VM.

Runtime output is useful for validation and experiments, but it is distinct from observations of HIR, MIR, and artifacts defined in the [compiler design](../design/architecture.en.md).

When a runtime error occurs in a bytecode instruction derived from source, the diagnostic includes both the source location and the bytecode instruction index:

```text
cerune: cannot divide an integer by zero at 1:7 (bytecode instruction 0002)
```

The bytecode instruction index is still displayed when no source location is available. Compact diagnostics do not include source text or the input file path.

`run-vm --diagnostic-format runtime-v1` emits language check failures as a single record containing the reason, NodeId, and UTF-8 byte range. Compilation diagnostics and VM internal errors retain their existing format. Previously executed `print` output remains on stdout. C, LLVM, QBE, WAT, Windows/Linux assembly, and internal objects use the same failure records. See the [common diagnostic contract](../design/runtime-diagnostics.en.md) and [expected-failure examples](../../examples/runtime_failures/README.en.md).

## Version

```text
cerune --version
```

`cerune --version` prints the Cerune version.

## External settings not controlled by Cerune

Cerune does not choose external experiment policy such as:

- GCC versus Clang;
- optimization levels for external compilers;
- CPU targets for external toolchains;
- benchmark settings;
- measurement policy;
- comparison policy.

Those choices belong to the caller and should be recorded when necessary.

## Following LLVM origins

Run `cargo run -- emit-ir examples/string_origins.ceru`, then `cargo run -- emit-llvm examples/string_origins.ceru --target x86_64-unknown-linux-gnu --annotate-origins -o string-origins.ll`. Use `x86_64-pc-windows-msvc` for Windows. Run the example with `cargo run -- run examples/string_origins.ceru`.

`--annotate-origins` is optional and LLVM-only. Ordinary output is unchanged. The API is `compile_to_llvm_with_options(source, llvm::Options { target, annotate_origins: true })`. See the [annotation contract](../design/observability.en.md#llvm-origin-annotations).

## WAT u64 output

Artifacts printing `u64` import `cerune.print_u64(i64) -> void`. The host writes unsigned 64-bit decimal digits followed by LF. JavaScript hosts use `BigInt.asUintN(64, value).toString()`. See the [u64 design](../design/u64.en.md).

## Cerune object generation

`emit-obj` requires `--target x86_64-pc-windows-msvc` or `x86_64-unknown-linux-gnu` and `-o`. It generates COFF/ELF without external tools and never writes binary data to stdout. `--annotate-origins` retains origin labels. Invalid options and compilation diagnostics preserve existing output. Linking and execution remain separate explicit operations. See the [native encoder](../design/native-encoder.en.md). The library API `compile_to_native_object(source, target, annotate_origins)` returns `Vec<u8>`.

## Explicit WAT flush

Artifacts containing `flush();` import `cerune.flush_stdout_v1() -> i32`. Hosts return 0 for success and nonzero for failure. Failure sends an `io-v1` record through `write_error_byte` and traps. Hosts missing the import fail instantiation. Memory stays private.
