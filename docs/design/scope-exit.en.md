# Releasing resources on an early return

[日本語](scope-exit.ja.md) · [Development syntax](../reference/language.en.md) · [Runnable example](../../examples/scope_exit.ceru) · [Open questions in #672](https://github.com/Cerune-Lang/Cerune/issues/672)

## What happens if the second reservation fails?

The example reserves two numbered slots. Each successful reservation registers a call to release that slot. If a reservation fails, `?` returns the reason to the caller.

```cerune
first: i64 = reserve(1, busy)?;
defer release(first);
second: i64 = reserve(2, busy)?;
defer release(second);
```

Run `cerune run examples/scope_exit.ceru` to try three cases. The example's `release` prints each number as it runs.

| Busy slot | Registration order | Printed before returning | Value received by the caller |
| --- | --- | --- | --- |
| 1 | None | Nothing | `Err{error: 1}` |
| 2 | 1 | 1 | `Err{error: 2}` |
| Neither | 1, 2 | 2, 1 | `Ok{value: 3}` |

In the [TCP example](../../examples/network/echo.ceru), `defer close_echo();` follows a successful connection. If the peer ends its output before sending the greeting byte, the program finishes the read, prints a message, then disconnects. The helper prints the disconnect status. [Tests](../../tests/tcp_client.rs) use a fresh loopback connection per run and check the count and order of operations and the output with tracing enabled.

### Collect a receive result before disconnecting

The [display label example](../../examples/network/scoped_receive.ceru) registers `defer close_echo();` after connecting and `defer collect(ticket.id);` after starting the receive. The later registration runs first.

- If the label is missing, `label(header)?` returns `None` from the function. The `collect` helper requests cancellation, calls `wait` for the receive to finish, then calls `poll` to collect the result, including the number of bytes already received.
- With a label, evaluating the return value calls `wait` first. The later cancellation request leaves the completed result in `Ready`. The second `wait` in `collect` still leaves that result available for a single `poll`.

[Loopback tests](../../tests/tcp_client/tasks.rs) check both paths with tracing on and off for identical output, one connection and one disconnect. The `--trace-tcp` record shows one `tcp.take` for the same ticket before the disconnect.

### What if the caller keeps a copy of the ticket?

In the [child process example](../../tests/process_cli/handoff.ceru), `completed_copy` runs the deferred `finish(child)` before returning the ticket. Once `finish` collects the result, operations on any copy of that ticket yield `Unknown`. The next child gets a fresh ticket and keeps waiting for input when the program uses the old one.

To collect the result in the caller, register `defer` there. [Read the task records](async-io.en.md) to find the expressions that started the child, collected the result and used the same ticket again.

## Why register a call?

Cerune programs can copy a connection name or a slot number. Closing the resource for every copy would risk closing the same resource twice.

| Approach | How the program identifies who releases the resource |
| --- | --- |
| `defer` | The code that acquired the resource names the function and supplies its arguments immediately. |
| A scoped construct such as `using` | Each resource type needs a known operation to run when leaving the block. |
| Automatic cleanup at the end of an owner's lifetime (RAII) | A single owner releases the resource. Transferring ownership passes that duty to the new owner. |

The development compiler schedules one call per `defer` registration. Saving only a name can close a newer connection opened under that name before exit. Save a [close ticket](tcp-client.en.md#handing-a-connection-to-another-function) to guard against reuse. After transfer, a deferred close with the previous ticket returns `PermissionDenied` and the new holder can continue communicating.

## When cleanup fails

- The [file test](../../tests/file_io/mod.rs) prints 7 and schedules a save of `abc` followed by printing 9 before returning 8. If the write fails after one byte and close also fails, the output remains 7 and the file contains `a`. The record shows `WriteFailed` and `cleanup=failed`. The call points to the user's `defer` statement and the stop points to the write instruction in `std:fs`.
- In the [FFI test](../../tests/modules/ffi.rs), a deferred function copies a C buffer and releases it. If the call returns −7 and release returns −9, `CallFailed` retains both codes. Once the function returns, the next deferred call can read the release count.

## Passing an array

`defer show(row);` saves the contents of a dynamic array at registration. Changing `row[0]` later leaves the value that `show` will read intact. The call consumes the saved array directly, avoiding a second allocation. A [capacity test](../../tests/dynamic_arrays.rs) prepares two single-element `[i64]` arrays, one for the argument and one for the result. Both fit in 16 bytes. With 15 bytes, execution stops while computing the result.

## What shows up in the record?

Run `cerune emit-ir examples/scope_exit.ceru`. Look for names starting with `$defer_arg_` for saved arguments and `$defer_result_` for a return value computed before cleanup. The compiler places ordinary calls at each exit. Calls from the same registration have distinct NodeIds and point back to the same `defer` statement. A stop inside the function points to the operation that failed.

- When `?` returns an error value, registrations reached so far run on the way out. To include cleanup status in the return value, call the release function directly before constructing the result.
- A runtime stop while computing an argument or return value ends execution at that operation. A stop during cleanup leaves subsequent calls unexecuted. Recovery after forced termination depends on the OS and peer.
- Many early returns can multiply the code generated for cleanup. The current compiler allows up to 65,536 generated calls and argument reads combined across all exits in one program. The diagnostic points to the registration that would exceed this limit.
