# 登録した相手と TLS で通信する

[English](secure-clients.en.md) · [TCP の使い方](tcp-client.ja.md)

ビルドの結果を読む例では、実行者が `checks` という名前でサーバーと取得先を登録します。プログラムは取得先の名前と、受け取れる本文の最大バイト数を指定します。

```cerune
import "std:net::https" as https;

reply: = https::get("checks", 4096u64);
if reply.complete && reply.code == 200u64 {
    print(reply.transferred);
}
```

```text
checks → 登録した IP とポートへ接続 → 証明書で ci.example を確認
                                     ↓ 成功
                            GET /builds/latest を1回送信
                                     ↓
             プログラム ← 本文と結果     記録 ← 呼出し位置、バイト数、状態
```

## 手元で試す

HTTP 応答の読取りは、メモリ上のテスト用バイト列だけで確認できます。長さを指定する応答と、小分けで送る応答を 1 バイトずつ異なる位置で区切り、続きが届く場合と途中で切れる場合を試します。

```sh
cargo test --locked --features tls --lib runtime::net::https::tests
```

Rust の開発環境と OpenSSL コマンドがあれば、次の試験で [HTTPS](../../examples/network/https.ceru) と [TLS 上の TCP](../../examples/network/tls.ceru) を動かせます。試験ごとに一時証明書を発行し、同じテスト用の応答を自分のマシンから返します。

```sh
cargo test --locked --features tls --test tcp_client tls::
```

次は設定ファイルの例です。アドレスと名前には説明用の予約値を使っています。実際に接続するときは、利用を許可したサーバーの値に置き換えます。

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

- 実行者は1つの登録名に1つの用途を指定します。プロジェクトの `tcp-targets` に含まれる名前だけが、そのアプリで有効になります。待受け用の登録では接続できません。
- `address` の IP とポートへ直接接続します。`server_name` は証明書と照合する名前で、HTTPS では Host ヘッダーにも使います。ホスト名を再検索したり、環境変数のプロキシを経由したりする処理はありません。
- rustls が証明書の信頼経路、有効期間、名前を検査します。既定の信頼元はビルドに含まれる webpki-roots です。社内用には登録ごとに `ca_pem` へ CA 証明書1枚を PEM で指定できます。その場合、その登録は指定した証明書だけを信頼します。信頼元の更新には再ビルドまたは設定の変更が必要です。オンラインの失効確認、クライアント証明書、認証ヘッダーは対象外です。

## 短い受信を判定する

| 操作 | 読み方 |
| --- | --- |
| `tcp::connect_tls("monitor")` | TCP 接続と TLS の確認に合わせて `timeout_ms` を使います。平文と TLS の登録を取り違えると接続する前に `PermissionDenied` が返ります。 |
| `send`・`receive`・`receive_exact` | [TCP と同じ呼出し](tcp-client.ja.md)で、上限は1操作の暗号化前のバイト数です。送信数はソケットへの書込みを終えたブロックの合計です。相手が処理した量は応答で確認します。 |
| 7 バイト待つ間に6 バイトで終了 | 相手が TLS の終了通知を送れば `Ok`、`eof=true`。通知が届かず通信が切れた場合は `Transport`、`eof=false`。どちらも確認済みの6 バイトが残ります。 |
| `disconnect` | TLS の終了通知を送り、接続を解放します。送受信中の通信エラーや時間切れの後は、次の接続を明示的に開きます。 |
| [非同期の送受信](async-io.ja.md) | 受付から結果の回収まで接続を占有し、復号済みの未読データを保持します。この間に同じ接続で同期受信を試みると、受信用の配列領域を予約する前に `PermissionDenied` が返ります。取消が先に確定した場合は、最後のバイトまで処理済みでも、結果を回収すると接続が閉じます。完了が先なら、後から取り消しても結果は `Ready` のままです。受付番号で実際の転送量を確かめ、再送の要否を判断します。接続・切断・HTTPS GET は同期です。 |

## HTTPS の応答を判定する

`get` は接続から応答までに一つの時間上限を使います。`send_bytes` はヘッダー込みの要求、`receive_bytes` は本文の上限です。プログラムの指定が登録値を超えると `ByteLimit` が返ります。受信用配列を確保できない場合は接続前に停止します。

| フィールド | 意味 |
| --- | --- |
| `status` | 通信結果を表す `tcp::Status`。最後まで読めた 404 でも `Ok` になります。 |
| `code` | HTTP の応答コード。ヘッダーを確認できる前の失敗は 0 です。 |
| `complete` | 本文の末尾まで確認できたかを表します。 |
| `bytes`・`transferred` | 確認済みの本文とそのバイト数。途中まで届いた結果を使う前に `complete` を確認します。 |

HTTP/1.1 の Content-Length、チャンク転送、本文のない 204・304 に対応します。ヘッダーは 16 KiB・64 項目まで、チャンクの長さや改行を含む本文以外の読取りは合計 64 KiB までです。長さ指定の重複・競合、終端が切断だけの応答、圧縮、チャンク拡張、トレーラー、暫定応答は受け付けません。リダイレクトはコードを返して終了します。Cookie の保存・再送や要求の自動再試行はありません。応答を読んだら残り時間内に [TLS の終了通知](https://www.rfc-editor.org/rfc/rfc9112.html#section-9.8)を送ります。相手が先に切断していても、長さを確認済みの応答は有効です。

## 記録から確認できること

`--trace events.jsonl --trace-tcp` で呼出し元の NodeId とソース範囲、操作、登録番号、バイト数、EOF、結果を記録します。GET では判明した HTTP コードも残ります。既存の `Transport` を受け取ったときに、記録上の `TlsCertificate`、`TlsProtocol`、`TlsTruncated`、`HttpProtocol`、`HttpTruncated` から発生箇所を絞れます。

`cerune debug-trace events.jsonl` は保存した履歴だけを読みます。通信の操作名と状態名、要求量と転送量、GET の応答コードを検査します。たとえば要求が 4 バイトで転送量が 5 バイトの行があれば、その行の内容を伏せて行番号を返します。

たとえば本文の最初のバイトを配列の添字に使うと、範囲外で停止したときの添字から本文の一部が分かります。1 バイト以上の受信を許可した接続先がある場合、VM は通常の診断と `VmError` のデバッグ表示で添字・配列長・シフト量を伏せます。平文の TCP も対象です。受信前や切断後も同じ扱いです。停止理由と命令位置は残り、`--diagnostic-format runtime-v1` で他の実行器と出自を照合できます。Rust ホストで `VmError::kind()` や `output()` を直接読む場合は、取得した値や出力に機密情報が含まれ得ます。

記録から登録名、アドレス、URL、ヘッダー、本文、証明書を除きます。秘密鍵やセッション鍵を記録する機能もありません。通信量や順番から利用状況を推測できるため、記録も適切に管理してください。ソースに直接書いた値やプログラムが明示的に出力した値は、生成物や標準出力に残り得ます。設定は配布物の外に保管し、経路比較にはテスト用の相手を使います。

[生成したクライアントの手順](tcp-client.ja.md)では TCP ランタイムを `--features tcp-c-abi,tls` でビルドします。Native 配布用には `--release` を付け、128 MiB 以内のアーカイブを指定します。WAT 参照ホストは `--features tls` を付けます。GET がある WAT は `https_code_v1` の提供も要求します。TLS を含まないランタイムは v3 設定を読み込む段階で停止します。

CLI で `requires a runtime built with --features tls` と表示されたら、実行に使う Cerune を `cargo build --locked --features tls --bin cerune` でビルドし直します。診断の先頭の `tcp-config-v1` は読込みエラーの形式、`cerune-tcp-config-v3` は設定ファイルの形式です。接続先や設定の値は診断に含めません。

[Repolarium の使用例](https://github.com/Cerune-Lang/Repolarium/pull/7)では、起動時に Git が返す HEAD と、CI で試験に通ったコミット ID を照合します。対象の ID を外部に送らず、実行者が選んだファイルを HTTPS で 1 回取得して手元で比較します。`--trace` を使うときは、受信後の処理にも注意してください。たとえば最初に違う桁でループを抜けると、分岐の記録から一致した桁数が分かります。この例では同じ長さの行を末尾まで比較します。

### Native で必要なランタイムを確かめる

`build native` はアプリの入口から呼び出す関数をたどります。条件分岐のどちらかに `connect_tls` または `https::get` があれば、生成した Object が `cerune_tcp_v1_create_tls` を要求します。`std:net::tcp` を読み込んで平文の `connect` だけを使うアプリでは、従来のアーカイブを使えます。

切断用の票を使える経路もあると、TLS と併用する場合は `cerune_tcp_v1_create_tls_lease`、平文だけなら `cerune_tcp_v1_create_lease` を要求します。TLS との併用時は引き続き設定 v3 を使います。下表は票を使わず TLS を呼ぶ場合の記録です。

| 確認するファイル | TLS を使うときの値 |
| --- | --- |
| `runtime.json` | `external_symbols` に `cerune_tcp_v1_create_tls` が含まれる |
| `link-plan.json` | `tcp_runtime.required_abi.constructor` が同じシンボルを指す |
| 配布先の `runtime-requirements.json` | `tcp_runtime.configuration.schema` は `cerune-tcp-config-v3`。接続設定は実行時に渡す |

TLS を含まないアーカイブを選ぶとリンク時にシンボルの不足が分かります。C・LLVM・QBE の生成物は共通 ABI の関数を使い、設定の読込み時に v3 への対応を検査します。

[接続先の照合についての RFC 9525](https://www.rfc-editor.org/rfc/rfc9525.html) と [HTTP メッセージの長さを決める RFC 9112 §6.3](https://www.rfc-editor.org/rfc/rfc9112.html#section-6.3) を参照してください。
