# Virtual standard modules

[日本語](standard-modules.ja.md) · [Using and extending the standard library](standard-library.en.md)

The compiler bundles the standard module sources. For example, `import "std:io" as io;` makes `io::read_line(4096)` available to read a line of up to 4096 bytes. `print` and `flush` are built-in statements.

Use these names in `import` declarations. Modules added since the v0.13.0 release are marked “v0.14.0 development”.

| Task | Module |
| --- | --- |
| Lines and arguments | `std:io`, `std:env` |
| [Numeric limits, math constants, fixed units and ASCII](../reference/language.en.md#standard-module-constants) | `std:num::limits`, `std:num::float::limits`, `std:math::constants`, `std:time::units`, `std:bytes::units`, `std:ascii` |
| Numbers, strings and bytes | `std:num`, `std:num::range`, `std:num::float`, [`std:num::format`](standard-library.en.md#formatting-integers), `std:string`, `std:string::order`, `std:string::split`, `std:string::edit`, `std:bytes` |
| Collections, math and pseudorandom sequences | `std:collections`, [`std:collections::fifo`](standard-library.en.md#reusing-slots-in-a-queue), [`std:collections::arena`](standard-library.en.md#an-arena-of-basic-blocks), [`std:collections::bitset`](standard-library.en.md#bit-sets), [`std:collections::deque`](standard-library.en.md#double-ended-queues), `std:collections::ordered`, `std:collections::search`, `std:collections::select`, `std:collections::sort`, `std:math`, `std:random` |
| Read Unicode scalars (v0.14.0 development) | [`std:string::scalars`](standard-library.en.md#reading-one-scalar-at-a-byte-offset) |
| Transform and summarize arrays (v0.14.0 development) | [`std:collections::transform`](collection-transform.en.md) |
| [Maps and sets](collection-map-set.en.md) (v0.14.0 development) | [`std:collections::map`](../../src/standard/collections_map.ceru), [`std:collections::set`](../../src/standard/collections_set.ceru) |
| [Hash tables and key equality](collection-hash.en.md) (v0.14.0 development) | [`std:collections::hash`](../../src/standard/collections_hash.ceru) |
| Path strings | `std:path` |
| Values and failures | `std:option`, `std:result`, `std:runtime` |
| Files | `std:fs`, `std:fs::bytes` |
| Subprocesses | `std:process`, `std:process::run` |
| Databases | `std:db`, `std:db::run` |
| TCP | `std:net::tcp`, `std:net::tcp::server`, `std:net::tcp::lease` |
| HTTPS | `std:net::https` |
| C functions | `std:ffi` |
| Drawing and GUI | `std:draw`, `std:draw::space`, `std:draw::batch`, `std:gui`, `std:gui::drag` |
| Asynchronous operations | `std:task`, `std:process::task`, `std:process::session`, `std:net::tcp::task` |
| Elapsed time | `std:time` |
| Value checks | `std:test` |

## Check a computed value

Run [the midpoint example](../../examples/modules/checks.ceru) with `cerune run examples/modules/checks.ceru`. The midpoint of 0.2 and 0.4 evaluates to `0.30000000000000004`. If it falls within 0.000001 of 0.3, the next check receives the actual value.

```cerune
import "std:test" as test;
print(test::near((0.2f64 + 0.4) / 2.0, 0.3f64, 0.000001, 0.0));
```

The [check functions](../../src/standard/test.ceru) return `Result<T, test::Failure>`. On success, `Ok` carries the first argument.

| Call | Passes when | Reason for a mismatch |
| --- | --- | --- |
| `check(condition)` | The condition is true | `Condition` |
| `equal(a, b)` | `a == b` | `ExpectedEqual` |
| `different(a, b)` | `a != b` | `ExpectedDifferent` |
| `near(a, b, absolute, relative)` | Either error is at or below its tolerance | `OutsideTolerance` |

`near` uses one type (`f32` or `f64`) for all four arguments. A negative, infinite or NaN tolerance returns `InvalidTolerance`. Next, an infinite or NaN operand returns `NonFinite`. The absolute check accepts two zeros. Relative error divides the absolute difference by the larger magnitude. For opposite signs, divide each magnitude first and add the ratios to avoid overflow in the difference.

Use [`?`](error-handling.en.md) to return the first `Err` to the caller. In a project test, compare the printed result with the expected output. Integer division by zero in an argument stops at that expression. The [regression tests](../../tests/modules/values.rs) check the location and prior output.

## Summarize and search part of an array

Run the [sample window](../../examples/sample_window.ceru) with `cerune run examples/sample_window.ceru --array-heap-limit 0`. The functions read a portion of a fixed array.

```text
original index          0    1    2    3    4    5
samples                -1   10   12   12   25   90
borrow samples[1 .. 5]      10   12   12   25       → sum = 59
index in this window         0    1    2    3       → first 12 at position 1
```

| Function | Result and rules |
| --- | --- |
| [`math::sum`](../../src/standard/math.ceru) | Add in order starting at zero in `T: Number`. Empty inputs give zero. Integer overflow stops at the addition |
| `math::min(a, b)`, `math::max(a, b)` | Smaller or larger of two numbers of the same type. A tie keeps the left value including its zero sign. The first NaN takes precedence |
| `math::isqrt(n)` | Integer square root of a `u64`. Binary search for the largest integer whose square fits within `n` |
| [`collections::get`](../../src/standard/collections.ceru) | Return the item as `Option<T>`. Negative indices and positions past the last element give `None` |
| `collections::position` | First match by `==`, as `Option<i64>` |
| `collections::lower_bound` | First position whose integer value is at least the requested value, or the length if all are smaller, including zero for an empty input. Supply a sequence in ascending order |
| `collections::without_at` (v0.14.0 development) | Return an array omitting the element at the given index and preserving the order of the rest. An out-of-range index gives a copy of all elements |

For a `borrow` argument the compiler uses the original element type. Index evaluation, range checks and the actual call follow the same order as with explicit type arguments. An item returned from `get` follows ordinary copy rules.

In v0.13.0, use a `for` loop to add each batch’s weight to the crate weight. In the v0.14.0 development build, the [parcel example](collection-transform.en.md) uses `map` to weigh each batch, then passes the crate weight and an addition function to `fold`.

If you only need the total, [choose a fold to suit the input](collection-transform.en.md#get-the-same-total-from-batch-records-and-two-columns). If each batch record holds an array of box weights, `fold_rows` borrows the record to read the weights. For two columns of counts and weights per box, `try_zip_fold` pairs the values at each position.

`map_rows` collects one result per row in an array. To [stop at the first error](collection-transform.en.md#returning-the-first-error), use `try_fold` or `try_fold_rows` with a function `step` that returns a `Result`. The first call receives the initial value as its first argument. Each later call receives the value from the previous `Ok`. If `step` returns `Err`, the fold returns that error to the caller.

| Function in `std:collections::transform` | Callback type (`res` refers to `std:result`) | Example |
| --- | --- | --- |
| `map_rows` (`T: Record`) | `fn(borrow T) -> U` | [`weigh` borrows each parcel record](collection-transform.en.md#weigh-each-parcel-by-borrowing-its-record) and adds up the weights of its contents. |
| `try_fold` | `fn(A, T) -> res::Result<A, E>` | Read each [axis length](../../examples/shape_product.ceru) by value and report the index of the first axis with a negative length. |
| `try_fold_rows` (`T: Record`) | `fn(A, borrow T) -> res::Result<A, E>` | Borrow each [layer record](../../examples/layer_chain.ceru) and compare its input count with the preceding layer’s output count. |

### Look up stock movements by warehouse ID

The [inventory lookup in v0.13.0](../../examples/lookup_field.ceru) uses `equal_range` to find matching rows in a sorted column of warehouse IDs. With the v0.14.0 development build, use `cerune run examples/inventory_map.ceru` to read [the same six records](../../examples/inventory_map.ceru) in the order the movements took place.

- Import `std:collections::set` as `set` and record the warehouse IDs in the set `seen`. It lists the IDs in order of first appearance, `[10, 4, 12]`. The call `set::contains(borrow seen, 11u64)` returns `false`.
- Import `std:collections::map` as `dict` and store each warehouse's row count and net change in the map `stock`. The call `dict::get(borrow stock, 11u64)` returns `None`. Looking up warehouse 12, which received two units and shipped two, gives `Some{value: (2, 0)}`.

Start with `empty` for both [maps and sets](collection-map-set.en.md). On success, `try_insert` returns `Ok` containing the updated map or set. On failure, `Err` holds an `InsertError` from `std:collections`. The `remove` function returns a copy without the requested ID. You can still read the original.

### Replay a sequence

[`random::next_u31(state: u32) -> u32`](../../src/standard/random.ceru) computes `(state × 48271) % 2147483647` using `u64`. Pass the last result into the next call. The [argument example](../../examples/arguments/seed.ceru) with `-- 1337 3` yields `64538327 → 1478294467 → 18110394`. Choose a seed from 1 through 2147483646 for a varying sequence. Zero and multiples of the modulus give a stream of zeros. Use this generator for reproducible experiments and test data.

## Read integers stored low byte first

Check the byte order before reading an [ELF header](../../examples/files/elf_header.ceru) or [relocation](../../examples/files/elf_relocation.ceru). In little-endian order the two bytes `34 12` represent `0x1234`, or 4660.

```cerune
import "std:bytes" as b;

packet: [u8; 4] = [99, 52, 18, 77];
print(b::read_le(borrow packet[1..3], 0, 2)); // Some{value: 4660}
print(b::read_le(borrow packet[1..3], 1, 2)); // None{}
print(b::encode_u16_le(4660));                // [52, 18]
```

`read_le` takes an `i64` offset from the start of the borrowed range and an `i64` width, both in bytes. It returns `Some` in `Option<u64>` when the width is 1 through 8 and all requested bytes are present. A negative offset, a short range or an invalid width yields `None`. Checking the width before testing `offset ≤ length − width` avoids addition overflow even at the maximum `i64` offset.

In the [write example](../../examples/files/little_endian_fields.ceru), `encode_u16_le`, `encode_u32_le` and `encode_u64_le` take a `u16`, `u32` and `u64` respectively. They return fixed arrays of 2, 4 and 8 bytes. Conversion uses zero dynamic array capacity. The caller chooses where to store the result.

## Inspect text and paths

In the [record example](../../examples/path_record.ceru), NUL follows `src/星.ceru`. The first NUL is at byte offset 12, so `string::find` returns `Some(12)`. UTF-8 offsets start at zero.

- [`string::starts_with`, `string::ends_with`, `string::find`](../../src/standard/string.ceru) and their [`bytes` counterparts](../../src/standard/bytes.ceru) compare exact bytes. An empty needle matches both ends and its first position is zero. A missing match gives `None` in `find`.
- [Decode a selected range](strings.en.md) with `string::try_from_utf8_slice(borrow bytes[start..end])`. Use `string::validate_utf8_slice` for validation alone.
- `string::slice(text, start, end)` returns a half-open range as `Option<string>`. Negative, reversed, out-of-range or mid-scalar offsets give `None`. Equal valid positions give the empty string and the full range returns the original value. Other valid ranges copy just the requested bytes to a temporary array. Array and string allocation limits still apply.
- [`string::find_in` and `range_equals`](../../examples/string_range.ceru) search and compare fields using offsets into the original string. Use `valid_range` to check both positions.
- [Read symbols in name order](../../examples/symbol_order.ceru) with `std:string::order` for comparisons and `std:collections::sort` for indices. Equal names retain their source order.
- In the v0.14.0 development build, [find the moon in a shop name](../../examples/scalar_positions.ceru). Use the range from `next` in `std:string::scalars` to extract the four bytes of `🌙`.
- [`std:string::split`](../../examples/split_fields.ceru) provides `once` to take the text on each side of the first separator and `range` to locate the next separator by byte offset.
- In Cerune v0.13.0, [`std:num::float`](float-parsing.en.md) provides `parse_f32_in` and `parse_f64_in` to read a numeric field directly from the original string.
- [`string::join(borrow parts, separator)`](../../examples/string_join.ceru) joins strings in the borrowed range in order. Pass `""` to place each element’s UTF-8 bytes directly after the previous element.
- [`path::file_name` and `path::extension`](../../src/standard/path.ceru) take a string and `Separators::Slash {}` (`/`) or `Separators::SlashOrBackslash {}` (`/` and `\`). An empty final component gives `None`. A missing dot or a last dot at the start or end of the component gives no extension. These functions operate on text. When opening a file, `std:fs` enforces access permissions and path checks.

## Resolution and identity

- Imports starting with `std:` must match a name in the table exactly. An unknown name produces an error at the import.
- Preserve existing relative `.ceru` resolution. Add no environment variables, search paths, network downloads, or general package manager.
- Register each standard module once per compilation. Aliases and imports from multiple user files share ordinary struct/enum definitions across all backends.
- `modules::from_source` resolves in-memory source and bundled modules only, rejecting relative file imports. compile(&str) and compile_to_ir(&str) use this path without implicit file I/O. APIs taking a single SourceFile preserve their existing behavior without resolving imports; use modules::from_source when the full SourceMap including standard sources is needed.

The subprocess execution module is named `std:process::run`. Update imports using the previous spelling `std:process/run` to the new name. The entire import string is matched as a reserved identifier. Types come from `std:process` and the execution function comes from `std:process::run`.

## Check calls and types from previous releases

In v0.13.0, [`std:string`](../../src/standard/string.ceru) adds `join` to combine strings and `find_in` to search a byte range. A change to the imported module text changes `source_sha256` even for an application that only calls older functions. Run `cerune project check --manifest Cerune.toml --allow-read . --sources --json` before and after the upgrade. Compare the `files` entries for each target to identify changed modules. After review, pass the new value to [`--source-sha256`](project-core.en.md).

Changing `max` from `u64` to `u32` in `std:net::tcp`'s `receive(name: string, max: u64) -> Outcome` would break programs that pass a `u64`.

Run `cargo test --locked --lib modules::compatibility`. The [test](../../src/modules/compatibility.rs) imports and type-checks current modules under their published names.

| Release | Modules | Public declarations | Aliases used in declarations |
| --- | ---: | ---: | ---: |
| [v0.11.0](../../tests/fixtures/standard-v0.11.0.txt) | 26 | 207 | 10 |
| Total including the [v0.12.0 additions](../../tests/fixtures/standard-v0.12.0-additions.txt) | 33 | 240 | 15 |

A change to a parameter name or type, a generic constraint, an array length, `borrow` or an enum variant reports the module and previous declaration. When updating function bodies, also check [execution results and stop locations](../../tests/modules/upgrade_v012.rs).

## SourceId and observation

SourceIds are compilation-local registration-order identifiers: register the entry first, then traverse dependencies in declaration order. Do not reserve a fixed numerical ID for std:io or assume IDs match across compilations.

SourceMap distinguishes user and standard sources. Each standard source records its import name from the list above and contract version 1. emit-sources includes its text, SourceId, kind, identifier, and version, without inventing a filesystem path. Preserve anonymous spans and manifests for existing single-source inputs without standard modules.

The input operation's Span refers to its location in the bundled function. The caller's HIR Call retains the user's Span, allowing observation of the relationship between caller, function, and input operation. Never render a virtual-source diagnostic against the same offsets in a user file.

## Line/EOF and common IR

Public enum ReadLine has Line { text: string } and End. Its bundled function body remains observable. Only reading itself becomes a common IR operation; ordinary enum/match and ownership lowering are reused.

The internal operation returns strict UTF-8 text; an empty string represents confirmed EOF. Blank lines remain nonempty because LF/CRLF are preserved, allowing the bundled wrapper to convert this representation into Line/End. The internal operation is not a public user name; resolve the dedicated call in bundled source into an internal AST name.

Preserve the [line-input contract](line-input.en.md), including limits, consumption, failures, budgets, and origins. That document tracks route support; unsupported routes must not substitute success or EOF.

## Execution and checks

Pass Input and Output explicitly to HIR/MIR/SSA `run_with_io` or VM `run_bytecode_with_io`. Existing capture APIs keep input unconfigured. [CLI and generated C/LLVM/QBE/Native](stdin-connections.en.md) connect actual stdin. [Versioned WAT input hosts](wat-input-host.en.md) are also implemented. Native lowers input from ordinary/SSA MIR through LIR, ASM, and self-encoded Object. Unused functions are retained, so importing std:io alone includes input support in generated artifacts.

The [Cerune line-input fixture](../../tests/fixtures/line_input.ceru) executes print → flush → read_line → match. [Differential tests](../../tests/standard_input.rs) supply independent identical inputs to four executors and check [expected output](../../tests/fixtures/line_input.stdout), operation order, failures, and ownership. A [real stdin example](../../examples/stdin/README.en.md) is also tested across all routes.

```sh
cargo test --test standard_input
cargo run -- emit-sources tests/fixtures/line_input.ceru
cargo run -- emit-ir tests/fixtures/line_input.ceru
```

## Program arguments: std:env

Bundled arg_count/arg/Argument declarations reuse the same SourceMap, name resolution and enum lowering. HIR/MIR/SSA/VM, CLI and generated C/LLVM/QBE/WAT/Native are connected. See the [contract and remaining work](dogfooding-inputs.en.md) and [example](../../examples/arguments/README.en.md).

## Pure integer parsing

`std:num` provides `parse_i64(string) -> ParseI64`. Bundled Cerune source implements the checks; routes only add internal common-IR byte access. See the [syntax, range and origin contract](integer-parsing.en.md).

## File operations in std:fs

The bundled virtual source declares `read_text` and `write_new`. Common IR connects them to explicit file connections in HIR/MIR/SSA/VM. Windows/Linux CLI uses `--file-root` for OS connections. Generated C/LLVM/QBE select connections with a dedicated startup marker. WAT supports versioned hosts, including a Windows/Linux [real-OS reference host](../../experiments/wat_host/README.en.md). Native Windows/Linux OS connections are also implemented. See the [contract and Rust APIs](file-io.en.md) and [save/readback example](../../examples/files/README.en.md).

Use `read_bytes` and `write_bytes_new` from `std:fs::bytes` for binary data. Both take a limit in bytes.

## Calling C functions with std:ffi

[Check a name selected at runtime and the argument types](c-ffi.en.md) to obtain a status and result.

## Subprocess data types in std:process

Import [request and result types](subprocess-values.en.md) from `std:process` and the execution function from `std:process::run`. See the [value examples](../../examples/process_results/README.en.md) and [connections by route](subprocess-execution.en.md).

## SQLite and TCP

`std:db` provides SQL values, rows, statements and transaction finish modes. Pass a request to `run` from `std:db::run`. See the [SQLite examples](sqlite.en.md).

Use `std:net::tcp` to connect, send, receive and disconnect. Use `std:net::tcp::server` to listen and accept connections. Use `std:net::tcp::lease` to hand off responsibility for closing a stream. See the [TCP examples](tcp-client.en.md).

Use `tcp::connect_tls` for encrypted transfers or `https::get` for a registered path. [TLS clients and HTTPS GET](secure-clients.en.md)

## std:draw / std:draw::space

`std:draw` transforms points and sends shapes one frame at a time. `std:draw::space` clips lines and triangles at the near plane and projects them into `std:draw`. [2D and 3D examples](../../examples/gui/README.en.md)

## std:draw::batch

[Waves](../../examples/gallery/waves.ceru) sends 140 commands per row. `submit` checks up to 256 commands in order. [Transfer details](gui.en.md)

## std:gui

The [GUI example](../../examples/gui/README.en.md) reads events with `std:io` and writes complete frames. The [host protocol](gui.en.md) describes the order and lifetime of these operations.

`std:gui::drag` tracks the [dragged item and destination](gui-interaction.en.md) and reports a drop or cancellation.

## Handle input while waiting

`std:process::task` and `std:net::tcp::task` use tickets from `std:task` to check progress and collect results after cancellation. With `std:process::session`, [read the first line from a running child](async-io.en.md#check-the-first-line-while-the-child-is-running), close stdin and use the same ticket to collect the final result with `poll` from `std:process::task`.

## Elapsed time with std:time

After `import "std:time" as time;`, `time::monotonic_ns()` returns elapsed nanoseconds as `u64`. The first read in each execution returns zero. Timer resolution can produce equal consecutive readings. A decreasing clock stops with `clock-reversed` and overflow with `clock-out-of-range`.

HIR, MIR, SSA, the VM, C, LLVM, QBE, Native and the [WAT host](../../experiments/wat_host/README.en.md) read in the order they execute `time.monotonic_ns`. Short-circuiting skips a read. WAT library exports diagnose clock reads at generation time.

Generated C includes the clock code. LLVM, QBE and Native pass the call site to `cerune_clock_v1_read` and link the [same C11 code](../../src/codegen/clock/runtime.c.inc). It reads `QueryPerformanceCounter` on Windows and `clock_gettime(CLOCK_MONOTONIC)` on POSIX. An OS read failure stops with `clock-unavailable`. Live readings depend on the OS and execution conditions.

The `clock` event in `--trace` records `ns`, the caller's NodeId and source span. Live time includes trace overhead. [Replay the same readings](../reference/cli.en.md) for comparisons with tracing enabled and disabled. Rust hosts get a fresh clock from `RunResources::new` and can set its `clock` field to a clock built with `Clock::replay`.
