# Connect to a registered server over TLS

[日本語](secure-clients.ja.md) · [TCP clients](tcp-client.en.md)

To read a build result, the operator registers a server and a request path under the name `checks`. The program chooses the name and the maximum response body size.

```cerune
import "std:net::https" as https;

reply: = https::get("checks", 4096u64);
if reply.complete && reply.code == 200u64 {
    print(reply.transferred);
}
```

```text
checks → connect to the registered IP and port → verify ci.example
                                                      ↓ on success
                                        send GET /builds/latest once
                                                      ↓
          program ← body and result         trace ← call site, counts and status
```

## Try it locally

Check HTTP response parsing with synthetic bytes in memory. The test splits a fixed-length and a chunked response at every byte position, then tries both a second read and an early end of input.

```sh
cargo test --locked --features tls --lib runtime::net::https::tests
```

With Rust and the OpenSSL command installed, run the [HTTPS](../../examples/network/https.ceru) and [TCP over TLS](../../examples/network/tls.ceru) clients against a loopback peer. Each test issues temporary certificates and serves the same synthetic responses locally.

```sh
cargo test --locked --features tls --test tcp_client tls::
```

This configuration uses reserved example addresses and names. Substitute those of a server you have permission to use.

```json
{
  "schema": "cerune-tcp-config-v3",
  "endpoints": [],
  "listeners": [],
  "tls": [
    { "name": "monitor", "address": "192.0.2.8:7443", "server_name": "probe.example",
      "timeout_ms": 3000, "send_bytes": 2, "receive_bytes": 7 }
  ],
  "https": [
    { "name": "checks", "address": "192.0.2.9:443", "server_name": "ci.example",
      "path": "/builds/latest", "timeout_ms": 3000, "send_bytes": 256, "receive_bytes": 4096 }
  ]
}
```

```sh
cargo run --locked --features tls -- run examples/network/https.ceru --tcp-config host.json
cargo run --locked --features tls -- run examples/network/tls.ceru --tcp-config host.json
```

- Each name permits one role. Projects can use names in their requested `tcp-targets` list. A listener grant cannot open a client connection.
- The runtime connects directly to the IP and port in `address`. It checks the certificate against `server_name` and uses the same name for the HTTPS Host header. No DNS lookup or environment proxy is involved.
- rustls checks the certificate chain, validity period and name. By default the build includes webpki-roots. An optional `ca_pem` containing one PEM CA certificate replaces those roots for that registration. Update trust by rebuilding or changing the registration. Online revocation checks, client certificates and authentication headers are outside this version.

## Interpret a short read

| Operation | What to expect |
| --- | --- |
| `tcp::connect_tls("monitor")` | The connection and handshake share one `timeout_ms` interval. A mismatch between a plain and an encrypted registration returns `PermissionDenied` before connecting. |
| `send`, `receive`, `receive_exact` | Use [the TCP calls](tcp-client.en.md). Limits apply to application bytes per operation. Sent counts cover blocks flushed to the socket. Use a reply to establish how much the peer processed. |
| The peer closes after six of seven bytes | With TLS close notification, expect `Ok` and `eof=true`. An abrupt end returns `Transport` and `eof=false`. Both preserve the six verified bytes. |
| `disconnect` | Send a TLS close notification and release the connection. After an I/O failure or timeout, open a new connection explicitly. |
| [Asynchronous transfers](async-io.en.md) | The task holds the connection and buffered plaintext from submission through collection. A synchronous read on that connection returns `PermissionDenied` before reserving space for the requested bytes. If cancellation wins, collection closes the session even when the last byte has already transferred. If completion wins, a later cancellation leaves the result `Ready`. Check the actual byte counts on collection before deciding whether to retry. Connection setup, disconnect and GET are synchronous. |

## Interpret an HTTPS response

One deadline covers connection through response. `send_bytes` includes the request headers. `receive_bytes` bounds the response body. A program asking for more than the registered limit receives `ByteLimit`. Failure to reserve the language result array stops execution before connecting.

| Field | Meaning |
| --- | --- |
| `status` | The transport result as `tcp::Status`. A complete 404 response returns `Ok`. |
| `code` | HTTP status, or zero before a valid header arrives. |
| `complete` | Whether the client verified the end of the message. |
| `bytes`, `transferred` | The verified body prefix and its length. Check `complete` before using the result. |

The HTTP/1.1 client accepts Content-Length, chunked transfer and bodyless 204 and 304 responses. Response headers have a 16 KiB limit and at most 64 fields. Total framing, including chunk lengths and line endings, is limited to 64 KiB. The client rejects conflicting or repeated length fields, close-delimited messages, compression, chunk extensions, trailers and interim responses. A redirect returns its status. The client never follows it, retains cookies or retries requests automatically. It attempts to send the [TLS close notification](https://www.rfc-editor.org/rfc/rfc9112.html#section-9.8) within the original deadline. A peer that has already disconnected cannot invalidate a fully framed response.

## Inspect a call

`--trace events.jsonl --trace-tcp` records the caller's NodeId and source range, operation, registration index, byte counts, EOF and status. A GET includes the HTTP code when known. When a program receives `Transport`, use the trace to distinguish `TlsCertificate`, `TlsProtocol`, `TlsTruncated`, `HttpProtocol` and `HttpTruncated`.

`cerune debug-trace events.jsonl` reads the saved trace offline. It checks network operation names, statuses, byte counts and HTTP codes. If a row reports five bytes transferred for a four-byte request, for example, the diagnostic identifies the line number and omits the row contents.

For example, if a program uses the first response byte as an array index, an out-of-range diagnostic could reveal that byte. When any permitted endpoint allows at least one byte of input, the VM omits indices, array lengths and shift counts from ordinary diagnostics and `VmError` debug formatting. This applies to plain TCP too, even before a read and after disconnecting. The reason and instruction location remain available. Use `--diagnostic-format runtime-v1` to compare origins across executors. Rust hosts reading `VmError::kind()` or `output()` directly may receive sensitive values or output.

Trace rows omit registered names, addresses, URLs, headers, bodies and certificates. The runtime has no key logging hook enabled. Treat traces as sensitive because traffic volume and order can reveal usage. Values written into source or explicitly printed by a program can appear in artifacts or stdout. Keep operator settings outside the package and use synthetic peers for route comparisons.

For [generated clients](tcp-client.en.md), build the TCP archive with `--features tcp-c-abi,tls`. Use `--release` for Native distribution to keep the archive within 128 MiB. Build the WAT reference host with `--features tls`. WAT with GET also imports `https_code_v1`. A runtime built without TLS rejects v3 configuration at startup.

If the CLI reports `requires a runtime built with --features tls`, rebuild the executable with `cargo build --locked --features tls --bin cerune`. The prefix `tcp-config-v1` identifies the diagnostic format. The configuration format is `cerune-tcp-config-v3`. The message omits the destination and configuration values.

[Repolarium](https://github.com/Cerune-Lang/Repolarium/pull/7) compares the local HEAD with a passing commit published by CI. It fetches one operator-selected file over HTTPS and compares it locally, keeping the local ID on the machine. With `--trace`, consider how the program processes the body. A loop that stops at the first mismatch reveals the matching prefix length in branch events. This example checks all bytes of equal-length lines.

### Check the runtime for a Native build

`build native` follows calls from the program entry point. If either branch can call `connect_tls` or `https::get`, the object requires `cerune_tcp_v1_create_tls`. An application that imports `std:net::tcp` and uses only plain `connect` can keep using its original archive.

If a reachable call also uses close tickets, the object requires `cerune_tcp_v1_create_tls_lease` for TLS or `cerune_tcp_v1_create_lease` for plain TCP. TLS still uses configuration v3. The table shows the TLS case without tickets.

| File | What to check for TLS |
| --- | --- |
| `runtime.json` | `external_symbols` includes `cerune_tcp_v1_create_tls` |
| `link-plan.json` | `tcp_runtime.required_abi.constructor` names the same symbol |
| Packaged `runtime-requirements.json` | `tcp_runtime.configuration.schema` is `cerune-tcp-config-v3`. Supply the settings at startup. |

Selecting an archive without TLS produces a missing symbol at link time. C, LLVM and QBE output uses the shared ABI and checks for v3 support when loading the configuration.

See [RFC 9525 on service identity](https://www.rfc-editor.org/rfc/rfc9525.html) and [RFC 9112 §6.3 on message length](https://www.rfc-editor.org/rfc/rfc9112.html#section-6.3).
