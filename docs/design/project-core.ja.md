# プロジェクトに登録した入口を確認する

[English](project-core.en.md)

ターゲットは、製品・例・実験・テストとして開発者が名前を付けたプログラムです。[カウンタの例](../../examples/project/Cerune.toml)には製品1本とテスト2本を登録しています。どの入口からも同じ計算関数を呼び出します。

```sh
cerune project list --manifest examples/project/Cerune.toml
```

| ターゲット | 用途 | 入口（設定ファイルからの相対パス） |
| --- | --- | --- |
| count（既定） | application | src/main.ceru |
| count-overflow | test | tests/overflow.ceru |
| count-test | test | tests/count.ceru |

指定したUTF-8のTOMLファイル1個を読みます。上限は65,536バイトです。ターゲットは名前順で表示します。末尾に `--json` を指定すると、`cerune-project-list-v1` 形式でプロジェクト、ソースルート、ターゲットを取得できます。`Cerune.toml` に `[syntax]` があれば、`syntax` に表記の設定も表示されます。エラーは標準エラーと終了コード1で伝えます。

## カウンタを新規作成する

```sh
cerune project init my-counter
cd my-counter
cerune project run count --manifest Cerune.toml --allow-read . -- -2
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
```

既存の親ディレクトリの下に、新しい名前を指定します。CLI に同梱したカウンタ例から `src`、`tests`、`Cerune.toml`、`Cerune.test.toml`、`Cerune.release.toml` を作成します。ディレクトリ名は自由で、ひな形のプロジェクト名は `counter`、アプリ名は `count` です。既存のファイルやディレクトリを指定すると、書込み前にエラーで終了します。上の例は `-1` を表示し、続くテストでは 3 ケースが通ります。

v0.13.0 以降のひな形には整形済みのソースが入ります。`cerune project fmt src/main.ceru --manifest Cerune.toml --allow-read . --check` を実行すると、作成直後のファイルは整形済みなので終了コードは 0 です。`next-overflow` が確認する加算は `src/counter.ceru` の 2 行 12 列にあります。v0.11.0 と v0.12.0 で作った[従来のひな形](../../tests/fixtures/project-v0.11.0/src/counter.ceru)は 1 行 41 列です。既存のプロジェクトでは、そのソースと `Cerune.test.toml` を一緒に使います。

## プロジェクトで使う let の表記を選ぶ

v0.13.0 から、宣言の先頭に `let` を付けるか、型を推論するときに `infer` と書くかを選べます。上で作った `Cerune.toml` の末尾に次の [構文プロファイル](syntax-profile.ja.md) を追加して、両方の語を必須にします。

```toml
[syntax]
let = "required"
infer = "required"
```

`src/counter.ceru` を次の内容に置き換えます。ここでは、両方を省いた宣言から始めます。

```cerune
pub fn next(value: i64) -> i64 {
    n: = value + 1;
    return n;
}
```

設定を表示してからカウンタを検査します。

```sh
cerune project list --manifest Cerune.toml --json
cerune project check --manifest Cerune.toml --allow-read .
```

最初のコマンドで `syntax.let` と `syntax.infer` がどちらも `"required"` になっていることを確認します。v0.14.0 開発版では、指定を省いた `syntax.blocks`、`syntax.conditions`、`syntax.function_bodies` にも既定値の `"either"` が表示されます。次の検査では、2 行 5 列の `n` に `let` を付けるよう案内が出ます。`let n: = value + 1;` に直してもう一度検査すると、今度は 2 行 10 列の `:` の後に `infer` を付けるよう案内が出ます。

最初に整形案を表示し、`let n: infer = value + 1;` を確認してから `--write` で保存します。`--check` が成功したら、最後のコマンドで `5` が表示されます。

```sh
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read .
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read . --write
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read . --check
cerune project run count --manifest Cerune.toml --allow-read .
```

`let` と `infer` には `"required"`（付ける）、`"forbidden"`（省く）、`"optional"`（どちらも受け付け、整形では元の表記を保つ）を指定できます。既定値はどちらも `"optional"` です。`[syntax]` 全体を省くと、5 項目すべてに既定値が適用され、`project list --json` の出力では `syntax` が省略されます。

設定を変えると、桁あふれを起こす式 `value + 1` の位置も変わります。次の列番号は行頭に空白を四つ置いた場合です。

| `syntax.let` | `syntax.infer` | 整形した 2 行目 | `value` の開始列 |
| --- | --- | --- | --- |
| `"forbidden"` | `"forbidden"` | `n: = value + 1;` | 10 |
| `"forbidden"` | `"required"` | `n: infer = value + 1;` | 16 |
| `"required"` | `"forbidden"` | `let n: = value + 1;` | 14 |
| `"required"` | `"required"` | `let n: infer = value + 1;` | 20 |

`cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .` で、`next-overflow` が期待する 2 行 12 列と実際の位置の違いを確認します。今回の設定では `Cerune.test.toml` の `stop` の位置を `line = 2, column = 20` に直し、再度テストします。HIR・MIR・SSA・VM のどの経路でも `counting` を表示してから、同じ加算で `integer-overflow` が起きます。

## カウンタの関数を字下げで書く

v0.14.0 開発版では、関数や繰り返しの本体に[波括弧と字下げのどちらを使うか](syntax-profile.ja.md#波括弧と字下げを選ぶ)も選べます。先ほどの `Cerune.toml` の `[syntax]` に `blocks` の行を足します。

```toml
[syntax]
let = "required"
infer = "required"
blocks = "indent"
```

```sh
cerune project check --manifest Cerune.toml --allow-read .
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read .
```

`project check` は `src/main.ceru` の 6 行 19 列にある `{` を指し、字下げにするよう案内します。次の `project fmt` は指定したファイルだけを整形して表示します。`src/counter.ceru` のプレビューでは、戻り値の型の後に `:` が付き、関数の中の 2 行が 4 文字ずつ下がります。

```cerune
pub fn next(value: i64) -> i64:
    let n: infer = value + 1;
    return n;
```

このプロジェクトはアプリと二つのテストから `counter.ceru` を読み込みます。4 ファイルのそれぞれに `--write` を指定して保存します。

```sh
cerune project fmt src/main.ceru --manifest Cerune.toml --allow-read . --write
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read . --write
cerune project fmt tests/count.ceru --manifest Cerune.toml --allow-read . --write
cerune project fmt tests/overflow.ceru --manifest Cerune.toml --allow-read . --write
cerune project check --manifest Cerune.toml --allow-read .
cerune project run count --manifest Cerune.toml --allow-read .
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
```

`project check` では三つのターゲットがすべて `OK` になり、`project run` は `5` を表示します。`src/main.ceru` の `fn` と `if` の本体は字下げになり、`match` とその各分岐には波括弧が残ります。今回は `value + 1` の先頭が 2 行 20 列に残るので、先ほど直した `next-overflow` も通ります。

`blocks = "braces"` に変えて同じ 4 ファイルを整形すると波括弧に戻せます。`"either"` では各ブロックの書き方を保ちます。[エディタでの整形と診断](formatting.ja.md#プロジェクトでの表記の検査)にもこの設定を使います。依存先にあるコードの表記は、そのパッケージの `Cerune.toml` を指定して検査します。

### カウンタの条件に丸括弧を付ける

字下げにしたカウンタで試します。`Cerune.toml` の `blocks = "indent"` の下に `conditions = "parenthesized"` を足します。[条件全体を囲む丸括弧](syntax-profile.ja.md#条件全体を丸括弧で囲むか選ぶ)を付ける場所を調べて、整形案を表示します。

```sh
cerune project check --manifest Cerune.toml --allow-read .
cerune project fmt src/main.ceru --manifest Cerune.toml --allow-read .
```

診断が指すのは `src/main.ceru` の 7 行 8 列、`env::arg_count()` の先頭です。呼び出しの `()` は引数を書く場所です。整形案では比較式全体を囲み、7 行目は `if (env::arg_count() == 0):`、10 行目は `if (env::arg_count() == 1):` になります。

`project fmt` に `--write` を付けて保存し、もう一度 `project check` を実行します。`project run count` の出力は `5` です。`conditions = "bare"` に変えて整形すると `if env::arg_count() == 0:` に戻ります。`"either"` では条件ごとの表記を保ちます。`project lsp` で試すときは、設定を変えた後にサーバーを再起動します。

### カウンタの戻り値を式で書く

先ほどの `next` は変数 `n` を作ってから返すため、本体に文が二つあります。[`=>` を使う書き方](syntax-profile.ja.md#関数の戻り値を式で書く)を試すには、`src/counter.ceru` を次のように書き直します。`return` の後に計算式を直接置きます。

```cerune
pub fn next(value: i64) -> i64:
    return value + 1;
```

`Cerune.toml` の `[syntax]` に `function_bodies = "expression"` を加えます。最初のコマンドで 1 行 31 列の `:` に診断が出ます。次のコマンドで `pub fn next(value: i64) -> i64 => value + 1;` を確認し、保存します。

```sh
cerune project check --manifest Cerune.toml --allow-read .
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read .
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read . --write
cerune project run count --manifest Cerune.toml --allow-read .
```

実行結果は `5` です。加算 `value + 1` の先頭は 1 行 35 列に移ります。`Cerune.test.toml` の `next-overflow` の `stop` を `line = 1, column = 35` に直して `cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .` を実行すると、4 経路とも同じ位置での桁あふれを確認できます。

`function_bodies = "block"` と `blocks = "indent"` で整形すると、上の 2 行に戻ります。`function_bodies = "either"` ではどちらも使えます。

## 既存のアプリを登録する

ソースを置いたディレクトリから始めます。[Paletta](https://github.com/Cerune-Lang/Paletta/blob/3740118d515e49631e40b8039c578ac077abc1be/Cerune.toml) と [Luve](https://github.com/Cerune-Lang/Luve/blob/cd1feae7cc5072f3b37d897906c04fbfac4e8f25/Cerune.toml) では、次のファイルを使っています。

| ファイル | 書く内容 | 確認に使うコマンド |
| --- | --- | --- |
| `Cerune.toml` | ソースの場所と、アプリ・テスト・公開ライブラリの名前と入口 | `project list`、`project check --sources` |
| `Cerune.test.toml` | 入力、実行経路、期待する出力、停止を試す場合は理由と位置 | `project test plan` |
| `Cerune.permissions.toml` | `run-permissions = true` のときに各アプリが使うファイル名や子プロセスの登録名 | `project plan` |
| `Cerune.lock` | `project lock` が記録した依存先の設定とライブラリの内容を示す SHA-256 | `project lock --check` |

既存のソースが1本なら、まず次の `Cerune.toml` を置きます。[コピーの例](../../examples/project_permissions/src/copy.ceru) を `copy` として登録する設定です。手元のソースに合わせて場所と名前を変えてください。

```toml
schema = 1
[project]
name = "copy-note"
run-permissions = true
[sources]
roots = ["src"]
[targets.copy]
kind = "application"
entry = "src/copy.ceru"
```

`cerune project check --manifest Cerune.toml --allow-read .` で入口と参照先を検査します。起動前に `Cerune.permissions.toml` に[読み書きできるファイル名](../../examples/project_permissions/Cerune.permissions.toml)を登録します。

アプリごとに非公開の `fn main() -> void` を1つ置き、共通の関数は各アプリから import します。[Luve](https://github.com/Cerune-Lang/Luve/blob/cb0c8cd7034e6da5be87bbb58fb1c9ebe8077b31/README.md) では、MCP で何をしたいかに合わせて起動する名前を選びます。

| 目的 | アプリ名 | [読めるファイル](https://github.com/Cerune-Lang/Luve/blob/cb0c8cd7034e6da5be87bbb58fb1c9ebe8077b31/Cerune.permissions.toml) | 起動できる子プロセス |
| --- | --- | --- | --- |
| 言語仕様を調べる | `luve` | 日英の資料10件 | なし |
| Cisa と LiseOS の結果を読む | `luve-evidence` | `program.record.json`、`liseos.entry.json` | なし |
| Native と WAT の公開関数を比べる | `luve-exports` | `native.json`、`wat.json` | なし |
| 作例を検証する | `luve-check` | 資料10件、検証計画、作例4件 | `compiler` |

サブモジュールを取得した Luve のディレクトリで、各アプリの起動計画を確認します。

```sh
cerune project plan luve --manifest Cerune.toml --route vm
cerune project plan luve-evidence --manifest Cerune.toml --route vm
cerune project plan luve-exports --manifest Cerune.toml --route vm
cerune project plan luve-check --manifest Cerune.toml --route vm
cerune project graph luve-evidence --manifest Cerune.toml --allow-read .
```

4つの計画に表示される `permissions-sha256` は、同じ許可ファイル全体を指します。各アプリに許可する操作は `file-read` と `process-target` の行で確認できます。最後のコマンドでは、`pkg:paletta::evidence` から[記録の照合処理](https://github.com/Cerune-Lang/Paletta/blob/6f7c8c565c9620c456c897316b583e01acd69889/lib/evidence.ceru)をたどれます。

## 設定の書き方

- `schema = 1`、`[project].name`、`[sources].roots`、1件以上の `[targets.<名前>]` を指定します。プロジェクト名とターゲット名にはASCII英数字、ハイフン、アンダースコアが使えます。`project.version` は任意の文字列、`project.default-target` は登録済みの名前です。どちらも省略できます。
- 各ターゲットには `kind`（`application`、`example`、`experiment`、`test`、`library`）と `entry` を書きます。入口はルート内の `.ceru` の相対パスです。区切りは `/`。ルートに `.` を指定すると設定ファイルのディレクトリを表します。ルートや入口の表記の重複、親をたどるパス、未対応のキーはエラーになります。
- 一覧が示すのは設定に書かれた内容です。ソースがまだ存在しなくても表示できます。実ファイルと `main` の検査には `project check` を使います。実行に使えるファイルや外部ツールの許可は、実行する人が指定します。

## 全ターゲットを実行前に検査する

```sh
cerune project check --manifest examples/project/Cerune.toml --allow-read examples/project
```

`--allow-read` に設定ファイルを置いたディレクトリを指定します。この呼出しで、宣言されたルート内のソース本文を検査するための指定です。各ターゲットから相対importをたどり、共通フロントエンドで型検査します。仮想標準モジュールにはコンパイラ同梱の定義を使います。

| 調べる場所 | 確認する内容 |
| --- | --- |
| 実行するターゲットの入口 | 非公開の `fn main() -> void` が1つあり、トップレベルの実行文がないこと |
| ライブラリと import 先 | 関数・型・定数と import を記述できる。実行するターゲットの入口への参照、`main` の宣言、トップレベル実行文はエラー |
| ソースファイル | ディレクトリハンドルを基準にリンクを解決し、宣言ルート内の通常ファイルを開くこと。複数のハードリンクを持つソースと、同じ実ファイルを指す入口の重複はエラー |

全ターゲットが通ると名前と入口を表示します。`--json` で `cerune-project-check-v1` の結果を取得できます。失敗時は標準エラーへ理由を表示し、終了コード1を返します。ソースの読込み上限は1ファイル8 MiB、1回の検査全体で64 MiB・1,024ファイル読込みです。共通ファイルを別のターゲットから読み直した場合も数えます。

### 検査したソースで起動する

リポジトリのルートから PowerShell で次の例を実行します。`$digest` にはカウンタが読み込む全ソースの SHA-256 が入ります。

```powershell
Set-Location examples/project
$report = cerune project check --manifest Cerune.toml --allow-read . --sources --json | ConvertFrom-Json
$digest = $report.sources.count.source_sha256
cerune project run count --manifest Cerune.toml --allow-read . --source-sha256 "$digest" -- -2
```

一致すると `-1` が表示されます。検査後に `src/counter.ceru` の末尾へ空行を加えて最後の行だけを再実行すると、アプリの開始前に終了コード1で停止し、期待値と読み込んだ値を標準エラーへ出します。照合に使ったメモリ上のソースをそのまま HIR・MIR・SSA・VM で使います。

| `cerune-project-sources-v1` の項目 | 確かめられること |
| --- | --- |
| `sources.count.files` | 入口から import をたどった順に、ソースID・名前・UTF-8バイト数・本文のSHA-256を記録。標準モジュールは `kind` に名前と版が入る |
| `sources.count.source_sha256` | 読み込んだ順に各ファイルの名前と本文を並べ、各項目の前にバイト数を符号なし64ビットのリトルエンディアンで付けて計算。`project test` と Native ビルドでも同じ値を記録する |

`--sources` は全ターゲットの検査成功後に一覧を出します。本文はコンパイラ内に留まります。`count` が参照しないテスト専用ファイルの編集は `count` の値に影響しません。実行時の接続許可は `--permissions-sha256` または保存した許可で照合します。

`lock-dependencies = true` のプロジェクトでは、検査に使った `Cerune.lock` の SHA-256 も確認できます。リポジトリのルートで次の例を試せます。

```sh
cerune project check --manifest examples/project_dependencies/Cerune.locked.toml --allow-read examples/project_dependencies --sources --json
```

`Cerune.lock` の末尾に空行を足すと、ファイル全体のバイト列から計算する `sources.report.dependency_lock_sha256` が変わります。読み込むソースの名前と本文が同じなら `sources.report.source_sha256` は元の値を保ちます。

両方の値を指定して、確認した版の温度変換アプリを実行する例です。PowerShell で `examples/project_dependencies` に移動します。

```powershell
$inventory = cerune project check --manifest Cerune.locked.toml --allow-read . --sources --json | ConvertFrom-Json
$app = $inventory.sources.report
cerune project run report --manifest Cerune.locked.toml --allow-read . --source-sha256 $app.source_sha256 --dependency-lock-sha256 $app.dependency_lock_sha256
```

両方が一致すると `68` を表示します。`--dependency-lock-sha256` は `lock-dependencies = true` のプロジェクトで使えます。`Cerune.lock` だけが変わっても、指定した値と異なればアプリを起動する前に止まります。

プロジェクト内のファイル名は `src/counter.ceru` のように `/` で記録します。Windows で以前の記録に `\` が含まれる場合、`project check --sources` で SHA-256 を取り直してください。本文は改行も含めた UTF-8 バイト列で比較するため、LF を CRLF に変えると値が変わります。

### 入口から import をたどる

`project graph` は登録名を1つ指定して、その入口から読み込んだファイルと、各 `import` が指す先を表示します。コンパイラは `project run` と同じ読取り許可・依存の解決規則・型検査を使い、結果を表示して終了します。次の例はリポジトリのルートで実行します。

```sh
cerune project graph report --manifest examples/project_dependencies/Cerune.locked.toml --allow-read examples/project_dependencies
cerune project graph packet-store --manifest examples/sqlite/Cerune.toml --allow-read examples/sqlite
```

[温度変換](../../examples/project_dependencies/src/main.ceru)の入口は `#1` です。`units` は `Cerune.locked.toml` で指定した依存名です。`#2` の中の `scale.ceru` は `#2` と同じディレクトリから読み込みます。

```text
#1 src/main.ceru
   └─ pkg:units::degrees → #2 packages/temperature/src/degrees.ceru
                             └─ scale.ceru → #3 packages/temperature/src/scale.ceru
```

[パケット保存](../../examples/sqlite/app/tcp_blob.ceru)では、入口と `std:db::run` の両方が `std:db` を読み込みます。出力の `#1 -> #3` と `#4 -> #3` から、両者が同じ標準モジュールを使うことが分かります。DB や TCP の接続設定は不要です。

末尾に `--json` を加えると `cerune-project-graph-v1` を取得できます。

| 項目 | 読み方 |
| --- | --- |
| `entry`、`sources` | 入口のソース ID と `check --sources` で得られる対象のファイル一覧・SHA-256。単一ファイルで import も pub もないとき、入口は 0 |
| `imports` | 読み込んだファイル順、各ファイルの宣言順に並ぶ。`from` と `to` はソース ID。`path`、`alias`、`public` と、宣言の UTF-8 バイト範囲 `[byte_start, byte_end)` を記録 |
| `packages` | `.` がこのプロジェクト。各パッケージの版、依存名と解決先、設定の SHA-256、該当するソース ID を記録。選んだ入口から使わない依存の `source_ids` は空。Git のコミットとアーカイブの SHA-256 は該当時に記録 |
| `catalog_selections` | 一覧から選んだパッケージごとの要求範囲、確定した版とファイル。依存を固定した場合はロックの記録を使用 |

### ライブラリを登録する

[温度変換の例](../../examples/project_library/Cerune.toml)では、`degrees` を `kind = "library"` として登録しています。`project check` は、まだアプリから呼ばれていないライブラリも型検査します。同じプロジェクトのアプリは相対 import で `pub fn fahrenheit` を呼べます。`examples/project_library` に移動して次のコマンドを実行すると、摂氏20度を華氏に換算して `68` を表示します。

```sh
cerune project check --manifest Cerune.toml --allow-read .
cerune project run weather --manifest Cerune.toml --allow-read .
cerune project build ir weather --manifest Cerune.toml --allow-read . --include-sources -o weather.ir.json
cerune run-image ir weather.ir.json
```

後半の 2 行では、アプリの IR と両ファイルの本文を保存し、保存した IR を実行します。出力は同じ `68` です。[VM で試す例と保存できる範囲](owned-routes.ja.md#保存したアプリの停止位置をたどる)も確認できます。

### 別プロジェクトの公開関数を使う

[版を指定する温度変換例](../../examples/project_dependencies/Cerune.locked.toml)では、アプリが次のように依存先を指定します。

```toml
[dependencies.units]
path = "packages/temperature"
package = "temperature"
version = "1.0.0"
```

[2プロジェクトの温度変換例](../../examples/project_dependencies/Cerune.toml)では、アプリ側の `[dependencies.units]` に `path = "packages/temperature"` を指定します。ライブラリ側の `Cerune.toml` には `degrees` という library ターゲットがあります。アプリは `import "pkg:units::degrees" as degrees;` と書き、`degrees::fahrenheit(20)` を呼びます。どのモジュールを公開するかはライブラリ側が選び、関数や型を使うにはそのモジュールの `pub` 宣言が必要です。

ローカル依存と固定Git依存では、`package` と `version` をそれぞれ省略できます。指定すると、依存先の `[project]` に書かれた名前・版と文字列で照合します。たとえば `1.0` と `1.0.0` は異なる版です。`project plan` でアプリが要求した値を確認できます。実行やロック作成時には、ライブラリ自身が宣言した依存先も照合します。要求した版が違う場合や版の宣言が欠けている場合は、依存名と理由を表示して停止します。

`examples/project_dependencies` で次のコマンドを順に実行します。

```sh
cerune project plan report --manifest Cerune.toml
cerune project run report --manifest Cerune.toml --allow-read .
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
```

計画には依存名と宣言したディレクトリが表示されます。計画の表示で読むのは指定した設定ファイルだけです。実行時に各ディレクトリの `Cerune.toml` を読み、HIR・MIR・SSA・VM のテストはいずれも `68` と改行を期待します。Native のビルド・配布では、読み込んだライブラリのソースも SHA-256 の照合対象です。

- ローカル依存のディレクトリは宣言元のプロジェクト直下またはその下に置き、そのプロジェクトのソースルートの外に配置します。たとえば `src` と `packages/temperature` です。読取りには利用者が指定した `--allow-read` を使います。
- 依存先の相対 import は依存先のソースルート内で解決します。`pkg:` の名前は import を書いたプロジェクトの設定から引きます。別名で同じライブラリを参照しても、公開型は同じ型です。
- 一度に読むプロジェクトはルートを含め128個まで、設定ファイルは各65,536バイトまでです。ソースには既存の読取り上限が適用されます。

ライブラリをディレクトリごと渡すときは、`Cerune.toml`、`[sources].roots` の各ディレクトリ、`[targets.*].entry` の各ファイルとその依存先を入れてください。アプリから呼ぶのが公開関数一つでも、Cerune は読込み時にテストを含めて登録先を確認します。利用するライブラリのソースだけを配るには [`project pack`](#ライブラリを1ファイルで渡す) を使えます。

v0.13.0 では、開けなかった場所をプロジェクト名と設定上の相対パスで示します。たとえば `project temperature, source root "tests"` なら、`temperature` の `tests` ディレクトリを確認します。`project temperature, target check, entry "tests/demo.ceru"` なら、`[targets.check]` の `entry` と実際のファイル名を照合してください。

### 依存の版と本文を固定する

アプリの `[project]` に `lock-dependencies = true` を指定し、同じディレクトリに `Cerune.lock` を置きます。[温度変換の設定例](../../examples/project_dependencies/Cerune.locked.toml)と[付属のロックファイル](../../examples/project_dependencies/Cerune.lock)で試せます。

```console
cd examples/project_dependencies
cerune project lock --manifest Cerune.locked.toml --allow-read . --check
cerune project run report --manifest Cerune.locked.toml --allow-read .
```

まず `--check` で固定した版と手元のライブラリを照合し、確認した `Cerune.lock` の SHA-256 を読みます。続く `run` は温度を変換して `68` を表示します。

更新を検討するときは、同じディレクトリで次の順に確認します。

```console
cerune project lock --manifest Cerune.locked.toml --allow-read . --diff
cerune project lock --manifest Cerune.locked.toml --allow-read . -o candidate.lock
```

| 操作 | 読むもの | 確認できること |
| --- | --- | --- |
| `--check` | 固定した版と手元のライブラリ | 版・本文・参照先が一致するか。版を固定した後は一覧を取り除いても照合できる |
| `--diff` | 既存のロックと、現在の設定から選び直した依存 | 追加・削除・変更の一覧。たとえば一覧から選ぶ `units` が 1.10.0 から 1.12.1 に変わると両方の版を表示する |
| `-o candidate.lock` | 現在の設定から選び直した依存 | 候補を新規ファイルに保存する。内容と SHA-256 を確認して採用したファイルを `Cerune.lock` として保存する |

`--check` と `--diff` は読取り専用です。版の選び直しには手元にある一覧と配布ファイルを使います。`--json` を末尾に付けると、順に `cerune-dependency-lock-check-v1`、`cerune-dependency-lock-diff-v1` の記録を取得できます。`changes` は項目ごとにキー順です。空白や改行だけが変わった場合、`changes` は空でも実際のバイト列を示す `locked_sha256` と `candidate_sha256` は異なります。JSON の同じオブジェクトに同名のキーが複数ある場合は読込み時に診断します。

| 記録 | 照合内容 |
| --- | --- |
| パッケージ | 直接・推移依存の別名と相対パス、プロジェクト名と版、公開ライブラリ名と入口、解析したマニフェストの SHA-256。コメントや改行だけのマニフェスト変更は同じ設定になります。 |
| ソースと import | 各ライブラリから読む私有モジュールを含む UTF-8 本文の SHA-256 と import 先。改行1バイトの変更でも該当ファイルを診断します。 |
| テスト・Native 配布 | テスト結果・ビルド記録・検証記録に、実際に使ったロックファイル自体の SHA-256 を残します。 |

`check`・`run`・テスト・ビルドは利用者の読取り許可を受け、アプリを処理する前に全依存のライブラリを確かめます。処理には照合済みの本文と import 先を使います。アプリ側の本文は引き続き編集できます。照合の対象は起点プロジェクトの設定で選びます。計画表示は設定を読むだけです。ロックファイルの上限は4 MiBで、ライブラリの読込みには通常のソース上限を適用します。

## ライブラリを1ファイルで渡す

温度換算の例で試せます。`examples/project_dependencies` で次のコマンドを実行してください。

```sh
cerune project pack --manifest packages/temperature/Cerune.toml --allow-read packages/temperature -o temperature.cerupkg
```

`pack` は公開ターゲット `degrees` を型検査し、入口と、そこから読む `scale.ceru` を新規ファイルに保存します。標準出力の先頭に、配布ファイル全体の SHA-256 が表示されます。

1. 空のディレクトリに `temperature.cerupkg`、アプリの `Cerune.toml`、`src/main.ceru` を同じ配置でコピーします。
2. コピーしたマニフェストの `[dependencies.units]` を次の内容に変更し、`<SHA-256>` に受け取りを認めた64桁の値を入れます。
3. コピー先で `cerune project run report --manifest Cerune.toml --allow-read .` を実行すると `68` を表示します。

```toml
[dependencies.units]
path = "temperature.cerupkg"
sha256 = "<SHA-256>"
package = "temperature"
version = "1.0.0"
```

配布形式 `cerune-source-package-v1` は UTF-8 の JSON です。公開ライブラリ名、コンパイラが実際に読んだ各ソースの本文・相対パス、各 import の宣言と解決先を確認できます。推移依存の本文も含むため、受け手は配布ファイルだけでライブラリを読み込めます。利用側が import に指定できる入口は作者の公開ターゲットです。仮想標準モジュールは利用側のコンパイラが提供します。

利用側は SHA-256 を照合してからメモリ上で読み、同じ配布ファイルを指す別名は型を共有します。ロックには配布ファイルと個々のソースの SHA-256 が残ります。1プロジェクトで読み込む Git アーカイブとソースパッケージの合計上限は64 MiBです。

## パッケージ名と版の範囲で選ぶ

上の手順で作った `temperature.cerupkg` を使います。`examples/project_dependencies` で一覧を作り、摂氏20度を華氏に換算します。[例のマニフェスト](../../examples/project_dependencies/Cerune.catalog.toml)

```sh
cerune project catalog --allow-read . -o temperature-catalog.json temperature.cerupkg
cerune project run report --manifest Cerune.catalog.toml --allow-read .
cerune project lock --manifest Cerune.catalog.toml --allow-read . -o catalog-candidate.lock
```

`report` は `68` を表示します。`[dependencies.units]` の `catalog` は、この依存を宣言したマニフェストから見た一覧のパスです。`package = "temperature"` と `require = "^1.0"` を指定すると、一覧にある 1.0.0 以上 2.0.0 未満の安定版のうち、最も新しい版を選びます。各配布ファイルのパスは一覧を置いたディレクトリから読みます。`project list` と計画表示では宣言を確認でき、実行時に `--allow-read` で許可したファイルを読みます。

たとえばアプリが `temperature` に `^1` を、依存ライブラリが同じ一覧の `temperature` に `~1.2` を要求したとします。一覧に `1.2.0`・`1.2.3`・`1.8.0` があると、どちらも `1.2.3` を使います。アプリの条件を `~1.8` にすると、共通の版がないため、両方の依存の別名と条件を表示して停止します。比較には宣言元から解決した一覧のディレクトリ、一覧のファイル名、パッケージ名を使います。他の一覧に同名のライブラリがあれば、そちらは独立して版を選べます。

一覧に登録するパッケージには `1.2.3` のような完全な版番号が必要です。同じパッケージで `1.2.3+one` と `1.2.3+two` のように優先順位が等しい版を登録すると、作成時に該当する一覧を拒否します。プレリリースを選ぶには条件で明示します。[版条件の書き方](https://docs.rs/semver/latest/semver/struct.VersionReq.html)

`catalog-candidate.lock` の `catalog_selections` を開くと、依存の別名ごとに条件、選んだ版、ファイル名、SHA-256 を確認できます。自分のプロジェクトで候補を `Cerune.lock` として採用し、`[project]` に `lock-dependencies = true` を指定すると、一覧を取り除いた後も記録済みの配布ファイルを照合して実行できます。依存を更新するときは `project lock` で現在の一覧から新しい候補を作ります。

同じ一覧の同じパッケージを指す別名は、ロック内でも版・ファイル・SHA-256 が一致する必要があります。以前のロックが別名ごとに異なる版を記録している場合は、`project lock` で新しい候補を作り、選択された版を確認して採用してください。

## HTTPS 配布元からライブラリを取得する

配布する人は `project pack` で作ったファイルと `project catalog` で作った一覧を、同じ相対パスで HTTPS サーバーに置きます。利用する人は一覧の URL と curl 実行ファイルを指定します。温度換算例を新しいディレクトリにコピーし、次のように `temperature` を取得すると、最後のコマンドが `68` を表示します。

```sh
cerune project fetch --allow-registry <HTTPS-URL> --package temperature --require "^1.0" --curl <curl-path> -o temperature.cerupkg
cerune project catalog --allow-read . -o temperature-catalog.json temperature.cerupkg
cerune project run report --manifest Cerune.catalog.toml --allow-read .
```

`fetch` は一覧を読み、条件を満たす最新版を選んで、その1ファイルを取得します。HTTP 200 の応答を受け、SHA-256、ファイル内部のパッケージ名と版が一覧に一致したときに、新しいファイルを保存します。標準出力の JSON に、一覧の URL・SHA-256、要求した版の範囲、実際に取得した URL・版・SHA-256 が残ります。取得後のチェック・テスト・ビルドはローカルのファイルを使います。`project lock` で採用した版を記録すれば、前節の手順でオフライン実行できます。

初版の配布元は、認証情報を必要としない静的な HTTPS サーバーです。curl の証明書検証を使い、組織内の認証局は `--ca-file <PEMファイル>` で指定できます。リダイレクトは受け付けず、一覧は64 KiB、パッケージは64 MiB、各取得は30秒までです。通信は直接接続で、curl のユーザー設定・プロキシ環境変数を読み込まずに実行します。

手元で配布から実行まで試すには `cargo test --locked --features sqlite --test modules project_fetches_from_https -- --ignored` を実行します。テストは Node.js、OpenSSL、curl を使ってローカルの配布元を起動し、取得後に停止します。4つの実行器で温度換算を比較し、Windows・Linux の x64 では Clang でリンクした実行ファイルでも `68` を確認します。

## Git で公開したライブラリを使う

[Git 版の温度変換例](../../examples/project_dependencies/Cerune.git.toml)は、以前のコミットにあるライブラリで摂氏20度を華氏68度に変換します。`examples/project_dependencies` で次のコマンドを実行します。`<git-path>` には Git の実行ファイルを指定してください。

```sh
cerune project fetch --allow-git https://github.com/Cerune-Lang/Cerune.git --subdir examples/project_dependencies/packages/temperature --rev dfa3fa8ca171d8578f54ddf5e9ed1ee3b6f80b53 --git <git-path> -o temperature.tar
cerune project run report --manifest Cerune.git.toml --allow-read .
```

- **取得する。** `fetch` は指定した HTTPS リポジトリからコミットを取得し、Git が書き出した tar を新しいファイルに保存します。ルートに `Cerune.toml` がある場合は `--subdir` を省略できます。手元のリポジトリを使うときは `--allow-git <URL>` を `--mirror <ディレクトリ> --url <URL>` に置き換えます。このとき URL は作者が記録する取得元です。Git に通信プロトコル v2 を指定し、ブランチが先へ進んだ後も固定コミットの ID を要求します。取得先がその ID を提供できない場合は失敗として報告します。
- **固定する。** `fetch` が返す `path` と `git` の値を依存宣言に記入します。`rev` は完全なコミット ID、`sha256` は tar 全体のハッシュです。Git のバージョンや配布用の属性で tar の内容が変わった場合は、以前のハッシュとの差を確認できます。
- **オフラインで使う。** アプリと tar を一緒にコピーすれば、Git やネットワーク接続を用意せずにチェック・実行・テスト・ビルドできます。Cerune は tar の SHA-256 と Git がヘッダーに書いたコミット ID を照合し、通常ファイルとディレクトリだけを一時ディレクトリに展開します。全依存の tar は合計64 MiB、各 tar はヘッダーを含めて4,096件までです。ロックを使う場合は取得元・コミット・ハッシュに加え、実際に読んだソースと import 先も記録します。

同じ URL とサブディレクトリから取得したライブラリを複数の名前で使う場合、コミットとハッシュが一致したときに同じ型として扱います。異なる版を指定すると、依存の解決時に診断します。認証が必要なリポジトリには、利用者が用意したミラーを指定できます。[Git の tar 出力](https://git-scm.com/docs/git-archive)

## 登録名でアプリを起動する

```sh
cerune project plan count --manifest examples/project/Cerune.toml
cerune project run count --manifest examples/project/Cerune.toml --allow-read examples/project -- -2
```

`plan` は設定ファイルだけを読み、`count` の入口 `src/main.ceru`、実行経路 `hir`、起動時に指定する読取り許可のディレクトリ、宣言されたルート `src`・`tests` を表示します。末尾に `--json` を付けると `cerune-project-run-plan-v1` 形式で取得できます。

`project plan` と `project run` は `--route <route>` で経路を選べます。既定は HIR です。たとえば `cerune project run count --manifest examples/project/Cerune.toml --allow-read examples/project --route vm -- -2` は登録済みの入口をバイトコード VM で1回実行し、`-1` を表示します。どの経路でも同じファイル名と子プロセス名を照合し、停止したソース位置を記録します。 [最適化ごとの比較](#最適化の前後で同じ時刻を読む)には、同じ経路名をテスト設定にも使えます。

`run` には `kind = "application"` の登録名を指定します。指定した設定を読み直し、全入口の実ファイルを確認してから、選んだ入口とそのimport先を検査します。その結果をIR実行器に渡します。上の例は `-1`、引数を省くと `5` を表示します。

`--allow-read` はコンパイラがソースを読む許可です。アプリからのファイル操作には `--file-root`、子プロセスの起動には `--process-config` を明示します。通常の `run` と同じく、`--trace` で実行を記録でき、最初の `--` より後はすべてアプリの引数になります。

### アプリが使うファイルと子プロセスを確認する

[コピーの例](../../examples/project_permissions/Cerune.toml)では、`[project]` に `run-permissions = true` を指定します。同じ場所に置く `Cerune.permissions.toml` に、アプリが使う名前を書きます。

```toml
schema = 1

[run.copy]
file-read = ["note.txt"]
file-create = ["copy.txt"]
```

1. `examples/project_permissions` で `cerune project plan copy --manifest Cerune.toml` を実行します。読取りは `note.txt`、新規作成は `copy.txt` と表示されます。`permissions-sha256` は確認した設定ファイル全体のバイト列から計算した値です。
2. 作業用のディレクトリ `data` を作り、UTF-8 の `data/note.txt` を用意します。`copy.txt` は新規に作るので、その名前のファイルがない場所を使います。
3. 次のコマンドの `<SHA-256>` に手順1の値を入れます。アプリは入力をそのまま `data/copy.txt` に保存し、バイト数を表示します。実行時に設定が変わっていれば、ソースを読む前に停止します。

```sh
cerune project run copy --manifest Cerune.toml --allow-read . --permissions-sha256 <SHA-256> --file-root data
```

[保存した IR・VM から同じコピーを試す](owned-routes.ja.md#保存したアプリにファイル操作を許可する)ときも、手順1で確認した許可一覧を使えます。

各リストを省略したときの許可名は0件です。依存ライブラリからファイルを開く場合も、起動したアプリのリストを使います。ファイル名は大文字・小文字を含めて照合します。許可外の読取り・新規作成では、OS がファイルを開く前に `file-v1` の `permission-denied`、ソース位置、転送済み0バイトを記録します。テキスト操作とバイナリ操作の両方に適用します。

子プロセスを使うアプリでは `process-targets = ["formatter"]` のように登録名を指定し、起動する人が `--process-config <JSON>` で実行ファイルを選びます。両方にある名前だけが使えます。それ以外の名前には `Unregistered` が返り、アプリは結果を見て処理を続けられます。子プロセス自身は起動した OS ユーザーの権限で動きます。

TCPクライアントではアプリ欄に `tcp-targets = ["echo"]`、待受け側では `tcp-listeners = ["inbox"]` を書きます。`project run` に計画の `--permissions-sha256` と実行者の `--tcp-config` を渡すと、両方に登録した名前で接続できます。保存済みのファイル許可で起動する場合はTCP接続を指定できません。[TCP設定例](tcp-client.ja.md)

[C 関数](c-ffi.ja.md)を呼ぶ場合は、アプリ欄の `ffi-targets = ["hypot"]` と実行者の `--ffi-config` に同じ登録名を指定します。起動時に `--permissions-sha256` で申告書を照合します。

SQLite を使うアプリは、同じ権限ファイルに `database = { read = true, write = false, ddl = false }` のように操作を申告します。計画を確認し、`project run` にその SHA-256 と `--db-config` を渡します。DB の場所は起動時の JSON で選び、許可する操作をさらに絞れます。保存済みのファイル許可が対象にするのはファイル接続だけです。[テーブル数を表示する例](sqlite.ja.md#登録したアプリを名前で実行する)

`run-permissions` を省略した既存プロジェクトでは、従来の起動オプションでファイルと子プロセスの接続を選べます。登録名を指定する `project run` で SQLite に接続するには `database` の申告が必要です。ビルド済みの Native 実行ファイルを起動するときは、実行者が `--db-config` で操作を許可します。

### ファイルの許可を保存して使う

Windows と Linux では、確認したファイル名と接続先を自分の設定ディレクトリに保存できます。次の例は `copy` の VM 実行を1時間許可します。前の例で作った `copy.txt` がある場合は、新規作成を試せる空き名を用意するため、先に別名に移してください。

```sh
cerune project grant create copy-vm --manifest Cerune.toml --target copy --route vm --allow-read . --file-root data --permissions-sha256 <SHA-256> --valid-for 3600
cerune project grant show copy-vm
cerune project run copy --manifest Cerune.toml --allow-read . --route vm --saved-grant copy-vm --file-root data
cerune project grant revoke copy-vm
```

`show` は読取り名・新規作成名、対象アプリ、経路、ディレクトリ、ダイジェスト、発行・失効時刻（Unix 秒）を JSON で表示します。実行時にはプロジェクトの設定値、許可宣言、読み込んだソース、依存ロック、コンパイラ本体を照合します。依存のあるアプリでは `lock-dependencies = true` と検証済みの `Cerune.lock` が必要です。同じ名前のディレクトリを置き換えた場合も、OS が開いたディレクトリの識別子を照合します。入力ファイルの中身は実行ごとに変えられます。

許可は `.cerune-grants-v1` に保存します。親ディレクトリは Windows では `LOCALAPPDATA`、Linux では `XDG_CONFIG_HOME`（省略時はホーム）です。プロジェクトと実行用ファイルの外にある、本人が管理するディレクトリを使います。Windows は OS がそのアカウントに割り当てたローカルアプリデータの配下を確認します。Linux は所有者が実行者と一致し、他のユーザーが書き込めないことを確認します。設定やソースが変わったら、古い許可を取り消し、配布元と変更内容を確認してから作り直します。失効・取消しは次の起動から効きます。子プロセスの利用は起動ごとに `--permissions-sha256` と `--process-config` で指定します。

## 登録名からNative実行ファイルを作る

`my-counter` 内で、Linux x64用の計画を表示してからビルドする例です。

```sh
cerune project build native count --manifest Cerune.toml --plan --target x86_64-unknown-linux-gnu --linker /usr/bin/clang -o built
cerune project build native count --manifest Cerune.toml --allow-read . --target x86_64-unknown-linux-gnu --linker /usr/bin/clang -o built
./built/program -2
```

最初のコマンドは設定ファイルだけを読み、入口、ソースルート、必要な読取り許可、対象、リンカ、出力先、各上限をJSONで表示します。次のコマンドは設定を読み直し、`project run` と同じ規則で `count` とそのimport先を検査します。実行ファイルを起動するのは最後の行で、`-1` と改行を表示します。Windows x64では `--target x86_64-pc-windows-msvc` と実際の `clang.exe` のパスを指定し、`.\built\program.exe -2` で実行します。リンカと出力先の相対パスはコマンドを実行したディレクトリを基準にします。

検査済みのソースをビルドするには、`project check --sources --json` から `sources.count.source_sha256` を取り出し、`--plan` と `--allow-read` のそれぞれの直前に `--source-sha256 "$digest"` を加えます。たとえば共有ファイル `src/counter.ceru` に空行を追加した場合も、検査時の値と一致するまでビルドは出力先の作成やリンカの起動に進みません。

| 手順 | SHA-256 の確認 |
| --- | --- |
| `--plan` | 指定した期待値を `expected_source_sha256` に表示。ソースを読むのはビルド時 |
| `--allow-read .` | メモリに読み込んだソースから計算して期待値と照合。一致したソースをコンパイルし、実測値を `project.source_sha256` に保存 |
| `release native` | 計画に期待値がある場合は、ビルド記録の実測値と一致することを確認 |

`built/manifest.json` の `project.plan` で実際に使った計画を、`project.source_sha256` でソース名と本文の組合せを確認できます。同じソースから実行した `project test --json` の `source_sha256` と照合できます。読み込んだファイルの一覧は `source-index.json`、Clangに渡した引数と結果は `link-plan.json` と `link-result.json` に残ります。[生成過程とNativeビルドオプション](native-build.ja.md)

依存を固定したアプリでは、`--plan` と `--allow-read` のそれぞれの前に `--dependency-lock-sha256` と確認済みの値を指定できます。計画には `expected_dependency_lock_sha256` が入り、ビルド時に読み込んだ `Cerune.lock` と照合します。不一致なら出力先の作成前に止まります。配布時にも、計画の値と `project.dependency_lock_sha256` が一致することを検査します。

### ビルドする経路を名前で選ぶ

[カウンタの設定](../../examples/project/Cerune.toml)では、`[profiles.baseline]` と `[profiles.inspect]` に `backend = "native"` を指定しています。次の表は、同じ `count` をどう生成し、どの途中結果を読み返せるかを示します。

| `--profile` | `transformations` | ビルドディレクトリに残る表現 |
| --- | --- | --- |
| `baseline` | `[]` | HIR → MIR → LIR → Object |
| `inspect` | `["ssa"]` | HIR → MIR → SSA → MIR → LIR → Object。元の MIR、SSA、変換後の MIR と対応表を保存 |

Linux x64 で `inspect` の配布物を作る例です。Windows x64 ではターゲットを `x86_64-pc-windows-msvc` に替え、使用する Clang のパスを渡します。

```sh
cd examples/project
cerune project build native count --manifest Cerune.toml --profile inspect --plan --target x86_64-unknown-linux-gnu --linker /usr/bin/clang -o built
cerune project build native count --manifest Cerune.toml --profile inspect --allow-read . --target x86_64-unknown-linux-gnu --linker /usr/bin/clang -o built
cerune project release verify --manifest Cerune.toml --tests Cerune.test.toml --release Cerune.release-inspect.toml --target x86_64-unknown-linux-gnu --allow-read . --build built --receipt inspect.json
cerune project release package --receipt inspect.json --build built --archive count.tar.gz
```

[配布設定](../../examples/project/Cerune.release-inspect.toml)の `[native].profile` にも `inspect` を指定します。検証と梱包では、ビルド時の名前・変換列・実際の SSA 設定を照合します。異なるプロファイルの実行ファイルはここで検出できます。名前を使わない既存のビルドには、従来の配布設定を使います。

プロファイルが指定するのは変換の選択です。`--ssa` と `--profile` の併記は診断します。対象 OS、リンカ、出力先、ソース読取りの許可、ソース本文の同梱は実行者が CLI で指定します。

## 登録したテストの計画を読む

[テスト設定](../../examples/project/Cerune.test.toml)はケースごとにターゲット名と期待値を指定します。`list` はケース名・ターゲット名・入口を名前順に表示し、`plan` は各ケースの経路・引数・標準入力・期待する終了と出力を表示します。どちらも指定した 2 個の設定ファイルを各 65,536 バイトまで読みます。v0.13.0 で `stdout_file` を指定したケースでは、期待する出力のファイルも読みます。SQLite または TCP のテストデータを使う登録アプリのケースでは、同じディレクトリの `Cerune.permissions.toml` も読みます。ソースが未作成でも計画を確認できます。

```sh
cerune project test list --manifest examples/project/Cerune.toml --tests examples/project/Cerune.test.toml
cerune project test plan --manifest examples/project/Cerune.toml --tests examples/project/Cerune.test.toml
```

| ケース | 入口 | 計画にある入力と期待値 |
| --- | --- | --- |
| `count-unit` | `tests/count.ceru` | HIRで引数なし。計算関数の検査結果として `true\n` を期待 |
| `next-negative` | `src/main.ceru` | VMで製品に引数 `-2` を渡し、次の整数 `-1\n` を期待 |
| `next-overflow` | `tests/overflow.ceru` | 4経路で `i64` の上限に1を足し、停止前の出力と加算式の位置を確認 |

テスト設定に `schema = 1` を指定し、`[tests.<ケース名>]` の `target` に登録済みの `test` または `application` ターゲットを指定します。ケース名はターゲット名と同じ文字が使えます。1経路なら `route = "vm"` のように指定します。省略時は `hir` です。複数経路では `routes` に実行順を書きます。`route` と `routes` の併記、空の配列、経路の重複は設定エラーです。`args` は文字列の配列（既定は空配列）、`stdin` はUTF-8で渡す文字列（既定は空入力でEOF）です。引数は既存の実行時の件数・バイト数上限とNUL検査に従います。

正常終了を期待する場合は `[tests.<ケース名>.expect]` に `termination = "normal"` と期待する標準出力を書きます。`list` の末尾に `--json` を付けると、登録したケースを `cerune-project-test-list-v1` で表示します。`plan` は入力と期待値も表示します。`routes` を使う設定では `cerune-project-test-plan-v2` の各ケースに実行順の配列が入り、単一経路の従来の設定では `cerune-project-test-plan-v1` の `route` が読めます。

### 複数行の標準出力を指定する

[時刻を指定して合計を求める例](../../examples/project_timing/Cerune.test.toml)の `elapsed` は、`sum`、合計 `5550`、経過時間 `77` を 1 行ずつ表示します。各行末に LF が 1 バイトずつ付くので、出力は合計 12 バイトです。従来の書き方では `stdout = "sum\n5550\n77\n"` です。v0.13.0 では同じ期待値を次のようにも書けます。

```toml
[tests.elapsed.expect]
termination = "normal"
stdout_lines = ["sum", "5550", "77"]
```

`[tests.<ケース名>.expect]` ごとに `stdout`、`stdout_lines`、`stdout_file` のうち 1 項目だけを指定します。`termination = "runtime-stop"` の場合も、停止までに表示する内容を同じ方法で指定します。

| 確かめたい出力 | 書き方 | 照合する内容 |
| --- | --- | --- |
| 末尾の改行まで指定する | `stdout = "a\r\nb"` | `a` の後に CRLF、`b` の直後で終了 |
| 行ごとに LF を付ける | `stdout_lines = ["a", "b"]` | `"a\nb\n"`。最後の行にも LF が付く |
| 空行を含める | `stdout_lines = ["a", "", "b"]` | `"a\n\nb\n"`。空文字 1 個が空行 1 行になる |
| 出力が 0 バイトであることを確かめる | `stdout = ""` または v0.13.0 の `stdout_lines = []` | 空文字列。`stdout_lines = [""]` なら LF が 1 バイト |
| 長い出力をファイルで管理する | `stdout_file = "expected/session.stdout"` | ファイルにある UTF-8 の全バイト |

`stdout_lines` の各要素には 1 行の本文を書きます。TOML の文字列を復号した後に CR や LF を含む要素は設定エラーになります。改行の種類を指定する場合や、最後の行を改行なしで終える場合は `stdout` か `stdout_file` を使います。

`stdout` では TOML の複数行文字列も使えます。次の例を LF で保存すると、上の `elapsed` と同じ 12 バイトになります。

```toml
stdout = """
sum
5550
77
"""
```

TOML は開始の `"""` 直後の改行を取り除きます。`77` と閉じる `"""` の間の改行は出力に含まれます。末尾を改行なしにするには、最終行を `77"""` と書きます。

この複数行文字列を CRLF で保存して試すと、期待値は `"sum\r\n5550\r\n77\r\n"` の 15 バイトになりました。設定ファイルの改行が LF でも CRLF でも同じ 12 バイトを期待するには、`stdout` に `\n` と書くか `stdout_lines` を使います。

リポジトリのルートから次を実行すると、計画の `tests.elapsed.expect.stdout` と VM での照合結果を確認できます。計画の JSON には、どの書き方でも `stdout` に展開した全文が載ります。共有できるテスト用の値を使ってください。

```sh
cd examples/project_timing
cerune project test plan --manifest Cerune.toml --tests Cerune.test.toml --json
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --case elapsed --route vm --json
```

### 長い出力をファイルに置く

[Ribuné のテスト設定](https://github.com/Cerune-Lang/Ribune/blob/6d7616120329570faf3fa41bf1448dc051563800/Cerune.test.toml)の `parser` は、96 行、586 バイトを 1 個の `stdout` に書いています。先頭の 48 行は `true` で、49 行目から `main-parameters`、`duplicate-function`、`mixed-main` と続きます。v0.13.0 でこの内容をファイルに移すときは、計画の JSON から `tests.parser.expect.stdout` を文字列として読み取り、末尾の LF を含む全 96 行を `expected/parser.stdout` に保存します。`[tests.parser.expect]` の出力の指定は `stdout_file = "expected/parser.stdout"` に置き換えます。

| 確認すること | 書き方と上限 |
| --- | --- |
| 場所 | `--tests` に指定したファイルと同じディレクトリに `expected` を作り、その直下に通常ファイルを置く。`expected` とファイルは実体を用意し、シンボリックリンクや複数のハードリンクを避ける |
| 名前 | `expected/` に続けて、半角英数字、`_`、`-` を 1 文字以上使い、末尾に `.stdout` を付ける。拡張子を含めて 255 バイトまで。[ファイル名の規則](file-io.ja.md)に従い `NUL` や `COM1` などの予約名を避ける |
| 内容 | UTF-8 で保存する。先頭の BOM、CR、LF、末尾の改行もバイト単位で照合する |
| 容量 | 1 ファイルあたり 65,536 バイトまで。1 つのテスト設定で合計 1 MiB まで。同じファイルを 2 ケースで使うと、そのバイト数を 2 回足す |

### 既存のプロジェクトにテストを置く

`project init` の例では `tests/` に試験用のソースを置きます。既存のプロジェクトでは、次の順で配置を決められます。

1. 既に使っている `test/` や `tests/`、実装の隣など、試験を置く場所を選びます。その場所を含むディレクトリを `[sources].roots` に指定します。ローカル依存のディレクトリは範囲から外します。
2. `[targets.<名前>]` に入口の `.ceru` を登録し、テスト設定でその名前と入力、期待する結果を指定します。たとえば [Cordette](https://github.com/Cerune-Lang/Cordette/blob/090f2a901818ddc9a3f5e197c80d7a4da3548b30/Cerune.toml) は曜日計算を調べる専用の入口と、実際のアプリを使うケースを[同じ設定ファイル](https://github.com/Cerune-Lang/Cordette/blob/090f2a901818ddc9a3f5e197c80d7a4da3548b30/Cerune.test.toml)に登録しています。
3. `project test list` でケース名、`plan` で経路を確認します。`project check --sources` では全ターゲットの入口と参照するソースを確認できます。

各処理系の標準コマンドで、その言語のテストを実行できます。次の例では、Cerune の入口を `tests/total.ceru` に登録し、`cerune project test` で実行します。Cerune は入口から import をたどり、実行時には選択外を含む全入口の存在も確認します。

| 処理系 | 配置例・コマンド | 探し方と注意点 |
|---|---|---|
| [Node.js](https://nodejs.org/docs/latest-v24.x/api/test.html#running-tests-from-the-command-line) | `tests/total.test.mjs` · `node --test` | `*.test.mjs` は名前で見つかります。単数形の `test/` 以下では `helper.mjs` も実行対象になります。 |
| [Rust](https://doc.rust-lang.org/cargo/reference/cargo-targets.html#tests) | `tests/total.rs` · `cargo test` | Cargo は既定で `tests/` 直下の各 Rust ファイルを統合テストとしてビルドします。 |
| [Python](https://docs.python.org/3.14/library/unittest.html#test-discovery) | `tests/test_total.py` · `python -m unittest discover -s tests` | `unittest` は指定先から `test*.py` を探します。[pytest](https://docs.pytest.org/en/stable/explanation/goodpractices.html#conventions-for-python-test-discovery) は `test_*.py` と `*_test.py` を探します。 |
| [Go](https://pkg.go.dev/cmd/go#hdr-Test_packages) | `sum/total_test.go` · `go test ./...` | パッケージごとに `*_test.go` を探します。実装の隣に置けます。 |
| [C#](https://learn.microsoft.com/en-us/dotnet/core/tools/dotnet-test) | `tests/TotalTests.cs` · `dotnet test tests/Probe.csproj` | [SDK](https://learn.microsoft.com/en-us/dotnet/core/project-sdk/overview#default-includes-and-excludes) は既定でプロジェクト配下の `.cs` をコンパイルします。アプリ用とテスト用の `.csproj` を `src/` と `tests/` に並べて置くと、アプリへのテストコードの混入を防げます。 |

### 空のSQLiteデータベースでアプリを試す

[SQLiteのテスト設定](../../examples/sqlite/Cerune.test.toml)の `empty-catalog` は、テーブル数を表示するアプリに空のDBを渡します。リポジトリのルートで次を実行すると、HIR・MIR・SSA・VMの各経路で `0\n` を照合できます。

```sh
cerune project test --manifest examples/sqlite/Cerune.toml --tests examples/sqlite/Cerune.test.toml --allow-read examples/sqlite --case empty-catalog --json
```

`[tests.<名前>.sqlite]` で `initial = "empty"`、許可する `read`・`write`・`ddl`、SQLの実行上限を指定します。各経路が専用のDBを受け取るので、ケース内で作ったテーブルは次の実行時には存在しません。登録アプリでは、ケースの許可がアプリの申告に収まることを計画時に確認します。`project test plan --json` で設定と権限ファイルのSHA-256を読めます。

初期データを用意する例が `store-packet` です。`initial = "tables"` とし、同じケースの `sqlite.tables` に次のように書きます。

```toml
[[tests.store-packet.sqlite.tables]]
name = "packets"
columns = [{ name = "payload", type = "blob" }]
rows = [[{ blob = [1, 2] }]]
expect_rows = [[{ blob = [1, 2] }], [{ blob = [0, 255, 13, 10] }]]
```

初期行を使う試験にはSQLite対応のコンパイラを使います。テストは新しいDBにSQLiteのSTRICTテーブルを作り、`rows` の値を順番にバインドして挿入します。アプリは宣言された権限で開きます。実行後、テストが読取り専用でDBを開き、宣言した表の列名・型と、rowid順の全行を照合します。列は `integer`、`real`、`text`、`blob`、`any` を使えます。セルには `"null"` または `{ integer = 7 }` のような型付きの値を書きます。`any` は各セルのSQLite型を保持します。実数には有限値を指定します。

表名・列名には64文字までの半角英数字とアンダースコアを使います。接頭辞 `sqlite_` は表名で、`rowid`・`_rowid_`・`oid` は列名で予約されています。1ケース16表、各表32列、初期行・期待行は各256行まで、表宣言のJSONは合計64 KiBまでです。計画と配布記録に宣言した値が載るため、公開できる試験データを使ってください。不一致の診断には表名と行番号、セルの違いなら列名も載ります。

Native候補と展開後の実行ファイルも毎回新しいDBで試します。表を指定する必須ケースがあると、配布計画・検証記録・展開結果の形式はv4です。各経路で表の照合に成功すると、表名と期待行のJSONのSHA-256が `sqlite_rows_sha256` に残ります。空のDBだけを使うSQLiteの配布試験はv2です。

### TCPの対話をテストする

TCPの対話は `[tests.<名前>.tcp]` で宣言します。テスト実行時にループバックで新しい相手を起動し、登録アプリの `tcp-targets` に含まれる名前で接続します。`steps` には相手側から見た `send` と `expect` を順に書きます。各 `expect` は指定したバイト数が揃うまで読み、内容を照合します。最後に相手が送信を終え、アプリが追加のバイトを送らずに接続を閉じるところまで確かめます。誤った返信は先頭から数えたバイト位置で分かります。[対話の実行例](../../examples/network/README.md)

試験用の相手が待受けを始める前に失敗すると、`project test --json` は `ERROR` を返します。`diagnostic` の `TCP test peer (bind)` はポートの確保、`TCP test peer (spawn worker)` は通信を担当するスレッドの起動で失敗したことを示します。続くメッセージに OS のエラーが残ります。アプリを実行した後に返信の不足や余分なバイトを検出すると、判定は `FAIL` となり、受信した何バイト目で差が出たかを 0 から数えて表示します。

1ケースの上限は64手順、宣言する送受信の合計は16 KiBです。`send_limit` と `receive_limit` でアプリの1回の転送上限を指定します。TCPを使い、初期データ付きの表を使わない配布試験はv3です。計画にはテスト用のバイト列が載ります。実行時に割り当てたポート番号は保存先に持ち越さず、展開後に新しい相手と同じ対話を試します。

### 異常停止を期待値にする

`next-overflow` は `counting` と表示してから、`i64` の最大値を `next` に渡します。import先の式 `value + 1` で上限を超えるので、次のように書けます。

```toml
[tests.next-overflow]
target = "count-overflow"
routes = ["hir", "mir", "ssa", "vm"]

[tests.next-overflow.expect]
termination = "runtime-stop"
stdout = "counting\n"
stop = { family = "runtime-v1", code = "integer-overflow", source = "src/counter.ceru", line = 2, column = 12 }
```

`family` と `code` は診断の種類と停止理由です。実測値は `project test --json` の `result.stop` で読めます。数値演算には `runtime-v1`、呼出し深さには `call-v1`、引数・ファイル・標準入出力にはそれぞれ `arguments-v1`、`file-v1`、`io-v1` を使います。`source` には表示されたプロジェクト相対パス（区切りは `/`）か、`std:io` などの仮想ソース名を指定します。`line` と `column` は停止した式の先頭を指し、どちらも1始まりです。列はUnicodeスカラー値で数えます。停止した式は `result.stop_origin` の `node_id`、`source_id` と UTF-8 のバイト範囲 `[byte_start, byte_end)` で確認できます。

たとえば `(a + b) / c` のどの演算で止まったかを調べるには、各経路の `node_id` と範囲を照合します。同じケースで開始行・列が一致しても、異なる式を報告した経路は FAIL です。登録テスト、テスト行列、配布前の必須テストで同じ照合を行います。

## 登録したケースを実行する

`project test` では名前付きオプションと値を1組にして、任意の順に指定できます。たとえば `project check` で使った `--manifest … --allow-read …` の後ろに `--tests …` を追加できます。各オプションは1回までで、`--json` は末尾に置きます。`--` で始まるファイル名は `./--名前` と書きます。`list` と `plan` では操作名を先頭に置き、`--manifest` と `--tests` を指定します。

```sh
cerune project test --manifest examples/project/Cerune.toml --tests examples/project/Cerune.test.toml --allow-read examples/project
```

| ケース | 実行経路 | 期待値と一致した標準出力 | 判定 |
| --- | --- | --- | --- |
| `count-unit` | HIR | `true\n`（5バイト） | PASS |
| `next-negative` | VM | `-1\n`（3バイト） | PASS |
| `next-overflow` | HIR・MIR・SSA・VM | 指定した位置で停止する前に `counting\n`（9バイト） | PASS |

Ceruneはケースと経路の組ごとに子プロセスを起動します。子プロセスは `project check` と同じ読取り許可で入口とimport先を検査し、そのソースから生成したプログラムを実行します。プログラムにはケースの引数とUTF-8の標準入力を渡し、入力が尽きるとEOFを返します。ファイル操作と外部プロセスの接続は未設定です。標準出力は届いた順にバイト単位で照合します。

### 標準出力で最初に違った位置を読む

`project test` と `project matrix run` は、期待値と実際の出力を UTF-8 のバイト単位で比べます。たとえば `"桜!\nresult=2\n"` を期待して `"桜!\nresult=3\n"` が出ると、次のように表示されます。

```text
stdout differs at byte 12 (line 2, byte 8)
```

先頭からの位置は 0 から、行番号と行内のバイト位置は 1 から数えます。`桜` は UTF-8 で 3 バイトなので、1 行目の `桜!\n` は 5 バイトです。続く `result=` の 7 バイトまでが一致し、`5 + 7 = 12` の位置、つまり 2 行目の 8 バイト目で数字が変わっています。

| 最初に違う箇所 | 表示の例 | 確認すること |
| --- | --- | --- |
| 実際の出力が先に終わった | `line 4, byte 1, actual output ended` | `elapsed` で `77` の行の後に空行を 1 行期待したところ、実際の出力は 3 行で終わった |
| 期待値が先に終わった | `line 3, byte 3, expected output ended` | `77` で終わる期待値に対し、実際の出力にはその後に LF がある |
| 改行の種類が違う | `line 2, expected CRLF, got LF` | 2 行目の末尾で、期待値の CRLF と実際の LF が食い違った。TOML の複数行文字列、期待値のファイル、Git の改行設定を調べる |

`--json` では `result.first_difference` に先頭からの位置、`result.stdout_bytes` に実際の出力バイト数が入ります。最初の違いが LF と CRLF のときだけ、`result.stdout_line_ending` に次のような情報が加わります。

```json
{"line":2,"expected":"CRLF","actual":"LF"}
```

配布候補の実行ファイルも、改行を含む元のバイト列で照合します。改行の不足や末尾の CR だけが異なるときは、表示された行とバイト位置を確かめます。

### テスト結果の判定を読む

各ケースの結果で、終了のしかたと標準出力の両方を確認できます。

| 判定 | 読み方 |
| --- | --- |
| PASS | 終了のしかたと標準出力の全バイトが一致した。異常停止を指定したケースでは、停止理由とソース位置も一致した。 |
| FAIL | 出力、終了のしかた、停止理由、ソース位置のいずれかが期待と異なった。停止までに出力したバイト数も読める。 |
| ERROR | ソースの検査や変換に失敗した、子プロセスが異常終了した、または設定や同じターゲットのソースが実行の途中で変わった。 |
| TIMEOUT / CANCELLED | 実行中のケースが制限時間に達した、または全体の制限時間に達してケースを開始できなかった。 |

各経路の実行前に、テスト計画と、依存を固定した場合は `Cerune.lock` をテスト開始時の記録と照合します。ソースの SHA-256 はターゲットごとに最初の検査で記録し、同じターゲットを使う後続のケースと経路で照合します。配布候補のアプリには最初のケースから Native ビルド時の値を使います。

値が異なる経路は `ERROR` になり、テスト用の SQLite や TCP 相手を準備する前に止まります。梱包時にも、同じターゲットに異なるソースの SHA-256 が混在する検証記録を拒否します。

ケース名の順に、各ケースの経路を指定順で実行します。制限時間はソース検査を含めて各経路10秒、全体で120秒です。経路の一つが失敗しても、時間内は後続の経路とケースを検査します。終了コードが0になる条件は、ケースが1件以上あり、すべてのケースで指定した全経路がPASSになることです。

`routes` を使う設定のJSON結果は `cerune-project-test-result-v2` です。各ケースの `runs` に経路と判定が指定順で並び、全経路が期待値に一致すると `passed` が `true` になります。従来の単一経路の設定には `cerune-project-test-result-v1` を返します。どちらの形式でも出力バイト数、最初に異なる位置、診断を確認できます。解決した設定と、各ターゲットで実行に使ったソース名・本文をSHA-256で識別します。2件目を単独で試すには `cerune run-vm examples/project/src/main.ceru -- -2` を実行します。

### ケースと経路を選んで再実行する

たとえば、オーバーフロー時の停止位置をVMで確認するには、次のように指定します。

```sh
cerune project test --manifest examples/project/Cerune.toml --tests examples/project/Cerune.test.toml --allow-read examples/project --case next-overflow --route vm --json
```

`--case` だけを指定すると、そのケースの全経路を実行します。`--route` だけなら、その経路を登録した全ケースを実行します。一致する組が0件ならエラーです。結果の形式は `cerune-project-test-selection-v1` です。上の例では `selected_runs` が1、`registered_runs` が6になり、`plan_sha256` で全件実行と同じ設定をたどれます。

v0.13.0 では `--case=next-overflow` とも書けます。`-` で始まる名前には `=` を使います。たとえば `--case=--json --json` は、名前が `--json` のケースを実行し、結果を JSON で出力します。

### 実行前に対象を確認する

確認した範囲を実行するには、実行時にも同じ絞り込み条件を指定します。`--target` は [プロジェクトに登録した名前](../../examples/project_line_size/Cerune.toml)で、アプリとテストのどちらも選べます。`--case` や `--route` を加えると、全条件に合う組だけが残ります。

```sh
cd examples/project_line_size
cerune project test preview --manifest Cerune.toml --tests Cerune.test.toml --target line-size --route vm --json
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --target line-size --route vm --json
```

[この例](../../examples/project_line_size/Cerune.test.toml)では、`eof` は HIR のみ、`utf8-line` は HIR と VM に登録されています。VM を選ぶと全3件のうち `utf8-line` の1件が残ります。絞り込みを指定した実行では、全件が一致しても結果の形式は `cerune-project-test-selection-v1` です。

`preview` は設定と `stdout_file` で指定したファイルを読み、ケース名、ターゲット名、入口、経路、件数を表示します。JSON の形式は `cerune-project-test-preview-v1` です。引数、入力データ、期待値まで確認するときは `plan` を使います。

実行時に `--plan-sha256` に続けてプレビューの `plan_sha256` を渡すと、プロジェクトと全ケースの登録内容を照合します。選択外のケースや `stdout_file` の内容などが変わった場合も実行前に停止します。`stdout` を `stdout_lines` に書き換えても、展開した文字列と他の設定が同じなら `plan_sha256` は同じです。絞り込み条件は毎回コマンドで選びます。ソースと依存ロックの内容は実行時に確認します。

## 指定したケースと経路を順番に試す

[カウンタの試験表](../../examples/project/Cerune.matrix.toml)は、桁あふれを SSA で、引数 `-2` を VM で、同じ桁あふれを HIR で試します。`[[jobs]]` の各行に、テスト設定で登録した `case` と `route` を書きます。

```sh
cd examples/project
cerune project matrix plan --manifest Cerune.toml --tests Cerune.test.toml --matrix Cerune.matrix.toml
cerune project matrix run --manifest Cerune.toml --tests Cerune.test.toml --matrix Cerune.matrix.toml --allow-read .
```

`plan` は設定 3 ファイルと、`stdout_file` で指定したファイルを読み、入口・実行順・今回省いたケースと経路・計画の SHA-256 を表示します。`run` に `--plan-sha256 <表示された値>` を加えると、テスト入力・期待値や経路の順番が変わったときは実行前に止まります。

1件ずつ新しいプロセスでテストします。登録上限は128件、制限時間は1件10秒、全体120秒です。各経路に同じケースの引数と標準入力を渡し、外部ファイルや子プロセスへのアクセスを無効にして実行します。2回の桁あふれはいずれも `counting\n` を出力した後、`src/counter.ceru` の 2 行 12 列で `integer-overflow` になれば合格です。1件失敗しても残りの結果を記録し、コマンドは終了コード1を返します。

`--json` で、各ジョブの引数・標準入力・期待値、実行の判定、ソースの SHA-256、依存ロックを使った場合はその SHA-256 を取得できます。試験表で省いた経路は `omitted` に残ります。配布に必須の試験は `Cerune.release.toml` で指定します。

## 配列と文字列の上限を試す

[この例](../../examples/project_limits/src/main.ceru)は `1` を表示し、2個の `i64` を動的配列にコピーして表示し、最後に `"ab"` と `"c"` を連結して表示します。配列には 2 × 8 = 16 バイト、連結した文字列には UTF-8 で 3 バイトを使います。

| [ケース](../../examples/project_limits/Cerune.test.toml) | `array_heap_limit` | `string_heap_limit` | 表示した行 | 結果 |
| --- | ---: | ---: | --- | --- |
| `exact` | 16 | 3 | `1`、`[2, 3]`、`abc` | 正常終了 |
| `short-array` | 15 | 既定値 | `1` | 3行21列の `array_copy` で停止 |
| `short-string` | 既定値 | 2 | `1`、`[2, 3]` | 5行11列の `concat` で停止 |

```sh
cd examples/project_limits
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --json
```

両方ともバイト数を整数で指定します。テストから指定できる範囲は 0〜67,108,864 です。省略した項目には各 64 MiB の既定値が使われます。0 はその種類の領域を1バイトでも必要とする操作を試すときに使えます。上限を超えると `allocation-limit-exceeded` で停止します。結果の JSON でケースごとの指定値、停止した式の位置、それまでの出力バイト数を確認できます。値を変更すると[実行計画](../../examples/project_limits/Cerune.matrix.toml)の SHA-256 も変わります。

[配布候補の試験](../../examples/project_limits/Cerune.release.toml)は `exact` です。Native ビルドの引数に `--array-heap-limit 16 --string-heap-limit 3` を加えます。候補ケースが指定した値は実行ファイルのビルド記録と照合します。他の必須ケースでは、各経路にそのケースの上限を適用します。必須ケースのどれかで上限を明示すると、配布計画・検証記録・展開後の記録は v6 です。

## 最適化の前後で同じ時刻を読む

[0から99までの各値に6を足して合計する例](../../examples/project_timing/src/main.ceru)の結果は `4950 + 600 = 5550` です。計算の前後で単調時計を読み、引数 `elapsed` を指定すると差をナノ秒で表示します。

```sh
cd examples/project_timing
cerune project run measure --manifest Cerune.toml --allow-read . --route ssa -- elapsed
cerune project run measure --manifest Cerune.toml --allow-read . --route ssa-sccp-v1 --clock-samples-ns 0,77 -- elapsed
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --json
```

最初の実行で表示する時間はマシンの負荷などで変わります。2回目は読取り値を指定したため、毎回 `sum`、`5550`、`77` の順に表示します。速度を比べるときは[反復計測の手順](../../experiments/timing/README.md)を使います。

[テスト設定](../../examples/project_timing/Cerune.test.toml)の `routes` には、`hir`、`mir`、変換前の `ssa`、`vm` に加えて、`cerune --help` に載っている SSA の変換名を指定できます。例の `ssa-sccp-v1` は定数を伝播して分岐を簡略化します。[ループの前へ計算を移す変換](ssa-licm.ja.md)は `ssa-licm-v1` です。どの命令が移ったかは `observe` が出力する `program.licm.json` で確認できます。どちらも変換前の SSA に指定した変換を1回適用します。保存済みのファイル操作許可も、申請した経路名にだけ適用されます。

| ケース | `clock_samples_ns` | 各経路の合格条件 |
| --- | --- | --- |
| `elapsed` | `"0,77"` | 3行の出力が一致して正常終了する |
| `short` | `"0"` | `sum` と改行を出し、16行15列の2回目の読取りで `clock-samples-exhausted` が起きる。命令の NodeId とソース範囲も一致する |

`clock_samples_ns` は0から始まる十進数をコンマでつないだ文字列です。各値は直前以上の `u64` で、1〜10,000個を指定できます。値を省略したケースには実時計を使います。[実行順の設定](../../examples/project_timing/Cerune.matrix.toml)では、時刻列や変換名を変えると計画の SHA-256 が変わります。

[配布計画](../../examples/project_timing/Cerune.release.toml)では `elapsed` を候補の動作確認に使います。必須ケースで配列・文字列の上限を省略し、時刻列を指定すると、計画・検証結果・展開後の記録には v5 を使います。候補と展開後の実行ファイルには同じ列を渡し、実行ファイルの SHA-256 と出力を照合します。上限と時刻列の両方を省略した計画は従来どおり v1〜v4 です。

## Nativeアプリの配布計画を読む

どのアプリを配布し、どのテストを通し、最後に実行ファイルへ何を入力するかを `Cerune.release.toml` に書きます。アプリ名は `Cerune.toml` から、ケース名は `Cerune.test.toml` から選びます。既存のプロジェクトにもこのファイルを追加できます。

```toml
schema = 1

[native]
application = "count"
required-tests = ["count-unit", "next-negative", "next-overflow"]
candidate-test = "next-negative"
```

`examples/project` で次のコマンドを実行すると、カウンタの配布計画がJSONで表示されます。Windows x64を対象にする場合は `--target x86_64-pc-windows-msvc` を指定します。この例で計画の表示に使うのは指定した 3 ファイルです。v0.13.0 で `stdout_file` を指定したケースでは、期待する出力のファイルも読みます。

```sh
cerune project release plan --manifest Cerune.toml --tests Cerune.test.toml --release Cerune.release.toml --target x86_64-unknown-linux-gnu
```

| 計画の項目 | カウンタで確認できること |
| --- | --- |
| `required_tests` | 宣言順にケースと実行経路を表示します。`next-overflow` では、停止前の出力、整数オーバーフローの診断、発生位置まで確認できます。 |
| `candidate` | 必須ケースのうち、選んだアプリが正常終了する1件を使います。`next-negative` の引数は `-2`、期待する標準出力は `-1\n`、終了コードは0、標準エラーは空です。 |

もう一つの例は `examples/project_line_size` です。同じコマンドで、`line-size` が標準入力の `桜\r\n` を5バイトと数えて `5\n` を表示する計画を読めます。どちらの例でも、ここに表示する値は実行前の期待値です。

### 配布候補の実行結果を保存する

Linux x64で `examples/project_line_size` から次の2行を実行します。Windows x64では、両方のターゲットを `x86_64-pc-windows-msvc` に変更し、`--linker` にClangの実際のパスを指定します。

```sh
cerune project build native line-size --manifest Cerune.toml --allow-read . --target x86_64-unknown-linux-gnu --linker /usr/bin/clang -o built
cerune project release verify --manifest Cerune.toml --tests Cerune.test.toml --release Cerune.release.toml --target x86_64-unknown-linux-gnu --allow-read . --build built --receipt candidate.json
```

1. ビルド時に、登録アプリのソースとリンク済み実行ファイルのSHA-256を記録します。以前のビルドに実行ファイルのSHA-256がない場合は、新しいディレクトリにビルドし直します。
2. 検証時には、配布計画で選んだすべてのケースを宣言順に、それぞれの登録経路で実行します。停止を期待するケースでは、停止前の出力・理由・ソース位置まで照合します。
3. アプリ名、入口、ターゲット、ソース、実行ファイルをビルド記録と照合し、一時ディレクトリにコピーした実行ファイルに候補ケースの引数と標準入力を渡します。候補の実行時間は最長10秒です。

合格すると、配布計画、経路ごとの結果、候補に渡した入力、実際の出力・終了コード、ソース・実行ファイル・ビルド記録のSHA-256を `candidate.json` に保存します。この例では `桜\r\n` を渡し、標準出力が `5\n`、標準エラーが空、終了コードが0であることを確かめます。`--receipt` にはビルドディレクトリの外に新しいファイル名を指定してください。不一致は標準エラーと終了コード1で確認できます。

### 梱包して展開先で試す

上の例で作った `candidate.json` と `built` を使い、候補を検証したものと同じ対象OSで実行します。

```sh
cerune project release package --receipt candidate.json --build built --archive line-size.tar.gz --json
```

1. 必須ケース・経路がそろった記録を読み、`release native` と同じ手順で配布ディレクトリを作ります。候補記録にある実行ファイルとビルド記録のSHA-256を梱包前に照合します。
2. 配布ディレクトリをtar.gzにまとめ、新しい一時ディレクトリに展開します。梱包前の `SHA256SUMS` で全ファイルを確認し、展開した実行ファイルとビルド記録を候補のSHA-256に照合します。
3. 展開先の実行ファイルに記録済みの引数と標準入力を渡します。標準出力・標準エラー・終了コードが一致すると、新しい `line-size.tar.gz` を保存します。

同じ Cerune で同じビルドをもう一度梱包すると、保存先を変えても `tar.gz` の SHA-256 は一致します。tar には固定の更新時刻と所有者・グループ番号 0 を記録します。Linux では実行ファイルを `0755`、ほかのファイルを `0644` にします。ソースからビルドし直すと、リンカが書く時刻やビルド先のパスにより、結果が変わることがあります。

標準出力のJSONには、元の候補記録とアーカイブのSHA-256、展開先の入口・実行ファイル・ビルド記録の照合結果、実際の入出力と終了コードが入ります。不一致の理由は標準エラーに出ます。カウンタでも同じコマンドを使い、`--archive` に `count.tar.gz` を指定できます。

### カウンタの配布候補を試す

Windows または Linux の x64 環境で、リポジトリのルートから次を実行します。第 1 引数には使う Cerune CLI、第 2 引数には `project init` で作ったプロジェクト、第 3 引数にはその `count` を同じ OS 向けにビルドしたディレクトリを指定します。

このスクリプトは `examples/project/Cerune.test.toml` と検証対象のテスト計画を照合します。旧版で作ったカウンタを検証するときは、作成時の版のリポジトリで、その版のスクリプトとひな形を使います。

```sh
node scripts/verify-project-counter.cjs <ceruneのパス> <プロジェクト> <ビルド先>
```

スクリプトはカウンタ例の必須ケースが登録されていることを確認し、追加分を含む全ケースを全登録経路で実行します。次に、`count` のソースSHA-256をビルド記録と照合し、実行ファイルのコピーに `-2` を渡します。終了コード0、標準出力の3バイト `-1\n`、空の標準エラーがそろうと、全件の結果と実行したファイルのSHA-256をJSONで出力します。

### カウンタを梱包して展開先で試す

```sh
node scripts/verify-project-counter.cjs <ceruneのパス> <プロジェクト> <ビルド先> --package count.tar.gz
```

Windows・Linuxのx64で、上の配布候補試験に続けて `cerune release native` で配布ディレクトリを作ります。ホストの `tar` で全体を圧縮し、新しいディレクトリに展開して各ファイルを梱包前の `SHA256SUMS` と照合します。展開した実行ファイルとビルド記録のSHA-256が候補試験の値と一致したら、展開先で `count` に `-2` を渡します。

終了コード0、標準出力 `-1\n`、標準エラー0バイトを確認すると、指定した新規ファイルにアーカイブを保存します。標準出力のJSONには候補の全件テスト、展開先の実行結果、実行ファイルとアーカイブのSHA-256が入ります。Windows・LinuxのNative CIでは、この記録を `counter-distribution.json` として保存します。

[プロジェクト管理 #338](https://github.com/Cerune-Lang/Cerune/issues/338) · [テスト #339](https://github.com/Cerune-Lang/Cerune/issues/339) · [CLI #340](https://github.com/Cerune-Lang/Cerune/issues/340)
