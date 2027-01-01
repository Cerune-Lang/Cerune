# 宣言とブロックの書き方を整える

[English](formatting.en.md)

## ファイル一つで試す

`cerune fmt` は v0.13.0 から宣言の先頭に付ける `let` と[型を推論する位置の `infer`](infer-omission.ja.md) を、v0.14.0 開発版ではブロックの波括弧と字下げ、条件の丸括弧、関数の戻り値の書き方も整えられます。`--let`、`--infer`、`--blocks`、`--conditions`、`--function-bodies` はそれぞれ 1 回ずつ指定できます。既定値はどれも `preserve` で、元の書き方を保ちます。`let` と `infer` は `show` で付け、`hide` で省きます。

最初の二つのコマンドで整形結果を標準出力に表示します。三つ目で変更が必要かを調べ、最後のコマンドで保存します。

```sh
cerune fmt src/main.ceru --infer show
cerune fmt src/main.ceru --let show --infer hide
cerune fmt src/main.ceru --let show --infer hide --check
cerune fmt src/main.ceru --let show --infer hide --write
```

次の表では、整形した行のうち宣言を含む箇所を示します。

| 入力 | 指定 | 整形結果 |
| --- | --- | --- |
| `for (i:, v: in a)` | `--let show` | `for (let i:, let v: in a)` |
| `for (i:, v: in a)` | `--infer show` | `for (i: infer, v: infer in a)` |
| `for (i:, v: in a)` | `--let show --infer show` | `for (let i: infer, let v: infer in a)` |
| `let mut n: infer = 1;` | `--let hide --infer hide` | `mut n: = 1;` |
| `(x, (_, y)): = pair;` | `--let show --infer show` | `let (x, (_, y)): infer = pair;` |
| `infer: infer = 1;` | `--infer hide` | `infer: = 1;` |
| `let: i64 = 1;` | `--let show --infer show` | `let let: i64 = 1;` |

`let` は `mut` の前、タプルでは一番外側の宣言の先頭に付きます。`for` では初期化の宣言や反復の添字と要素をそれぞれ整え、更新節の代入を保ちます。型名、変数名、`let(...)` のような関数呼び出し、`let = ...` のような代入はそのままです。定数、関数の引数、フィールドには宣言した型を使います。

[`binding-else`](error-handling.ja.md) では `--let show` で `E::A { x: n } = v else { return; };` の先頭に `let` が付きます。`--let hide` はこの接頭辞だけを取り除きます。`x: n` はフィールドと変数名の対応を示すので、どの `--infer` 設定でもこのままです。どちらの書き方もパーサーは `StmtKind::BindingElse` として読み取ります。

## 波括弧と字下げを変換する

次の例を `show.ceru` に保存します。`show(1)` の呼び出しは、正の数を受け取ると `value` を表示し、最後に `0` を表示します。

```cerune
fn show(n: i64) -> void {
    if n > 0 { // positive
        value: = if n == 1 { 10 } else { 20 };
        print(value); // result
    } // end of test
    print(0);
}

fn main() -> void {
    show(1);
}
```

```sh
cerune fmt show.ceru --blocks indent
cerune fmt show.ceru --blocks indent -o indented.ceru
cerune fmt indented.ceru --blocks indent --check
cerune fmt indented.ceru --blocks braces
```

最初のコマンドは次の内容を表示し、二つ目は `indented.ceru` に保存します。三つ目の終了コードは 0 です。最後のコマンドは波括弧に戻したときのプレビューです。

```cerune
fn show(n: i64) -> void:
    if n > 0: // positive
        value: = if n == 1 { 10 } else { 20 };
        print(value); // result
    // end of test
    print(0);

fn main() -> void:
    show(1);
```

`fn` と `if` 文の本体が字下げになり、値を選ぶ `if` 式には波括弧が残ります。どちらのファイルも `cerune run` で実行すると `10`、`0` の順に表示します。

`// positive` は見出しの末尾、`// result` は呼出しの末尾に残ります。閉じ波括弧の後にあった `// end of test` は、`if` 文の外にある 1 行のコメントになります。この結果を波括弧に戻しても、コメントは独立した行に残ります。

`--blocks preserve` は、字下げと波括弧を同じファイルで使っているときも各ブロックの書き方を保ちます。[変換できる本体と入れ子の例](syntax-profile.ja.md#波括弧と字下げを選ぶ)では、`else` がどちらの `if` に対応するかを確かめられます。

v0.14.0 開発版で、[数字の行だけを合計する例](error-handling.ja.md#binding-else-で数字の行だけを合計する)の `binding-else` を変換してみましょう。保存先には新しいファイル名を使います。

```sh
cerune fmt examples/modules/total.ceru --blocks indent -o total-indented.ceru
cerune run total-indented.ceru
cerune fmt total-indented.ceru --blocks braces
```

`--blocks indent` は `else {` を `else:` に変え、末尾の `};` を取り除きます。パターンの `{ value: n } =` と `continue;` はそのままです。実行すると `skipped` が 2 回、続いて `7` が表示されます。最後のコマンドは `else {` と `};` を復元した結果を表示します。

## 条件の丸括弧を変換する

上の `show.ceru` で、文の `if` と値を選ぶ `if` の両方を変換してみます。保存先には新しいファイル名を使います。

```sh
cerune fmt show.ceru --blocks indent --conditions parenthesized -o wrapped.ceru
cerune fmt wrapped.ceru --conditions parenthesized --check
cerune fmt wrapped.ceru --conditions bare
```

`wrapped.ceru` では `if (n > 0): // positive` と `value: = if (n == 1) { 10 } else { 20 };` になります。二つ目のコマンドは終了コード 0 を返します。最後のプレビューでは `if n > 0:` と `if n == 1` に戻り、字下げとコメントは残ります。

`--conditions parenthesized` は条件全体を囲む丸括弧があるとき、その組数を保ちます。`--conditions bare` は `while ((n > 0))` を一度で `while n > 0` にします。[式の一部や値の組み立てを囲む丸括弧](syntax-profile.ja.md#条件全体を丸括弧で囲むか選ぶ)は残ります。丸括弧の追加で構文の入れ子の上限を超えると、整形器はその理由を報告し、保存先の内容を保ちます。

## 関数の戻り値の書き方を変換する

[入出庫が 2 件ある例](syntax-profile.ja.md#関数の戻り値を式で書く)を `stock.ceru` に保存します。`record` の戻り値を `=>` の後に書いたファイルから始めます。

```sh
cerune fmt stock.ceru --function-bodies block --blocks indent -o stock-long.ceru
cerune run stock-long.ceru
cerune fmt stock-long.ceru --function-bodies expression
cerune fmt examples/inventory/stock.ceru --function-bodies expression
```

最初のコマンドで保存した `stock-long.ceru` では、`record` の定義が次のようになります。実行すると元のファイルと同じ `(2, 0)` が出ます。

```cerune
fn record(total: Total, change: i64) -> Total:
    return Total { rows: total.rows + 1, net: total.net + change };
```

三つ目は `return` を使った本体を `=> Total { rows: total.rows + 1, net: total.net + change };` に戻すプレビューです。四つ目はリポジトリの先頭で試します。[実際の集計に使うファイル](../../examples/inventory/stock.ceru)では、`const fn movement` と `pub fn record` が式になり、複数の文を実行する `show` はブロックのままです。

`--function-bodies block` で `=>` を展開するとき、`--blocks indent` を指定すると字下げになり、`--blocks preserve` または `--blocks braces` なら波括弧になります。すでにあるブロックは `--blocks preserve` で元の書き方を保ちます。`--blocks` だけを指定した場合、`=>` はそのままです。[変換試験](../../src/format/function_bodies.rs)では、`return` の前後のコメントや `match` の分岐を示す `=>` も確認します。

## プロジェクトでの表記の検査

[カウンタを字下げにする手順](project-core.ja.md#カウンタの関数を字下げで書く)では、`Cerune.toml` の `[syntax]` に `let`、`infer`、`blocks` を指定します。条件の書き方には `conditions`、一つの式を返す関数の書き方には `function_bodies` を追加します。`cerune project fmt` と `cerune project lsp` はこの設定を使います。ファイル一つだけで試すときは、右の列の指定を組み合わせます。

| `Cerune.toml` の項目 | 値 | 単独の `cerune fmt` で使う指定 |
| --- | --- | --- |
| `let` または `infer` | `"optional"` または省略 | `--let preserve` または `--infer preserve` |
| `let` または `infer` | `"required"` | `--let show` または `--infer show` |
| `let` または `infer` | `"forbidden"` | `--let hide` または `--infer hide` |
| `blocks` | `"either"` または省略 | `--blocks preserve` |
| `blocks` | `"braces"` | `--blocks braces` |
| `blocks` | `"indent"` | `--blocks indent` |
| `conditions` | `"either"` または省略 | `--conditions preserve` |
| `conditions` | `"parenthesized"` | `--conditions parenthesized` |
| `conditions` | `"bare"` | `--conditions bare` |
| `function_bodies` | `"either"` または省略 | `--function-bodies preserve` |
| `function_bodies` | `"block"` | `--function-bodies block` |
| `function_bodies` | `"expression"` | `--function-bodies expression` |

プロジェクトを検査するときは、入口とそこから読み込むプロジェクト内のファイルについて、構文解析後に最初の表記違反を報告します。例えば `mut let: = 1;` の変数名は `let` です。両方の語が必須なら、まず `mut` の位置に `let` を追加するよう案内します。次に `:` の後に `infer` を補うと、`let mut let: infer = 1;` になります。この検査を通ってから型検査、実行、コード生成、ライブラリの梱包へ進みます。

`cerune project lsp` は選んだターゲットが読むソースを、編集中の未保存の内容も含めて診断します。整形を依頼すると、プロジェクトのソースディレクトリにある未参照のファイルにも設定に沿った編集案を返します。適用と保存はエディタで行います。設定を変更したらサーバーを再起動します。

依存パッケージとそこから相対パスで読むファイル、同梱の標準モジュールは、利用側の設定にかかわらず元の表記で読み込めます。依存先の文書や仮想文書を開くと、単独の `cerune lsp` と同様、文書ごとに診断し、整形時には `let` と `infer` の有無、各ブロック、条件、関数の書き方を保ちます。依存パッケージ自身の設定を使うには、そのパッケージをプロジェクトとして開きます。

## 出力と保存

単独の `cerune fmt` では、近くに `Cerune.toml` があってもコマンドの指定が使われます。入力は 8 MiB までの UTF-8 のファイル一つです。構文だけで整形できるので、依存先を取得する前や型検査・実行の前に使えます。次の出力方法から一つ選びます。

| 指定 | 動作 |
| --- | --- |
| 省略 | 整形結果を標準出力に表示する |
| `--check` | 一致すれば終了コード 0。差があれば標準エラーに通知し終了コード 1。標準出力は空で、ファイルは元のまま |
| `--write` | 変更があれば指定した入力ファイルに保存する |
| `-o <file>` | 指定した出力先に保存する |

構文、UTF-8、サイズ、オプションを確認した後、保存先と同じディレクトリに一時ファイルを作ります。置換できるのは書き込み可能な通常ファイルです。シンボリックリンクを置換先に指定するとエラーになります。

## 空白とコメント

字下げを空白 4 個にそろえ、区切り記号や演算子の前後、ブロック内の改行、末尾の改行を整えます。空行は最大 1 行、空の入力は空のままです。行の折り返し方は整形器が決め、`import` は記述順を保ちます。値を作る式、`match` のパターン、列挙型の各候補のフィールドを短くまとめ、型引数の山括弧と比較演算子を区別します。`else if` を保ち、[`if` 式](../../examples/value_selection.ceru) の各選択肢を `x: = if ready { 1 } else { 0 };` のように波括弧と同じ行に置きます。

コメントと文字列・数値リテラルの表記は元ソースから写します。文字列内部の日本語・エスケープ・NUL・CR/LF はそのままです。コードの改行は LF にそろえます。行コメントの本文を保ち、末尾の CR は行末形式として扱います。

[ブロックコメント](../../examples/formatting/comments.ceru) は、開始の `/*` から対応する `*/` までを改行や字下げも含めてそのまま写します。字句解析と整形は同じ処理で入れ子の深さを数えます。深さが 1 増えるごとに入力を 2 バイト消費するので、ファイルの読み込み上限が深さの上限にもなります。コメント内の `//` も本文の一部です。

### 配列の要素を並べる行

v0.14.0 開発版では、配列の `[` と最初の要素の間で改行すると、各要素を 1 行ずつ並べ、最後の `]` を宣言と同じ深さにそろえます。[荷物の記録](../../examples/parcel_columns.ceru)では 1 行を 1 組の箱に使い、箱ごとの重さはその行の中に並べられます。

```cerune
batches: = [
    Batch { weights: array_copy([250, 250]) },
    Batch { weights: array_copy([550]) },
    Batch { weights: array_copy([250, 250]) },
];
```

内側の `[250, 250]` は `[` と最初の `250` が同じ行にあるので、短くまとまります。字下げで関数本体を書く場合も同じです。型の `[i64]`、添字の `rows[i]`、無名関数が取り込む値の一覧には、従来の書き方を使えます。

Rust API で `SourceSyntax` の各欄を指定して初期化する場合は、配列の開き括弧の位置を記録する `array_literals` を加えます。最初に空の記録を作る場合は `SourceSyntax::default()` を使えます。

## 整形前後で意味とエラーの位置を確かめる

[整形器](../../src/format.rs)は、パーサーが `BindingSyntax` に記録した宣言の位置、`BlockSyntax` に記録したブロックの開始・終了位置、`ConditionSyntax` に記録した条件の位置、`FunctionBodySyntax` に記録した関数本体の先頭とセミコロンの位置を使います。指定に応じて対応する記号を置き換え、コメントを引き継いで出力します。出力をもう一度解析し、宣言の接頭辞 `let`、型推論の `infer`、[条件全体を囲む省略可能な丸括弧](../../src/format/conditions.rs)を除いたトークン列が、指定どおりに記号を置き換えた列と一致するかを確かめます。[変換のテスト](../../src/format/blocks.rs)では、同じ指定で 2 回整形しても結果が変わらないことを確認します。

[割り算の例](syntax-profile.ja.md#同じ意味をどう確かめるか) では、同じ行の宣言に `let` を加えるとエラーの列が 4 つ、`infer` を加えると 6 つ移ります。整形前後のソースをそれぞれコンパイルすると、各ファイルの `SourceId` と `Span` から原因の式をたどれます。`emit-sources` は読み込んだソースをそのまま表示します。
