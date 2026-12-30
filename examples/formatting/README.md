# ブロックと宣言の書き方を変えてみる

[English](README.en.md)

v0.14.0 の `cerune` を使い、リポジトリのルートから試します。整形結果を保存する例では、出力先の `target` ディレクトリを用意し、`-o` に新しいファイル名を指定します。

## 字下げで書いた例を波括弧に変える

[blocks.ceru](blocks.ceru) は空席が 0、2、5 席のバスを順に調べ、グループ全員が乗れる最初のバスの添字を返します。関数 `bus`、`for`、`while`、`if` と `else` の本体を字下げで書いています。

```sh
cerune run examples/formatting/blocks.ceru
cerune fmt examples/formatting/blocks.ceru --blocks braces -o target/buses.ceru
cerune run target/buses.ceru
cerune fmt target/buses.ceru --blocks braces --check
cerune fmt target/buses.ceru --blocks indent
```

1 人なら添字 1 のバス、3 人と 5 人なら添字 2 のバスに乗れます。7 人が乗れるバスはないので、どちらのファイルでも次の順に表示されます。

```text
1
2
2
wait
```

`--check` の終了コードは 0 です。最後のコマンドは、もう一度字下げにした結果を表示します。`for (index:, free: in borrow seats):` では、丸括弧の中の二つの `:` が宣言の一部で、最後の `:` が本体の始まりです。[波括弧と字下げを選べる箇所](../../docs/design/syntax-profile.ja.md#波括弧と字下げを選ぶ)も参照してください。

## 宣言の let を省く

[bindings.ceru](bindings.ceru) は、変数の宣言、`for` の初期化、配列の反復に `let` を付けた例です。先頭の `let` を省いても、宣言の `:` と、値を変更できることを示す `mut` は残ります。

```sh
cerune run examples/formatting/bindings.ceru
cerune fmt examples/formatting/bindings.ceru --let hide -o target/bindings.ceru
cerune run target/bindings.ceru
cerune fmt target/bindings.ceru --let hide --check
```

両方の実行結果は同じです。

```text
6
2
5
[9, 4]
[2, 4]
false
```

| 選択 | 動作 |
| --- | --- |
| `--let preserve`（既定） | 各宣言の `let` の有無を保つ |
| `--let show` / `hide` | 宣言の先頭に `let` を付けるか省く。`let` という変数名はそのまま |
| `--infer preserve` / `show` / `hide` | 型推論を表す `infer` を保つ、付ける、省く |
| `--blocks preserve` / `braces` / `indent` | ブロックごとの書き方を保つ、波括弧にそろえる、字下げにそろえる |
| 保存指定なし | 整形結果を標準出力へ表示 |
| `--check` | 整形済みなら終了コード 0、変更が必要なら 1。入力ファイルはそのまま |
| `--write` / `-o <file>` | 入力に上書きするか、指定した名前で保存する |

整形するときは入力ファイルの構文を読み、コメントや文字列の内容を保ちます。整形結果をコンパイルすると、診断は整形後のファイルの位置を示します。[コメントの位置と保存方法](../../docs/design/formatting.ja.md)も確認できます。

## コメントを保つ

[comments.ceru](comments.ceru) はカードを配る例です。入れ子の説明と割り算の途中の注記を残したまま整形します。実行すると `4` と、文字列に書いた `/* text */` が表示されます。

```sh
cerune fmt examples/formatting/comments.ceru
cerune run examples/formatting/comments.ceru
```

## inferを省略する

[infer.ceru](infer.ceru) は、通常の束縛と `for` の初期化に `value: = expression;` を使います。`for (let i:, let mut value: in saved)` と書くと、添字は `i64`、この例の要素は `u8` になります。コピーした要素に 1 を足しても、次のループで `borrow saved[1..2]` から読む値は元の `4` です。後半では `u64`、小数、文字列、短絡評価も試します。

```sh
cerune run examples/formatting/infer.ceru
cerune fmt examples/formatting/infer.ceru --let show --infer show -o target/infer.ceru
cerune run target/infer.ceru
cerune emit-ir target/infer.ceru
```

両方の実行結果は次のとおりです。IRには省略前と同じ解決型が表示されます。

```text
6
[9, 4]
[2, 4]
0
3
1
5
4
18446744073709551615
1.5
日本語
false
```

v0.12.0 で試す場合は、添字と要素に `let i: infer, let mut value: infer in saved`、次のループでは `value: infer in borrow saved[1..2]` と書きます。`fmt --let` は先頭の `let` を整え、`infer` の表記を保ちます。[設計](../../docs/design/infer-omission.ja.md)で、省略できる場所と出力から元の式をたどる方法を確認できます。
