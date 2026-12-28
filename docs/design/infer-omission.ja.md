# 束縛で `infer` を省略する

[English](infer-omission.en.md)

## どこで省略できるか

[構文プロファイルの比較表](syntax-profile.ja.md)で、`let` と `infer` を組み合わせた四通りの宣言を確認できます。開発版の `[syntax].let` は先頭の `let` だけを検査します。

`value: = 1;` と `value: infer = 1;` は、どちらも初期値の `1` から型を決めます。`:` が新しい名前の宣言を示します。すでに宣言した変数に値を代入するときは `value = 2;` と書きます。

```cerune
let mut value: = 1;
value = 2;
print(value);
```

[例を実行する](../../examples/formatting/infer.ceru)と、数値や配列の型、コピー後の代入、短絡評価の結果を確認できます。

| 場所 | 書き方 | 型を決める手掛かり |
| --- | --- | --- |
| 通常の束縛（トップレベル・関数・ブロック） | `let mut value: = 1;` | 初期値。先頭の `let` は任意で、再代入する変数に `mut` を付ける |
| `for` の初期化 | `for (mut i: = 0; i < 3; i = i + 1) {}` | 初期値の `0`。更新節の `i = i + 1` は既存の変数への代入 |
| [配列の反復](array-iteration.ja.md) | `for (i:, value: in values) {}` | 添字は `i64`。要素は配列の要素型。開発版ではそれぞれの `infer` を省略できる |
| 定数・引数・戻り値・フィールド | `fn twice(value: i64) -> i64 { return value * 2; }` | 宣言に型を明記する |

`:` の後の `=` は初期値の始まりを示します。配列の反復では `,` が添字の宣言の終わり、`in` が要素の宣言の終わりを示します。`for (i: i64, value: in readings)` や `for (i:, value: u8 in readings)` のように片方だけに型を書くこともできます。v0.12.0 では添字・要素ともに型名か `infer` を書きます。

`for (value: = in readings)` と書くと、`=` の直後に初期値の式が必要なため構文エラーになります。`for (value in readings)` は宣言に必要な `:` が足りません。

## 型とソース位置をたどる

パーサーは `infer` を書いた場合も省いた場合も `TypeSpec::Infer` を返します。省略形の後に続く記号や `in` は初期化や反復を読むときに使います。例えば `for (i:, v: in a)` では `i:` と `v:` がそれぞれの宣言の範囲です。型の解決から HIR・MIR・SSA・VM・各コード生成先まで、既存の推論と反復の規則を使います。

- `emit-sources` で元の表記を、`emit-ir` で解決後の型と式の番号を確認できます。整数の既定型、数値の接尾辞、複合値、評価順、短絡、コピー、再代入の可否、型エラーはどちらの表記でも同じです。
- [`fmt --let`](formatting.ja.md) は束縛の先頭にある `let` の有無を調整し、`infer` の表記を保ちます。`--infer` と推論した型の書き戻しは未実装です。
- 整形によって文字数が変わると、エラーが指すバイト位置も変わります。各ソースをコンパイルして得た NodeId と Span から、実際に停止した式を確認します。

## 検証方法

1. [整形テスト](../../src/format/tests.rs)では空白で各束縛の開始・終了位置を揃えて AST と IR 全体の一致を確認します。[配列の反復テスト](../../tests/array_iteration.rs)ではそれぞれの表記で実際に停止した式とそれまでの出力を照合します。
2. [実行例](../../examples/formatting/infer.ceru)で省略形、明示形、各整形方針を HIR・MIR・SSA・VM・C・LLVM・QBE・WAT・ASM・Object で比較します。
3. 省略できない位置と型エラー、停止理由と直前までの出力、元のソースと整形後の診断位置、コメントの保持、同じ設定で2回整形した結果の一致を確かめます。

## 条件で初期値を選ぶ

[#105](https://github.com/Cerune-Lang/Cerune/issues/105) の [`else if` 文](../../examples/else_if.ceru)に加え、開発版では [`if` 式](../../examples/value_selection.ceru)を初期値に使えます。`count: = if ready { 1u8 } else { 0 };` は `count: infer =` と書いた場合と同じく、最初の選択肢の `1u8` から `count` と `0` の型を `u8` に決めます。
