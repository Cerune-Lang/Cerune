# Handle input while waiting for a child process or TCP

[日本語](async-io.ja.md) · [TCP example](../../examples/network/README.en.md) · [Child process example](../../examples/process_execution/README.en.md)

A blocking Git call in a button handler delays the next click until Git exits. Save the ticket when starting Git and check for a result on each timer event.

```text
click  → jobs::start(request) → Ticket { id, state }
                                │
input  → select another item    │
timer  → jobs::poll(id) ────────┼→ Pending     wait for another event
                                ├→ Ready       collect the result once
stop   → jobs::cancel(id) ──────┤
timer  → jobs::poll(id) ────────┴→ Cancelling  or Cancelled with progress
```

## Choose an operation

| Module | Start | Poll result |
| --- | --- | --- |
| `std:process::task` | `start(request)` | `task::Poll<process::Outcome>` |
| `std:net::tcp::task` | `send(name, bytes)`, `receive(name, max)`, `receive_exact(name, count)` | `task::Poll<tcp::Outcome>` |

Import `std:task` for `Ticket`, `State` and `Poll<T>`. A child uses the existing executable registrations and limits. Transfer data after `std:net::tcp` connects or the server accepts a connection. Opening and closing a connection are synchronous.

1. An accepted request returns `Pending` and a positive ticket number. Each execution can hold one child task and one TCP transfer. A second request of the same kind returns `Busy` until collection. Synchronous operations on a leased connection return `PermissionDenied`.
2. Ticket zero indicates a rejected submission. `Busy` indicates an outstanding request, `Unconfigured` a missing connection and `Unavailable` a setup failure. Check the existing `Outcome` for request errors such as an unregistered name or a limit violation.
3. On `Ready`, inspect the exit code or transfer status. `Cancelled` also carries confirmed progress and any child cleanup report. Already sent bytes or changes to external state may persist. A collected number or a number from the other service yields `Unknown`.
4. The first of cancellation and publication wins. If cancellation wins, expect `Cancelling` during cleanup. If publication wins, the completed result remains available as `Ready`. Failure to collect a worker result releases reservations and returns `Unavailable`.

Keep the item and ticket from the time of submission. If the user changes selection, apply the reply to its original item. When refreshing the same item, collect the old result and use the newer one for display.

## Wait when there is no other work

The [command-line example](../../examples/network/async_echo.ceru) needs the next reply before it can continue. Repeating `poll` uses CPU time and records many identical `Pending` states. In development builds both modules provide `wait(id: u64) -> task::State`.

```text
ticket → wait(id) → Ready     → poll(id) → collect the result once
                  → Cancelled → poll(id) → collect progress up to cancellation
                  → Unknown               invalid or already collected ticket
                  → Unavailable           worker lost, reservations released
```

- `wait` blocks the calling thread. Use `poll` on timer events in a GUI.
- The original timeout continues to run. Cleanup can take additional time. A timed-out operation can be `Ready`, so check the result returned by `poll`.
- Repeated waits return the same state while the result awaits collection. Another request of the same kind returns `Busy` and a leased TCP connection remains in use.
- A `process.wait` or `tcp.wait` record refers to the original ticket and starting expression. Look for byte counts in `take`. Use `--trace-tcp` for TCP records.

## Find the call that prevents code generation

Try generating C for the [asynchronous TCP example](../../examples/network/async_echo.ceru). The diagnostic points to `jobs::wait(ticket.id)` on line 10. You can check whether the generator can handle the wait before opening a connection.

```sh
cerune emit-c examples/network/async_echo.ceru --target x86_64-unknown-linux-gnu
```

```text
async_echo.ceru:10:9 → jobs::wait(ticket.id) → std:net::tcp::task → task.tcp.wait
```

C, LLVM, QBE, WAT and Native trace the operation back to a call in the importing file. Imports retain functions even when you use only a type. When there is no caller, the diagnostic points inside the standard module. `build native` checks these calls before reading runtime archives. Applications using asynchronous tasks can run on HIR, MIR, SSA and VM.

The development compiler can [save applications using `std:process::task`](owned-routes.en.md#keep-the-screen-responsive-while-git-runs) in IR 48 or VM 42. Each run uses the supplied process grants and starts with an empty ticket table. Run applications that use asynchronous TCP from source.

## Run and inspect

HIR, MIR, SSA and VM use the same runtime. Child process connections support Windows and Linux. C, LLVM, QBE, WAT and Native report unsupported asynchronous operations during generation.

```sh
cerune project test --manifest examples/network/Cerune.toml --tests examples/network/Cerune.test.toml --allow-read examples/network
```

Each route gets an independent local peer. Compare bytes in both directions and program output. Repeating a request against a live service can repeat external effects.

With `--trace <new-file>`, a `task` row identifies the operation, ticket, original NodeId and byte span, state and timeout. The `take` row includes confirmed byte counts and timeout status. Add `--trace-tcp` to include TCP events. Records omit arguments and payloads.

Cancelling a Windows pipe read can leave its final byte count unknown. When a child result has `progress_known` set to false, counts are confirmed lower bounds. Once all transfers have ended, cancellation replies arrived and the child and handles were reclaimed, the next request can open a fresh connection from the same registration. Incomplete cleanup or an invalid notification disables the registration.

When a window closes with outstanding work, the executor requests cancellation, joins the workers and releases the reserved arrays. A result left uncollected at exit carries `discarded: true`.

The log follows the order in which the program observes events. OS completion times are outside the log. Tests hold back publication to cancel first, then exercise cancellation after publication. The number of pending polls can vary.
