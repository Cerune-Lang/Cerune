# Standard modules and external calls

[日本語](runtime-roadmap.ja.md) · [Roadmap](language-roadmap.en.md) · [Bundled sources](../../src/standard)

## Search borrowed bytes in v0.8.0

[Repolarium](https://github.com/Cerune-Lang/Repolarium) reads NUL-delimited Git records. [Symnexa](https://github.com/Cerune-Lang/Symnexa/pull/8) checks the ELF prefix and finds the end of a symbol inside the string table. Both need offsets relative to a borrowed slice. The compiler now bundles [the same two Cerune functions](../../src/standard/bytes.ceru) as `std:bytes`. [Run the examples](../../examples/repolarium/search.ceru) with `--array-heap-limit 0`.

## Choose a standard module by task

In the [project comparison](ecosystem.en.md), Symnexa uses `bytes::encode_u32_le` to write four bytes of a relative address. Sashimi uses `bytes::read_le` to read lengths and positions. Paletta and Luve use [`str::slice`](../../src/standard/string.ceru), which returns `None` when an offset falls inside a UTF-8 scalar.

Names omit `std:`. See [virtual source resolution](standard-modules.en.md) and each operation's design for route coverage.

| Task | Modules | What to check |
| --- | --- | --- |
| Inspect a result | `option`, `result`, `runtime` | Inspect the reason and location of [supported expression failures](runtime-diagnostics.en.md). Prior output and committed updates remain visible. |
| Draw | `draw`, `draw::space`, `draw::batch`, `gui`, `gui::drag` | Replay [frames and input](gui.en.md) and compare pixels on one display. |
| Use constants | `num::limits`, `num::float::limits`, `math::constants`, `time::units`, `bytes::units`, `ascii` | Check the type and value of [one hour and thirty minutes expressed in minutes](../reference/language.en.md#standard-module-constants) without a clock connection. |
| Read and write bytes | `bytes` | Find the first match or check either end of a borrowed range. [Read and encode little-endian integers](../../examples/files/little_endian_fields.ceru). |
| Work with numbers | `math`, `collections`, `collections::ordered`, `collections::search`, `random` | Sum a [sample window](../../examples/sample_window.ceru) and replay a sequence. |
| Inspect names | `path` | Read a file name and extension from [a text record](../../examples/path_record.ceru). |
| Measure time | `time` | [Time a batch](../../experiments/timing/README.en.md) or replay a sequence of readings. |
| Check a value | `test` | [Check a midpoint](../../examples/modules/checks.ceru) and report a missed tolerance. |
| Call C functions | `ffi` | Select a [registration](c-ffi.en.md) by name and inspect status, progress and cleanup. |
| Keep equal names in source order | `string::order`, `collections::sort` | [Sort indices by name](../../examples/symbol_order.ceru) and read line numbers from the original array. |
| Find a symbol in a shop name (v0.14.0 development) | `string::scalars` | Find the byte offsets before and after [the moon](../../examples/scalar_positions.ceru) and read the matching bytes from the original text. |
| Deliver in arrival order | `collections::fifo` | Reuse [two slots](../../examples/packet_fifo.ceru). When both are full, deliver the oldest packet and retry. |
| Work at either end | `collections::deque` | [Schedule tasks](../../examples/task_deque.ceru). Put urgent work at the front and cancel the last task at the back. |
| Fill in branch targets | `collections::arena` | Assign an ID to the [loop header](../../examples/block_arena.ceru), add its body and exit, then fill in the two branch targets. |
| Track visited numbers | `collections::bitset` | [Traverse a loop](../../examples/reachable_blocks.ceru), skip blocks already visited and find blocks unreachable from the entry. |
| Split text | `string::split` | [Count bytes per field](../../examples/split_fields.ceru), including empty fields between adjacent separators and after a trailing separator. |
| Select rows and edit text | `collections::select`, `string::edit` | Keep [matching row indices](../../examples/matching_rows.ceru) and clear the selection when the query is empty. |
| Total weights and find matching parcels (v0.14.0 development) | `collections::transform` | Compute the [weight of each batch](../../examples/parcel_totals.ceru) with `map` and add the weights to the crate weight with `fold`. Borrow each row with `map_rows` for [an itemized list](../../examples/parcel_weights.ceru). Compare `fold_rows` and `try_zip_fold` in the [rows and columns example](../../examples/parcel_columns.ceru). Shorten one column and read both lengths from `Err`. Use `filter` to list [parcels over 500 g](../../examples/parcel_limits.ceru) and compare how many parcels `any` and `all` check. Check [axis lengths and layer connections](collection-transform.en.md#returning-the-first-error) with `try_fold` and `try_fold_rows` to locate the first invalid value. |
| [Total stock movements by warehouse](collection-map-set.en.md) (v0.14.0 development) | `collections::map`, `collections::set` | Check the [inventory example](../../examples/inventory_map.ceru). Warehouse 11 has no records. Warehouse 12 has two with a net change of zero. |
| [Look up declarations by name](collection-hash.en.md) (v0.14.0 development) | `collections::hash` | The [declarations and references example](../../examples/symbol_index.ceru) returns the latest declaration for each name. Distinct names remain accessible when their searches start at the same slot. |
| Format integers | `num::format` | Combine a hexadecimal offset and a decimal byte count in [one line of output](../../examples/integer_format.ceru). |
| Read values | `string`, `num`, `num::range`, `num::float` | [Validate a borrowed UTF-8 range](strings.en.md) and locate the first error. Count bytes and Unicode scalars, parse integers and floating-point values. |
| Supply inputs | `io`, `env` | Distinguish [a line from EOF](line-input.en.md) and retrieve arguments. Direct Windows console input is unsupported. |
| Save or launch | `fs`, `fs::bytes`, `process`, `process::run` | Read and create files in a [selected directory](file-io.en.md). Inspect a [registered child process](subprocesses.en.md) result. |
| Update rows | `db`, `db::run` | Bind values and test commit and rollback with [SQLite](sqlite.en.md). |
| Communicate | `net::tcp`, `net::tcp::server`, `net::tcp::lease` | [Connect or listen](tcp-client.en.md) by registered name. `receive` returns available data. `receive_exact` reads until the requested count, EOF or failure. Use `transfer` to issue a new ticket to the function responsible for closing the connection. |
| Use encrypted connections | `net::https` | Read a registered path with [`https::get`](secure-clients.en.md) and check the HTTP code, byte count and completion. Use `tcp::connect_tls` to send and receive over TCP. Both need a runtime built with `tls`. |
| Check child startup | `process::session` | Read the [first line of stdout](async-io.en.md#check-the-first-line-while-the-child-is-running), close stdin and collect the final result. |
| Handle input while waiting | `task`, `process::task`, `net::tcp::task` | Check [asynchronous operations](async-io.en.md) by ticket and inspect transferred bytes after cancellation. |

## [Follow four bytes through a call and cleanup](c-ffi-bytes.en.md)

[WAT and JS/TS bindings](wat-js-bindings.en.md) let a host call Cerune functions with `i32` and `f64`. Cerune v0.13.0 also supports `f32`. The [C ABI tests](c-ffi.en.md) call in the other direction. A static declaration and a dynamic request share one registry.

```text
Name allowed by operator → check types and calling convention → C test function
Source call site         → request four bytes → count or failure → cleanup
                           └ read-only record ──────────────────────┘
```

1. **Before the call**, check the registered name, types, length and calling convention. Expect zero calls on a missing name or type mismatch. Start with a trusted test library because in-process C code has the privileges of its host.
2. **During the call**, pass `00 FF 0D 0A`. Test success and failure after two bytes. Input lives for the duration of the call. Use the registered release function for output allocated by C. `--trace` records the call site, owner, input length, output limit, progress, output lengths and both return codes. The input payload and registered `context` go only to the C function.
3. **After the call**, compare call counts, processed data and releases of acquired resources using an independent peer per route. Check that observation adds no calls. Compare with a subprocess if a host must survive termination by foreign code.
4. **Notifications from C** use a [registration token and acceptance order](c-ffi.en.md). A Rust host receives two presses and a close once, then replays them in Cerune. A late call with the old token reports a closed registration.

## Handle input while waiting for a child or TCP

Use [v0.10.0 tickets and cancellation](async-io.en.md) in Repolarium to change selection during a Git query. Route results to their original item so late replies preserve the new selection. TCP tests give each route its own local peer. Track external operation counts in [#104](https://github.com/Cerune-Lang/Cerune/issues/104).

## Evaluating standard library additions

The [inventory lookup in v0.13.0](../../examples/lookup_field.ceru) finds rows with the requested warehouse ID and sums their changes. The [map example in the development build](../../examples/inventory_map.ceru) updates totals as goods arrive and leave. [Measurements with the same six records](../../experiments/timing/README.en.md#record-stock-changes-and-look-up-warehouses) compare the time to insert and look up records and the array space needed by each approach. To check only whether a warehouse has records, compare the ID column with a set.

Clocks and pseudorandom generators can replay the same input sequence. The [local HTTPS tests](../../tests/tcp_client/tls.rs) also exercise certificate name mismatches and early disconnects. Start with usage and failure examples and exercise existing modules first. Track declarations, route support, permissions and persistent effects in [#342](https://github.com/Cerune-Lang/Cerune/issues/342). Use [#341](https://github.com/Cerune-Lang/Cerune/issues/341) to review recoverable outcomes and reasons to stop.
