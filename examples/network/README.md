# TCPクライアント

[English](README.en.md)

[echo.ceru](echo.ceru) は、`echo` に接続して挨拶を受け取ると、4バイトを送ります。開発版の `defer close_echo();` で、接続に成功したときだけ切断を予約します。挨拶が届かず `return` した場合も、最後の行に切断結果が表示されます。

```text
試験用サーバー → 2A          → receive("echo", 100) が1バイト返す
試験用サーバー ← 00 FF 0D 0A ← send
試験用サーバー → 00 FF 0D 0A → receive_exact("echo", 4) が4バイト返す
```

`cargo test --test tcp_client` でローカルの試験用サーバーを起動し、HIR・MIR・SSA・VMで例を実行します。サーバーが2バイトで送信を終える場合も試します。自分のサーバーで試すには、同じ手順で応答するサーバーのIPアドレスとポートを設定ファイルに記入します。[設定ファイルの例](../../docs/design/tcp-client.ja.md)

```sh
cerune run examples/network/echo.ceru --tcp-config tcp.json
```

WindowsとLinuxでは生成C・LLVM・QBE・WAT・Nativeも同じ試験用サーバーと通信できます。[生成・リンク・起動手順](../../docs/design/tcp-client.ja.md#生成したクライアントを動かす)

### プロジェクトのテストとして実行する

[テスト設定](Cerune.test.toml)の `send` は相手から送るバイト、`expect` はアプリから受け取るバイトです。上から順に実行し、最後に相手が送信を終えます。テストごとに自分のマシン上に相手を用意するので、次のコマンドだけで4経路を比較できます。

```sh
cerune project test --manifest examples/network/Cerune.toml --tests examples/network/Cerune.test.toml --allow-read examples/network
```

[echo_server.ceru](echo_server.ceru) は待受け側の例です。2件の接続を順番に受け取り、届いたバイトを送り返します。[設定と実行手順](../../docs/design/tcp-client.ja.md#tcpの接続を受け付ける)

## 応答を待つ間に別の処理を進める

[async_echo.ceru](async_echo.ceru) では `wait` で処理の終了を待ち、`poll` で結果を受け取ります。GUI ではタイマーが届くたびに `poll` を一度呼びます。[受付番号、取消、記録の読み方](../../docs/design/async-io.ja.md)

## TLS 接続と HTTPS GET

[tls.ceru](tls.ceru) は暗号化した接続で先頭の1バイトと続きを読みます。[https.ceru](https.ceru) は登録したパスから本文を取得し、応答コードと受信量を表示します。[登録と結果の読み方](../../docs/design/secure-clients.ja.md)

```sh
cargo test --locked --features tls --test tcp_client tls::
```
