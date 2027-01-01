# 構文プロファイルでプロジェクトの表記をそろえる

[English](syntax-profile.en.md)

[**構文プロファイル**](https://github.com/Cerune-Lang/Cerune/issues/654)は、[文法](../reference/language.ja.md#文法)で使える書き方からプロジェクトで使うものを選ぶ設定です。[カウンタの例](project-core.ja.md#プロジェクトで使う-let-の表記を選ぶ)では `Cerune.toml` に `[syntax]` を書きます。v0.13.0 で宣言の `let` と `infer` を選べるようになり、v0.14.0 開発版では、波括弧と字下げ、条件全体を囲む丸括弧、関数の戻り値の書き方も選べます。[対話入力（REPL）](../reference/cli.ja.md#対話入力の表記を設定する)で使う 5 項目は利用者ごとに保存できます。

```toml
[syntax]
let = "required"
infer = "forbidden"
blocks = "either"
conditions = "either"
function_bodies = "either"
```

## 宣言に付ける語を選ぶ

次の四つの宣言は、どれも初期値 `0` から型を `i64` と推論し、変更できない変数 `x` を作ります。上の設定に合うのは 3 行目の `let x: = 0;` です。`required` はその語を付け、`forbidden` は省く指定です。`let` と `infer` の既定値はどちらも `optional` で、付けても省いても使えます。

| 宣言 | 受け付ける `syntax.let` | 受け付ける `syntax.infer` |
| --- | --- | --- |
| `x: = 0;` | `optional`、`forbidden` | `optional`、`forbidden` |
| `x: infer = 0;` | `optional`、`forbidden` | `optional`、`required` |
| `let x: = 0;` | `optional`、`required` | `optional`、`forbidden` |
| `let x: infer = 0;` | `optional`、`required` | `optional`、`required` |

`let x: i64 = 0;` のように型名を書くと、宣言には `let` の指定だけが効きます。`for (let i:, let v: in a)` では、[添字と要素の型](infer-omission.ja.md)を両方とも推論し、各宣言に表の指定が効きます。

## 波括弧と字下げを選ぶ

| `syntax.blocks` | プロジェクトで使える書き方 | 単独のファイルで同じ整形を試す |
| --- | --- | --- |
| `"either"` または省略 | ブロックごとに選べる。整形時も選んだ書き方を保つ | `cerune fmt file.ceru --blocks preserve` |
| `"braces"` | 本体を `{` と `}` で囲む | `cerune fmt file.ceru --blocks braces` |
| `"indent"` | 見出しの末尾に `:` を置き、次の行から本体を字下げする | `cerune fmt file.ceru --blocks indent` |

名前付き関数（`fn`、`const fn`）、`if` 文の各分岐（`if`、`else if`、`else`）、`for` と `while`、[パターンが一致しないときの `else`](error-handling.ja.md#binding-else-で数字の行だけを合計する) で、本体に文が一つ以上あるときに書き方を選べます。次のプログラムを `file.ceru` に保存し、`cerune run file.ceru` で試せます。

```cerune
const fn next(n: i64) -> i64:
    return n + 1;

fn count(limit: i64) -> i64:
    let mut total: = 0;
    for (let mut i: = 0; i < limit; i = next(i)):
        if i == 0:
            total = 1;
        else if i == 1:
            total = total + 2;
        else:
            total = total + 3;
    return total;

fn main() -> void:
    let mut remaining: = count(3);
    while remaining > 0:
        print(remaining);
        remaining = remaining - 2;
```

`count(3)` のループは `i` が 0、1、2 のときに順に 1、2、3 を足します。合計は 6 です。`while` は残りを表示してから 2 を引くので、`6`、`4`、`2` が 1 行ずつ出ます。

- `:` の後には行末のコメントも置けます。空行とコメントだけの行を飛ばし、最初の文の行頭にある空白の数を、その本体で使います。字下げにはスペースを使います。[整形器](formatting.ja.md)は 1 段を 4 個のスペースにそろえます。
- 同じ深さの文は行頭をそろえます。見出しと同じ位置まで戻ると本体が終わります。途中まで戻した行には、そろえる位置を示す診断が出ます。
- `binding-else` の右辺を複数行に書くときは、束縛の先頭を基準にします。例えば `let` の前に空白を 4 個置いたら、`else:` の次の行に書く `return;` の前には空白を 8 個置くと、一段深くなります。
- 代入、呼出し、`return` などの末尾には `;` を書きます。計算の途中では改行できます。`for` の丸括弧の内側にある `i: =` は変数の宣言で、丸括弧の後の `:` が本体の始まりです。
- 空の本体は `{}` と書きます。値を選ぶ [`if` 式](../../src/parser/selection.rs)、無名関数の本体、`match` とその分岐は波括弧で囲みます。例えば `let sign: = if n > 0 { 1 } else { 0 };` では、各分岐に値を一つ書きます。

### どの if に else が対応するか

次の二つのプログラムでは、`x` が 0 なので外側の条件が成立し、`n` が作られます。`n` は 0 なので内側の `else` が選ばれ、`print(x);` が `7` を表示します。

```cerune
fn main() -> void {
    let mut x: = 0;
    if x == 0 {
        let n: = 0;
        if n == 1 {
            x = 42;
        } else {
            x = 7;
        }
    }
    print(x);
}
```

```cerune
fn main() -> void:
    let mut x: = 0;
    if x == 0:
        let n: = 0;
        if n == 1:
            x = 42;
        else:
            x = 7;
    print(x);
```

`else` は対応させる `if` と同じ位置にそろえます。次の例では `else` とその中の代入を 1 段左へ動かしました。外側の条件が成立すると `else` に進まないので、`x` は初期値の `0` のままです。

```cerune
fn main() -> void:
    let mut x: = 0;
    if x == 0:
        let n: = 0;
        if n == 1:
            x = 42;
    else:
        x = 7;
    print(x);
```

| `x` の初期値 | `n` の初期値 | 内側の `if n == 1` に対応 | 外側の `if x == 0` に対応 |
| --- | --- | --- | --- |
| 0 | 0 | 7 | 0 |
| 0 | 1 | 42 | 42 |
| 1 | 宣言を通らない | 1 | 7 |

`n` を使えるのは外側の `if` の本体の中です。最初の二つの例で `print(x);` の次の行に同じ字下げで `print(n);` を足すと、波括弧の例では 12 行 11 列、字下げの例では 10 行 11 列の `n` に診断が出ます。[入れ子の試験](../../src/format/blocks.rs)では、波括弧の中に字下げを使う場合と、その逆も確認します。

## 条件全体を丸括弧で囲むか選ぶ

`conditions` は `if` 文と `if` 式の条件、両方の `else if`、`while` の条件に使います。たとえば上のカウンタで `conditions = "parenthesized"` を指定すると、`if (i == 0):`、`else if (i == 1):`、`while (remaining > 0):` と書きます。本体には `blocks` の設定を使います。

| `syntax.conditions` | 許される書き方 | 単独ファイルの整形 |
| --- | --- | --- |
| `"either"` または省略 | 条件ごとに選べる | `--conditions preserve` |
| `"parenthesized"` | 条件全体を 1 組以上の丸括弧で囲む | `--conditions parenthesized` |
| `"bare"` | 条件全体を囲む省略可能な丸括弧を外す | `--conditions bare` |

`if (a || b) && c` の丸括弧は、先に `a || b` を調べるためのものです。`bare` ではこのまま、`parenthesized` では `if ((a || b) && c)` と書きます。`for` の見出し、`match` の対象とガードは元の表記を保ちます。

`if (Gate { open: true }.open) { print(1); }` では、最初の `{` が値の組み立てに使われると伝えるために丸括弧が必要です。この 1 組はどの設定でも使えます。`if check(Gate { open: true })` なら、呼び出しの丸括弧が値を囲んでいるため、`bare` の条件になります。[整形で両方を試す](formatting.ja.md#条件の丸括弧を変換する)

## 関数の戻り値を式で書く

[倉庫の入出庫を数える例](../../examples/inventory/stock.ceru)では、`record` が記録を 1 件受け取るたびに、件数 `rows` を 1 増やし、合計 `net` にその増減を足します。[ループ](../../examples/inventory/loop.ceru)でも [`fold` に渡す関数](../../examples/inventory/fold.ceru)でも使う計算です。次のプログラムを `stock.ceru` に保存し、`cerune run stock.ceru` で試せます。

```cerune
type Total { rows: i64, net: i64 }

fn record(total: Total, change: i64) -> Total =>
    Total { rows: total.rows + 1, net: total.net + change };

start: = Total { rows: 0, net: 0 };
end: = record(record(start, 2), -2);
print((end.rows, end.net));
```

内側の呼び出しで件数は 1、合計は 2 になります。外側の呼び出しで件数は 2、合計は 0 になるので、出力は `(2, 0)` です。`record` を次の関数に置き換えても、同じ型の値を同じ順に作ります。

```cerune
fn record(total: Total, change: i64) -> Total {
    return Total { rows: total.rows + 1, net: total.net + change };
}
```

| `syntax.function_bodies` | 本体が `return 式;` 一文の関数 | 単独のファイルの整形 |
| --- | --- | --- |
| `"either"` または省略 | 関数ごとに選ぶ | `--function-bodies preserve` |
| `"block"` | 本体に `return 式;` を書く | `--function-bodies block` |
| `"expression"` | 戻り値の型の後に `=> 式;` を書く | `--function-bodies expression` |

対象は、戻り値の型を指定した `fn` と `const fn` で、本体が `return 式;` 一文に収まるものです。`=>` の後の式には `if` 式や `match` も使えます。例えば `fn charge(n: i64) -> i64 => if n > 0 { n } else { 0 };` なら、`conditions` で `n > 0` の丸括弧も選べます。式を評価するのは関数を呼ぶたびに 1 回です。

複数の文を実行する関数と `void` を返す関数は、`blocks` に合わせて波括弧か字下げで書きます。無名関数は波括弧を使います。`function_bodies = "expression"` と `blocks = "indent"` を組み合わせると、上の `record` は `=>` で書き、複数の文が並ぶ `main` は字下げします。`function_bodies = "block"` を選ぶと、`record` も `blocks` に合わせます。[ファイルを整形して試す](formatting.ja.md#関数の戻り値の書き方を変換する)

## どのファイルに適用するか

コマンドとファイルの所属から、表記の検査に使う設定が決まります。

| 操作 | 検査に使う設定 |
| --- | --- |
| `cerune run file.ceru`、`cerune run --source-stdin` | 近くに `Cerune.toml` があっても、文法で有効な表記を自由に組み合わせられる |
| `cerune repl` | 起動時に読み込んだ REPL 用の設定で、入力したプログラムを検査する。既定の Freeform ではすべての表記を選べる |
| `project check`、`project run`、`project build`、`project pack` | 指定したプロジェクトに属し、その操作で読み込むファイルに適用する |
| `pkg:` で取り込んだ依存先と、その中の相対 import | 宣言、ブロック、条件、関数は元の表記で読める。依存先の表記を検査するときは、そのパッケージの `Cerune.toml` を指定する |
| 同梱の標準モジュール | コンパイラが提供するソースをそのまま使う |

`Cerune.toml` に `blocks = "braces"` と書いたプロジェクトで、`cerune repl syntax set --blocks indent` を実行したとします。次に `cerune repl` を起動すると、ブロックは字下げで書きます。`cerune project check` は引き続き `Cerune.toml` に従って波括弧を検査します。

例えばアプリで字下げを選んでも、ライブラリには波括弧を使えます。[依存先を固定する `project lock`](../../src/project/dependencies/lock.rs) は依存ライブラリを読みます。アプリの入口の表記は、`project check` や `project run` がそのファイルを読むときに検査します。[固定後の実行例](../../tests/modules/project_let.rs)で確認できます。

`project lsp` は選んだターゲットから読むファイルを、未保存の編集も含めて診断します。整形を依頼すると、プロジェクトのソースディレクトリ内では、ターゲットから未参照の文書にも設定を反映した編集案を返します。依存先や仮想文書を開くと、単一文書の診断と整形が使われます。[設定を変えたらサーバーを再起動](formatting.ja.md#プロジェクトでの表記の検査)します。

## どこで何を検査するか

1. [パーサー](../../src/parser.rs)は宣言の先頭と接頭辞の位置を `BindingSyntax` に記録します。型を推論する宣言では、`:` と明記した `infer` の位置も記録します。`let: i64 = 1;` の `let` は変数名です。接頭辞を付けると `let let: i64 = 1;` になります。文を含むブロックの開始と終了の位置、字下げを使ったかどうかは `BlockSyntax` に記録します。Rust API の `parser::BlockSyntax` に加わった `pub binding_else: bool` は、`binding-else` の `else` に続く本体で `true` になります。`ConditionSyntax` には条件の範囲と外せる丸括弧の位置、値の組み立てに必要な丸括弧の有無を記録します。`FunctionBodySyntax` には、式で書ける名前付き関数について、`{`・`:`・`=>` の位置、値の後の `;` の位置、`=>` を使ったかどうかを記録します。
2. [ソースの読込み処理](../../src/modules.rs)が、[ファイルの所属](../../src/project/dependencies.rs)から設定を選びます。そのファイルの構文とモジュールの規則を確かめた後、最初の表記違反にファイル番号と位置を添えて報告します。検査やビルドの後もソースは元のままです。対話入力では `modules::from_repl_source` が同じ規則で最初の表記違反を探し、入力したプログラムの行と列を示します。
3. 検査を通ったプログラムは共通の名前解決、型検査、Cerune IR の生成へ進みます。どの実行器やコード生成先を選んでも、変数の有効範囲、変更の可否、評価順、停止条件は言語の規則で決まります。

## 診断に合わせて直す

[カウンタの設定](project-core.ja.md#カウンタの関数を字下げで書く)を `blocks = "indent"` に変えて検査すると、関数を開く `{` に `--blocks indent` の案内が出ます。`blocks = "braces"` では、字下げを始める `:` が `--blocks braces` の案内の位置です。複数の指定に合わないときは、ファイル内で最初に直す位置を示します。例えば `for` の丸括弧内の宣言は、本体を開く記号より先に検査します。

[対話入力で 5 項目を指定する例](../reference/cli.ja.md#対話入力の表記を設定する)では、宣言に `let` が必要です。2 行目を `value: = next(6);` にすると、`cerune: REPL requires 'let' before this binding at 2:1` と表示されます。`let value: = next(6);` に直してプログラム全体をもう一度入力すると、`7` が表示されます。

以前の開発版で `blocks = "indent"` を使っていた場合、更新後は `binding-else` の `else {` にある `{` も検査の対象です。[プロジェクトの整形手順](../reference/cli.ja.md#プロジェクトの設定で整える)で `else:` に変換できます。フィールドを選ぶ `Value { value: n }` の波括弧は残ります。

次に `blocks = "either"` に戻し、`[syntax]` の `let` と `infer` をどちらも `"required"` にして、`fn main() -> void` の本体に次の一行を置きます。単独の `cerune fmt src/main.ceru --check` は既定の `preserve` で試します。

| 本体の一行 | `project check` | 単独の `fmt --check` | 直す箇所 |
| --- | --- | --- | --- |
| `let x: = ;` | 構文エラー | 構文エラー | `=` の後に初期値を書く |
| `x: = 1;` | `x` に `let` の案内 | 整形済み | `--let show --infer show` で両方補う |
| `let x: = 1;` | `:` に `infer` の案内 | 整形済み | `--infer show` で `let x: infer = 1;` にする |
| `let x: i64 = true;` | 型エラー | 整形済み | 型と初期値を合わせる |
| `let x:infer=1;` | 成功 | 整形が必要 | `let x: infer = 1;` と空白を入れる |

一つの宣言では `let` を先に確認します。`let` が必要なら宣言の先頭で `--let show` を、`let` を省く設定なら接頭辞の位置で `--let hide` を案内します。

`let x: = 1;` で `infer` が必須なら、コロンを指して次の修正方法を案内します。

```text
project requires 'infer' after ':' for an inferred type. Use cerune fmt <file> --infer show
```

`infer = "forbidden"` で `let x: infer = 1;` を検査すると、取り除く `infer` の 5 文字を指します。

```text
project forbids 'infer' for an inferred type. Use cerune fmt <file> --infer hide
```

## 同じ意味をどう確かめるか

[5 項目を組み合わせる試験](../../tests/modules/project_fmt.rs)では、243 通りの設定で同じプログラムを整形し、再度整形した結果と比べます。条件の中で呼ぶ関数も含めて表示が `1`、`2`、`1`、`3`、`4` の順になることを確かめます。[関数内でのゼロ除算の試験](../../tests/formatting/cli.rs)では、波括弧、字下げ、`=>` のそれぞれで `7` を表示してから `9 / n` で停止することと、各ソースでその式を指すことを確認します。

[倉庫の集計を途中で止める試験](../../tests/modules/project_fmt.rs)では、倉庫 12 の増減を `9223372036854775807` と `1` に変えます。2 件を足すと `i64` の上限を超えます。ループと `fold` のどちらも、倉庫 10、4、11 の結果を表示してから `stock.ceru` の `total.net + change` で停止します。`record` を字下げで書いた版と `=>` で書いた版で、それぞれこの式を指すことを確かめます。

次の例は、まず単独のファイルで試します。`print(7);` と割り算を宣言と同じ行に置くと、宣言の長さが診断の列番号にどう影響するかが分かります。

```cerune
fn main() -> void {
    x: = 0; print(7); print(1 / x); print(99);
}
```

[プロジェクトの試験](../../tests/modules/project_let.rs)では、2 項目の設定 9 組に対し、冒頭の表の四つの宣言を一つずつ当てはめます。許可された表記では `7` を一度表示し、`print(99)` に到達する前に `1 / x` で `division-by-zero` が起きます。式の先頭は、表の上から順に 2 行目の 29、35、33、39 列目です。違反した表記では実行前に宣言の該当箇所が示され、標準出力は空です。

上の入れ子の例のうち、内側の `if` に `else` を付けた二つの例で `x = 7;` を `print(7); x = 1 / n;` に変えると、波括弧でも字下げでも `7` を表示した後、8 行 27 列の `1 / n` で停止します。表記を変えた後は、そのファイルの位置と出力を確かめます。

| 観点 | 確かめ方 |
| --- | --- |
| 文法・設定 | 有効な組合せ、混在、設定の省略、許可される表記と違反する表記を[プロジェクトの試験](../../tests/modules/project_let.rs)で確認する。文法違反、表記違反、型エラーをそれぞれ単独で起こす |
| 値と実行順 | 各表記で型、スコープ、可変性、引数の評価順、短絡、コピー後の値を確認する。[実行例](../../tests/formatting/routes.rs)を使い、各実行器と生成コードの結果を期待値と照合する |
| 停止した位置 | [停止前の出力と原因の式](../../tests/formatting/cli.rs)を調べる。ファイル番号・ノード・範囲は各原文に対応付ける。文字数が変わると、位置を含む生成物のバイト列も変わり得る |
| 整形 | [コメントとトークン](../../src/format/blocks.rs)を確認し、同じ指定で二度整形して二回目の変更がゼロになることを確かめる |

## 対話入力で else を続ける

v0.14.0 開発版の `cerune repl` で、上の[入れ子の例](#どの-if-に-else-が対応するか)を試せます。既定の Freeform では波括弧と字下げの両方を使えます。Enter で改行し、プログラムの最後まで入力してから、次の行に `:run` と書きます。波括弧の例では `main` を閉じる `}` までがプログラムです。空行やコメントを挟んで `else` を続けたり、`}` の次の行に `else` を置いたりできます。

入力した行は `:run` または入力の終わり（EOF）まで一つのプログラムとして扱います。`:run` を除いて保存したファイルと同じ規則で、どの `if` に `else` が続くかが決まります。内側に続けると `7`、外側に続けると `0` が出ます。[対話入力の試験](../../tests/formatting/repl.rs)では、波括弧と字下げが混ざる場合も [#306](https://github.com/Cerune-Lang/Cerune/issues/306) の例に沿って照合します。

実行が終わると新しい入力が始まります。前のプログラムで作った変数や関数を使うには、使う行までを一度に入力します。[入力を消す操作と終了方法](../reference/cli.ja.md#対話入力で一つずつ実行する)も確認できます。
