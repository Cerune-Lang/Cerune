# 構文プロファイルでプロジェクトの表記をそろえる

[English](syntax-profile.en.md)

同じ初期値 `0` から型を `i64` に決め、変更できない変数 `x` を作る宣言を四通りに書けます。開発版では、プロジェクトの [`Cerune.toml`](project-core.ja.md#プロジェクトで使う-let-の表記を選ぶ) にある `[syntax]` で、先頭の `let` と型を推論する位置の `infer` をそれぞれ指定できます。

```toml
[syntax]
let = "required"
infer = "forbidden"
```

この設定に合うのは、次の表の 3 行目 `let x: = 0;` です。`required` はその語を付け、`forbidden` は省く指定です。`optional` はどちらの書き方も受け付けます。項目を省くと、その項目に `optional` が適用されます。

| 宣言 | 受け付ける `syntax.let` | 受け付ける `syntax.infer` |
| --- | --- | --- |
| `x: = 0;` | `optional`、`forbidden` | `optional`、`forbidden` |
| `x: infer = 0;` | `optional`、`forbidden` | `optional`、`required` |
| `let x: = 0;` | `optional`、`required` | `optional`、`forbidden` |
| `let x: infer = 0;` | `optional`、`required` | `optional`、`required` |

このように、[文法](../reference/language.ja.md#文法)で使える表記からプロジェクトで受け付けるものを選ぶ設定を**構文プロファイル**と呼びます。`let x: i64 = 0;` のように型名を書くと、`let` の指定だけが効きます。`for (let i:, let v: in a)` では、[添字と要素の型](infer-omission.ja.md)を両方とも推論し、各宣言に表の指定が効きます。

## どのファイルに適用するか

コマンドとファイルの所属から、表記の検査に使う設定が決まります。

| 操作 | 検査に使う設定 |
| --- | --- |
| 単独の `cerune run file.ceru` など | 近くに `Cerune.toml` があっても、文法で有効な表記を自由に組み合わせられる |
| `project check`、`project run`、`project build`、`project pack` | 指定したプロジェクトに属し、その操作で読み込むファイルに適用する |
| `pkg:` で取り込んだ依存先と、その中の相対 import | 利用側から読むときは四通りとも受け付ける。依存先の表記を検査するときは、そのパッケージの `Cerune.toml` を指定する |
| 同梱の標準モジュール | コンパイラが提供するソースをそのまま使う |

例えばアプリで `infer` を必須にして、ライブラリでは省くことができます。アプリの `project lsp` で依存先や仮想文書を開くと、単一文書の診断と整形が使われます。ライブラリの設定で修正案を受け取るには、ライブラリをプロジェクトとして開きます。

## どこで何を検査するか

1. [パーサー](../../src/parser.rs)は宣言の先頭と接頭辞の位置を `BindingSyntax` に記録します。型を推論する宣言では、`:` と明記した `infer` の位置も記録します。`let: i64 = 1;` の `let` は変数名です。接頭辞を付けると `let let: i64 = 1;` になります。
2. [ソースの読込み処理](../../src/modules.rs)が、[ファイルの所属](../../src/project/dependencies.rs)から設定を選びます。そのファイルの構文とモジュールの規則を確かめた後、最初の表記違反にファイル番号と位置を添えて報告します。検査やビルドの後もソースは元のままです。
3. 検査を通ったプログラムは共通の名前解決、型検査、Cerune IR の生成へ進みます。どの実行器やコード生成先を選んでも、変数の有効範囲、変更の可否、評価順、停止条件は言語の規則で決まります。

[整形と診断の手順](../reference/cli.ja.md#ソース整形)で書き方をそろえられます。`project lsp` は選んだターゲットから読むファイルを診断します。整形を依頼すると、プロジェクトのソースディレクトリ内では、ターゲットから未参照の文書にも設定を反映した編集案を返します。設定を変えたらサーバーを再起動します。

## 診断に合わせて直す

`[syntax]` の `let` と `infer` をどちらも `"required"` にして、`fn main() -> void` の本体に次の一行を置きます。単独の `cerune fmt src/main.ceru --check` は既定の `preserve` で試します。

| 本体の一行 | `project check` | 単独の `fmt --check` | 直す箇所 |
| --- | --- | --- | --- |
| `let x: = ;` | 構文エラー | 構文エラー | `=` の後に初期値を書く |
| `x: = 1;` | `x` に `let` の案内 | 整形済み | `--let show --infer show` で両方補う |
| `let x: = 1;` | `:` に `infer` の案内 | 整形済み | `--infer show` で `let x: infer = 1;` にする |
| `let x: i64 = true;` | 型エラー | 整形済み | 型と初期値を合わせる |
| `let x:infer=1;` | 成功 | 整形が必要 | `let x: infer = 1;` と空白を入れる |

ファイルごとに宣言を先頭から調べ、最初の違反を報告します。一つの宣言では `let` を先に確認します。`let` が必要なら宣言の先頭で `--let show` を、`let` を省く設定なら接頭辞の位置で `--let hide` を案内します。

`let x: = 1;` で `infer` が必須なら、コロンを指して次の修正方法を案内します。

```text
project requires 'infer' after ':' for an inferred type. Use cerune fmt <file> --infer show
```

`infer = "forbidden"` で `let x: infer = 1;` を検査すると、取り除く `infer` の 5 文字を指します。

```text
project forbids 'infer' for an inferred type. Use cerune fmt <file> --infer hide
```

## 同じ意味をどう確かめるか

```cerune
fn main() -> void {
    x: = 0; print(7); print(1 / x); print(99);
}
```

[プロジェクトの試験](../../tests/modules/project_let.rs)では、2 項目の設定 9 組に対し、冒頭の表の四つの宣言を一つずつ当てはめます。許可された表記では `7` を一度表示し、`print(99)` に到達する前に `1 / x` で `division-by-zero` が起きます。式の先頭は、表の上から順に 2 行目の 29、35、33、39 列目です。違反した表記では実行前に宣言の該当箇所が示され、標準出力は空です。

今後、同じ意味を表す書き方を増やすときも、先に例ごとの期待値を決めます。複数の経路が同じ誤りを含む可能性があるためです。

| 観点 | 確かめ方 |
| --- | --- |
| 文法・設定 | 有効な組合せ、混在、設定の省略、許可される表記と違反する表記を[プロジェクトの試験](../../tests/modules/project_let.rs)で確認する。文法違反、表記違反、型エラーをそれぞれ単独で起こす |
| 値と実行順 | 各表記で型、スコープ、可変性、引数の評価順、短絡、コピー後の値を確認する。[実行例](../../tests/formatting/routes.rs)を使い、各実行器と生成コードの結果を期待値と照合する |
| 停止と出自 | [停止前の出力と原因の式](../../tests/formatting/cli.rs)を調べる。ファイル番号・ノード・範囲は各原文に対応付ける。文字数が変わると、位置を含む生成物のバイト列も変わり得る |
| 整形 | [コメントとトークン](../../src/format/tests.rs)を確認し、同じ指定で二度整形して二回目の変更がゼロになることを確かめる |

[インデントでブロックを書く案](https://github.com/Cerune-Lang/Cerune/issues/306)は検討中です。新しい書き方の文法と意味を決めてから、プロジェクトで選べる項目を検討します。[条件式](https://github.com/Cerune-Lang/Cerune/issues/105)のように、どの式をいつ評価するかを決める機能は言語設計で扱います。
