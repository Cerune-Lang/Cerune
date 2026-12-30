# 束縛で `infer` を省略する

[English](infer-omission.en.md)

## どこで省略できるか

[構文プロファイルの比較表](syntax-profile.ja.md) で、`let` と `infer` を組み合わせた四通りの宣言を確認できます。例えば `Cerune.toml` の `[syntax]` で `let = "required"` と `infer = "forbidden"` を選ぶと、次の例のように `let` を付けて `infer` を省けます。

`value: = 1;` と `value: infer = 1;` は、どちらも初期値の `1` から型を決めます。`:` が新しい名前の宣言を示します。すでに宣言した変数に値を代入するときは `value = 2;` と書きます。

```cerune
let mut value: = 1;
value = 2;
print(value);
```

[例を実行する](../../examples/formatting/infer.ceru)と、数値や配列の型、コピー後の代入、短絡評価の結果を確認できます。次の表には、文法上使える書き方を示します。

| 場所 | 書き方 | 型を決める手掛かり |
| --- | --- | --- |
| 通常の束縛（トップレベル・関数・ブロック） | `let mut value: = 1;` | 初期値。先頭の `let` は任意で、再代入する変数に `mut` を付ける |
| タプルから取り出す宣言 | `(a, (_, b)): = (1, (false, 2));` | タプル全体の型を初期値から決める。`infer` を書けるのは一番外側の `)` に続く `:` の後だけ |
| `for` の初期化 | `for (mut i: = 0; i < 3; i = i + 1) {}` | 初期値の `0`。更新節の `i = i + 1` は既存の変数への代入 |
| [配列の反復](array-iteration.ja.md) | `for (i:, value: in values) {}` | 添字は `i64`。要素は配列の要素型。v0.13.0 ではそれぞれの `infer` を省略できる |
| 定数・引数・戻り値・フィールド | `fn twice(value: i64) -> i64 { return value * 2; }` | 宣言に型を明記する |

[`binding-else`](error-handling.ja.md) の `E::A { x: n } = v else { return; };` では、`x: n` はフィールド `x` の値を名前 `n` で取り出す指定です。ここでは `syntax.let` が文の先頭に効き、`x: n` はどの `syntax.infer` 設定でも同じです。

`:` の後の `=` は初期値の始まりを示します。配列の反復では `,` が添字の宣言の終わり、`in` が要素の宣言の終わりを示します。`for (i: i64, value: in readings)` や `for (i:, value: u8 in readings)` のように片方だけに型を書くこともできます。v0.12.0 では添字・要素ともに型名か `infer` を書きます。

`for (value: = in readings)` と書くと、`=` の直後に初期値の式が必要なため構文エラーになります。`for (value in readings)` は宣言に必要な `:` が足りません。

## 型とソース位置をたどる

パーサーは `infer` を書いた場合も省いた場合も `TypeSpec::Infer` を返します。省略形の後に続く記号や `in` は初期化や反復を読むときに使います。例えば `for (i:, v: in a)` では `i:` と `v:` がそれぞれの宣言の範囲です。型の解決から HIR・MIR・SSA・VM・各コード生成先まで、既存の推論と反復の規則を使います。

- `emit-sources` で元の表記を、`emit-ir` で解決後の型と式の番号を確認できます。整数の既定型、数値の接尾辞、複合値、評価順、短絡、コピー、再代入の可否、型エラーはどちらの表記でも同じです。
- 単独の [`cerune fmt`](formatting.ja.md) では、`--infer show` で `value: infer = 1;`、`--infer hide` で `value: = 1;` に整えます。既定の `--infer preserve` は元の表記を保ちます。`--let` は先頭の `let` に効きます。型名を明記した `value: i64 = 1;` はどの `--infer` 設定でも同じです。
- 整形によって文字数が変わると、エラーが指すバイト位置も変わります。各ソースをコンパイルして得た `NodeId` と `Span` から、実際に停止した式を確認します。

## 検証方法

次の試験で、表記を変えたときの診断と実行結果を確認します。

1. [プロジェクトの試験](../../tests/modules/project_let.rs)では、タプル、`for` の初期化、配列の添字と要素のうち一か所だけ表記を変えます。`infer = "required"` なら `:`、`"forbidden"` なら `infer` を指すことを確かめます。設定に合うプログラムでは、変数名 `infer` をそのまま使って `5` を表示できます。
2. [整形テスト](../../src/format/tests.rs)では空白で各宣言の開始・終了位置をそろえ、AST と IR 全体の一致を確認します。[配列の反復テスト](../../tests/array_iteration.rs)ではそれぞれの表記で実際に停止した式とそれまでの出力を照合します。
3. [実行例](../../examples/formatting/infer.ceru)の省略形、明示形、整形結果を [共通の試験例](../../tests/formatting/routes.rs) として使い、HIR・MIR・SSA・VM・C・LLVM・QBE・WAT・ASM・Object の 10 経路で比較します。省略できない位置と型エラー、停止理由と直前までの出力、診断位置、コメントの保持、同じ設定で 2 回整形した結果の一致も確かめます。

## 条件で初期値を選ぶ

[#105](https://github.com/Cerune-Lang/Cerune/issues/105) の [`else if` 文](../../examples/else_if.ceru)に加え、v0.13.0 では [`if` 式](../../examples/value_selection.ceru)を初期値に使えます。`count: = if ready { 1u8 } else { 0 };` は `count: infer =` と書いた場合と同じく、最初の選択肢の `1u8` から `count` と `0` の型を `u8` に決めます。

条件式には文と同じ `if` と `else if` を使うため、条件を上から順に読むと、どの値を選ぶかが分かります。候補の `?:` を使うと、式が重なったときの結び付きを新しく覚える必要があります。今の書き方では、式の末尾の `?` は失敗を呼出し元へ返す箇所を示します。

例えば `if ready { 1 } else { 2u8 }` を単独で使うと、先頭の `1` は `i64` になり、`2u8` で型の違いが分かります。タプルの中でも同じです。`count: u8 = if ready { 1 } else { 2u8 };` と書けば、両方を `u8` として検査します。
