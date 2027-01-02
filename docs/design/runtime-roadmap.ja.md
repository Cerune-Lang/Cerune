# 標準モジュールと外部関数の検討順

[English](runtime-roadmap.en.md) · [ロードマップ](language-roadmap.ja.md) · [同梱ソース](../../src/standard)

## v0.8.0 で配列を借りて検索する

[Repolarium](https://github.com/Cerune-Lang/Repolarium) は NUL 区切りの Git レコードを読みます。[Symnexa](https://github.com/Cerune-Lang/Symnexa/pull/8) は ELF の先頭を確認し、文字列表の中でシンボル名の終端を探します。どちらも借りた範囲の先頭を0とするので、[同じ2関数](../../src/standard/bytes.ceru)を `std:bytes` として同梱しました。[検索例](../../examples/repolarium/search.ceru) は `--array-heap-limit 0` で動きます。

## 用途から標準モジュールを選ぶ

[周辺プロジェクトでの比較](ecosystem.ja.md)では、Symnexa が `bytes::encode_u32_le` で相対アドレスの下位4バイトを書き、Sashimi が `bytes::read_le` で長さや位置を読みます。Paletta と Luve が使う [`str::slice`](../../src/standard/string.ceru) は、UTF-8 の1文字を途中で切る指定に `None` を返します。

表では `std:` を省略しています。[仮想ソースの解決規則](standard-modules.ja.md)と各操作の設計書で、利用できる実行経路を確認できます。

| 使い方 | モジュール | 確認できること |
| --- | --- | --- |
| 結果を調べる | `option`, `result`, `runtime` | [対応する式の失敗](runtime-diagnostics.ja.md)を理由と位置で調べる。停止までの出力や確定済みの更新は残る。 |
| 描く | `draw`, `draw::space`, `draw::batch`, `gui`, `gui::drag` | [画面と入力](gui.ja.md)を再生し、同じ表示先で画素を照合する。 |
| バイト列を読む・書く | `bytes` | 借りた範囲で先頭や末尾の一致と、最初に一致する位置を調べる。[整数を下位バイトから読み書きする](../../examples/files/little_endian_fields.ceru)。 |
| 定数を使う | `num::limits`, `num::float::limits`, `math::constants`, `time::units`, `bytes::units`, `ascii` | [1 時間 30 分を分に換算する例](../reference/language.ja.md#標準モジュールの定数)で型と値を確認する。時計への接続は不要。 |
| 数値を処理する | `math`, `collections`, `collections::ordered`, `collections::search`, `random` | [測定値の一部](../../examples/sample_window.ceru)を集計し、同じ乱数列を再現する。 |
| 名前を調べる | `path` | [文字列とパスの例](../../examples/path_record.ceru)でファイル名と拡張子を読む。 |
| 時間を測る | `time` | [反復計測](../../experiments/timing/README.md)で所要時間を読み、同じ時刻列で実行を再現する。 |
| 計算結果を検査する | `test` | [中点の例](../../examples/modules/checks.ceru)で誤差を調べ、許容差を超えた理由を返す。 |
| C 関数を呼ぶ | `ffi` | [登録先](c-ffi.ja.md)を名前で選び、成否、処理数、解放結果を読む。 |
| 同じ名前の出現順を保って並べる | `string::order`, `collections::sort` | [名前順の添字](../../examples/symbol_order.ceru)で元の配列から行番号を読む。 |
| 店名にある記号を見つける（v0.14.0 開発版） | `string::scalars` | [月の印](../../examples/scalar_positions.ceru)の先頭と直後のバイト位置を調べて、元の文字列からそのまま読む。 |
| 受け取った順に取り出す | `collections::fifo` | [送信待ちの 2 枠](../../examples/packet_fifo.ceru)を繰り返し使い、満杯のときは先頭を届けてから追加をやり直す。 |
| 先頭と末尾を使う | `collections::deque` | [仕事の順番](../../examples/task_deque.ceru)を決める。急ぎの仕事を先頭に入れ、最後に頼まれた仕事を取り消す。 |
| ブロックの行き先を後から決める | `collections::arena` | [繰り返しの入口](../../examples/block_arena.ceru)に番号を付け、本体と出口を追加した後で分岐先を書き込む。 |
| 調べた番号を覚える | `collections::bitset` | [ループを含む経路](../../examples/reachable_blocks.ceru)で、一度調べたブロックを飛ばし、入口から到達できない番号を探す。 |
| 文字列を区切る | `string::split` | [項目ごとのバイト数](../../examples/split_fields.ceru)を求め、連続する区切りの間と末尾の空の項目も数える。 |
| 一覧から行を抽出し、文章を整える | `collections::select`, `string::edit` | [検索した行の位置](../../examples/matching_rows.ceru)を保存し、検索語を消すと選択を解除する。 |
| 重さを集計して条件に合う荷物を探す（v0.14.0 開発版） | `collections::transform` | [各組の重さ](../../examples/parcel_totals.ceru)を `map` で求め、`fold` で外箱の重さに加える。[明細](../../examples/parcel_weights.ceru)には `map_rows` で各行を借りて重さを記録する。[行と列の例](../../examples/parcel_columns.ceru)で `fold_rows` と `try_zip_fold` の合計を比べ、片方の列を短くして `Err` から両方の長さを読み取る。[500 g を超える荷物](../../examples/parcel_limits.ceru)を `filter` で集め、`any` と `all` が何個目まで調べるかを比べる。[軸の長さや層の接続](collection-transform.ja.md#最初のエラーで集計を終える)を `try_fold` と `try_fold_rows` で検査し、最初に条件に合わなかった値を調べる。 |
| [倉庫ごとに入出庫を集計する](collection-map-set.ja.md)（v0.14.0 開発版） | `collections::map`, `collections::set` | [在庫の例](../../examples/inventory_map.ceru)で、倉庫 11 は記録がなく、倉庫 12 は 2 件で増減の合計が 0 個だと確かめる。 |
| [名前から宣言を引く](collection-hash.ja.md)（v0.14.0 開発版） | `collections::hash` | [宣言と参照の例](../../examples/symbol_index.ceru)で、同じ名前なら最後の宣言を返す。異なる名前が同じ枠から探索を始めても両方を引ける。 |
| 整数を表示用の文字列にする | `num::format` | [コードの位置と大きさ](../../examples/integer_format.ceru)を16進と10進で1行にまとめる。 |
| 値を読む | `string`, `num`, `num::range`, `num::float` | [借りたバイト列を UTF-8 として検査](strings.ja.md)し、最初の誤りの位置を調べる。バイト数や Unicode スカラー値の個数を求め、整数と浮動小数点数を読む。 |
| 入力を指定する | `io`, `env` | [行と EOF](line-input.ja.md)を判別し、引数を取得する。Windows の直接コンソール入力は未対応。 |
| 保存・起動する | `fs`, `fs::bytes`, `process`, `process::run` | [指定したディレクトリ](file-io.ja.md)で読み、新規に保存する。[登録済みの子プロセス](subprocesses.ja.md)の結果を調べる。 |
| 行を更新する | `db`, `db::run` | [SQLite](sqlite.ja.md) で値をバインドし、コミットとロールバックを試す。 |
| 通信する | `net::tcp`, `net::tcp::server`, `net::tcp::lease` | [接続と待受け](tcp-client.ja.md)を登録名で指定する。`receive` は届いた分、`receive_exact` は指定数・EOF・失敗まで読む。`transfer` で切断を担当する関数に新しい票を渡す。 |
| 暗号化して通信する | `net::https` | 実行者が登録したパスを [`https::get`](secure-clients.ja.md) で読み、HTTP コード・受信量・完了を確認する。TCP の送受信には `tcp::connect_tls` を使う。どちらも `tls` を有効にした実行環境が必要。 |
| 子プロセスの起動を確認する | `process::session` | [標準出力の最初の1行](async-io.ja.md#子プロセスの起動を最初の1行で確認する)を読み、標準入力を閉じてから終了結果を受け取る。 |
| 応答を待つ間に入力を受け取る | `task`, `process::task`, `net::tcp::task` | [非同期操作](async-io.ja.md)の受付番号で進捗を確認し、取消後の処理済みバイト数を調べる。 |

## [4バイトを渡して処理と解放を追う](c-ffi-bytes.ja.md)

[WAT と JS/TS](wat-js-bindings.ja.md) にはホストから Cerune の `i32`・`f64` 関数を呼ぶ仕組みがあります。v0.13.0 では `f32` も使えます。[C ABI の試験](c-ffi.ja.md)では Cerune から C を呼ぶための登録先を用意します。静的な宣言と動的な要求に同じ登録表を使います。

```text
実行者が許可した名前 → 型と呼出し方を照合 → テスト用 C 関数
Cerune の呼出し位置 → 要求 4 バイト       → 処理数または失敗 → 解放
                       └ 読取り専用の記録   ───────────────┘
```

1. **呼出し前**に、登録名、引数の型、長さ、呼出し規約を照合します。未登録・型違いなら呼出し回数は 0 回です。テスト用の関数から始める理由は、同じプロセスで動く C コードにはプロセス自身の権限があるためです。
2. **呼出し中**は `00 FF 0D 0A` を渡し、全件成功と2バイト処理後の失敗を試します。入力の寿命は呼出し中です。C が確保して返した領域は登録済みの関数で解放します。`--trace` には呼出し位置、所有者、入力長、出力上限、処理数、出力数、処理と解放の戻り値を記録します。入力本文と登録時の `context` は C 関数にだけ渡します。
3. **呼出し後**は、各経路に用意した相手の記録を使って、呼出し回数、処理済みの内容、確保した資源の解放回数を比較します。観測を有効にしても再呼出しが起きないことを確かめます。外部コードがプロセスを停止させた場合も扱えるかは、子プロセス方式と比較して判断します。
4. **C からの通知**は[登録番号と受付順](c-ffi.ja.md)を使います。「押す → 押す → 閉じる」の3件を一度だけ受け取り、Rust ホストが取り出してから Cerune で再生します。登録を解除した後の通知は古い宛先で停止します。

## 子プロセスと TCP の応答を待つ間の操作

[v0.10.0 の受付番号と取消](async-io.ja.md)を使い、Repolarium で選択中の項目と Git の照会先が変わる場合を試します。開始時の項目へ結果を返し、古い応答が次の選択を上書きするのを防ぎます。通信試験では経路ごとにローカルの相手を用意します。[#104](https://github.com/Cerune-Lang/Cerune/issues/104) で外部操作の回数を追います。

## 標準に加える判断材料

公開版 v0.13.0 の[在庫検索](../../examples/lookup_field.ceru)では、倉庫番号に一致する行を探してから増減を足します。開発版の[辞書を使う例](../../examples/inventory_map.ceru)では、入出庫のたびに合計を更新します。[同じ 6 件を使った計測](../../experiments/timing/README.md#在庫の記録を追加して倉庫番号で引く)では、配列と辞書で登録時間、検索時間、必要な配列の容量を比べます。記録の有無だけを調べる場合は、番号の列と集合を比べます。

時刻や乱数は同じ入力列を再生できます。HTTPS では [試験用サーバー](../../tests/tcp_client/tls.rs) に接続し、証明書の名前が違う場合や途中で応答が切れた場合も調べます。最初に利用例と失敗例を書き、既存モジュールで表現できる部分を確認します。宣言、対応経路、必要な権限、失敗時に残る変更を [#342](https://github.com/Cerune-Lang/Cerune/issues/342) に記録し、呼出し側が扱える失敗と停止理由を [#341](https://github.com/Cerune-Lang/Cerune/issues/341) で検討します。
