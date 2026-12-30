# optional letと整形

[English](README.en.md)

[bindings.ceru](bindings.ceru)は、通常の宣言・for初期化・配列反復に`let`を付けた例です。型・`mut`・評価順・短絡・配列コピーの意味は従来と同じです。`:`は必須です。

リポジトリのルートから試します。

```sh
cargo run --quiet -- run examples/formatting/bindings.ceru
cargo run --quiet -- fmt examples/formatting/bindings.ceru --let hide -o target/bindings.ceru
cargo run --quiet -- run target/bindings.ceru
cargo run --quiet -- fmt target/bindings.ceru --let hide --check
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
| `--let preserve`（既定） | 元のlet有無を保持 |
| `--let show` / `hide` | 宣言のletを追加／除去。識別子のletは保持 |
| `--infer preserve` / `show` / `hide` | 開発版では型推論の語を保持／追加／省略。型名と変数名は保持 |
| 保存指定なし | 整形結果を標準出力へ表示 |
| `--check` | 変更が必要なら終了1。ファイルを変更しない |
| `--write` / `-o <file>` | 入力を置換／別ファイルへ保存。併用不可 |

コメントとリテラルを保持し、import先の読込み・実行はしません。整形後はそのソースに対応した位置情報でコンパイルされます。[契約と制限](../../docs/design/formatting.ja.md)を参照してください。

## inferを省略する

[comments.ceru](comments.ceru) はカードを配る例です。入れ子の説明と割り算の途中の注記を残したまま整形します。実行すると `4` と、文字列に書いた `/* text */` が表示されます。

```sh
cargo run --quiet -- fmt examples/formatting/comments.ceru
cargo run --quiet -- run examples/formatting/comments.ceru
```

[infer.ceru](infer.ceru) は、通常の束縛と `for` の初期化に `value: = expression;` を使います。開発版では `for (let i:, let mut value: in saved)` と書くと、添字は `i64`、この例の要素は `u8` になります。コピーした要素に 1 を足しても、次のループで `borrow saved[1..2]` から読む値は元の `4` です。後半では `u64`、小数、文字列、短絡評価も試します。

```sh
cargo run --quiet -- run examples/formatting/infer.ceru
cargo run --quiet -- fmt examples/formatting/infer.ceru --let show --infer show -o target/infer.ceru
cargo run --quiet -- run target/infer.ceru
cargo run --quiet -- emit-ir target/infer.ceru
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
