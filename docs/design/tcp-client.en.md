# A TCP client for registered endpoints

[日本語](tcp-client.ja.md) · [TLS clients and HTTPS GET](secure-clients.en.md)

The operator assigns an IP address and port to each name. For example, registering `echo` as `127.0.0.1:7000` lets the program connect to that peer by name. Each registration specifies permission and a per-call byte limit for each direction, plus a timeout. Registering a peer or inspecting a report performs no socket I/O.

```json
{
  "schema": "cerune-tcp-config-v1",
  "endpoints": [
    { "name": "echo", "address": "127.0.0.1:7000", "timeout_ms": 2000,
      "send_bytes": 1024, "receive_bytes": 4096 }
  ]
}
```

The configuration is limited to 65,536 bytes. Omit a byte limit or use `null` to deny that direction. A limit of zero permits only an empty transfer. Supply a numeric IPv4 or IPv6 socket address with a port.

| Operation | Result |
| --- | --- |
| Connect | Opens one TCP connection under the selected name. A second connect while it is open returns `AlreadyConnected`. |
| Send | Writes in order and reports the byte count accepted by the local OS. A short write continues at the first unsent byte. Peer receipt or storage requires an application-level acknowledgement. |
| `receive(max)` | Returns after the first read with data. With a maximum of 100, three available bytes let the client reply while the peer keeps the connection open. TCP can split a message across multiple reads. |
| `receive_exact(count)` | Joins TCP fragments until the requested count is reached. EOF, timeout or error returns the confirmed prefix. An exact-length read finishes without probing the next byte. A later positive-length read can discover EOF. |
| Disconnect | Before a ticket is claimed, closes the local socket. An explicit connect using the same name starts a fresh stream. |

The runtime checks permissions and byte limits before socket access. A short transfer or interruption uses the time remaining from the original operation. Empty transfers consume zero bytes. Once a read encounters EOF, later reads report EOF and the client can still send to the peer.

For example, a call to `receive_exact(4)` that times out after `00 FF` returns those two bytes, a requested count of four, a transferred count of two and `TimedOut`. The next receive starts at the following byte. Route comparisons use a fresh local test peer for each run.

## Calling TCP from Cerune

Import `std:net::tcp` as `tcp` to connect, send, receive and disconnect. Each returns a `tcp::Outcome` with `status`, the counts `requested` and `transferred`, an `eof` flag, and the received prefix in `bytes: [u8]`. If the peer finishes sending after two bytes, `tcp::receive_exact("echo", 4u64)` returns those bytes with `status = Ok`, `transferred = 2` and `eof = true`. A timeout returns `TimedOut` with the bytes already received. The caller can continue.

In the development version of [echo.ceru](../../examples/network/echo.ceru), `main` registers `defer close_echo();` as soon as `connect` returns `Ok`. Whether `main` reaches the end or returns early because the peer finished sending before the greeting, `close_echo` calls `tcp::disconnect("echo")` once and prints its status. A failed connection prints only the connection status.

Pass the configuration above with `cerune run examples/network/echo.ceru --tcp-config tcp.json`. With no configuration, `connect` returns `Unregistered`. For a project, list `tcp-targets = ["echo"]` under the application in `Cerune.permissions.toml`. Pass the reviewed `--permissions-sha256` from `project plan` and the configuration file to `project run`. Only names listed by both the application and the operator are available.

HIR, MIR, SSA and the VM can run the example. The IR and bytecode show distinct `tcp.receive` and `tcp.receive_exact` operations. In Rust, `Network::last_report()` exposes the last operation, registration index, caller NodeId, SourceId and span, counts, EOF and failure. The program owns the received bytes. The runtime reserves the result array before reading from the socket. Exceeding the array heap limit stops execution at reservation.

## Handing a connection to another function

In the development compiler, use `std:net::tcp::lease` when a function schedules cleanup with `defer` and later hands a connection to its caller.

| Call | On success |
| --- | --- |
| `lease::claim(name)` | Issues a `Ticket` to close a stream opened by `connect`, `connect_tls` or `accept`. |
| `lease::transfer(name, ticket)` | Issues a fresh ticket. Every copy of the previous number expires, including copies saved by `defer`. |
| `lease::close(name, ticket)` | Closes this stream and returns a `tcp::Outcome`. Use `server::close_listener` to stop listening. |

This function takes responsibility for an already open `echo` connection. After a successful handoff the deferred `release` prints `PermissionDenied` for the old number. The caller checks the returned status and closes the stream with the new ticket after use. If transfer fails, the original ticket remains valid and the deferred call closes the stream.

```cerune
import "std:net::tcp" as tcp;
import "std:net::tcp::lease" as lease;

fn release(ticket: lease::Ticket) -> void {
    print(lease::close("echo", ticket).status);
}

fn handoff() -> lease::Ticket {
    current: = lease::claim("echo");
    if (current.status != tcp::Status::Ok {}) { return current; }
    defer release(current);
    return lease::transfer("echo", current);
}
```

- A `Ticket` contains `status: tcp::Status` and `id: u64`. On failure, `id` is zero. The status describes issuance. Each operation checks the name and current number. Numbers start at 1 in each network context and increase until exhaustion returns `AllocationFailed`. They detect stale closes. The operator's configuration determines permissions and byte limits.
- Send and receive continue to use the name. A second claim, a stale or mismatched ticket, or a plain `tcp::disconnect` on a claimed stream returns `PermissionDenied`. A disconnected stream returns `NotConnected`, and an unknown name returns `Unregistered`. Reopening the name starts an unclaimed stream.
- While an asynchronous transfer holds the stream, all three operations return `PermissionDenied` until `poll` collects the result, even after `wait`. After a cancelled transfer is collected, the original ticket can close plain TCP. TLS discards the session on cancellation, so close returns `NotConnected`. A failed TLS shutdown notification also leaves the stream closed.
- With `--trace-tcp`, the record contains the call site and result. Only successful claims and transfers add the issued number in `lease`. All three operations report zero requested and transferred bytes. The [executable example and test](../../tests/tcp_client/lease.rs) also check which bytes reach the next connection.

## Read the order and source location of socket operations

```sh
cerune run examples/network/echo.ceru --tcp-config tcp.json --trace echo.jsonl --trace-tcp
```

Each `tcp` event records a completed call in execution order (`seq`). The fields `node`, `file`, `start` and `end` identify the calling expression. The endpoint is its registration index or `null` for an unregistered name. The trace omits names, addresses and payloads.

If the peer finishes sending before the greeting, the trace has three entries in order, `connect` → `receive` (zero bytes, `eof = true`) → `disconnect`. When the peer greets the client and echoes only two of its four bytes, the trace contains the following five entries.

| Operation | Requested bytes | Transferred bytes | EOF |
| --- | ---: | ---: | --- |
| connect | 0 | 0 | false |
| receive | 100 | 1 | false |
| send | 4 | 4 | false |
| receive_exact | 4 | 2 | true |
| disconnect | 0 | 0 | false |

The status comes from the operation's result. If the peer keeps the connection open after two bytes, the exact read reports `TimedOut`, two bytes transferred and `eof = false`. Reaching the trace limit lets the program continue. With `--trace-db` the same file shows whether a transaction committed before the reply.

Use the same options for HIR, MIR, SSA and the VM. For generated code, emit with `--with-trace`. Pass the trace settings to the WAT reference host or between `--cerune-runtime-v1` and `--` on a C, LLVM, QBE or Native executable. Link the C file from `emit-trace-runtime` for LLVM, QBE and Native. Instrumented TCP executables need the matching TCP runtime with `cerune_tcp_v1_trace_row`.

## Running a generated client

Generated C, LLVM and QBE call the same Rust runtime as HIR, MIR, SSA and the VM. The commands below build [echo.ceru](../../examples/network/echo.ceru) on x86-64 Linux GNU. The peer sends a one-byte greeting, waits for four bytes, then echoes them.

```sh
cargo rustc --locked --lib --target x86_64-unknown-linux-gnu --features tcp-c-abi --crate-type staticlib
cerune emit-c examples/network/echo.ceru --target x86_64-unknown-linux-gnu -o echo.c
clang --target=x86_64-unknown-linux-gnu -std=c11 echo.c target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o echo
./echo --cerune-runtime-v1 --tcp-config tcp.json --
```

For LLVM, generate the following `.ll` file and replace `-std=c11 echo.c` with `echo.ll` in the link command above.

```sh
cerune emit-llvm examples/network/echo.ceru --target x86_64-unknown-linux-gnu -o echo.ll
```

With QBE 1.3, emit the IL and translate it to assembly. Use `echo.s` in place of `-std=c11 echo.c` in the link command above.

```sh
cerune emit-qbe examples/network/echo.ceru --target x86_64-unknown-linux-gnu -o echo.ssa
qbe -t amd64_sysv -o echo.s echo.ssa
```

For x86-64 Windows MSVC, select `x86_64-pc-windows-msvc` when emitting and linking, and use the matching `cerune_lang.lib`. Pass `-t amd64_win` to QBE. The [generated client test](../../tests/tcp_client/generated.rs) lists the Windows linker arguments. Arguments following `--` at launch go to the program.

Before reading the socket, each generated client queries the required capacity and allocates the Cerune result array. A timeout after a partial read preserves the received bytes. Call `cerune_tcp_v1_last_report` to inspect the caller’s location and transfer counts. [Public header](../../src/runtime/net/abi/cerune_tcp_v1.h)

C ABI operations 11, 12 and 13 are claim, transfer and close. Pass zero in `count` for claim or the current number for transfer and close. Operations 11 and 12 return the issued number or zero on failure in `requested`, including in `last_report`. C, LLVM and QBE require `cerune_tcp_v1_create_lease` when the module is present. Native follows reachable functions to select the [required archive](secure-clients.en.md) at link time.

## Running the WAT client

Modules using close tickets request `tcp_begin_lease_v1` in place of `tcp_begin_v1`. For claim and transfer, the second result of `tcp_execute_v1` carries the issued number. An older host reports a missing import at instantiation.

Pass the same endpoint configuration to the Rust reference host. The module exports only `main`.

~~~sh
cerune emit-wat examples/network/echo.ceru -o echo.wat
cargo run --locked --manifest-path experiments/wat_host/Cargo.toml -- echo.wat --tcp-config tcp.json --
~~~

| Host imports | Values exchanged |
| --- | --- |
| `tcp_begin_v1` or `tcp_begin_lease_v1`, then `tcp_chunk_v1` | WAT supplies the operation, requested count and caller’s node and source range, then sends the endpoint name in chunks of up to eight bytes. The low byte comes first. |
| `tcp_prepare_v1` | The host checks the registered name and permissions and returns the receive capacity and a flag requesting the send payload. WAT reserves the receive array and supplies any approved payload in chunks. |
| `tcp_execute_v1` | WAT supplies the reserved capacity. The host performs one operation and returns the status, transferred count and EOF flag. For claim and transfer the second result is the issued number. |
| `tcp_copy_v1`, `tcp_release_v1` | WAT reads up to eight bytes at a time from the completed result, then releases the host buffer. Reading a range twice leaves the next socket byte untouched. |

An unconfigured host returns `Unregistered`. Configured endpoints use the same Rust runtime as the other routes. Host code can read the origin and counts again with `Session::last_report()`. The scalar WAT library reports TCP operations at their source locations during generation. [Route comparison tests](../../tests/tcp_client.rs), [runtime tests](../../src/runtime/net/tests.rs).

## Reading TCP instructions in Native LIR

Run `cerune emit-lir examples/network/echo.ceru --target x86_64-pc-windows-msvc` to see the five operations and the frame slots holding their arguments and results. Use `x86_64-unknown-linux-gnu` for Linux. Add `--ssa` to inspect the instructions produced through SSA.

`Receive` and `ReceiveExact` have distinct instructions. For either one, `name_offset` identifies the endpoint name, `argument_offset` the byte count and `outcome_offset` the destination for `tcp::Outcome`. The following `source` and `mir` lines identify the operation in the standard module and the MIR instruction it came from.

## Running a Native executable

Pass the output of `emit-asm` or `emit-obj` to Clang in place of the generated C file in the earlier link command. For example, build a direct object for x86-64 Linux and link it with the target's TCP runtime.

```sh
cerune emit-obj examples/network/echo.ceru --target x86_64-unknown-linux-gnu -o echo.o
clang --target=x86_64-unknown-linux-gnu echo.o target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o echo
./echo --cerune-runtime-v1 --tcp-config tcp.json --
```

Native reserves the result array before calling the TCP runtime and copies the transferred bytes into `[u8]`. EOF and timeout preserve the bytes already received. Windows MSVC and Linux GNU tests link and run both assembly and direct objects, check the source call position, and compare the output before an array-limit stop. [Route tests](../../tests/tcp_client/generated.rs)

## Distribute a TCP application

Pass the static library built for the target to `--tcp-runtime`. Create `tcp.json` on the receiving machine before starting the application. On Windows, use target `x86_64-pc-windows-msvc`, archive `cerune_lang.lib`, and executable `program.exe`.

```sh
cerune build native examples/network/echo.ceru --target x86_64-unknown-linux-gnu --linker /usr/bin/clang --tcp-runtime target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -o echo-build
cerune release native echo-build -o echo-release
./echo-release/build/program --cerune-runtime-v1 --tcp-config tcp.json --
```

`echo-build/link-plan.json` lists the inputs and arguments passed to Clang. `echo-release/runtime-requirements.json` records the linked bytes under `tcp_runtime.archive.sha256`. For a program using both TCP and subprocesses, pass a library containing both ABIs to `--tcp-runtime` and `--process-runtime`. The linker receives that file once.

## Accept incoming TCP connections

[echo_server.ceru](../../examples/network/echo_server.ceru) accepts two peers in succession and echoes the bytes each sends. Save the following as `listener.json`, choosing an available loopback port.

```json
{
  "schema": "cerune-tcp-config-v2",
  "endpoints": [],
  "listeners": [
    {"name": "inbox", "address": "127.0.0.1:7000", "timeout_ms": 10000,
     "send_bytes": 4, "receive_bytes": 4}
  ]
}
```

```sh
cerune run examples/network/echo_server.ceru --tcp-config listener.json
```

| Call | Result |
| --- | --- |
| `server::listen("inbox")` | Starts listening at the configured address. Repeating the call keeps the listener and returns `Ok`. |
| `server::accept("inbox")` | Accepts one peer. A timeout returns `TimedOut` and leaves the listener ready for another call. Before listening it returns `NotConnected`. While a peer is active it returns `AlreadyConnected`. |
| `tcp::receive_exact`, `tcp::send`, `tcp::disconnect` | Exchange data with the accepted peer using the same name. After disconnecting, the program can accept the next peer. |
| `server::close_listener("inbox")` | Stops listening. An accepted connection stays open. Close it with `lease::close` if claimed, or `tcp::disconnect` otherwise. Closing an already closed listener returns `Ok`. |

Import `std:net::tcp::server` as `server` and `std:net::tcp` as `tcp`. A v2 configuration lists both outbound `endpoints` and inbound `listeners`. Names must be unique across both lists. Listening on an outbound name returns `PermissionDenied`. A registered application declares incoming names under `tcp-listeners` in `Cerune.permissions.toml`. The operator supplies the permissions file's SHA-256 when running it. Loading the configuration only registers names. The first `listen` opens the port.

`emit-ir` shows `tcp.listen`, `tcp.accept` and `tcp.close_listener`. Reports number outbound endpoints first, followed by listeners in declaration order. Listener operations report zero requested and transferred bytes.
