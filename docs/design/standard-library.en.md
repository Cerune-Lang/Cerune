# Using and extending the standard library

[日本語](standard-library.ja.md) · [Imports and declarations](standard-modules.en.md) · [Operations by execution route](v1-readiness.en.md)

Consider a program that checks whether a commit passed CI. The application decides which ID counts as a match. Other applications can use the same certificate checks and response handling.

```text
Application   Repolarium compares the reply with local HEAD
                     ↑ status, HTTP code, byte count, completion, body
Standard API  https::get("checks", 4096u64)
                     ↓ common IR operation and source location
Runtime       check the registered address, name, path, time and byte limits
                     ├ certificate accepted → send one GET and read the response
                     └ record the outcome when tracing is enabled
Trace         call site, operation, registration index, counts, status, HTTP code if known
```

To [run this example](secure-clients.en.md), register the destination at startup. A single file and a project use the same function. In a [project](project-core.en.md), the name must appear in both the application's request and the operator's grants. The operator changes the configuration to select another service. Diagnostics and traces omit the URL, headers and body.

## From import to execution

1. **Read declarations.** The compiler resolves names beginning with `std:` from [bundled sources](../../src/standard). An unknown name produces a diagnostic at the import. Resolution needs no file search or package download.
2. **Select a target.** Generated programs retain unused functions. For example, `std:process` suffices for the result types. Importing `std:process::run` requires a matching runtime or host in the generated program.
3. **Execute the operation.** The program opens a connection or starts a child when it reaches the call. A recorded event lets you inspect the result.

The [import test](../../src/modules/compatibility.rs) imports each module by itself and executes `print(true);`. With no configured services, HIR, MIR, SSA and the VM each print one line containing `true`. The test also checks emission of C, LLVM, QBE and native objects for Windows x64 MSVC and Linux x86-64 GNU, plus WAT. For imports marked **executors only** below, emission reports the unsupported operation even if the program only imports the module. Individual operation tests cover linking and actual I/O.

```sh
cargo test --locked --lib modules::compatibility
```

## Inputs, failures and checks

Prefix the names in this table with `std:`. The linked guides describe OS, linker and host requirements. Use the [failure guide](error-handling.en.md) to see when the caller can continue and which files or transfer counts to inspect.

| Modules and operations | What to supply and what to check |
| --- | --- |
| `math`, `collections` | `sum` adds in order using the element type and stops on integer overflow. An out-of-range `get` returns `None`. Pass ascending integers to `lower_bound`. [Example](../../examples/sample_window.ceru) |
| `bytes`, `string`, `path` | `bytes::find` returns a [byte offset from the start of the borrowed slice](error-handling.en.md). Use `scalar_count` for Unicode scalar values. Strings preserve NUL, CR and LF. The path function `extension` inspects a string using the selected separators. [Example](../../examples/path_record.ceru) |
| `bytes::read_le`, `encode_u16_le`, `encode_u32_le`, `encode_u64_le` | Short reads return `None`. Encoders return fixed arrays. [Read ELF fields and write a file](../../examples/files/README.en.md) |
| `num`, `num::float`, `option`, `result`, `runtime`, `test` | Inspect return values for invalid syntax, range errors, missing values and numerical error. [Propagate a failure](error-handling.en.md) to the caller. Updates completed before a failure in an expression supported by [attempt](runtime-diagnostics.en.md) remain visible. |
| `random`, `time` | Feed the previous result to `next_u31`. For [repeatable timing tests](../../experiments/timing/README.md), supply the same sequence of nanoseconds to `monotonic_ns`. |
| `env`, `io`, `draw`, `draw::space`, `draw::batch`, `gui`, `gui::drag` | Fix arguments at startup. The byte limit for [line input](line-input.en.md) includes the line ending. [Display tests](gui.en.md) feed the same events and compare the order of drawing commands. |
| `fs`, `fs::bytes` | Read or create a file under the granted directory. [If writing fails after creation](file-io.en.md), even an empty file causes the next run to stop with `already-exists`. |
| `process`, `process::run`, `db`, `db::run` | Launch a [child process](subprocess-execution.en.md) by its registered name and inspect termination and cleanup. Give each [SQLite](sqlite.en.md) run its own database in the same initial state. Compare rows and transaction outcomes. |
| `net::tcp`, `net::tcp::server`, `net::https` | Register destinations and listeners. Check the received prefix and transfer count for [TCP](tcp-client.en.md). Enable `tls` and compare [TLS and HTTPS](secure-clients.en.md) with synthetic responses. |
| `task`, plus `process::task` and `net::tcp::task` (the latter two are executors only) | `task` supplies ticket and state types. Collect [asynchronous results](async-io.en.md) even after requesting cancellation and check completed transfers. |
| `ffi` (executors only) | Register [C functions](c-ffi.en.md) by name and signature. The operator supplies `--ffi-config`. [Registered applications](../../examples/ffi/README.en.md) also use `ffi-targets` with `--permissions-sha256`. |

## Deciding what to publish

- The language specifies types, evaluation order, ownership and stop locations. Try reusable operations in ordinary Cerune first. For example, [searches in Git and ELF data](runtime-roadmap.en.md) led to `bytes::find`. Applications and external packages manage service-specific authentication and CI decisions.
- Use `snake_case` for functions and `UpperCamelCase` for types. Place inputs before limits and tolerances. Specify units, ranges, borrow duration, copies and values available after failure. Test empty inputs and values on either side of a limit. For an external operation, document grants, partial success, cleanup after cancellation and which fields appear in traces.
- When changing a [previously published declaration](../../tests/fixtures/standard-v0.11.0.txt), record how old programs behave, the replacement call and how long the old name will work. Check the ABI version for changes to the arguments and results exchanged by generated code and its runtime. Load old files to test [saved programs](owned-routes.en.md). The scope and duration of v1.0.0 support are under [review for #498](https://github.com/Cerune-Lang/Cerune/issues/498).
