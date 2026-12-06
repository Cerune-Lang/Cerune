# A TCP client for registered endpoints

[日本語](tcp-client.ja.md)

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
| Disconnect | Closes the local socket. An explicit connect using the same name starts a fresh stream. |

The runtime checks permissions and byte limits before socket access. A short transfer or interruption uses the time remaining from the original operation. Empty transfers consume zero bytes. Once a read encounters EOF, later reads report EOF and the client can still send to the peer.

For example, a call to `receive_exact(4)` that times out after `00 FF` returns those two bytes, a requested count of four, a transferred count of two and `TimedOut`. The next receive starts at the following byte. Route comparisons use a fresh local test peer for each run.

## Calling TCP from Cerune

Import `std:net::tcp` as `tcp` to use the five functions. Each returns a `tcp::Outcome` with `status`, the counts `requested` and `transferred`, an `eof` flag, and the received prefix in `bytes: [u8]`. If the peer finishes sending after two bytes, `tcp::receive_exact("echo", 4u64)` returns those bytes with `status = Ok`, `transferred = 2` and `eof = true`. A timeout returns `TimedOut` with the bytes already received. The caller can continue.

Pass the configuration above with `cerune run examples/network/echo.ceru --tcp-config tcp.json`. With no configuration, `connect` returns `Unregistered`. For a project, list `tcp-targets = ["echo"]` under the application in `Cerune.permissions.toml`. Pass the reviewed `--permissions-sha256` from `project plan` and the configuration file to `project run`. Only names listed by both the application and the operator are available.

HIR, MIR, SSA and the VM can run the example. The IR and bytecode show distinct `tcp.receive` and `tcp.receive_exact` operations. In Rust, `Network::last_report()` exposes the last operation, registration index, caller NodeId, SourceId and span, counts, EOF and failure. The program owns the received bytes. The runtime reserves the result array before reading from the socket. Exceeding the array heap limit stops execution at reservation.

Generated C, LLVM, QBE, WAT and Native support is pending. These emitters diagnose the operation and its source position when the program imports the module. [Example](../../examples/network/README.en.md), [route comparisons](../../tests/tcp_client.rs), [runtime tests](../../src/runtime/net/tests.rs).
