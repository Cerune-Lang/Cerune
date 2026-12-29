# Common runtime failure records

[日本語](runtime-diagnostics.ja.md)

## Check prior output and the failing expression

Run the [integer overflow example](../../examples/runtime_failures/hello_cerune.ceru) from the repository root. Use a fresh filename for each trace.

```sh
cerune run examples/runtime_failures/hello_cerune.ceru --diagnostic-format runtime-v1 --trace stop.jsonl
```

| Question | Where to look | Expected result |
| --- | --- | --- |
| What did the program print? | Standard output | A greeting and two numbers on three lines. Execution stops before printing `99` |
| Why did it stop? | Standard error | The `runtime-v1` diagnostic gives `integer-overflow`, a node ID and the byte range of `limit + 1` |
| How did the command finish? | CLI exit code | 1 in this example |
| Which operation failed? | `stop.jsonl` | The `stop` event carries the reason and location. The final `end` event reports `complete` when the trace was written in full |

Try `run-mir`, `run-mir` with `--ssa`, and `run-vm`. Run each command first without `--trace stop.jsonl` and then with a trace. Compare standard output, the diagnostic and the exit code to see whether recording affected this computation.

## Diagnostics by route

| Route | Current runtime diagnostics |
| --- | --- |
| IR Executor | `run` / `run-ir`: source-aware diagnostics or explicit `runtime-v1`; CLI exits with code 1 |
| MIR and SSA | `run-mir` and `run-mir --ssa` report the reason and location. Use `--diagnostic-format runtime-v1` to compare with the example above |
| VM | `run-vm`: default human-readable diagnostics and explicit `runtime-v1` format |
| Windows/Linux direct assembly | Write `runtime-v1` to stderr, then fast-fail on Windows or execute an illegal instruction on Linux |
| Internal COFF/ELF encoder | Encodes the same assembly lowering and diagnostics |
| C | `runtime-v1` on C standard stderr, followed by `abort` |
| LLVM | `runtime-v1` using the explicit Windows/Linux output ABI, followed by a trap |
| QBE | `runtime-v1` using the explicit Windows/Linux output ABI, followed by `abort` |
| WAT | `runtime-v1` bytes through `cerune.write_error_byte`, followed by `unreachable` |

IR Executor, VM, C, LLVM, QBE, WAT, direct assembly, and internal objects expose comparable reasons and source locations for language check failures. Verification requires both the record and each route's intended termination; OS and host exit codes remain route-specific.

## Record

```text
cerune: runtime-v1 code=division-by-zero node=1 bytes=6..11
```

This identifies division in `print(1 / 0);`. Each ASCII line contains:

- `code`: A failure reason from the table below.
- `node`: The corresponding Cerune IR NodeId. A failure inside a callee identifies the failing expression, not the caller's expression.
- `file` (optional): A positive registered `SourceMap` file ID between `node` and `bytes`. Absence means the existing anonymous source 0.
- `bytes`: The original UTF-8 source range, zero-based with an exclusive end. These are not line numbers or displayed character counts.

The [file-identity API](source-files.en.md) produces records such as `cerune: runtime-v1 code=division-by-zero node=1 file=2 bytes=6..11`, with a range local to that file. Existing single-source APIs and CLI inputs without import/pub retain their records. Readers must support this optional field; older strict readers cannot accept registered-file records. The bundled observation script and WAT validation host validate both forms, rejecting `file=0`, leading zeros, duplicate fields, and invalid numbers. CLI inputs using [modules](modules.en.md) report file IDs, including the entry, resolved against the inventory and text from `emit-sources`.

Records exclude paths, source text, and runtime values. Interpret them with the same source and compiler version. NodeIds are not persistent across edits or versions. Native observation manifests also record the source SHA-256 and tools used.

| Code | Meaning |
| --- | --- |
| `integer-overflow` | Addition, subtraction, multiplication, negation, or left shift exceeds the type's range |
| `division-by-zero` | Integer division by zero |
| `division-overflow` | Integer division result exceeds the type's range |
| `remainder-by-zero` | Integer remainder with a zero divisor |
| `invalid-shift-count` | Shift count is negative or at least the type's bit width |
| `integer-conversion-out-of-range` | Explicit integer-to-integer conversion exceeds the range |
| `conversion-out-of-range` | Conversion involving floating point exceeds the range |
| `conversion-inexact` | Conversion changes the value |
| `conversion-not-finite` | NaN or infinity cannot convert to an integer |
| `conversion-nan` | Changing float types cannot preserve NaN |
| `conversion-negative-zero` | Integer conversion cannot preserve negative zero's sign |
| `array-range-out-of-bounds` | Invalid array-copy range |
| `array-length-out-of-range` | Negative `array_repeat` count |
| `allocation-size-overflow` | String/array length or allocation layout is unrepresentable |
| `allocation-limit-exceeded` | Live string contents or array element storage exceeds its respective budget |
| `allocation-failed` | Allocation reports failure after validation |
| `array-index-out-of-bounds` | Array index is outside its bounds |

For array assignments, the NodeId identifies the assignment or instruction that checked the index. The byte range identifies the failing `[...]`. The program checks indices from left to right and evaluates the right-hand side only after all checks pass. An integer-to-float conversion that rounds beyond a range still reports `conversion-inexact`: it cannot preserve the original integer value.

This format does not classify compilation diagnostics, invalid-bytecode internals, OS resource failures, or output I/O failures as language check failures. The VM uses existing diagnostics for those cases; unexpected generated-code crashes must not receive fabricated common records.

## Usage and retained output

```sh
cerune run examples/runtime_failures/function_division.ceru --diagnostic-format runtime-v1
```

`run` / `run-ir` show the reason and source location; `run-vm` keeps the existing source/bytecode-position diagnostics. `--diagnostic-format runtime-v1` selects common records for language check failures. The VM exits with code 1. `ExecutionError::runtime_failure()` exposes structured reasons and ranges.

Previously executed `print` operations are not rolled back. Captured VM APIs retain output in `VmError::output()`. Incremental APIs already deliver it to the connection and leave `output()` empty. The CLI delivers output during execution and flushes at completion unless the connection failed; it does not print it again. [Output-connection failures](standard-io.en.md) remain distinct from language check failures. Direct ASM/native objects flush existing stdout buffers and write the stderr record. Linux then executes `ud2`; Windows uses `FAST_FAIL_FATAL_APP_EXIT` (rcx=7, `int 0x29`, status `0xc0000409`). This does not guarantee the display order of merged stdout/stderr. Windows programs containing strings retain their existing binary stdout behavior.

Writing uses the explicitly selected target's Linux `write` or Windows `_write`. Diagnostic comparisons normalize CRLF/LF. If stderr is closed or a write fails partway through, code still attempts the target-specific stop, but complete diagnostic delivery is not guaranteed. Observation tools reject incomplete records.

The internal Windows ASM/COFF routes do not yet emit unwind information. We reproduced an illegal-instruction exception followed by a different OS failure from a deeper generated stack. Language checks now explicitly emit [fast-fail](https://learn.microsoft.com/en-us/cpp/intrinsics/fastfail?view=msvc-170), which terminates without invoking exception handlers (Windows 8 or later). Code 7 describes the OS termination; `runtime-v1` carries Cerune's specific reason and origin. Tests require matching records and prior output in addition to the exit status. Generating [unwind information](https://learn.microsoft.com/en-us/cpp/build/exception-handling-x64?view=msvc-170) for debugger stack recovery remains separate work.

## Implementation decisions

C passes immutable location strings into checked helpers, which report codes and locations through standard C stderr on failure. QBE and LLVM likewise use read-only data and helper arguments. Successful paths do not mutate a global current-location variable, and caller locations do not overwrite failures inside called functions.

LLVM requires `--target` for potentially failing operations, conversions, or bounds checks, as well as strings. Even `print(1 + 2);` emits a checked addition. Missing targets produce a diagnostic rather than inferring Windows/Linux from the host. QBE also selects its diagnostic ABI through the explicit target. Strings require a target; numeric-only calls without one retain the previous Linux/SysV assumptions. Windows writes the record with `_write`, disables additional CRT messages and crash collection, then calls `abort` for exit code 3. See [QBE Windows support](qbe-windows.en.md).

WAT emits ASCII bytes from statically specialized checked helpers through `cerune.write_error_byte(i32) -> void`. Modules with diagnostics require this import. Hosts retain/write these bytes as stderr and preserve previous stdout when a trap occurs. Neither memory nor mutable diagnostic state is exported. Complete delivery is not guaranteed if the host discards output, throws from an import, or encounters an I/O error.

Each source-derived failure site has a read-only record. This increases artifact size, but reporting runs only on failure branches, without introducing mutable “current location” state on successful paths. Records require neither dynamic allocation nor externally mutable diagnostic variables. Checks needed to distinguish numeric conversion reasons are always generated as part of preserving operation semantics.

`--annotate-origins` still only controls observational comments and symbols. It does not disable runtime diagnostics. Tests compare instruction/data contents and behavior with and without annotations. Failure ABIs and output functions depend on the explicit compilation target, not the host OS.

## Verification

`cargo test --test runtime_routes` uses these external tools. Configured but unavailable tools fail the test. This test runs QBE on Linux x86-64. Windows uses `cargo test --test qbe_windows -- --include-ignored`, requiring exact stdout/stderr bytes even for numeric-only programs. For the existing C and LLVM routes in `runtime_routes`, Windows numeric-only CRT output normalizes CRLF to LF for comparison; output containing strings requires exact bytes, including NUL and CR/LF.

| Environment variable | Tool |
| --- | --- |
| `CERUNE_TEST_CC` | C compiler and linker for QBE-generated assembly, such as `clang` |
| `CERUNE_TEST_LLVM_CLANG` | Clang for generated LLVM |
| `CERUNE_TEST_QBE` | QBE 1.3 executable |
| `CERUNE_TEST_NODE` | Node.js |
| `CERUNE_TEST_WAT2WASM_JS` | Path to WABT's `bin/wat2wasm` script |

CI configures all tools used by its platform. Locally, unavailable unconfigured tools or a missing WAT compiler configuration produce an explicit skip; skipped routes are not execution coverage.

[Four expected-failure examples](../../examples/runtime_failures/README.en.md) trace overflow, nested array assignment, division inside a function, and successful, short-circuited, and failing calls to the same function. They are separate from normal examples and list their intended failure reasons.

`observe-native.cjs --run --expect-trap` runs the VM with common records and compares reason, NodeId, byte range, and prior output with native execution. It also requires SIGILL / Windows fast-fail termination. Matching diagnostics with successful termination, unreported crashes, additional errors, and timeouts do not pass. The manifest's `runtimeFailure` stores the matched record.

Tests compare 49 failure cases with known reasons, matching Windows/Linux assembly and internal objects against the VM. They include Unicode, CRLF, short-circuiting, function calls, default-field expressions, conversion boundaries, and retained output. The 50 normal examples and existing test suite also remain part of validation.

C, LLVM, QBE, and WAT run these 49 cases plus the expected-failure examples and additional evaluation-order cases. C and LLVM use both `-O0` and `-O2`; QBE-generated assembly is linked with both flags.

This failure test limits linking to 30 seconds and generated execution to 10 seconds. A timeout fails with the case name and captured output. Stdout/stderr use temporary files, separating child termination from pipe EOF. `CERUNE_TEST_TRACE=1` reports each case's start and end. Linux CI limits the full test command to eight minutes (with a ten-second termination grace period), limits the job to fifteen minutes, and preserves the test log as an artifact.

Linux CI sets the disposable runner's `kernel.core_pattern` to a file pattern and applies `ulimit -c 0` in the test shell. Core size limits alone do not disable piped crash collection. This configures the CI observation environment; generated `ud2` instructions and diagnostic checks remain unchanged. Core files are not used by these assertions. Tracing also records successful comparisons and temporary-directory cleanup. The eight-minute deadline covers the entire pipeline, including the log collector `tee`.

## What completed before a callee stopped?

The [SQLite and TCP test](../../tests/sqlite/project.rs) runs the following program on HIR, MIR, SSA and VM. Each run gets a fresh TCP peer and a private database with the same initial row.

```text
receive 4 bytes → insert and commit → echo the 4 bytes → print 4 and LF
  → call divide(0) → stop at 8 / n in divide.ceru
```

A passing run delivers the four bytes to the peer, leaves both expected rows in the database, writes exactly `4\n`, and reports division by zero at the expected expression. Changing the transaction to roll back makes the test fail on the missing second row.

### Handle calculation and conversion failures (v0.7.0)

Import `"std:runtime" as rt` and use `rt::attempt::<i64>(n / d)` to obtain a `Result<i64, rt::Stop>`. For `8 / 2`, the `Ok` payload is 4. For `8 / 0`, the `Err` payload contains `division-by-zero`, the division’s NodeId and SourceId, and its UTF-8 byte range. The caller can match the result and continue. [Runnable example](../../examples/runtime_capture.ceru)

The protected expression can combine numeric literals, variables, constants, negation, arithmetic, integer remainder, bitwise operations, shifts, numeric conversions and calls such as `rt::attempt::<i64>(divide(8, 0))`. If `quotient: i64 = n / d;` fails inside `divide`, the `Err` points to that division. Arguments are evaluated from left to right until the first failure. The SQLite test catches a division in an imported file, prints the reason, then disconnects the TCP peer with the committed rows and delivered reply intact.

Inspect `divide` in `emit-ir` for its function ID, declaration site and the added `$capture_failures` argument. Ordinary calls pass `false` and `attempt` passes `true`. Both enter the same function and count once toward call depth. For the local `quotient`, the division checks and the branch returning `Err` precede the binding. The helper that checks the return expression is labeled `stop-capture`. Exceeding the depth limit stops at the original call site.

A protected callee returns an integer, `f32`, `f64` or `bool`. It accepts these values, fixed arrays or read-only slices of them, or no arguments.

A local initializer, reassignment to a variable, number or boolean passed to `print`, or return expression can use these operations and call another function returning a number or boolean. If the calculation fails, the caller receives the original stop before the store or output. Earlier output and explicit flushes have already occurred. This also holds inside a branch or loop body. The same checks apply to `if`, `while` and `for` conditions and to the initializer and update in a `for` loop. The compiler reports the location of an unsupported expression.

### When a condition is false or its evaluation fails

Run the [boolean example](../../examples/runtime_boolean.ceru) with `cerune run examples/runtime_boolean.ceru`. The function `positive(d)` prints its argument before testing `12 / d > 0`. Each printed argument shows one call.

| Expression inside `rt::attempt::<bool>(...)` | Output from `positive` | Result |
| --- | --- | --- |
| `false && positive(0)` | None | `Ok` with `false` |
| `true || positive(0)` | None | `Ok` with `true` |
| `positive(0)` | `0` | `Err` with `division-by-zero` and the location of `12 / d` |
| `positive(3)` | `3` | `Ok` with `true` |

Run `cerune emit-ir examples/runtime_boolean.ceru` to see the call on the right and the check for its failure in the same branch. The left operand determines the answer in the first two rows.

### Locate a failure when passing or reading a slice

The [example](../../examples/runtime_slice.ceru) passes part of `[10, 20, 30, 40]` to `read`. The slice `borrow values[1 .. 3]` contains 20 and 30. Its first element has index 0 inside the function.

| Expression evaluated by `attempt` | Result | Failing expression |
| --- | --- | --- |
| `read(borrow values[1 .. 3], 0)` | `Ok` holding 20 | — |
| `read(borrow values[1 .. 3], 2)` | `array-index-out-of-bounds` | `values[index]` in the function |
| `read(borrow values[1 .. 5], 0)` | `array-range-out-of-bounds` | `borrow values[1 .. 5]` at the call site |

The start and end are each evaluated once, in order. Evaluation reaches the next argument only if the range is valid. The last call borrows the whole array and reads index 3, printing the original 40.

Look for `slice-view` in `cerune emit-ir examples/runtime_slice.ceru`. The `$slice_range` helper checks the bounds and `$slice_index` checks the index. With `$capture_failures` enabled, `Err` carries the same NodeId, SourceId and byte positions as an ordinary stop. Taking a subslice checks the bounds against the length of the slice received by the function.

### Finding the expression that overflowed

The [packet example](../../examples/runtime_arithmetic.ceru) multiplies the item count by the size of one item and adds eight bytes for the header. Here `max` is the largest `u64` value.

| Call | Result | First failing expression |
| --- | --- | --- |
| `packet_size(3, 4)` | 20 | None |
| `packet_size(max, 2)` | `integer-overflow` | `count * item_bytes` |
| `packet_size(max, 1)` | `integer-overflow` | `payload + 8` |
| `packet_size(max - 8, 1)` | `max` | None |

Inspect `emit-ir` for the check `item_bytes > 0 && count > max / item_bytes` before the multiplication. The division runs only when `item_bytes` is positive. The addition checks `payload > max - 8`. Operands are evaluated once from left to right. Each check and its operation use the same values.

A shift count must be at least zero and less than the integer width in bits. The expression `1u8 << 8` reports `invalid-shift-count`. The expression `2u8 << 7` reports `integer-overflow` because 256 exceeds the range of `u8`.

### Reading an array element

The [array example](../../examples/runtime_index.ceru) copies a fixed array into a dynamic array named `values`. The expression `rt::attempt::<i64>(values[1])` returns 20 in `Ok`. A negative index or one at or beyond the length returns `Err` with `array-index-out-of-bounds` and the read site. Even with three slots reserved, an array containing one element only allows a read at index 0.

Inspect `rows[i()][j()]` in `emit-ir`. The program calls `i()` once and checks the row. Only if the row exists does it call `j()` once and check the column. The result identifies the first failing read by NodeId and Span.

The example stores two eight-byte integers. Reads borrow those 16 bytes, so even with a 16-byte limit the caller can update `values[1]` to 30 after handling the error. With a 15-byte limit the initial copy stops with `allocation-limit-exceeded`.

In `array_copy([8])[0] / array_copy([2])[0]`, the first temporary array is released after the left operand is read. The right operand can reuse those eight bytes, so an eight-byte limit is enough to compute 4.

### Assigning an array element

In the [assignment example](../../examples/runtime_assignment.ceru), `rt::attempt::<i64>(update(row, col, divisor))` calls a function containing this assignment.

```ceru
rows[row][column(col)] = replacement(divisor);
```

Valid rows and columns are 0 and 1. Calling `column` prints `column`, and calling `replacement` prints `value`.

| Arguments | Output before the result | Result received by the caller |
| --- | --- | --- |
| `2, 0, 0` | None | Out of bounds at `[row]` |
| `0, -1, 0` | `column` | Out of bounds at `[column(col)]` |
| `0, 1, 0` | `column` → `value` | Division by zero at `24 / divisor` |
| `0, 1, 3` | `column` → `value` | Updated value 8 |

Inspect `update` in `emit-ir` for an `array.check-index` instruction per subscript. Each subscript is evaluated once and the check and store use that same value. An ordinary call stops at the failing check. An `attempt` returns its NodeId and source location in `Err`.

### Converting integers

The [conversion example](../../examples/runtime_conversion.ceru) uses `rt::attempt::<u8>(convert<u8>(value))` to convert an `i64` to a `u8`. Values 0 and 255 pass through. For −1 and 256 the result contains `integer-conversion-out-of-range` and the location of the conversion. The spelling `u8(value)` has the same behavior.

Inspect `emit-ir` to see the range checks in the original type before conversion. For example, converting `u64` to `i64` only needs to check whether the value exceeds 9223372036854775807. If evaluating the argument fails first, the result identifies that operation and its reason.

### Conversions involving floating-point numbers

The [conversion example](../../examples/runtime_float.ceru) converts the same value in two ways. With `round<u8>(255.5)`, rounding produces 256, so `attempt` reports `conversion-out-of-range`. With `saturating_round<u8>(255.5)` the result is 255.

| Conversion | Checks in order |
| --- | --- |
| Float → integer, exact | Nonfinite input → negative zero → range → fractional part |
| Float → integer, checked rounding | Nonfinite input → range of the rounded result |
| Integer → float | Significant bits. `f32(16777216)` succeeds and `f32(16777217)` reports `conversion-inexact` |
| `f64` → `f32` | NaN → range of finite values → exact representation |
| `f32` → `f64` | NaN reports `conversion-nan`. Infinities retain their sign |

Inspect `byte` in `emit-ir` to follow the checks after a single evaluation of the argument. For `byte(42.5)`, the program converts the integer part 42 back to the original type for comparison and reports `conversion-inexact` at `convert<u8>(value)`. If the argument fails first, the result identifies that earlier expression and its reason.

### Conditions and loops

The [condition example](../../examples/runtime_conditions.ceru) prints the dividend on entry to `divide`. The output shows when the condition or update calls that function.

| Call | Output in order | Evaluation |
| --- | --- | --- |
| `report(0, 2)` | `0` | A true `n == 0` skips the right side of `||` and returns 0. |
| `report(8, 2)` | `8 → 4 → 2 → 8` | The condition prints 8. Each `continue` runs the update, printing 4 then 2. At 1, `break` exits and the function returns 8. |
| `report(8, 0)` | `4 → division-by-zero` | A false `d != 0` skips the right side of `&&`. The first update prints 4 before division fails. |

The caller then prints `continued`. Inspect `emit-ir` to see the branch that evaluates the right operand and the condition test that follows each update.
