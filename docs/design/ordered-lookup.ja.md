# キーと一致する範囲を二分探索で求める

[English](ordered-lookup.en.md) · [標準ライブラリ](standard-library.ja.md)

整数の列から同じ値を探すときは `equal_range`、レコードの名前などを比較関数で調べるときは `equal_range_by` を使います。どちらも `std:collections::ordered` の関数です。

## 同じ分に届いた荷物をまとめて探す

[配送の例](../../examples/ordered_lookup.ceru)は、到着時刻の「分」と重さを同じ順に記録します。どちらの配列も長さに定数 `COUNT` を使います。到着順に並んだ記録から、10 分に届いた荷物の重さを合計します。

```cerune
import "std:collections::ordered" as ordered;

const COUNT: i64 = 6;
minutes: [u16; COUNT] = [9, 10, 10, 10, 12, 14];
weights: [i64; COUNT] = [9, 4, 3, 8, 1, 2];
(first, end): = ordered::equal_range(borrow minutes, 10u16);
```

`equal_range` は昇順に並べた整数列を受け取ります。列の要素とキーの型は同じで、この例では `u16` です。戻り値は `(i64, i64)` で、`first` から `end` の直前までが一致します。件数は `end - first` です。

| 借りた範囲 | キー | 戻り値 | 読み方 |
|---|---|---|---|
| `minutes` | 10 | `(1, 4)` | `weights[1 .. 4]` の 4、3、8 を合計すると 15 kg |
| `minutes` | 11 | `(4, 4)` | 一致は 0 件。位置 4 に挿入すると昇順を保てる |
| `minutes[2 .. 5]` | 10 | `(0, 2)` | 借りた範囲の先頭が位置 0。元の列では位置 2 と 3 |
| `minutes[2 .. 2]` | 10 | `(0, 0)` | 空の列の挿入位置は 0 |

## 実行と比較の順序

```sh
cerune run examples/ordered_lookup.ceru --array-heap-limit 0 --call-depth-limit 2
```

```text
(1, 4)
15
(4, 4)
(0, 2)
```

[実装](../../src/standard/collections_ordered.ceru)は最初に [`lower_bound`](../../src/standard/collections.ceru) を呼んで、キー以上の最初の位置を求めます。次にその位置から末尾までを二分探索し、キーより大きい最初の位置を求めます。10 の例で比較する位置は順に 3、1、0 と 3、5、4 です。キーに 1 を足す必要がなく、`18446744073709551615u64` もそのまま比較できます。

2 回の探索はそれぞれ候補を半分に絞るため、長さ n の列で比較は合計 O(log(n + 1)) 回です。呼出し元があらかじめ列を昇順に並べておきます。固定長配列を借りるこの例では、配列ヒープの使用量は 0 バイトです。`equal_range` の実行中に `lower_bound` を呼ぶため、トップレベルからの呼出しに必要な深さは 2 です。

範囲を渡すときは開始、終了の順に評価し、範囲を検査してからキーを評価します。長さ 3 の列に `borrow a[1 .. 4]` を渡すと、この式の位置で `array-range-out-of-bounds` が記録されます。

## 入出庫を倉庫ごとに調べる

[在庫の例](../../examples/lookup_field.ceru)は、読点で区切った倉庫番号を順に調べます。`split::range` で読点の位置を探し、[整数読取り](integer-parsing.ja.md)に元の文字列とバイト位置を渡します。番号に一致した行だけを借りて入出庫を合計し、全行を順に調べた結果と比較します。

```sh
cerune run examples/lookup_field.ceru --array-heap-limit 0 --string-heap-limit 0
```

倉庫 11 は記録が 0 件です。倉庫 12 は入庫 2 個と出庫 2 個の記録があり、差引は同じ 0 個です。件数も返すので、この違いがわかります。`未定` と大きすぎる番号では、元の文字列のどこを読んだかを出力して次の番号へ進みます。

[探索の試験](../../tests/modules/ordered_lookup.rs)は、部分列とキーの組合せ 308 通りで両方の検索結果を照合します。[在庫の試験](../../tests/modules/field_lookup.rs)は保存した IR とバイトコードを読み戻し、合計、失敗位置、停止前の出力を確認します。

## 名前を指定してソースの行番号を探す

[名前で検索する例](../../examples/symbol_lookup.ceru)は、[並べ替えの例](../../examples/symbol_order.ceru)に出てくる 5 件を名前順に並べた配列から、`size` という名前が現れる行を探します。配列の各要素は名前と行番号を持つ `Symbol` です。行番号には `type Line = i64;` で別名を付けています。検索するときは名前の文字列だけを渡せます。

`equal_range_by<T, K>(borrow items: [T], key: K, compare: fn(T, K) -> i64) -> (i64, i64)` の `T` は要素の型、`K` はキーの型です。ここでは `T` が `Symbol`、`K` が `string` です。比較関数 `by_name` は要素から名前を取り出し、[`std:string::order` の `compare`](../../src/standard/string_order.ceru) で UTF-8 のバイト順に比べます。

```cerune
fn by_name(symbol: Symbol, key: string) -> i64 {
    return order::compare(symbol.name, key);
}

(first, end): = ordered::equal_range_by(borrow symbols, "size", fn by_name);
print((first, end));
for (symbol: Symbol in borrow symbols[first .. end]) {
    print(symbol.line);
}
print(ordered::equal_range_by(borrow symbols, "remove", fn by_name));
```

```sh
cerune run examples/symbol_lookup.ceru --array-heap-limit 0 --string-heap-limit 0 --call-depth-limit 3
```

```text
(3, 5)
3
10
(3, 3)
```

| 配列での位置 | 名前 | ソースの行番号 | `size` と比べた結果 |
| --- | --- | --- | --- |
| 0、1 | `add` | 7、12 | 負 |
| 2 | `append` | 11 | 負 |
| 3、4 | `size` | 3、10 | 0 |

比較結果が負なら要素がキーより前、0 なら一致、正なら後です。あるキーに対する判定が負、0、正の順になるように、あらかじめ配列を並べておきます。検索中は同じ組に対して同じ判定を返します。

`size` の検索では、位置 2、4、3 を調べて、結果が 0 以上になる最初の位置 3 を求めます。次に位置 3 からの範囲で位置 4 を調べます。最後の要素まで一致するので、終わりの位置は 5 です。同じ要素を両方の探索で比べることがあります。比較関数が途中で停止すると、その式の位置と停止するまでの出力が残ります。

`remove` は `append` と `size` の間に入るので、戻り値は `(3, 3)` です。空の範囲なら比較を行わず `(0, 0)` を返します。部分列を渡したときは `equal_range` と同様、借りた範囲の先頭が位置 0 です。

### 配列だけで何ができるか

名前の集合に `size` があるかを知りたいときは、名前順に並べた配列で `first < end` を確かめれば十分です。名前から行番号を引く辞書が欲しいときも、`symbols[first .. end]` を借りれば同じ名前の記録をすべて順に読めます。一覧を一度並べて何度も検索するのに向く方法です。途中に新しい名前を挿入するときは、後ろの記録をずらして順序を保ちます。

比較は合計 O(log(n + 1)) 回です。検索は配列を借り、比較ごとにその位置の要素とキーを値で渡します。この例では `equal_range_by`、`by_name`、`order::compare` と呼び出すので深さは 3 です。要素やキーの中に動的配列があると、その配列も値を渡すたびにコピーします。[コピーの試験](../../tests/modules/ordered_lookup.rs)では、行に `i64` が 2 個、キーに 1 個ある場合に、元の 24 バイト、検索に渡すキーの 8 バイト、比較に渡す 24 バイトの合計 56 バイトで 2 回の比較が完了します。
