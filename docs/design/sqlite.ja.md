# SQL の実行と SQLite の記録

[English](sqlite.en.md)

Cerune ソースに SQL を書き、`std:db::run` の `run(request)` を呼びます。共通 IR ではこの操作を `db.run` と表示します。IR・MIR・SSA の各実行器とバイトコード VM は同じ設定で SQLite に接続できます。`run`、`run-mir`、`run-mir --ssa`、`run-vm` に同じ `--db-config` を渡してください。生成 C は、指定したターゲット用の SQLite runtime とリンクして実行します。生成 LLVM と生成 QBE も同じ runtime を使います。生成 WAT は[参照ホスト](wat-database-host.ja.md)を通して同じ SQLite に接続します。Native の ASM と Object も同じターゲット用 runtime とリンクして実行できます。

### 複数回のSQL呼出しを実行順に読む

HIR・MIR・SSA・VMでは `--trace <新しいファイル> --trace-db` で `database::run` の記録を残せます。下の例の設定を用意し、`cerune run examples/sqlite/query.ceru --db-config db.json --trace query.jsonl --trace-db` を実行してください。各行のノード番号、ソースファイル番号、UTF-8のバイト範囲で呼出し位置を確認できます。

| 記録 | 読み取れる内容 |
| --- | --- |
| `db-statement` | 0から数えた文番号、SQLを受け取った場合はそのSHA-256、パラメーター数、完了の有無、変更行数、取得した行数・セル数・バイト数。 |
| `db-transaction` | 要求した文の数、最終的なトランザクションの状態、実行やロールバックで発生した失敗。 |

文に変更行数があっても、後でロールバックされる場合があります。確定結果はトランザクションの行で確認してください。SQL本文・バインド値・結果の中身は記録に含めません。生成WATでは[参照ホスト](wat-database-host.ja.md#sqlの実行順を保存する)で同じ記録を取得できます。件数・バイト数の上限は記録全体に適用されます。上限に達した後もプログラムは実行を続けます。

生成した実行ファイルで試す場合は、`emit-c`・`emit-llvm`・`emit-qbe`・`emit-asm`・`emit-obj` に `--with-trace` を付けて、対象OSのSQLite runtimeとリンクします。生成Cには記録を書き出すコードが入ります。LLVM・QBE・Nativeでは `cerune emit-trace-runtime -o trace-runtime.c` で出力したCファイルもリンクしてください。起動例は `program --cerune-runtime-v1 --db-config db.json --trace query.jsonl --trace-db --` です。

実行ファイルはSQLの処理が終わってから `cerune_db_v1_trace_rows` で各文とトランザクションの結果を読みます。たとえば取得したテキストが文字列の容量を超えた場合は、ロールバックの行、Ceruneの呼出し位置で停止した行の順に記録されます。保存先や記録件数の都合で記録が途切れても、コミット済みの行と呼出し元が受け取る結果は同じです。

### SELECT を試す

v0.7.0 に向けたコンパイラ配布設定では、5対象の `cerune` に SQLite を組み込みます。アーカイブから展開した `cerune` では、以下の `cargo run --locked --features sqlite --` を `cerune` に置き換えて実行できます。配布試験では5種類の SQL 値と、登録アプリ `table-count` の HIR・MIR・SSA・VM での出力を確認します。

[実行例](../../examples/sqlite/query.ceru)は5種類の値を SELECT に渡し、返された行から同じ値を読みます。次の JSON を `db.json` に保存し、`path` に既存 DB ファイルの絶対パスを指定してください。Windows のパスも `D:/data/example.sqlite` と書けます。SQLite の空の DB として新しい空ファイルも使えます。

```json
{
  "schema": "cerune-sqlite-config-v1",
  "path": "/absolute/path/to/example.sqlite",
  "permissions": { "read": true, "write": false, "ddl": false },
  "limits": {
    "statements": 8, "sql_bytes": 4096, "parameters": 32, "parameter_bytes": 4096,
    "rows": 32, "cells": 160, "result_bytes": 8192, "work_units": 1000
  }
}
```

```sh
cargo run --locked --features sqlite -- run examples/sqlite/query.ceru --db-config db.json
```

`outcome.results[i].rows[j].cells[k]` は完了した文、行、列の順に値を取り出します。`failure.present` が真なら `phase`、`reason`、`denied` で失敗した段階・理由・権限を読めます。文番号や SQLite のコードを取得できない場合は `-1` です。`rollback_failure` は取消し中の失敗を保持します。Rust の実行 API は直近のトランザクションの記録を返します。文のソース位置はバッチを実行した `run(request)` の呼出し箇所です。各文は番号と SQL の SHA-256 で識別できます。

### 登録したアプリを名前で実行する

`table-count` は、起動時に選んだ DB にあるテーブルの数を表示するアプリです。[権限ファイル](../../examples/sqlite/Cerune.permissions.toml) では読取りだけを申告しています。上の SELECT の例で用意した `db.json` を使い、リポジトリのルートで実行します。

```sh
cargo run --locked --features sqlite -- project plan table-count --manifest examples/sqlite/Cerune.toml --route vm
cargo run --locked --features sqlite -- project run table-count --manifest examples/sqlite/Cerune.toml --allow-read examples/sqlite --route vm --permissions-sha256 <digest> --db-config db.json
```

`<digest>` には表示された `permissions-sha256` を入れます。Cerune は DB を開く前に、アプリの申告と起動時の JSON の両方で有効な `read`・`write`・`ddl` を選びます。たとえば JSON で書込みを許可しても、`table-count` は読取りだけを使えます。HIR・MIR・SSA・VM とも、依存ライブラリから実行する SQL にもこの許可が及びます。SQL を拒否した理由はアプリの `outcome.failure` で読めます。テーブルがない新しい DB での表示は `0` です。

### 生成 C で同じ例を動かす

`emit-c` のターゲットと、runtime をビルドするターゲットを揃えます。実行時は `--cerune-runtime-v1` の直後に接続設定を渡します。`--` 以降はプログラムの引数です。

**Linux x86-64**

```sh
cargo rustc --locked --lib --features sqlite-c-abi --target x86_64-unknown-linux-gnu --crate-type staticlib
cargo run --quiet -- emit-c examples/sqlite/query.ceru --target x86_64-unknown-linux-gnu -o target/query.c
clang -std=c11 target/query.c target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o target/query
target/query --cerune-runtime-v1 --db-config db.json --
```

**Windows x64 (MSVC / Windows SDK)**

同梱の SQLite は DLL 版の C ランタイムを使います。生成 C も同じ設定でコンパイルし、リンク時に `msvcrt.lib` を選びます。

```powershell
cargo rustc --locked --lib --features sqlite-c-abi --target x86_64-pc-windows-msvc --crate-type staticlib
cargo run --quiet -- emit-c examples/sqlite/query.ceru --target x86_64-pc-windows-msvc -o target/query.c
clang -std=c11 -fms-runtime-lib=dll -D_CRT_SECURE_NO_WARNINGS target/query.c target/x86_64-pc-windows-msvc/debug/cerune_lang.lib '-Wl,/nodefaultlib:libcmt' -lmsvcrt -lkernel32 -lntdll -luserenv -lws2_32 -ldbghelp -ladvapi32 -lbcrypt -o target/query.exe
.\target\query.exe --cerune-runtime-v1 --db-config db.json --
```

生成 C は各 SQL 文の行を Cerune の配列と文字列へ変換します。SQLite は変換結果を受け取ってからコミットします。たとえば `UPDATE … RETURNING` の返却文字列がヒープ上限を超えると、SQLite は更新を取り消し、生成 C は呼出し元のソース位置で停止します。

### 生成 LLVM で同じ例を動かす

上の手順で作った SQLite runtime を LLVM にもリンクできます。`emit-llvm` の出力には `@cerune.db.statements` で SQL と引数を渡す処理、`@cerune.db.rows` で返却行を Cerune の配列に書き込む処理が残ります。どちらの OS でも、実行時の接続設定は生成 C と同じです。

**Linux x86-64**

```sh
cargo run --quiet -- emit-llvm examples/sqlite/query.ceru --target x86_64-unknown-linux-gnu -o target/query.ll
clang target/query.ll target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o target/query
target/query --cerune-runtime-v1 --db-config db.json --
```

**Windows x64 (MSVC / Windows SDK)**

```powershell
cargo run --quiet -- emit-llvm examples/sqlite/query.ceru --target x86_64-pc-windows-msvc -o target/query.ll
clang target/query.ll target/x86_64-pc-windows-msvc/debug/cerune_lang.lib -llegacy_stdio_definitions '-Wl,/nodefaultlib:libcmt' -lmsvcrt -lkernel32 -lntdll -luserenv -lws2_32 -ldbghelp -ladvapi32 -lbcrypt -o target/query.exe
.\target\query.exe --cerune-runtime-v1 --db-config db.json --
```

### 生成 QBE で同じ例を動かす

QBE 1.3 で生成したアセンブリを、上で作った SQLite runtime とリンクします。生成 IL には SQL とバインド値、呼出し元の NodeId と Span を渡す処理が残ります。返却行を配列に書き込む関数は、SQLite が更新を確定する前に呼ばれます。

**Linux x86-64**

```sh
cargo run --quiet -- emit-qbe examples/sqlite/query.ceru --target x86_64-unknown-linux-gnu -o target/query.ssa
qbe -t amd64_sysv -o target/query.s target/query.ssa
clang target/query.s target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o target/query
target/query --cerune-runtime-v1 --db-config db.json --
```

**Windows x64 (MSVC / Windows SDK)**

```powershell
cargo run --quiet -- emit-qbe examples/sqlite/query.ceru --target x86_64-pc-windows-msvc -o target/query.ssa
qbe -t amd64_win -o target/query.s target/query.ssa
clang target/query.s target/x86_64-pc-windows-msvc/debug/cerune_lang.lib -llegacy_stdio_definitions '-Wl,/nodefaultlib:libcmt' -lmsvcrt -lkernel32 -lntdll -luserenv -lws2_32 -ldbghelp -ladvapi32 -lbcrypt -o target/query.exe
.\target\query.exe --cerune-runtime-v1 --db-config db.json --
```

### 生成 WAT で同じ例を動かす

上で作った `db.json` を参照ホストに渡します。ホストが SQL を実行し、生成した WAT が各セルを Cerune の値に変換します。返却用の配列がメモリ上限に収まると、ホストは更新を確定できます。

```sh
cargo run --locked -- emit-wat examples/sqlite/query.ceru -o target/query.wat
cargo run --locked --manifest-path experiments/wat_host/Cargo.toml -- target/query.wat --db-config db.json --
```

### 同じ例を Native の Object から実行する

`emit-lir` で `DatabaseRun` を見ると、要求と結果の型 ID、スタック上の格納位置、元の MIR 命令とソース位置を確認できます。`emit-obj` は SASHIMI で命令を機械語に変換します。アセンブリを読むには、同じターゲットで `emit-asm` を使います。各コマンドに `--ssa` を加えると SSA 経由の結果を確認できます。

**Linux x86-64**

```sh
cargo run --quiet -- emit-obj examples/sqlite/query.ceru --target x86_64-unknown-linux-gnu -o target/query.o
clang target/query.o target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o target/query
target/query --cerune-runtime-v1 --db-config db.json --
```

**Windows x64 (MSVC / Windows SDK)**

```powershell
cargo run --quiet -- emit-obj examples/sqlite/query.ceru --target x86_64-pc-windows-msvc -o target/query.obj
clang target/query.obj target/x86_64-pc-windows-msvc/debug/cerune_lang.lib -llegacy_stdio_definitions '-Wl,/nodefaultlib:libcmt' -lmsvcrt -lkernel32 -lntdll -luserenv -lws2_32 -ldbghelp -ladvapi32 -lbcrypt -o target/query.exe
.\target\query.exe --cerune-runtime-v1 --db-config db.json --
```

生成コードは SQL と引数を SQLite に渡します。SQLite が行を返すたびに、生成コードが Cerune の文字列と配列に変換します。行を格納すると容量上限を超える場合は、SQLite が更新を取り消し、プログラムは `database::run` の呼出し位置を示して停止します。

### Native の実行ファイルを構築して配布する

先に作ったターゲット用アーカイブを `--db-runtime` に渡します。次は Linux x86-64 の例です。`/usr/bin/clang` は使用する Clang の絶対パスに置き換えてください。Windows x64 では `x86_64-pc-windows-msvc` とその `cerune_lang.lib` を指定します。配布物の実行ファイルは `build/program.exe` です。

```sh
cargo run --locked -- build native examples/sqlite/query.ceru --target x86_64-unknown-linux-gnu --linker /usr/bin/clang --db-runtime target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -o target/query-build
cargo run --locked -- release native target/query-build -o target/query-release
target/query-release/build/program --cerune-runtime-v1 --db-config db.json --
```

ビルド時にアーカイブの内容・SHA-256・リンク引数を保存します。配布時にはその記録を照合し、実行ファイルとアーカイブをコピーします。DB の場所と操作権限は、配布先で起動するときに `--db-config` で指定します。子プロセス操作も含む場合は `--process-runtime` を併記してください。`--features sqlite-c-abi,process-c-abi` で両方を含むアーカイブを作り、2つの引数に同じパスを渡すと、1ファイルをリンクします。

### Native の SQLite 呼出しを確かめる

Native の呼出し規約を試すプログラムは、SASHIMI で同じ命令から ASM と Object を生成します。試験ではそれぞれを SQLite runtime とリンクし、同じ初期値を持つ DB で `UPDATE … RETURNING` を実行します。変換を拒否したときの取消し、同じ接続で再実行したときの確定、文の NodeId・SourceId・バイト範囲を照合します。SQL と引数は C の試験用プログラムが渡します。

| ターゲット | `cerune_db_v1_open` に渡す JSON | `cerune_db_v1_run` に渡す出自（32バイト） |
| --- | --- | --- |
| Linux x86-64 | データのポインターと長さを RDI・RSI に置く | スタックに32バイトをコピーする |
| Windows x64 | ポインターと長さを並べた16バイトを用意し、そのアドレスを RCX に置く | 16バイトに整列した領域へコピーし、第5引数にそのアドレスを置く |

[呼出し命令の生成](../../src/codegen/x86_64/database/calls.rs) · [SQL と行変換の試験](../../tests/fixtures/sqlite/report.c)

## 文と値

[実行例](../../examples/sqlite_values.ceru)は `db::Statement` に INSERT 文と5個の引数を格納し、引数を型ごとに取り出します。次のコマンドで結果を確認できます。

```sh
cargo run --quiet -- run examples/sqlite_values.ceru
cargo test --locked --features sqlite --test sqlite
```

| SQLite の値 | Cerune の値 | 変換規則 |
| --- | --- | --- |
| NULL | `Value::Null` | 空の TEXT や BLOB と区別する。 |
| INTEGER | `i64` | 符号と64ビットの値を保つ。 |
| REAL | `f64` | SQLite が NaN を NULL に変換するため、NaN は bind の前に拒否する。 |
| TEXT | `string` | UTF-8 のバイト長で渡す。NUL・CR/LF・結合文字を保つ。結果が不正な UTF-8 なら、読取り時に失敗を返す。 |
| BLOB | `[u8]` | 空列と 0xff を含む任意のバイト列を扱う。 |

1つの `Statement` は1つの SQL 文を持ちます。`?1` は1番目の値を参照します。同じ番号を複数回使えます。値を SQL の文字列へ連結する処理はありません。各行の列は SELECT の順、行は SQLite が返した順です。順序を比較するクエリには `ORDER BY` を書きます。

## 接続とトランザクション

ホストはシンボリックリンクを経由しない既存ファイルの絶対パス、または専用のメモリ DB を明示します。ファイルを選ぶ人は親ディレクトリも管理します。SQLite が使うジャーナル等はそのファイルと同じ SQLite 接続で扱います。

| 許可 | SQLite が準備時に確認する操作 |
| --- | --- |
| 読取り | SELECT、列の読取り。 |
| 書込み | INSERT、UPDATE、DELETE。WHERE で列を読む場合は読取りも必要。 |
| DDL | 通常のテーブルとインデックスの作成、インデックスの削除。カタログの変更は SQLite に委ねる。 |
| 初版で拒否 | ATTACH・DETACH、PRAGMA、拡張の読込み、仮想テーブル、プログラムからのトランザクション制御など。関数はアダプタに挙げた集約・文字列・数値関数を許可する。 |

実行は要求全体のサイズを検査し、BEGIN、各文の準備・bind・行の取得、指定した COMMIT または ROLLBACK の順に進みます。文の失敗では後続の文を実行せず、実行中のトランザクションを取り消します。コミットの失敗と取消しの失敗は個別に記録します。最終状態が不明なら接続を閉じます。ロック競合は呼出し元へ返します。

ホストは要求全体の文数・SQL バイト数・引数の数とバイト数、結果の行数・セル数・バイト数を指定します。SQLite の進行確認は仮想マシン命令およそ100回ごとで、許可した回数を使い切ると中断します。この回数は SQLite の実装に依存します。

`execute_with_results` は各文の行とソース位置を呼出し側の変換処理に渡します。たとえば `INSERT ... RETURNING` で行を挿入できても、返す配列の容量が足りなければ、その文番号と `materialize` を記録し、それまでの書込みを取り消します。先に変換できた結果は呼出し元で読めます。保存できたかどうかは `transaction` で確認します。

## 実行後に読める情報

Cerune プログラムでは `db::Outcome.results` から完了した文の行を読み、`failure` と `rollback_failure` から失敗を調べます。ホストが SQLite アダプターから受け取る `Outcome.report` には、各文の SQL の SHA-256、NodeId、SourceId とバイト範囲、完了状態、行・セル・バイト数、SQLite が数えた更新行数が入ります。更新が確定したかは、要求全体のトランザクション結果で確認します。失敗には文番号、段階、理由、取得できた場合は SQLite の拡張エラーコードと拒否された操作を残します。サイズを超えた SQL の本文はハッシュ計算も省きます。

記録の JSON には SQL 本文、バインド値、取得したセルを含めません。保存した記録の表示・読込みは DB に接続せずに行えます。経路間の比較では同じ行とスキーマで初期化した DB を経路ごとに用意し、順序付きの行、更新、取消し後の内容を調べます。4経路の実行器と Rust のアダプターに、同じ表と行を持つ DB を1個ずつ用意します。テストでは4096バイトと8192バイトのページを使います。同じ UPDATE の後、コミット、明示したロールバック、主キー重複による取消しを試し、返された行、失敗、更新行数、再度開いた DB の内容を照合します。

今後、名前付き SQL は呼出し前に名前を SQL へ解決して既存の文・bind 処理に渡せます。クエリプランや SQLite VM 命令を残す場合は、呼出し側が選ぶ取得操作を追加し、元の SQL のダイジェストと出自に結び付けます。DB を読む処理と保存済み記録を表示する処理は、それぞれの入口から呼びます。Cerune 自身による SQL 処理系は将来の比較候補です。

[SQLite のトランザクション](https://www.sqlite.org/lang_transaction.html) · [SQLite の操作許可](https://www.sqlite.org/c3ref/set_authorizer.html)

## TCPで受け取ったバイトを保存する

[tcp_blob.ceru](../../examples/sqlite/app/tcp_blob.ceru) は、接続先 `peer` から4バイトを受け取り、SQLの `?1` にBLOBとして渡します。受信配列から借りた4バイトをコピーし、返信用の配列に8バイト分を予約します。SQLに保存するのも、コミット後に相手に返すのも、値が入っている先頭4バイトです。

1. DBに `CREATE TABLE packets(payload BLOB NOT NULL)` でテーブルを作り、`db.json` でそのDBの読取り・書込みを許可します。
2. `tcp.json` に試験用サーバーのIP・ポートを `peer` として登録し、送受信を各4バイト許可します。サーバーは接続後に4バイト送って返信を待ちます。
3. `cerune run examples/sqlite/app/tcp_blob.ceru --db-config db.json --tcp-config tcp.json` を実行します。

登録名 `packet-store` でも同じ例を実行できます。`examples/sqlite` で計画を開くと、TCPの接続先 `peer` とSQLの書込みが表示されます。次のコマンドの `<SHA-256>` に計画の `permissions-sha256` を入れ、設定ファイルのパスを指定してください。

```sh
cerune project plan packet-store --manifest Cerune.toml
cerune project run packet-store --manifest Cerune.toml --allow-read . --route hir --permissions-sha256 <SHA-256> --db-config db.json --tcp-config tcp.json
```

起動時のDB設定が読取りだけを許す場合、アプリは `permission-denied` を表示して切断します。テーブルに行は増えず、相手が受け取る返信は0バイトです。

同じ例をWATで動かすときは、SQLiteとTCPの設定ファイルを参照ホストに渡します。

```text
cerune emit-wat examples/sqlite/app/tcp_blob.ceru -o packet.wat
cerune-wat-host packet.wat --db-config db.json --tcp-config tcp.json --
```

Native配布物には、SQLiteとTCPの両方を含む静的ライブラリを使えます。以下はLinux x86-64の例です。起動時の設定には、上の手順で用意したDBと試験用サーバーを使います。

```sh
cargo rustc --locked --lib --features sqlite-c-abi,tcp-c-abi --crate-type staticlib
cerune project build native packet-store --manifest examples/sqlite/Cerune.toml --allow-read examples/sqlite --target x86_64-unknown-linux-gnu --linker /usr/bin/clang --db-runtime target/debug/libcerune_lang.a --tcp-runtime target/debug/libcerune_lang.a -o packet-build
cerune release native packet-build -o packet-release
```

`packet-release/release.json` の `entry` が実行ファイルを指します。ビルド記録の `project.plan` にアプリ名と入口が残ります。配布先では起動する人がDBの操作権限とTCPの接続先を設定し、そのファイルに `--cerune-runtime-v1 --db-config db.json --tcp-config tcp.json --` を渡します。

[Windows・Linuxの比較試験](../../tests/sqlite/tcp_blob.rs)では、HIR・MIR・SSA・VM・生成C・生成LLVM・生成QBE・生成WAT・Native ASM・Native Objectの各経路に空のテーブルを用意します。送信した `00 FF 0D 0A` が返信と保存した行の両方に残ること、書込みが許可されない場合と2バイトでEOFになった場合はテーブルが空のままで返信が0バイトであることを確かめます。Nativeでは通常のMIRとSSAを経由したMIRのそれぞれからASMとObjectを生成し、4つの実行ファイルで同じ結果を確かめます。

### 登録アプリの配布用アーカイブを検証する

上の `packet-build` で5ケースを検証します。空のDBのテーブル数は `0`、接続先を登録しない場合は `Unregistered{}`、2バイトで相手が送信を終えた場合は `short packet`、保存先の表がない場合は `invalid-sql` です。配布候補に使う `store-packet` では、`01 02` の1行を持つ表を用意し、`00 FF 0D 0A` を送ります。HIR・MIR・SSA・VM、Native候補、展開後の実行ファイルすべてで返信の4バイトと保存後の2行を照合します。

```sh
cerune project release verify --manifest examples/sqlite/Cerune.toml --tests examples/sqlite/Cerune.test.toml --release examples/sqlite/Cerune.release.toml --target x86_64-unknown-linux-gnu --allow-read examples/sqlite --build packet-build --receipt packet.json
cerune project release package --receipt packet.json --build packet-build --archive packet-store.tar.gz --json
```

実際にパケットを保存する試験では、展開した実行ファイルに試験用のSQLiteとTCPサーバーを接続し、コミットされた4バイトと返信を照合します。`table-count` 自体を配布する場合は、同アプリをビルドして [カタログ用の配布設定](../../examples/sqlite/Cerune.release-catalog.toml) を選ぶと、候補と展開後の両方で空のDBを問い合わせます。

### 保存前に4バイトの末尾を検査する

`examples/sqlite` で [Cerune.locked.toml](../../examples/sqlite/Cerune.locked.toml) を選ぶと、`packet-store` の入口は [checked_packet.ceru](../../examples/sqlite/app/checked_packet.ceru) です。受信した配列を [packet-format 1.0.0](../../examples/sqlite/packages/packet-format/src/frame.ceru) に貸し、検査に通ったときだけ4バイトをコピーします。

| `peer` からの入力 | 検査結果 | 保存と返信 |
| --- | --- | --- |
| `00 FF 0D 0A` | `Ok` | CR と LF を含めて保存し、コミット後に同じ4バイトを返信 |
| `00 FF` で送信終了 | `Err` → `short packet` | 追加0行、返信0バイト、切断 |
| `00 FF 0A 0D` | `Err` → `invalid terminator` | 追加0行、返信0バイト、切断 |

```sh
cerune project graph packet-store --manifest Cerune.locked.toml --allow-read . --json
cerune project test --manifest Cerune.locked.toml --tests Cerune.test.toml --allow-read . --case store-packet --json
```

1行目で `pkg:wire::frame` の読込み先と `sources` の2つの SHA-256 を確認します。2行目は試験用の相手とDBを用意し、正常な入力を4経路で試します。`runs[].result` の `source_sha256` と `dependency_lock_sha256` を1行目と、`sqlite_rows_sha256` を4経路間で照合できます。

上の Native 手順でもビルドと検証の両方に `Cerune.locked.toml` を指定します。ビルドでは `--allow-read` の前に `--source-sha256 <ソースの値> --dependency-lock-sha256 <ロックの値>` を置きます。展開後は `build/manifest.json` の `project` に両方の値が残ります。
