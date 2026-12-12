# WAT から SQLite に文と値を渡す

[English](wat-database-host.en.md)

参照ホスト `cerune-wat-host` は、起動時の `--db-config <json>` で指定した SQLite に接続します。設定ファイルのパスはホストの引数です。`--` の後ろはプログラムの引数です。`emit-wat` は `db.run` を含むプログラムに次の3個の import を生成します。`read` は要求中の SQL と引数を読み、`receive` は返却行を Cerune の配列に格納します。生成したモジュールに公開メモリはありません。

```text
Wasm                       参照ホスト                         SQLite
db_run_v1 ───────────────→ 文数・長さを検査
  read   ←──────────────── SQL と引数を最大8バイトずつ読取る
                           BEGIN → bind → step ─────────────→ 行を取得
  receive ←─────────────── 完了した文番号と行数
    db_row_v1 ───────────→ 現在の行から値を取得
  変換結果 ──────────────→ 成功なら次の文、失敗なら ROLLBACK
                           全文成功なら指定の COMMIT / ROLLBACK
db_outcome_v1 ──────────→ トランザクション・失敗の記録
```

## 呼出しと変換

すべての import は `cerune` 名前空間にあります。`db_run_v1(node, source, start, end, count, finish, read, receive) -> i32` の先頭5項目は i64、`finish` は i32（0 はコミット、1 はロールバック）、最後の2項目はモジュール内の関数を指す funcref です。戻り値 0 は結果を読める状態、1 は接続未指定です。SQL の権限不足や制約違反の詳細は結果に入ります。モジュールが外部に公開するのは `main` だけです。

| 関数 | 値の受け渡し |
| --- | --- |
| `read(field: i32, statement: i64, parameter: i64, offset: i64) -> i64` | field 0 は SQL のバイト数、1 は SQL 本文、2 は引数の個数、3 は値タグ、4 は数値のビット列またはバイト数（NULL は 0）、5 は TEXT / BLOB の内容です。番号は 0 始まりです。 |
| `receive(statement: i64, rows: i64) -> i32` | SQLite がトランザクションを開いている間に各文の結果を受け取ります。0 は成功、1 はゲストの上限超過、2 はメモリ確保失敗です。 |
| `db_row_v1(field: i32, row: i64, column: i64, offset: i64) -> i64` | receive の中で使います。field 0 は指定した行の列数、1 はセルの値タグ、2 はビット列またはバイト数、3 は TEXT / BLOB の内容です。 |
| `db_outcome_v1(part: i32, field: i32) -> i64` | part 0・field 0 はトランザクション（未開始・コミット・取消済み・不明の順に 0〜3）。part 1 は文や実行の失敗、2 は取消しの失敗です。field 0〜5 で有無・文番号・SQLite コード・段階・理由・拒否された権限を読みます。 |

値タグ 0〜4 は NULL・INTEGER・REAL・TEXT・BLOB です。INTEGER は符号付き64ビット、REAL は IEEE 754 の64ビットをそのまま渡します。本文の offset は 8 の倍数です。最初のバイトは i64 の下位8ビットに置き、最後のワードは宣言したバイト数までを使います。ソース位置とオフセットには整数を使います。

失敗の文番号と SQLite コードは取得できない場合に -1 です。段階・理由・権限は 0 が空、1 以降が共通 DB 宣言の各 `Phase::LABELS`・`Code::LABELS`・`Permission::LABELS` の掲載順です。v1 の番号は既存の順に固定します。保存用の記録には SQL の SHA-256 と出自・行数・更新数を使い、SQL 本文・引数・取得したセルを含めません。

## 検証

[Wasmi の試験](../../experiments/wat_host/tests/sqlite_protocol.rs)は非公開のメモリに SQL を持つ [WAT](../../experiments/wat_host/tests/fixtures/sqlite.wat) から UPDATE を実行します。行の変換を拒否し、同じ接続で再度 UPDATE を実行すると、加算前の値から計算した結果が返ります。変換中のトラップや不正な行番号・再入でも、SQLite の取消しを終えてから Wasm のエラーを返します。観測用の読取りは行を進めず、同じ値を何度でも読めます。

```sh
cargo test --locked --manifest-path experiments/wat_host/Cargo.toml --test sqlite_protocol
```

[SQL・値・権限の共通仕様](sqlite.ja.md)

## SQLの実行順を保存する

[SQLiteの実行例と設定ファイル](sqlite.ja.md)を使い、次の順に実行します。

```sh
cerune emit-wat examples/sqlite/query.ceru --with-trace -o query.wat
cerune-wat-host query.wat --db-config db.json --trace query.jsonl --trace-db --
```

`db-statement` の行でSQLのダイジェスト、変更行数、結果の大きさを確認できます。`db-transaction` の行には、その呼出しで更新を確定したか、取り消したかが残ります。文の数が上限を超えた場合は、最初の文を実行する前に `not-started` と失敗理由が記録されます。

ホストはSQLiteから受け取った報告を、関数呼出し・分岐・復帰と同じ順番と件数上限で記録します。SQL本文・引数・セルの内容は保存しません。
