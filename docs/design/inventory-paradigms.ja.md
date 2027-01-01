# 同じ 6 件の入出庫を 5 通りに集計する

[English](inventory-paradigms.en.md) · [辞書と集合](collection-map-set.ja.md) · [配列の変換と集計](collection-transform.ja.md) · [ロードマップ](language-roadmap.ja.md)

**v0.14.0 開発版**　11 番と 12 番の倉庫で、在庫の増減がともに 0 でした。入出庫の記録があるのはどちらでしょうか。[共通の入力](../../examples/inventory/stock.ceru)を受け取った順に見てみましょう。正の数は入庫、負の数は出庫です。

| 記録の順番 | 1 | 2 | 3 | 4 | 5 | 6 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 倉庫番号 `IDS` | 10 | 4 | 12 | 10 | 12 | 10 |
| 増減 `CHANGES` | +4 | +1 | +2 | −3 | −2 | +8 |

11 番の記録は 0 件です。12 番では 3 件目と 5 件目の増減が打ち消し合います。そこで、`Total` に記録の件数 `rows` と増減の合計 `net` を持たせ、`rows > 0` で記録の有無を判定します。

## 実行して答えを確かめる

Cerune のリポジトリの先頭で実行します。最初のコマンドはループで集計します。次のコマンドは [5 本のアプリ](../../examples/inventory/Cerune.toml)を HIR・MIR・SSA・VM で動かし、[試験の設定](../../examples/inventory/Cerune.test.toml)に従って 20 通りの出力を照合します。

```sh
cerune run examples/inventory/loop.ceru
cerune project test --manifest examples/inventory/Cerune.toml --tests examples/inventory/Cerune.test.toml --allow-read examples/inventory
```

[共通の期待出力](../../examples/inventory/expected/inventory.stdout)には、倉庫番号、記録の有無、`Some` に入れた `(件数, 合計)` または `None` が並びます。10 番は 4 − 3 + 8 = 9 です。

```text
(10, true, Some{value: (3, 9)})
(4, true, Some{value: (1, 1)})
(11, false, None{})
(12, true, Some{value: (2, 0)})
```

## どの行で加算するか

どの例も `u64` の倉庫番号を `==` で比較し、一致したときに `stock::record` で件数と合計を更新します。4 回の問い合わせで 6 行ずつ調べるので比較は 24 回、加算する行は合わせて 6 行です。

| 作例 | どこに処理を書くか | 10 番を集計する順番 |
| --- | --- | --- |
| [命令型のループ](../../examples/inventory/loop.ceru) | `for` の中の `if` で一致を調べ、`total = stock::record(total, row.change)` と更新する | 1、4、6 行目で合計が 4、1、9 になる |
| [値から始める呼出し](../../examples/inventory/receiver.ceru) | `total.stock::record(row.change)` と書く。`total` が第 1 引数、`row.change` が第 2 引数になる | ループと同じ行で同じ関数を呼ぶ |
| [関数を渡す `fold`](../../examples/inventory/fold.ceru) | `id` を保存した `step` に、ここまでの集計と次の行を渡す。番号が違う行では受け取った集計をそのまま返す | 6 回のうち 1、4、6 回目の `step` が加算する |
| [データ指向の 2 列](../../examples/inventory/columns.ceru) | `ids` の番号が一致したときだけ同じ添字の `changes[i]` を読む | 添字は 0 から数えるので 0、3、5 の増減を使う |
| [条件を指定する `filter`](../../examples/inventory/filter.ceru) | `at_warehouse` に選ぶ条件を書き、返ってきた行をループで集計する | 6 行すべての判定後に、選んだ 3 行を順に加算する |

オブジェクト指向で値に注目する書き方を試すには、ループと値から始める呼出しを見比べます。コンパイラは明記した `stock::record` を選び、引数を左から 1 回ずつ評価します。元の `total` に新しい件数と合計を反映するのは、関数が返した値を代入する時点です。

関数型の例では `step` の型が `fn(stock::Total, stock::Movement) -> stock::Total` です。合計だけを使うなら `fold` で次の行へ集計値を渡せます。選んだ行を後で表示するなら、`filter` に `fn(stock::Movement) -> bool` を渡し、その配列を使い回せます。選ぶ条件を宣言的に書き、足し方をループで指定した例です。

2 列の例は番号と増減をそれぞれ固定長配列に置きます。ほかの例の `ROWS` は、この 2 列から `const fn movement` がコンパイル時に作ります。実行時に毎回 6 行を調べる代わりに、登録時に集計を済ませる方法が[辞書の例](../../examples/inventory_map.ceru)です。[名前で行を引く例](../../examples/symbol_keys.ceru)と同様に `try_index_by` で元の各行を倉庫番号に対応させると、10 番には最後の行の +8 が残ります。3 件の合計 9 を保存するには、同じ番号に出会うたびに以前の値を取り出して加算します。

[回帰試験](../../tests/modules/inventory_paradigms.rs)では、辞書にも同じ 4 件を問い合わせ、最初に登場した番号の順 `[10, 4, 12]` と回答を確かめます。5 本の結果を保存した IR・VM でも照合します。

## 呼出し先と停止位置をたどる

```sh
cerune run-vm examples/inventory/fold.ceru --trace inventory-fold.jsonl
cerune emit-ir examples/inventory/fold.ceru
cerune emit-lir examples/inventory/fold.ceru --ssa --target x86_64-unknown-linux-gnu
cerune run-vm examples/inventory/fold.ceru --call-depth-limit 3
```

実行記録は新しいファイル名を指定します。最初の問い合わせである 10 番について、`row.warehouse == id` に対応する `branch` の `taken` は `true, false, false, true, false, true` の順です。`true` の直後の `call` が `record` を指します。IR で `fold` の `invoke` から保存していた `id` を受け取る関数をたどり、[LIR](lir-observation.ja.md) で `record` の関数番号と `Call` の `function_id` を照合できます。

`main` を 1 段目として、ループ、値からの呼出し、2 列の例は 2 段、`filter` は判定関数まで 3 段です。`fold` は `main → fold → step → record` の 4 段が必要です。最後のコマンドは最初の一致で `stock::record(total, row.change)` を呼ぶときに呼出し上限を超えて止まります。

## 動的配列へ何回コピーするか

```sh
cerune run-vm examples/inventory/fold.ceru --array-heap-limit 0
cerune run-vm examples/inventory/filter.ceru --array-heap-limit 96
cerune run-vm examples/inventory/filter.ceru --array-heap-limit 95
```

`filter` は 10 番の 3 行を保存します。1 行は `u64` と `i64` が各 8 バイトです。作業用の 3 行と戻り値の 3 行が同時に必要になるので、6 × 16 = 96 バイトを使います。95 バイトでは[標準モジュール](../../src/standard/collections_transform.ceru)の `return results` で `allocation-limit-exceeded` が起き、最初の集計を表示する前に止まります。

[計測プログラム](../../experiments/timing/inventory.rs)は、計時後に[配列操作を数える関数](../../experiments/timing/vm_array_cost.rs)で VM の命令列を複製し、配列操作の直後に元の式を表示する命令を挿入します。計測用の行を取り除いた出力をもう一度照合します。

| `filter` の 4 回の問い合わせ | 命令を実行した回数 | 内訳 |
| --- | ---: | --- |
| `array.initialize-next` | 12 | `array_try_push` で 3 + 1 + 0 + 2 行を入れ、`return results` で同じ 6 行をコピー |
| `array.reserve` | 5 | 10 番で 2 回、4 番で 1 回、11 番で 0 回、12 番で 2 回 |
| `array.allocate-elements` と `array.free-elements` | 各 8 | 作業用と戻り値で各 4 回。空配列を含む |

ここで数えたコピーは動的配列の要素を初期化する命令です。ほかの 4 本はこの命令が 0 回です。固定長配列の読取り、関数へ値で渡す引数、実行器内部のメモリ移動は集計の対象外です。`--array-heap-limit` は予約済みの空きも含め、同時に使う[動的配列の要素領域](owned-arrays.ja.md)をバイト単位で制限します。

## 表記を変えて出力と停止位置を確かめる

最初のコマンドで通常の試験を実行すると、表の設定 A と B で 5 本を確かめられます。次のコマンドは[構文プロファイル](syntax-profile.ja.md)の 5 項目をそれぞれ 3 通りから選び、3⁵ = 243 通りを試します。

```sh
cargo test --locked --test modules inventory_paradigms
cargo test --locked --release --test modules inventory_paradigms::all_inventory_profiles -- --ignored --exact --nocapture
```

| `[syntax]` の項目 | 設定 A | 設定 B | 元の表記を保つときの整形結果 |
| --- | --- | --- | --- |
| `let` | `required` | `forbidden` | `optional` は B と同じ |
| `infer` | `required` | `forbidden` | `optional` は B と同じ |
| `blocks` | `braces` | `indent` | `either` は A と同じ |
| `conditions` | `parenthesized` | `bare` | `either` は B と同じ |
| `function_bodies` | `block` | `expression` | `either` は A と同じ |

例えば `loop.ceru` の `rows: = stock::ROWS;` は `let` を省いているので、`optional` と `forbidden` で同じ行に整います。`let` を書き足して検査すると、`optional` はその行を受け入れ、`forbidden` は `let` の位置を指摘します。

各設定で元の 5 本と共通の `stock.ceru` を整形し、もう一度整形しても同じになることを確かめます。この例では各項目の表記は 2 種類です。通常の入力で 6 ファイルをひと組として数えると、Windows の release ビルドでは 2⁵ = 32 組の整形結果が得られました。表示される分布 `{1: 1, 2: 5, 4: 10, 8: 10, 16: 5, 32: 1}` の `4: 10` は、4 通りの設定で同じ内容になる組が 10 組あるという意味です。

同じ内容に整う設定もすべて実行します。HIR・MIR・SSA・VM の 4 通りに加え、元の SSA に 4 種類の最適化を一つずつ適用します。243 設定 × 5 本 × 8 通りで、次の入力ごとに 9,720 回、計 19,440 回の結果を照合します。

- 通常の入力では、倉庫 10、4、11、12 番の出力 4 行を確かめます。
- 12 番の増減を `9223372036854775807` と `1` に変えると、2 件目を加えたところで `i64` の上限を超えます。先に出力した 3 行、停止理由 `integer-overflow`、整形後の `stock.ceru` で停止した式 `total.net + change` の位置を照合します。

## コンパイルと実行の時間を測る

Windows x64、Ryzen 9 5950X、Rust 1.98.0 の最適化ビルドで、5 本の実行順を毎回変え、各 5 回の準備後に 10 回ずつ測りました。表は中央値です。コンパイルにはファイルの読取りから VM 命令の生成まで、実行には 4 行の出力文字列の作成までを含みます。

| 作例 | コンパイル (ms) | VM 実行 (ms) | 動的配列の最小上限 (バイト) |
| --- | ---: | ---: | ---: |
| `loop` | 1.491 | 0.255 | 0 |
| `receiver` | 1.527 | 0.248 | 0 |
| `fold` | 1.978 | 0.460 | 0 |
| `columns` | 1.508 | 0.246 | 0 |
| `filter` | 2.158 | 0.540 | 96 |

```powershell
cargo build --release --locked --lib -j1
$lib = @('--extern', 'cerune_lang=target/release/libcerune_lang.rlib', '-L', 'dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/inventory.rs -o target/inventory.exe
./target/inventory.exe
```

この表は 6 行を 4 回調べた実測例です。番号順の表から探す場合や何度も検索する場合には、[二分探索と辞書を比べた計測](../../experiments/timing/README.md#在庫の記録を追加して倉庫番号で引く)も参考になります。各倉庫の最新の記録を残す場合は、[1 件ずつ登録する方法と一括登録の比較](../../experiments/timing/README.md#一括登録の結果を-whitebase-で確かめる)を参照してください。

2 通りの表記でコンパイルの各段階と 8 通りの実行にかかる時間を測るには、[在庫の集計を段階ごとに計測する手順](../../experiments/timing/inventory_stages/README.md)を参照してください。
