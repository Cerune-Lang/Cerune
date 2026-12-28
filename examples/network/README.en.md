# TCP client

[日本語](README.md)

[echo.ceru](echo.ceru) connects to `echo` and sends four bytes after receiving a greeting. The example uses `defer close_echo();` in development builds to schedule a disconnect only after a successful connection. Even if the client returns early because the greeting never arrived, the last line shows the disconnect status.

```text
server → 2A          → receive("echo", 100) returns one byte
server ← 00 FF 0D 0A ← send
server → 00 FF 0D 0A → receive_exact("echo", 4) returns four bytes
```

Run `cargo test --test tcp_client` to start a local peer and run the example on HIR, MIR, SSA and VM. The tests also cover a peer that finishes sending after two bytes. To use your own peer, implement the exchange above and register its IP address and port. [Sample configuration](../../docs/design/tcp-client.en.md)

```sh
cerune run examples/network/echo.ceru --tcp-config tcp.json
```

Generated C, LLVM, QBE, WAT and Native executables can use the same peer on Windows and Linux. [Emit, link and run the client](../../docs/design/tcp-client.en.md#running-a-generated-client).

### Run as a project test

In the [test case](Cerune.test.toml), `send` lists bytes sent by the peer, and `expect` lists bytes the peer must receive from the app. The peer follows the steps in order and ends its write side after the last step. Each test starts its own local peer. Run all four routes with the following command.

```sh
cerune project test --manifest examples/network/Cerune.toml --tests examples/network/Cerune.test.toml --allow-read examples/network
```

[echo_server.ceru](echo_server.ceru) accepts two connections in sequence and echoes the received bytes. [Configuration and command](../../docs/design/tcp-client.en.md#accept-incoming-tcp-connections)

## Work while waiting for a reply

[async_echo.ceru](async_echo.ceru) calls `wait` to wait for completion and `poll` to collect the result. In a GUI, use `poll` once per timer event. [Tickets, cancellation and tracing](../../docs/design/async-io.en.md)

### What if a setting is missing during a receive?

[scoped_receive.ceru](scoped_receive.ceru) reads a display label while waiting for a greeting. With a development build, register a peer that sends two bytes as `echo` and run the following command.

```sh
cerune run examples/network/scoped_receive.ceru --tcp-config tcp.json -- label=ports
```

With `label=ports`, the client prints `ports` and the receive result. If it reads just `label` before the greeting arrives, `?` returns early, triggering cancellation and printing the number of bytes already received. Both paths collect the result before disconnecting. Run `cargo test --test tcp_client scoped_receive` to try both with local peers. [Cleanup order](../../docs/design/scope-exit.en.md)

## TLS clients and HTTPS GET

[tls.ceru](tls.ceru) reads one byte and the rest over an encrypted connection. [https.ceru](https.ceru) reads a registered path and prints the response code and byte count. [Registration and results](../../docs/design/secure-clients.en.md)

```sh
cargo test --locked --features tls --test tcp_client tls::
```
