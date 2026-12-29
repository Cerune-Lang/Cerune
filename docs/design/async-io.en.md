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
| `std:process::session` | `start(request, line_limit, startup_ms)` | `task::Poll<process::Outcome>` via `poll` from `std:process::task` |
| `std:net::tcp::task` | `send(name, bytes)`, `receive(name, max)`, `receive_exact(name, count)` | `task::Poll<tcp::Outcome>` |

Import `std:task` for `Ticket`, `State` and `Poll<T>`. A child uses the existing executable registrations and limits. Transfer data after `std:net::tcp` connects or the server accepts a connection. Opening and closing a connection are synchronous.

1. An accepted request returns `Pending` and a positive ticket number. Each execution can hold one child task and one TCP transfer. A second request of the same kind returns `Busy` until collection. Synchronous operations on a leased connection return `PermissionDenied`.
2. Ticket zero indicates a rejected submission. `Busy` indicates an outstanding request, `Unconfigured` a missing connection and `Unavailable` a setup failure. Check the existing `Outcome` for request errors such as an unregistered name or a limit violation.
3. On `Ready`, inspect the exit code or transfer status. `Cancelled` also carries confirmed progress and any child cleanup report. Already sent bytes or changes to external state may persist. A collected number or a number from the other service yields `Unknown`.
4. The first of cancellation and publication wins. If cancellation wins, expect `Cancelling` during cleanup. If publication wins, the completed result remains available as `Ready`. Failure to collect a worker result releases reservations and returns `Unavailable`.

Keep the item and ticket from the time of submission. If the user changes selection, apply the reply to its original item. When refreshing the same item, collect the old result and use the newer one for display.

## Wait when there is no other work

The [command-line example](../../examples/network/async_echo.ceru) needs the next reply before it can continue. Repeating `poll` uses CPU time and records many identical `Pending` states. `std:process::task` and `std:net::tcp::task` provide `wait(id: u64) -> task::State`.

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

## Check the first line while the child is running

[Register](subprocess-cli.en.md) the [test child](../../tests/support/process_child.rs) as `tool`. On receiving `DEMO\n`, it writes `probe-id\r\nnext\n` and waits for EOF on stdin. The parent reads the first line before closing stdin.

```cerune
import "std:process" as process;
import "std:process::session" as session;
import "std:process::task" as jobs;
import "std:string" as text;

request: = process::Request {
    target: "tool", arguments: array_copy(["session"]), stdin: text::to_bytes("DEMO\n"),
    stdout_limit: 32, stderr_limit: 32, timeout_ms: 10000,
};
ticket: = session::start(request, 10, 5000);
if ticket.id == 0u64 { print(ticket.state); } else {
    line: = session::wait_line(ticket.id);
    print(line.state);
    print(line.bytes);
    print(session::close_stdin(ticket.id));
    print(jobs::wait(ticket.id));
    print(jobs::poll(ticket.id));
}
```

The `session::Notification` returned by `wait_line` has `state` set to `Ready` and `bytes` containing the ten bytes of `probe-id\r\n`. The child is still running. Once stdin closes, it writes `done\n` and exits. Use `jobs::wait` to wait for completion and `jobs::poll` to collect all three lines including the first, stderr, exit code 7 and the cleanup report.

- `session::start(request, line_limit, startup_ms)` shares the single child slot with `jobs::start`. Set `line_limit` to 1 through `request.stdout_limit` bytes and `startup_ms` to 1 through `request.timeout_ms` milliseconds. An out-of-range value returns ticket 0 with state `Unavailable`. Startup reserves an extra `line_limit` bytes from `transfer_bytes` and the same capacity in a Cerune byte array.
- `session::wait_line(id)` blocks until the first LF and returns the raw bytes through that LF once. It preserves CR and NUL and skips UTF-8 decoding. Repeated reads and tickets outside this session return `Unknown`.
- `session::close_stdin(id)` requests EOF after all of `request.stdin` has been sent and returns the current `task::State`. Repeated requests close stdin only once. Collected tickets and tickets for other operations return `Unknown`.

| Event while awaiting the line | Notification state | Child handling and final result |
| --- | --- | --- |
| Stdout reaches EOF before LF | `Unavailable` | Request stdin closure automatically and retain partial output |
| The first `line_limit` bytes contain no LF | `Unavailable` | `OutputLimit` during stdout transfer |
| `startup_ms` elapses from submission | `Unavailable` | `Timeout`. The original `request.timeout_ms` covers the entire operation |
| `jobs::cancel` stops the child before the line is available | `Cancelled` | Terminate the child and collect partial results |

Other failures before a full line arrives, such as a launch failure, also yield `Unavailable`. Only `Ready` carries nonempty `bytes`. A line published before cancellation remains readable until final collection. For example, when both limits are ten bytes and the same read contains LF at byte ten and an eleventh byte, the notification is `Ready` and the final result reports `OutputLimit`. See the [test cases](../../tests/process_cli/session.ceru) and [#660](https://github.com/Cerune-Lang/Cerune/issues/660).

### Estimate space before starting a child

Suppose stdout can hold 48 bytes, stderr 16 and the startup line 8. The current executors use three 4,096-byte buffers for transfers and eight bytes per array element.

| Call | Required `transfer_bytes` | Free array space for results |
| --- | ---: | ---: |
| `jobs::start` | 12,288 + 48 + 16 = 12,352 bytes | (48 + 16) × 8 = 512 bytes |
| `session::start` | 12,352 + 8 = 12,360 bytes | (48 + 16 + 8) × 8 = 576 bytes |

For an authorized request, a shortfall of even one byte in either pool releases the reservations before launch. A session's `wait_line` returns `Unavailable`. A `Ready` from `jobs::wait` means a result is available. Read it with `jobs::poll`. As with a synchronous call, `report.failure` gives `OutputBudget` during `Reserve` and both streams are empty. An allocation failure during reservation yields `AllocationFailed`. The [capacity test](../../tests/process_cli/session.rs) also allocates an array after collection to check for leaks.

## Find the call that prevents code generation

Try generating C for the [asynchronous TCP example](../../examples/network/async_echo.ceru). The diagnostic points to `jobs::wait(ticket.id)` on line 10. You can check whether the generator can handle the wait before opening a connection.

```sh
cerune emit-c examples/network/async_echo.ceru --target x86_64-unknown-linux-gnu
```

```text
async_echo.ceru:10:9 → jobs::wait(ticket.id) → std:net::tcp::task → task.tcp.wait
```

C, LLVM, QBE, WAT and Native trace the operation back to a call in the importing file. Imports retain functions even when you use only a type. When there is no caller, the diagnostic points inside the standard module. `build native` checks these calls before reading runtime archives. Applications using asynchronous tasks can run on HIR, MIR, SSA and VM.

Development builds can save [applications using `std:process::task`](owned-routes.en.md#keep-the-screen-responsive-while-git-runs) starting with IR 48 and VM 42, and [applications using `std:process::session`](owned-routes.en.md#check-child-startup-in-a-saved-application) starting with IR 59 and VM 52. Each run uses the supplied process grants and starts with an empty ticket table. Images do not yet support `std:net::tcp::task`. Run those applications from source on HIR, MIR, SSA or VM.

## Run and inspect

HIR, MIR, SSA and VM use the same runtime. Child process connections support Windows and Linux. C, LLVM, QBE, WAT and Native report unsupported asynchronous operations during generation.

```sh
cerune project test --manifest examples/network/Cerune.toml --tests examples/network/Cerune.test.toml --allow-read examples/network
```

Each route gets an independent local peer. Compare bytes in both directions and program output. Repeating a request against a live service can repeat external effects.

With `--trace <new-file>`, a `task` row identifies the operation, ticket, call site NodeId and byte span, state and timeout. Follow `session.start`, `session.wait_line` and `session.close_stdin` by ticket. The `session.wait_line` row gives the line length in bytes. The `take` row includes final transfer counts and timeout status. Add `--trace-tcp` to include TCP events. Records omit arguments and payloads, including the startup line.

Cancelling a Windows pipe read can leave its final byte count unknown. When a child result has `progress_known` set to false, counts are confirmed lower bounds. Once all transfers have ended, cancellation replies arrived and the child and handles were reclaimed, the next request can open a fresh connection from the same registration. Incomplete cleanup or an invalid notification disables the registration.

When a window closes with outstanding work, the executor requests cancellation, joins the workers and releases the reserved arrays. A result left uncollected at exit carries `discarded: true`.

The log follows the order in which the program observes events. OS completion times are outside the log. Tests hold back publication to cancel first, then exercise cancellation after publication. The number of pending polls can vary.

### Find both the start and the operation

The [ticket example](../../tests/process_cli/handoff.ceru) starts a child in `open_child` and collects the result in `finish`. Each `task` row has `node`, `file`, `start` and `end` for the starting expression. The same four fields inside `action` locate the call that performed the operation. Byte offsets are relative to the start of the source file with an exclusive end.

| Question | How to read the record |
| --- | --- |
| Where did the program wait twice? | Each `process.wait` row has an `action` pointing to its own `wait` call. |
| Which call collected the result? | The `status` and `take` rows point to the same `poll`. |
| What happens to a collected ticket? | The state is `Unknown` and both locations point to the attempted operation. |
| What did the executor collect on exit? | `discarded: true` marks automatic collection. Only the start location remains. |

When calling `run_with_processes` from Rust without a depth limit, read `result.report.origin` to locate `jobs::start(request)`. The [four-executor test](../../tests/ir_executor/trace.rs) registers no targets and compares the location of the denied request and the output as execution continues.

Older traces without `action` remain readable. Use `discarded` to identify automatic collection.
