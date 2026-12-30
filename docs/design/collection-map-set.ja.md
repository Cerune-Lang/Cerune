# 在庫の記録を辞書と集合で調べる

[English](collection-map-set.en.md) · [標準ライブラリ](standard-library.ja.md) · [配列の範囲を渡す](slice-parameters.ja.md)

**v0.14.0 開発版**　11 番の倉庫には入出庫の記録がありません。12 番には 2 個入庫して 2 個出庫した記録があります。どちらも増減は 0 です。[在庫の例](../../examples/inventory_map.ceru)で、記録の有無と集計値を調べてみましょう。

```sh
cerune run examples/inventory_map.ceru
```

```text
[10, 4, 12]
(10, true, Some{value: (3, 9)})
(11, false, None{})
(12, true, Some{value: (2, 0)})
```

1 行目は集合に登録した倉庫番号です。入出庫の順は `10, 4, 12, 10, 12, 10` なので、最初に出てきた順に 3 件残ります。続く各行には、倉庫番号、集合にその番号があるか、辞書から引いた `(件数, 増減の合計)` を表示します。記録が 1 件もなければ辞書から `None` が返ります。

## 使いたい値に合わせて選ぶ

```cerune
import "std:collections::map" as dict;
import "std:collections::set" as set;

stock: dict::Map<u64, (i64, i64)> = dict::empty::<u64, (i64, i64)>();
seen: set::Set<u64> = set::empty::<u64>();
print(dict::get(borrow stock, 11u64));
print(set::contains(borrow seen, 11u64));
```

| 操作 | [辞書 `Map<K, V>`](../../src/standard/collections_map.ceru) | [集合 `Set<T>`](../../src/standard/collections_set.ceru) |
| --- | --- | --- |
| 調べる | `dict::get(borrow stock, id)` は `Option<V>`。`dict::position(borrow stock, id)` は範囲の先頭を 0 とする `Option<i64>` | `set::contains(borrow seen, id)` は `bool` |
| 登録する | `dict::try_insert(borrow stock, id, totals, limit)` | `set::try_insert(borrow seen, id, limit)` |
| 取り除く | `dict::remove(borrow stock, id)` | `set::remove(borrow seen, id)` |
| 受け取った配列を検査する | `dict::is_valid(borrow stock)` | `set::is_valid(borrow seen)` |

`try_insert` は成功すると更新後の値を `Ok` に入れて返します。`remove` は指定したキーを取り除いた結果を直接返します。どちらも元の配列はそのままです。値に配列を含む場合も、更新後の配列や `get` の戻り値を編集して元の記録を保てます。

## 同じ番号をもう一度登録するとき

`limit` は登録できるキーの数を表す `i64` です。`[10, 4, 12]` に対して上限を 3 にすると、10 番の集計値は先頭で更新でき、集合の並びもそのままです。4 番を削除してから登録し直せば `[10, 12, 4]` になります。未登録の番号を削除した結果は元と同じ内容です。

`try_insert` は次の順に判定します。`Err` の中には [`std:collections` の `InsertError`](../../src/standard/collections.ceru) が入ります。

| 条件 | 結果 |
| --- | --- |
| `limit` が現在の件数より小さい（負数を含む） | `InvalidLimit` |
| `key != key` が成立する。浮動小数点数の `NaN` など | `InvalidKey` |
| `==` で一致するキーがある | 最初のキーと位置を保つ。辞書では値を更新する |
| 新しいキーを入れると上限を超える | `Full` |
| それ以外 | 末尾に追加する |

在庫の例で `collect(3)` を `collect(2)` に替えると、3 種類目の 12 番で `?` が `Err` を呼び出し元に返し、`main` は `Full{}` と表示します。呼び出し側で `match` を使えば、元の値を調べて上限を変更し、もう一度登録できます。

## 配列をそのまま使うときの注意点

辞書は `[Entry<K, V>]`、集合は `[T]` の型別名です。`Entry` は `key` と `value` の二つのフィールドを持ちます。`for` は先頭から順に読み、配列どうしの `==` は並び順も比較します。

- キーは `==` で比較します。`-0.0` と `0.0` は同じキーで、最初に登録した符号が残ります。文字列は UTF-8 のバイト列で比べます。
- `empty` から始めて上の関数で更新するとキーの一意性を保てます。外部の配列を取り込むときや直接キーを書き換えたときは、使う範囲を一度 `is_valid` に渡してください。重複や自分自身と一致しないキーがあれば `false`、空の範囲なら `true` です。
- 例えば `ids: [i64; 2] = [3, 3];` を渡すと、`set::is_valid(borrow ids)` は `false` です。型推論で `ids: = [3, 3];` と書いた場合は、`set::is_valid::<i64>(borrow ids)` のように型引数を指定します。
- 開発版は先頭からキーを探します。1 回の検索で最大 `n` 件を比較し、`is_valid` は最大 `n(n+1)/2` 件を比較します。更新時には結果の配列をコピーします。入力が整列済みなら、[二分探索の例](../../examples/lookup_field.ceru)とも比べてみてください。

`n` 件のキーと値が固定長なら、`empty` にかかる時間と領域は一定です。検索にかかる時間は最大で件数に比例します。登録と削除は検索に加え、結果の件数に応じたコピーと領域が必要です。削除には [`without_at(borrow items, index)`](../../src/standard/collections.ceru) を使います。範囲の先頭を 0 として指定の位置を除き、添字が範囲外なら全件をコピーします。文字列の比較や入れ子の配列のコピーでは、要素の中身の長さも処理時間に影響します。

## 実行中に確保する領域

```sh
cerune emit-sources examples/inventory_map.ceru
cerune emit-ir examples/inventory_map.ceru
cerune run examples/inventory_map.ceru --array-heap-limit 0
```

最初のコマンドで同梱の関数本文を、次のコマンドで `array.allocate-elements` と要素のバイト数を確認できます。最後のコマンドは、最初の 1 件を保存する領域を確保できず、`std:collections::map` の `array_append` で `allocation-limit-exceeded` を報告して停止します。キーの件数が上限に達したときは、呼び出し元が `Full` を受け取って処理を続けられます。

[標準モジュールの試験](../../tests/modules/collection_map_set.rs)で HIR・MIR・SSA・VM と保存した IR・VM を照合します。[生成物の試験](../../tests/dynamic_arrays.rs)では、C・LLVM・QBE・WAT・アセンブリ・自前オブジェクトの実行結果を比べます。上限を 2 件にしたときの `Full` と、配列に使える容量が 0 バイトのときの停止位置も照合します。

[配列と比較した計測例](../../experiments/timing/README.md#在庫の記録を追加して倉庫番号で引く)には、同じ 6 件を倉庫番号順に登録し、4 件の検索にかかった時間と、処理を終えるのに必要な配列のバイト数を記録しています。
