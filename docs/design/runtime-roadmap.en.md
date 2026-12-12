# Standard modules and external calls

[日本語](runtime-roadmap.ja.md) · [Roadmap](language-roadmap.en.md) · [Bundled sources](../../src/standard)

## Search borrowed bytes in v0.8.0

[Repolarium](https://github.com/Cerune-Lang/Repolarium) reads NUL-delimited Git records. [Symnexa](https://github.com/Cerune-Lang/Symnexa/pull/8) checks the ELF prefix and finds the end of a symbol inside the string table. Both need offsets relative to a borrowed slice. The compiler now bundles [the same two Cerune functions](../../src/standard/bytes.ceru) as `std:bytes`. [Run the examples](../../examples/repolarium/search.ceru) with `--array-heap-limit 0`.

## The 22 modules in v0.9.0

Names omit `std:`. See [virtual source resolution](standard-modules.en.md) and each operation's design for route coverage.

| Task | Modules | What to check |
| --- | --- | --- |
| Inspect a result | `option`, `result`, `runtime` | Inspect the reason and location of [supported expression failures](runtime-diagnostics.en.md). Prior output and committed updates remain visible. |
| Draw | `draw`, `draw::space`, `draw::batch`, `gui` | Replay [frames and input](gui.en.md) and compare pixels on one display. |
| Search bytes | `bytes` | Check the prefix or find the first match in a borrowed range. |
| Call C functions | `ffi` | Select a [registration](c-ffi.en.md) by name and inspect status, progress and cleanup. |
| Read values | `string`, `num`, `num::float` | Count UTF-8 bytes and Unicode scalars, parse integers and floating-point values. |
| Supply inputs | `io`, `env` | Distinguish [a line from EOF](line-input.en.md) and retrieve arguments. Direct Windows console input is unsupported. |
| Save or launch | `fs`, `fs::bytes`, `process`, `process::run` | Read and create files in a [selected directory](file-io.en.md). Inspect a [registered child process](subprocesses.en.md) result. |
| Update rows | `db`, `db::run` | Bind values and test commit and rollback with [SQLite](sqlite.en.md). |
| Communicate | `net::tcp`, `net::tcp::server` | [Connect or listen](tcp-client.en.md) by registered name. `receive` returns available data. `receive_exact` reads until the requested count, EOF or failure. |

## [Follow four bytes through a call and cleanup](c-ffi-bytes.en.md)

[WAT and JS/TS bindings](wat-js-bindings.en.md) let a host call Cerune functions with `i32` and `f64`. The [C ABI tests](c-ffi.en.md) call in the other direction. A static declaration and a dynamic request share one registry.

```text
Name allowed by operator → check types and calling convention → C test function
Source call site         → request four bytes → count or failure → cleanup
                           └ read-only record ──────────────────────┘
```

1. **Before the call**, check the registered name, types, length and calling convention. Expect zero calls on a missing name or type mismatch. Start with a trusted test library because in-process C code has the privileges of its host.
2. **During the call**, pass `00 FF 0D 0A`. Test success and failure after two bytes. Input lives for the duration of the call. Use the registered release function for output allocated by C. `--trace` records the call site, owner, input length, output limit, progress, output lengths and both return codes. The input payload and registered `context` go only to the C function.
3. **After the call**, compare call counts, processed data and releases of acquired resources using an independent peer per route. Check that observation adds no calls. Compare with a subprocess if a host must survive termination by foreign code.
4. **For notifications**, specify unregistration, reentry, thread choice and handling of late events during shutdown. Start by [replaying two presses and a close](gui.en.md).

## Asynchronous work and networking in v0.10.0

In Repolarium, select another entry while it checks several working trees. Today a user can stop before the next check starts. Next, request cancellation during a check and replay both possible orders of completion and cancellation.

Compare with synchronous calls using the same input and permissions. Tie start, deadline, cancellation and completion to the source call. Verify that a late result cannot overwrite the new selection. Use independent simulated peers or sanitized recordings for network tests. Track external operation counts in [#104](https://github.com/Cerune-Lang/Cerune/issues/104).

## Evaluating standard library additions

Clocks and randomness need reproducible input sources. HTTP over TLS also needs certificate checks and deadlines. Start with usage and failure examples and exercise existing modules first. Track declarations, route support, permissions and persistent effects in [#342](https://github.com/Cerune-Lang/Cerune/issues/342). Use [#341](https://github.com/Cerune-Lang/Cerune/issues/341) to review recoverable outcomes and reasons to stop.
