# 子プロセスや TCP の応答を待つ間に入力を受け取る

[English](async-io.en.md) · [TCP の例](../../examples/network/README.md) · [子プロセスの例](../../examples/process_execution/README.md)

画面を更新する関数から Git を呼ぶと、Git が終了するまで次のクリックを処理できません。処理を始めたときに受付番号を保存しておけば、タイマーが届くたびに結果を調べられます。

```text
クリック → jobs::start(request) → Ticket { id, state }
                                  │
次の入力 → 項目を選択             │
タイマー → jobs::poll(id) ────────┼→ Pending     次の入力を待つ
                                  ├→ Ready       結果を一度受け取る
停止操作 → jobs::cancel(id) ──────┤
タイマー → jobs::poll(id) ────────┴→ Cancelling  または Cancelled と途中までの結果
```

## 操作を選ぶ

| import するモジュール | 開始する操作 | poll が返す値 |
| --- | --- | --- |
| `std:process::task` | `start(request)` | `task::Poll<process::Outcome>` |
| `std:net::tcp::task` | `send(name, bytes)`、`receive(name, max)`、`receive_exact(name, count)` | `task::Poll<tcp::Outcome>` |

`std:task` に `Ticket`、`State`、`Poll<T>` があります。子プロセスには従来の実行登録と制限を使います。TCP は `std:net::tcp` の `connect` またはサーバーの `accept` で接続済みの相手に送受信します。接続と切断は同期操作です。

1. 開始に成功すると `Pending` と 0 より大きい番号が返ります。実行中のプログラムごとに子プロセスと TCP を各1件保持できます。結果の受取りまで同種の次の要求は `Busy`、使用中の接続への同期操作は `PermissionDenied` になります。
2. 番号 0 は受付前の失敗です。`Busy` は前の処理が残っていること、`Unconfigured` は接続設定がないこと、`Unavailable` は実行の準備に失敗したことを示します。未登録の名前や入力制限など、個々の要求の失敗は従来の `Outcome` で確認します。
3. `poll` で `Ready` を受け取ったら、終了コードや通信の成否を調べます。`Cancelled` にも処理済みバイト数や子プロセスの終了処理が残ります。既に送ったバイトや外部の変更は相手に残り得ます。取得後の番号、他方のモジュールの番号は `Unknown` です。
4. 取消と結果の確定が重なったときは、先に確定した操作を採用します。取消が先なら終了処理の間は `Cancelling`、完了が先なら結果は `Ready` のままです。ワーカーから結果を受け取れなかった場合は `Unavailable` として予約を解きます。

画面で別の項目を選んだ後の応答には、開始時の項目と受付番号を使います。同じ項目を更新し直した場合は古い番号の結果を回収し、表示には新しい結果を使います。

## すぐに次の操作がないとき

[コマンド行の例](../../examples/network/async_echo.ceru)では、応答が届くまで入力を受け付ける必要がありません。ここで `poll` を繰り返すと、通信を待つ間にも CPU を使い、同じ `Pending` が何度も記録されます。開発版では両モジュールの `wait(id: u64) -> task::State` で処理の終了を待てます。

```text
受付番号を取得 → wait(id) → Ready     → poll(id) → 結果を一度受け取る
                          → Cancelled → poll(id) → 取消までの結果を受け取る
                          → Unknown               取得済み、または無効な番号
                          → Unavailable           結果を回収できず予約を解放
```

- `wait` は実行中のスレッドを止めます。GUI のイベント処理ではタイマーごとに `poll` を呼びます。
- 時間制限は開始時に指定した値が続きます。終了処理にも時間がかかることがあります。`Ready` には時間切れの結果も含まれるので、`poll` で受け取った内容を確認します。
- 結果を受け取るまでは、同じ番号で繰り返し `wait` しても同じ状態が返ります。その間、次の同種の要求は `Busy` です。TCP 接続も使用中のままです。
- `process.wait` と `tcp.wait` の記録から開始時の番号と式をたどれます。実際の転送量は `take` に記録されます。TCP の記録には `--trace-tcp` を指定します。

## 生成時に呼出し位置を確かめる

[非同期 TCP の例](../../examples/network/async_echo.ceru)を C に変換すると、10 行目の `jobs::wait(ticket.id)` で止まります。応答を待つときに必要な処理を生成できるかどうかは、通信を始める前に確認できます。

```sh
cerune emit-c examples/network/async_echo.ceru --target x86_64-unknown-linux-gnu
```

```text
async_echo.ceru:10:9 → jobs::wait(ticket.id) → std:net::tcp::task → task.tcp.wait
```

C・LLVM・QBE・WAT・Native の診断は、標準モジュールの中にある処理から呼出し元をたどります。型だけを使う場合も import した関数が生成対象に残るので、呼出し元が見つからないときは標準モジュールの位置を示します。`build native` はこの検査をランタイムの読込みより先に行います。非同期処理を含むアプリは HIR・MIR・SSA・VM で実行できます。

開発版では `std:process::task` を使うアプリを [IR 48・VM 42 で保存](owned-routes.ja.md#git-の読取り中に画面を操作する)できます。起動先と許可を実行時に指定し、毎回空の受付一覧から始めます。TCP の非同期操作を含む場合はソースから実行してください。

## 実行と記録

HIR・MIR・SSA・VM が同じ実行処理を呼びます。子プロセスの OS 接続は Windows と Linux で利用できます。生成 C・LLVM・QBE・WAT・Native では非同期操作を含むプログラムを生成時に診断します。

```sh
cerune project test --manifest examples/network/Cerune.toml --tests examples/network/Cerune.test.toml --allow-read examples/network
```

各経路にローカルの相手を用意し、送受信の内容と出力を照合します。実サービスに同じ要求を繰り返すと、その回数だけ副作用が生じます。

`--trace <新規ファイル>` の `task` 行には、操作、番号、開始箇所の NodeId とバイト位置、状態、制限時間が入ります。結果を取得した `take` 行で処理済みバイト数と時間切れを確認できます。TCP の記録には `--trace-tcp` も指定します。要求本文、引数、応答本文は記録の対象外です。

Windows で読取りを取り消すと、OS が最終バイト数を返せない場合があります。子プロセスの `progress_known` が false のとき、記録のバイト数は確認済みの下限です。すべての転送が終了し、取消の応答と子プロセス・ハンドルの回収を確認できれば、次の要求は同じ登録から新しい接続を作ります。回収が不完全な場合や通知が不正な場合は登録を停止します。

処理中にウィンドウを閉じた場合、実行器は残る処理に取消を要求し、ワーカーの終了を待って結果のために確保した配列を解放します。受け取らずに終えた結果には `discarded: true` が付きます。

記録の順番はプログラムが操作を実行した順です。OS が完了を通知した時刻は含みません。試験では結果の公開を止めて取消を先にした場合と、結果を公開してから取り消した場合を再現します。待っている間の `poll` の回数は環境によって変わります。
