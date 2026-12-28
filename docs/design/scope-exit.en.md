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

## Why register a call?

Cerune programs can copy a connection name or a slot number. Closing the resource for every copy would risk closing the same resource twice.

| Approach | How the program identifies who releases the resource |
| --- | --- |
| `defer` | The code that acquired the resource names the function and supplies its arguments immediately. |
| A scoped construct such as `using` | Each resource type needs a known operation to run when leaving the block. |
| Automatic cleanup at the end of an owner's lifetime (RAII) | A single owner releases the resource. Transferring ownership passes that duty to the new owner. |

The development compiler accepts `defer` with existing functions. Each registration schedules a call. Registering twice with the same connection name schedules two calls. When returning a connection, decide who will close it after the handoff. [Issue #672](https://github.com/Cerune-Lang/Cerune/issues/672) tracks ownership transfer, detection of double release and reuse after release, and who waits for a cancelled operation to finish.

## Passing an array

`defer show(row);` saves the contents of a dynamic array at registration. Changing `row[0]` later leaves the value that `show` will read intact. The call consumes the saved array directly, avoiding a second allocation. A [capacity test](../../tests/dynamic_arrays.rs) prepares two single-element `[i64]` arrays, one for the argument and one for the result. Both fit in 16 bytes. With 15 bytes, execution stops while computing the result.

## What shows up in the record?

Run `cerune emit-ir examples/scope_exit.ceru`. Look for names starting with `$defer_arg_` for saved arguments and `$defer_result_` for a return value computed before cleanup. The compiler places ordinary calls at each exit. Calls from the same registration have distinct NodeIds and point back to the same `defer` statement. A stop inside the function points to the operation that failed.

- When `?` returns an error value, registrations reached so far run on the way out. To include cleanup status in the return value, call the release function directly before constructing the result.
- A runtime stop while computing an argument or return value ends execution at that operation. A stop during cleanup leaves subsequent calls unexecuted. Recovery after forced termination depends on the OS and peer.
- Many early returns can multiply the code generated for cleanup. The current compiler allows up to 65,536 generated calls and argument reads combined across all exits in one program. The diagnostic points to the registration that would exceed this limit.
