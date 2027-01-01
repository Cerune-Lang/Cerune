# 入出庫 6 件を集計する

[English](README.en.md) · [作例一覧](../README.md) · [呼出し順と配列の使用量](../../docs/design/inventory-paradigms.ja.md)

11 番と 12 番の倉庫はどちらも在庫の増減が 0 です。出庫があったのはどちらでしょうか。v0.14.0 開発版で、リポジトリの先頭から[ループの例](loop.ceru)を実行します。

```sh
cerune run examples/inventory/loop.ceru
```

記録のある倉庫では、[出力](expected/inventory.stdout)の右端に件数と増減の合計が並びます。11 番は `None{}` で記録が 0 件です。12 番は `Some{value: (2, 0)}` です。[元の記録](stock.ceru)をたどると、3 件目に 2 個入庫し、5 件目に 2 個出庫しています。

次は 10 番の 3 件がどこで合計に加わるかを比べてみましょう。+4、−3、+8 の順に足すと、合計は 4、1、9 と変わります。

| ファイル | 読みどころ |
| --- | --- |
| [loop.ceru](loop.ceru) | `if` の中で `stock::record(total, row.change)` に現在の集計を渡す |
| [receiver.ceru](receiver.ceru) | 同じ呼出しを `total.stock::record(row.change)` と書く |
| [fold.ceru](fold.ceru) | `fold` に渡した `step` が各行を読み、次の行に渡す集計を返す |
| [columns.ceru](columns.ceru) | 倉庫番号が一致したときに、同じ添字で増減の列を読む |
| [filter.ceru](filter.ceru) | `filter` が 6 件すべてを調べた後、選んだ 3 件を足す |

[5 本のアプリ](Cerune.toml)を HIR・MIR・SSA・VM で実行し、[20 通りの試験](Cerune.test.toml)で同じ 4 行が出ることを確認できます。

```sh
cerune project test --manifest examples/inventory/Cerune.toml --tests examples/inventory/Cerune.test.toml --allow-read examples/inventory
```

[辞書を使う例](../inventory_map.ceru)は登録時に合計を更新します。最初に表示する `[10, 4, 12]` は倉庫番号が初めて現れた順です。
