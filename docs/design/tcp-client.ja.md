# 許可した接続先と TCP で通信する

[English](tcp-client.en.md) · [TLS 接続と HTTPS GET](secure-clients.ja.md)

実行者が接続名に IP アドレスとポートを割り当てます。たとえば `echo` を `127.0.0.1:7000` に登録すると、プログラムは `echo` を指定して接続できます。登録するときに送信・受信それぞれの許可と1操作の最大バイト数、時間上限を決めます。登録と記録の読取りはソケットを開きません。

```json
{
  "schema": "cerune-tcp-config-v1",
  "endpoints": [
    { "name": "echo", "address": "127.0.0.1:7000", "timeout_ms": 2000,
      "send_bytes": 1024, "receive_bytes": 4096 }
  ]
}
```

設定ファイルの上限は65,536バイトです。`send_bytes`・`receive_bytes` は省略または `null` でその方向を拒否し、0なら空の転送だけを許可します。アドレスには数値の IPv4 または IPv6 とポート番号を指定します。

| 操作 | プログラムから見える結果 |
| --- | --- |
| 接続 | 選んだ名前で TCP 接続を1本開きます。同じ名前で接続中にもう一度開くと `AlreadyConnected` が返ります。 |
| 送信 | 順に書き込み、OS が受理したバイト数を返します。短い書込みの続きは未送信の先頭から送ります。相手が受信・保存したことまで示す数ではありません。 |
| `receive(max)` | 1回の読取りで届いた分を返します。上限100に対して3バイト届けば、相手が接続を開いたままでも返事を送れます。TCPはメッセージの区切りを持たないため、複数回に分かれることがあります。 |
| `receive_exact(count)` | 指定した個数になるまで TCP の分割をつないで読みます。先に EOF、時間切れ、読取りエラーが来たら、その時点までのバイト列を返します。個数ちょうどなら先読みせず、次の正の長さの受信で EOF を確認します。 |
| 切断 | 切断用の票を取得する前は、接続名でローカルのソケットを閉じます。その後同じ名前で明示的に接続すると、新しいバイト列の先頭から通信できます。 |

送受信の許可と上限を確かめてからソケットに触れます。各操作に設定した時間は、短い送受信や割込みが起きても、最初の要求から数えます。空の送受信はバイトを消費しません。相手が送信を終えたことを一度観測すると、以後の受信は EOF を返します。こちらから相手への送信は続けられます。

たとえば `receive_exact(4)` を呼び、 `00 FF` を受け取った後に時間切れになれば、結果には `00 FF`、要求数4、転送数2、`TimedOut` が入ります。次の受信はその続きから読みます。経路比較は経路ごとに新しく起動したローカルの試験用サーバーで行います。

## Cerune から使う

`import "std:net::tcp" as tcp;` で接続、送信、受信、切断の関数を使えます。各関数が返す `tcp::Outcome` には、`status`、要求数 `requested`、転送数 `transferred`、相手の送信終了を表す `eof`、受信済みの配列 `bytes: [u8]` が入ります。たとえば `tcp::receive_exact("echo", 4u64)` は、2バイトで相手が送信を終えた場合、`status = Ok`、`transferred = 2`、`eof = true` とその2バイトを返します。時間切れなら `status = TimedOut` で、呼出し元が処理を続けられます。

v0.13.0 の [echo.ceru](../../examples/network/echo.ceru) は、`connect` が `Ok` を返した直後に `defer close_echo();` を登録します。`main` の末尾に着いたときも、挨拶を受け取る前に相手の送信が終わって `return` したときも、`close_echo` が `tcp::disconnect("echo")` を1回呼び、切断結果を表示します。接続に失敗したときは接続結果だけを表示します。

`cerune run examples/network/echo.ceru --tcp-config tcp.json` で上記の設定を渡します。設定を省略すると `connect` は `Unregistered` を返します。プロジェクトでは `Cerune.permissions.toml` のアプリ欄に `tcp-targets = ["echo"]` を書き、`project plan` で確認した `--permissions-sha256` と設定ファイルを `project run` に渡します。アプリの一覧と設定ファイルの両方に載る名前を使用できます。

HIR・MIR・SSA・VM で同じ例を実行できます。共通IRとバイトコードには `tcp.receive` と `tcp.receive_exact` が個別に現れます。Rust API の `Network::last_report()` で最後の操作、接続先の登録番号、呼出し元の NodeId・SourceId・Span、要求数・転送数、EOF、失敗理由を読めます。受信本文はプログラムが所有します。受信配列は通信前に確保し、配列の使用量上限に達した場合はそこで停止します。

## 接続を別の関数に引き渡す

v0.13.0 では `std:net::tcp::lease` を使って、接続を閉じる担当を決められます。たとえば接続を作った関数が `defer` で後片付けを予約し、準備が整ったら呼出し元に接続を渡す場合に使います。

| 操作 | 成功したとき |
| --- | --- |
| `lease::claim(name)` | `connect`、`connect_tls`、`accept` で開いた接続に、切断用の `Ticket` を発行します。 |
| `lease::transfer(name, ticket)` | 新しい `Ticket` を発行します。古い番号は、コピーや `defer` に保存したものも含めて失効します。 |
| `lease::close(name, ticket)` | 指定の接続を閉じ、`tcp::Outcome` を返します。待受けは `server::close_listener` で終了します。 |

次の関数は、呼出し側が開いた `echo` を引き受けます。引き渡しに成功すると、退出時の `release` は古い番号を使うため `PermissionDenied` を表示します。呼出し元は返された票の `status` を確かめ、`Ok` なら使用後にその票で接続を閉じます。移譲に失敗したときは元の票が有効で、退出時に接続を閉じます。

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

- `Ticket` には `status: tcp::Status` と `id: u64` が入ります。発行に失敗した場合の `id` は 0 です。`status` は発行時の結果を表し、操作のたびに接続名と現在有効な番号を照合します。一つの実行環境で番号は 1 から増え、使い切ると `AllocationFailed` を返します。番号は誤って古い接続を閉じるのを防ぐためのものです。接続先や転送量の権限は実行者の設定で決まります。
- 通信は引き続き接続名で行います。票が有効な間の `tcp::disconnect`、重複した取得、別の接続や失効した票での操作は `PermissionDenied` です。切断後は `NotConnected`、未登録名は `Unregistered` です。同じ名前を開き直すと、切断の担当は未定に戻ります。
- 非同期の送受信中は、`wait` 後も `poll` で回収するまで、取得・移譲・切断が `PermissionDenied` になります。取消を回収した後、平文 TCP は元の票で閉じられます。TLS は取消で接続を破棄するため `NotConnected` を返します。TLS の終了通知の送信に失敗した場合も、元の接続は閉じています。
- `--trace-tcp` では呼出し位置と結果に加え、取得・移譲の成功時だけ `lease` に発行番号を記録します。3操作とも要求・転送バイト数は 0 です。[実行例と回帰試験](../../tests/tcp_client/lease.rs)では再接続先に届いたバイトまで調べます。

## 通信の順序とソース位置を読む

```sh
cerune run examples/network/echo.ceru --tcp-config tcp.json --trace echo.jsonl --trace-tcp
```

`event = "tcp"` の行が接続・送受信・切断・待受けの各呼出しに対応します。`seq` は実行順、`node`・`file`・`start`・`end` は呼び出した式の位置です。`endpoint` には設定上の登録番号が入り、未登録なら `null` になります。通信先の名前・アドレス・本文は記録から省きます。

挨拶の前に相手が送信を終えると、記録は `connect` → `receive`（0バイト、`eof = true`）→ `disconnect` の3件です。挨拶の後に4バイトを送り、そのうち2バイトが返ってから相手が送信を終えると、次の5件が残ります。

| `operation` | 要求バイト数 | 転送バイト数 | `eof` |
| --- | ---: | ---: | --- |
| `connect` | 0 | 0 | false |
| `receive` | 100 | 1 | false |
| `send` | 4 | 4 | false |
| `receive_exact` | 4 | 2 | true |
| `disconnect` | 0 | 0 | false |

`status` は呼出しが返した結果です。相手が2バイト送ったまま待つと、同じ `receive_exact` の行が `TimedOut`、転送数2、`eof = false` になります。記録上限に達してもアプリは続行します。SQLiteを使う例では `--trace-db` を併用すると、受信、コミット、返信の順序を同じファイルで確認できます。

HIR・MIR・SSA・VM の各実行コマンドで同じ指定を使えます。生成物には `--with-trace` を指定し、WATでは参照ホストへ、C・LLVM・QBE・Nativeでは実行ファイルの `--cerune-runtime-v1` と `--` の間にトレース設定を渡します。LLVM・QBE・Nativeでは `emit-trace-runtime` のCファイルもリンクします。TCPを使うプログラムを `--with-trace` 付きでリンクするには、`cerune_tcp_v1_trace_row` を含む同じ版のTCPランタイムが必要です。

## 生成したクライアントを動かす

生成C・LLVM・QBEは、HIR・MIR・SSA・VMと同じRustランタイムを呼びます。下記は x86-64 Linux GNU で [echo.ceru](../../examples/network/echo.ceru) を実行する例です。相手は挨拶を1バイト送って待ち、クライアントから受け取った4バイトを返します。

```sh
cargo rustc --locked --lib --target x86_64-unknown-linux-gnu --features tcp-c-abi --crate-type staticlib
cerune emit-c examples/network/echo.ceru --target x86_64-unknown-linux-gnu -o echo.c
clang --target=x86_64-unknown-linux-gnu -std=c11 echo.c target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o echo
./echo --cerune-runtime-v1 --tcp-config tcp.json --
```

LLVMではソースから次の `.ll` を生成し、上のリンクコマンドの `-std=c11 echo.c` を `echo.ll` に置き換えます。

```sh
cerune emit-llvm examples/network/echo.ceru --target x86_64-unknown-linux-gnu -o echo.ll
```

QBE 1.3では、次の2コマンドでQBE ILをアセンブリに変換します。上のリンクコマンドには `-std=c11 echo.c` の位置に `echo.s` を渡します。

```sh
cerune emit-qbe examples/network/echo.ceru --target x86_64-unknown-linux-gnu -o echo.ssa
qbe -t amd64_sysv -o echo.s echo.ssa
```

x86-64 Windows MSVC では生成とリンクに `x86_64-pc-windows-msvc` を指定し、同じターゲット向けの `cerune_lang.lib` を使います。QBEには `-t amd64_win` を渡します。Windowsのリンク引数は[生成経路の実行試験](../../tests/tcp_client/generated.rs)にあります。起動時の `--` 以降はプログラム引数です。

受信では、生成したプログラムがランタイムに必要なバイト数を問い合わせ、Cerune配列を確保してからソケットを読みます。部分受信後の時間切れでも、読めたバイトは配列に残ります。`cerune_tcp_v1_last_report` で呼出し元の位置と転送数を再確認できます。[公開ヘッダ](../../src/runtime/net/abi/cerune_tcp_v1.h)

C ABI の操作番号は取得 11、移譲 12、切断 13 です。入力の `count` には取得時に 0、移譲と切断時に現在の番号を渡します。操作 11・12 の結果と `last_report` の `requested` には発行番号、失敗時には 0 が入ります。C・LLVM・QBE はこのモジュールを含むと `cerune_tcp_v1_create_lease` を要求します。Native は入口から呼べる関数を調べ、[必要なライブラリ](secure-clients.ja.md)をリンク時に照合します。

## WATで動かす

切断用の票を使うモジュールは `tcp_begin_v1` の位置に `tcp_begin_lease_v1` を要求します。対応するホストを使うと、取得と移譲で `tcp_execute_v1` の第2戻り値に発行番号が入ります。古いホストでは読み込み時に必要な import が分かります。

同じ設定ファイルをRustの参照ホストに渡します。生成したモジュールが公開する関数は `main` だけです。

~~~sh
cerune emit-wat examples/network/echo.ceru -o echo.wat
cargo run --locked --manifest-path experiments/wat_host/Cargo.toml -- echo.wat --tcp-config tcp.json --
~~~

| ホストが提供する関数 | 値の流れ |
| --- | --- |
| `tcp_begin_v1` または `tcp_begin_lease_v1` と `tcp_chunk_v1` | WATが操作番号・要求数・呼出し元のNodeIdとソース範囲を渡し、接続名を8バイトずつ送る。各チャンクの先頭は整数の下位8ビット。 |
| `tcp_prepare_v1` | ホストが接続名と許可を照合し、必要な受信容量と送信本文を渡す必要があるかを返す。WATが受信配列を確保し、送信時は許可された本文をチャンクで渡す。 |
| `tcp_execute_v1` | 予約した容量を渡すと、ホストが指定された操作を1回実行し、状態番号・転送数・EOFを返す。取得・移譲では第2戻り値が発行番号になる。 |
| `tcp_copy_v1`・`tcp_release_v1` | WATが受信済みの列から最大8バイトずつ取り出す。コピー後にホストの一時領域を解放する。同じ範囲を二度読んでもソケット上の次のバイトは消費されない。 |

ホストが設定を省略したときは `Unregistered` が返ります。設定した接続先への送受信は他経路と同じRustランタイムが担当します。位置と件数はホストの `Session::last_report()` で再確認できます。スカラー関数の公開用WATライブラリでTCPを使うと、生成時に操作の位置を表示します。[経路比較試験](../../tests/tcp_client.rs)・[ランタイム試験](../../src/runtime/net/tests.rs)

## Native LIRでTCP命令を読む

`cerune emit-lir examples/network/echo.ceru --target x86_64-pc-windows-msvc` で、5つの操作と各操作の引数・結果の格納位置を読めます。Linux 向けには `x86_64-unknown-linux-gnu` を指定します。`--ssa` を付けると SSA を経由した命令を表示します。

`Receive` と `ReceiveExact` はそれぞれ独立した命令です。`name_offset` は接続名、`argument_offset` は受信バイト数、`outcome_offset` は `tcp::Outcome` を置く位置を示します。直後の `source` と `mir` から、標準モジュール本文の入力位置と、変換前のMIR命令をたどれます。

## Nativeの実行ファイルで通信する

上のClangのリンク例で、生成Cの代わりに `emit-asm` の出力または `emit-obj` の出力を渡します。Linux x86-64でObjectを直接作る例です。

```sh
cerune emit-obj examples/network/echo.ceru --target x86_64-unknown-linux-gnu -o echo.o
clang --target=x86_64-unknown-linux-gnu echo.o target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o echo
./echo --cerune-runtime-v1 --tcp-config tcp.json --
```

Nativeは受信配列を確保してからTCPランタイムを呼びます。ランタイムが返した転送数だけを `[u8]` に書き戻すので、途中でEOFや時間切れになっても、その時点で届いたバイトを読み取れます。Windows MSVC・Linux GNUの試験ではASMと直接生成したObjectをそれぞれリンクして実行します。ソース上の呼出し位置と、確保上限で停止するまでの出力も照合します。[試験コード](../../tests/tcp_client/generated.rs)

## TCPを使うアプリを配布する

先ほど作った対象OS用の静的ライブラリを `--tcp-runtime` に指定します。下の例では、配布先で `tcp.json` を用意してから起動します。Windowsではターゲットに `x86_64-pc-windows-msvc`、ライブラリに `cerune_lang.lib`、起動時に `program.exe` を指定します。

```sh
cerune build native examples/network/echo.ceru --target x86_64-unknown-linux-gnu --linker /usr/bin/clang --tcp-runtime target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -o echo-build
cerune release native echo-build -o echo-release
./echo-release/build/program --cerune-runtime-v1 --tcp-config tcp.json --
```

`echo-build/link-plan.json` にClangへ渡した入力と引数、`echo-release/runtime-requirements.json` の `tcp_runtime.archive.sha256` にリンクしたバイト列のSHA-256が残ります。TCPと子プロセスを一緒に使うアプリでは、両方のABIを含むライブラリを `--tcp-runtime` と `--process-runtime` に指定できます。同じファイルは1回だけリンクします。

## TCPの接続を受け付ける

[echo_server.ceru](../../examples/network/echo_server.ceru) は、同じ待受けで2人の相手から順番にバイト列を受け取り、そのまま返します。実行者は次の設定を `listener.json` に保存します。アドレスは自分のマシンのループバック、ポートは空いているものを選びます。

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

| 呼出し | 結果 |
| --- | --- |
| `server::listen("inbox")` | 指定したアドレスで待受けを始めます。待受け中に再度呼ぶと、そのまま `Ok` を返します。 |
| `server::accept("inbox")` | 接続を1件受け取ります。時間内に来なければ `TimedOut` を返し、次の呼出しで再び待てます。待受けの開始前は `NotConnected`、前の接続を使用中なら `AlreadyConnected` が返ります。 |
| `tcp::receive_exact`・`tcp::send`・`tcp::disconnect` | 同じ名前で接続中の相手と通信します。切断後は次の接続を受け取れます。 |
| `server::close_listener("inbox")` | 新しい接続の待受けを終えます。受け取った接続は引き続き使えます。票があれば `lease::close`、取得前なら `tcp::disconnect` で閉じます。待受けが閉じていれば `Ok` が返ります。 |

`server` は `std:net::tcp::server`、`tcp` は `std:net::tcp` のimport名です。v2設定には発信用の `endpoints` と待受け用の `listeners` を両方書きます。登録名は全体で一意にします。発信用の名前で待受けようとすると `PermissionDenied` が返ります。登録アプリが待受けるには `Cerune.permissions.toml` の `tcp-listeners` に名前を書き、起動時に権限ファイルのSHA-256を指定します。登録だけではポートは開かず、最初の `listen` で開きます。

`emit-ir` には `tcp.listen`、`tcp.accept`、`tcp.close_listener` が現れます。実行記録の登録番号は `endpoints` の先頭から数え、その後に `listeners` の番号が続きます。待受け操作の要求・転送バイト数はともに0です。
