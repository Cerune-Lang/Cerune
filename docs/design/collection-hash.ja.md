# ハッシュ表とキーの照合

[English](collection-hash.en.md) · [辞書と集合](collection-map-set.ja.md) · [名前付き積型の借用](borrowed-records.ja.md) · [実装](../../src/standard/collections_hash.ceru)

**v0.14.0 開発版**　ハッシュ表は、キーから検索を始める位置を計算し、そこからキーを比べて行を探します。たとえば、プログラムに出てくる名前から宣言を何度も引く場合に使えます。`import "std:collections::hash" as hash;` で読み込みます。

## 保存する値と検索方法

| 用途 | 作るとき | 読むとき |
| --- | --- | --- |
| 名前から宣言を引く辞書 `HashMap<K, V>` | `try_index_by(borrow rows, fn name_of, ops, limit)` が行からキーを求める | `get(borrow index, name)` は `Option<V>` を返す |
| 名前の重複を除いた集合 `HashSet<K>` | `try_collect(borrow uses, ops, limit)` が要素をキーとして登録する | `contains(borrow names, name)` は `bool`、`position(borrow names, name)` は登録位置を表す `Option<i64>` を返す |

辞書はキーの集合 `index.keys` と行の配列 `index.values` を持ちます。`index.keys.items[i]` と `index.values[i]` が同じ登録に対応します。重複するキーは最初の表現と位置を保ち、辞書の行は最後に読んだ行に更新します。`items` を順にたどると、ハッシュ値が衝突しても初出順で読めます。

## キーに必要な二つの関数

`hash::keys(fn h, fn same)` は、`fn(K) -> u64` と `fn(K, K) -> bool` を `KeyOps<K>` にまとめます。表がその組を保存するので、登録と検索で同じ関数を呼びます。たとえば倉庫番号を 10 で割った余りが同じなら同じグループとするとき、`same` は余りを比べ、`h` も余りを返せます。

- `same` はキーを自分自身と比べたときに真を返し、引数の順を入れ替えても同じ答えになり、等しさが推移するように定義します。
- 等しいキーには同じハッシュ値が必要です。異なるキーが同じハッシュ値を取るときは、`same` を呼び、どのキーかを確認します。表を使う間、同じ入力には同じ判定とハッシュ値を返す関数を渡します。
- `hash::string_keys()` は UTF-8 の全バイトを先頭から読み、32 ビットの FNV-1a の結果を `u64` に広げます。文字列の `==` で照合するため、途中の NUL や、同じ文字に見えてもバイト列が異なる表記をそのまま扱えます。

## 宣言と参照の照合

[宣言を探す例](../../examples/symbol_index.ceru)は `add`、`size`、`add` の順に三つの宣言を読みます。`res` は `std:result`、`col` は `std:collections` の別名です。`name_of` は宣言の `name` を返します。

```cerune
res::Result::<hash::HashMap<string, Declaration>, col::InsertError>::Ok { value: index } = hash::try_index_by(borrow rows, fn name_of, hash::string_keys(), 2) else {
    print("index failed");
    return;
};
print(index.keys.items);
print(hash::get(borrow index, "add"));
print(hash::get(borrow index, "unused"));
```

```sh
cerune run examples/symbol_index.ceru
```

```text
["add", "size"]
Some{value: {name: "add", line: 12}}
None{}
unused
```

`add` は先頭のまま、行番号が 7 から 12 に更新されました。`unused` の検索結果は `None` です。最後に、参照された名前を集合に集め、辞書に登録されていない `unused` だけを表示します。

## 評価順と失敗

1. `limit` は登録できる異なるキーの数です。負なら直ちに `Err{error: InvalidLimit{}}` を返します。入力が空で上限が 0 以上なら空の表ができます。
2. 入力を先頭から読みます。辞書は各行で `key_of` を 1 回呼び、集合はその要素を使います。次に `same(key, key)` が偽なら `Err{error: InvalidKey{}}` を返します。たとえば `f64` の通常の `==` で NaN を比べた場合です。
3. 最初の有効なキーで、入力件数と上限の小さい方を `c` として、`2 * c` 個の検索用の枠を用意します。各枠は空きを示す `-1` または `items` の添字を持ちます。枠があれば `h(key)` を 1 回呼び、枠数で割った余りから調べます。異なるキーがあれば次の枠へ、末尾の次は先頭へ進みます。
4. 一致すれば重複として扱います。新たなキーが上限を超える場合は `Err{error: Full{}}` を返します。上限 0 では最初のキーの自己比較まで行い、ハッシュ値を求める前に `Full` になります。

三つのエラーは `std:collections` の `InsertError` です。途中まで作った表は破棄し、入力はそのまま残ります。関数呼び出しやメモリ確保で実行が停止した場合は、その式の位置と、それまでに出力した内容を確認できます。

## 検索時間と配列の容量

`n` 行、登録したキー `k` 個、キーの計算・比較や値のコピーをそれぞれ一定時間とすると、枠の初期化は `O(c)`、使う配列の容量は `O(c)` です。開始位置が均等に散らばれば 1 回の検索は平均 `O(1)`、一括登録は平均 `O(c + n)` です。全件が同じ枠から始まる場合は検索が `O(k + 1)`、登録が `O(c + n × (k + 1))` になります。文字列では長さ、配列を含む値ではコピーする要素数も時間に影響します。

`borrow index` で検索すると表の配列を借りて読めます。`get` で見つけた行は値として受け取ります。少数のキーや追加・削除の多い用途には[配列を先頭から探す辞書と集合](collection-map-set.ja.md)も使えます。[倉庫の計測例](../../experiments/timing/README.md#倉庫の記録を-4-周引く)で、件数と衝突による違いを比べられます。

## 登録済みのキーの検査

配列から自分で表を組み立てたときは、`is_valid_set(borrow names)` または `is_valid_map(borrow index)` で、枠数と添字、各キーから元の行を探せること、重複の有無、辞書の行数を調べられます。登録済みのキー同士も比べるため、検査は `O(c + k²)` です。検査する範囲は表に保存されたキーです。新しい入力にも等しさの規則が成り立つことは、関数の作成時に確かめます。

[検査例](../../tests/modules/collection_hash.rs)では、奇数同士、偶数同士を等しいと定義し、ハッシュ値には元の数をそのまま使います。4 枠のうち、`1` と `3` はそれぞれ枠 1 と枠 3 に入ります。両方とも自分の枠から見つかりますが、等しいキーが 2 件あるため、`is_valid_set` は `false` を返します。ハッシュ値にも 2 で割った余りを使えば、二つ目の奇数を登録するときに最初の奇数が見つかります。
