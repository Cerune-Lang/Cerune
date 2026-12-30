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
| `std:process::session` | `start(request, line_limit, startup_ms)` | `std:process::task` の `poll` で `task::Poll<process::Outcome>` |
| `std:net::tcp::task` | `send(name, bytes)`、`receive(name, max)`、`receive_exact(name, count)` | `task::Poll<tcp::Outcome>` |

`std:task` に `Ticket`、`State`、`Poll<T>` があります。子プロセスには従来の実行登録と制限を使います。TCP は `std:net::tcp` の `connect` またはサーバーの `accept` で接続済みの相手に送受信します。接続と切断は同期操作です。

1. 開始に成功すると `Pending` と 0 より大きい番号が返ります。実行中のプログラムごとに子プロセスと TCP を各1件保持できます。結果の受取りまで同種の次の要求は `Busy`、使用中の接続への同期操作は `PermissionDenied` になります。
2. 番号 0 は受付前の失敗です。`Busy` は前の処理が残っていること、`Unconfigured` は接続設定がないこと、`Unavailable` は実行の準備に失敗したことを示します。未登録の名前や入力制限など、個々の要求の失敗は従来の `Outcome` で確認します。
3. `poll` で `Ready` を受け取ったら、終了コードや通信の成否を調べます。`Cancelled` にも処理済みバイト数や子プロセスの終了処理が残ります。既に送ったバイトや外部の変更は相手に残り得ます。取得後の番号、他方のモジュールの番号は `Unknown` です。
4. 取消と結果の確定が重なったときは、先に確定した操作を採用します。取消が先なら終了処理の間は `Cancelling`、完了が先なら結果は `Ready` のままです。ワーカーから結果を受け取れなかった場合は `Unavailable` として予約を解きます。

画面で別の項目を選んだ後の応答には、開始時の項目と受付番号を使います。同じ項目を更新し直した場合は古い番号の結果を回収し、表示には新しい結果を使います。

## すぐに次の操作がないとき

[コマンド行の例](../../examples/network/async_echo.ceru)では、応答が届くまで入力を受け付ける必要がありません。ここで `poll` を繰り返すと、通信を待つ間にも CPU を使い、同じ `Pending` が何度も記録されます。`std:process::task` と `std:net::tcp::task` の `wait(id: u64) -> task::State` で処理の終了を待てます。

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

## 子プロセスの起動を最初の1行で確認する

[試験用の子プロセス](../../tests/support/process_child.rs)を [`tool` として登録](subprocess-cli.ja.md)します。子は `DEMO\n` を受け取ると `probe-id\r\nnext\n` を書き出し、標準入力の終わりを待ちます。親は最初の1行を読んでから標準入力を閉じます。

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

`wait_line` が返す `session::Notification` の `state` は `Ready`、`bytes` は `probe-id\r\n` の10バイトです。この時点で子はまだ動いています。標準入力を閉じると子は `done\n` を書いて終了します。`jobs::wait` で終了を待ち、`jobs::poll` で先頭行を含む全3行、標準エラー、終了コード7、後始末の結果を受け取ります。

- `session::start(request, line_limit, startup_ms)` と `jobs::start` は子プロセス1件分の枠を共有します。`line_limit` は1から `request.stdout_limit` バイト、`startup_ms` は1から `request.timeout_ms` ミリ秒の範囲です。範囲外なら受付番号は0、状態は `Unavailable` です。起動時に `transfer_bytes` から通知用に `line_limit` バイトを追加で確保し、Cerune の配列にも同じ容量を予約します。
- `session::wait_line(id)` は最初の LF まで待ち、LF を含むバイト列を一度だけ返します。UTF-8 として解釈せず、CR と NUL もそのまま渡します。受取り済みの番号やセッション以外の番号は `Unknown` です。
- `session::close_stdin(id)` は `request.stdin` を送り終えてから標準入力を閉じるよう依頼し、現在の `task::State` を返します。同じ番号で何度依頼しても閉じる操作は1回です。回収済みの番号やセッション以外の番号は `Unknown` です。

| 起動通知を待つ間に起きたこと | 通知の状態 | 子プロセスの処理と最終結果 |
| --- | --- | --- |
| LF より前に標準出力が EOF に達した | `Unavailable` | 自動で標準入力を閉じ、途中までの出力を残す |
| LF を含まずに `line_limit` バイトに達した | `Unavailable` | 標準出力の転送で `OutputLimit` |
| 開始から `startup_ms` が経過した | `Unavailable` | `Timeout`。処理全体には開始時から `request.timeout_ms` が適用される |
| 通知の準備が整う前に `jobs::cancel` で停止した | `Cancelled` | 子を強制終了し、途中までの結果を回収する |

起動失敗などで1行がそろわない場合も `Unavailable` です。`Ready` 以外では `bytes` は空です。取消前に届いた1行は最終結果を回収するまで読み取れます。たとえば上限の10バイト目が LF で、同じ読取りで11バイト目も届くと、通知は `Ready`、標準出力の上限も10バイトなら最終結果は `OutputLimit` です。[試験例](../../tests/process_cli/session.ceru)と [#660](https://github.com/Cerune-Lang/Cerune/issues/660) も参照してください。

### 起動に必要な容量を見積もる

標準出力を48バイト、標準エラーを16バイト、通知を8バイトまで受け取る例で考えます。現在の実行器は転送用に4,096バイトの領域を3個使い、配列の各要素に8バイトを確保します。

| 呼出し | `transfer_bytes` に必要な量 | 返却用に空けておく配列の容量 |
| --- | ---: | ---: |
| `jobs::start` | 12,288 + 48 + 16 = 12,352 バイト | (48 + 16) × 8 = 512 バイト |
| `session::start` | 12,352 + 8 = 12,360 バイト | (48 + 16 + 8) × 8 = 576 バイト |

許可された要求でどちらかが1バイトでも足りない場合、子の起動前に予約を取り消します。`wait_line` は `Unavailable` を返します。`jobs::wait` の `Ready` は「結果を受け取れる」という意味です。`jobs::poll` で受け取る `report.failure` は同期呼出しと同じ `OutputBudget`、発生段階は `Reserve` です。標準出力と標準エラーは空です。実際のメモリ確保が失敗した場合は `AllocationFailed` が返ります。[容量を変えて試す例](../../tests/process_cli/session.rs)では、回収後に配列を作って空き容量も確認します。

## 生成時に呼出し位置を確かめる

[非同期 TCP の例](../../examples/network/async_echo.ceru)を C に変換すると、10 行目の `jobs::wait(ticket.id)` で止まります。応答を待つときに必要な処理を生成できるかどうかは、通信を始める前に確認できます。

```sh
cerune emit-c examples/network/async_echo.ceru --target x86_64-unknown-linux-gnu
```

```text
async_echo.ceru:10:9 → jobs::wait(ticket.id) → std:net::tcp::task → task.tcp.wait
```

C・LLVM・QBE・WAT・Native の診断は、標準モジュールの中にある処理から呼出し元をたどります。型だけを使う場合も import した関数が生成対象に残るので、呼出し元が見つからないときは標準モジュールの位置を示します。`build native` はこの検査をランタイムの読込みより先に行います。非同期処理を含むアプリは HIR・MIR・SSA・VM で実行できます。

v0.13.0 は [`std:process::task` を使うアプリ](owned-routes.ja.md#git-の読取り中に画面を操作する)を IR 48・VM 42 から、[`std:process::session` を使うアプリ](owned-routes.ja.md#保存したアプリで子プロセスの起動を確認する)を IR 59・VM 52 以降で保存できます。起動先と許可を実行時に指定し、毎回空の受付一覧から始めます。`std:net::tcp::task` は保存の対象外です。ソースから HIR・MIR・SSA・VM で実行してください。

## 実行と記録

HIR・MIR・SSA・VM が同じ実行処理を呼びます。子プロセスの OS 接続は Windows と Linux で利用できます。生成 C・LLVM・QBE・WAT・Native では非同期操作を含むプログラムを生成時に診断します。

```sh
cerune project test --manifest examples/network/Cerune.toml --tests examples/network/Cerune.test.toml --allow-read examples/network
```

各経路にローカルの相手を用意し、送受信の内容と出力を照合します。実サービスに同じ要求を繰り返すと、その回数だけ副作用が生じます。

`--trace <新規ファイル>` の `task` 行には、操作、受付番号、呼出し箇所の NodeId とバイト位置、状態、制限時間が入ります。`session.start`、`session.wait_line`、`session.close_stdin` は同じ受付番号で追えます。`session.wait_line` で通知のバイト数、`take` で最終的な転送量と時間切れを確認できます。TCP の記録には `--trace-tcp` も指定します。要求本文、引数、通知を含む応答本文は記録の対象外です。

Windows で読取りを取り消すと、OS が最終バイト数を返せない場合があります。子プロセスの `progress_known` が false のとき、記録のバイト数は確認済みの下限です。すべての転送が終了し、取消の応答と子プロセス・ハンドルの回収を確認できれば、次の要求は同じ登録から新しい接続を作ります。回収が不完全な場合や通知が不正な場合は登録を停止します。

処理中にウィンドウを閉じた場合、実行器は残る処理に取消を要求し、ワーカーの終了を待って結果のために確保した配列を解放します。受け取らずに終えた結果には `discarded: true` が付きます。

記録の順番はプログラムが操作を実行した順です。OS が完了を通知した時刻は含みません。試験では結果の公開を止めて取消を先にした場合と、結果を公開してから取り消した場合を再現します。待っている間の `poll` の回数は環境によって変わります。

### 開始した行と結果を受け取った行を探す

[受付番号を関数に渡す例](../../tests/process_cli/handoff.ceru)では、`open_child` で子を起動し、`finish` で結果を受け取ります。`task` 行の `node`、`file`、`start`、`end` は起動した式を指します。同じ行の `action` にある4項目から、実際に操作した式を探せます。`start` と `end` はソース先頭からのバイト数で、終端のバイトは範囲外です。

| 確かめたいこと | 記録の読み方 |
| --- | --- |
| 同じ番号を2回待った | 2行の `process.wait` の `action` が、それぞれの `wait` を指す |
| どこで結果を受け取ったか | `status` と `take` が同じ `poll` を指す |
| 回収した番号をもう一度使った | 状態は `Unknown`。両方の位置がその操作を指す |
| 終了時に実行器が回収した | `discarded: true`。起動した式だけが残る |

Rust から `run_with_processes` で実行すると、呼出し深さの上限を指定しない場合も `result.report.origin` で `jobs::start(request)` の位置を確認できます。[4経路の試験](../../tests/ir_executor/trace.rs)では、起動を許可する対象を空にし、起動できなかった要求の位置と停止せずに続けたときの出力を照合します。

以前の記録に `action` がない場合も読み込めます。自動回収かどうかは `discarded` で判定します。
