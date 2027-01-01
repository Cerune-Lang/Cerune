# 名前付き積型の借用

[English](borrowed-records.en.md) · [配列の範囲を借りる](slice-parameters.ja.md) · [ハッシュ表](collection-hash.ja.md)

**v0.14.0 開発版**　名前と測定値の配列を一つにまとめた `Batch<T>` を考えます。件数や先頭の値を調べるたびに全件を複製すると、読みたい量に比べて多くのメモリを使います。引数の宣言と呼び出しの両方に `borrow` と書くと、関数は呼び出し元の配列をそのまま読めます。読み取れる期間はその呼び出しが終わるまでです。

## 引数と戻り値

[測定記録の例](../../examples/borrowed_record.ceru)には、次の三つの関数があります。

```cerune
type Batch<T> {
    name: string,
    readings: [T],
}

type Report<T> {
    batch: Batch<T>,
}

fn first<T>(borrow batch: Batch<T>) -> T {
    return batch.readings[0];
}

fn count<T>(borrow report: Report<T>) -> i64 {
    return array_len(report.batch.readings);
}

fn snapshot<T>(borrow batch: Batch<T>) -> Batch<T> {
    return batch;
}
```

| 呼び出し | 呼び出し中に読むもの | 戻り値 |
| --- | --- | --- |
| `count(borrow report)` | 記録の中にある配列の長さ | 件数 |
| `first(borrow report.batch)` | 指定した回の先頭の測定値 | 先頭の要素の値 |
| `snapshot(borrow report.batch)` | 指定した回の名前と全測定値 | 配列を含む独立した記録 |

`report.batch` の型が `Batch<i64>` なら、`first` の `T` は `i64` です。呼び出し先でさらに `borrow batch.readings` と書くと、配列を受け取る関数に読み取りを任せられます。値を返したり、別の変数に保存したりすると、通常の値渡しと同じく、含まれる動的配列もコピーされます。

## 借りられる値

- 仮引数には `type` で宣言した[名前付き積型](product-types.ja.md)を指定します。`Batch<T>` や `type Readings = Batch<i64>;` のような別名も使えます。型を呼び出し側で選ぶ場合は、[`T: Record`](generic-functions.ja.md#レコードの借用と操作の指定) と宣言すると `borrow batch: T` と書けます。
- ローカル変数や仮引数を起点に、フィールドや配列の添字をたどれます。たとえば `borrow reports[i].batch` は、`i` 番目の報告に入っている測定記録を読みます。
- 借りた値は読み取り専用です。呼び出しが終われば、呼び出し元の `mut` 変数に次の値を代入できます。`defer` で後から使う値は引数として保存するため、値渡しの関数を使います。
- `borrow readings: [T]` は[スライス](slice-parameters.ja.md)です。配列の一部を選べます。選んだ範囲を後に残すには `array_copy(readings)` を使います。

## 配列から 1 件を借りる

[荷物の検索](../../examples/search_rows.ceru)では、荷物ごとに品物の重さを配列に記録します。2 件目の荷物に品物が 3 個以上あるかを調べる方法を比べます。

| 書き方 | 判定関数が読むもの | この例で必要な配列の容量 |
| --- | --- | ---: |
| `contains_at_least(borrow parcels[1], 3)` | 2 件目の荷物 | 32 バイト |
| `parcel: = parcels[1];` の後に `contains_at_least(borrow parcel, 3)` | 2 件目からコピーした荷物 | 56 バイト |

元の配列には 1 件目と 2 件目を合わせて 4 個分の重さがあります。1 個 8 バイトなので、合計は 32 バイトです。2 件目を変数に取り出す場合は、その荷物の 3 個分を保存するために、さらに 24 バイト必要です。

`borrow parcels[i]` は荷物 1 件を、`borrow parcels[i .. i + 1]` は長さ 1 のスライスを渡します。スライスを受け取った関数では、最初の添字は 0 です。

添字は左から一度ずつ評価します。範囲外の添字が見つかると、[その要素を選ぶ式で停止](../../tests/borrowed_slices.rs)し、そこまでの出力が残ります。最初の添字を計算するときから関数が戻るまで、元の配列は読み取り専用です。たとえば、同じ呼び出しの後の引数で `array_try_push` を使って元の配列を変更しようとすると、コンパイラが変更箇所と借用の位置を示します。

## コピーが発生する位置

```sh
cerune run examples/borrowed_record.ceru
cerune run-vm examples/borrowed_record.ceru
```

```text
2
12
9
{name: "morning", readings: [12, 17]}
```

最初の 2 行は朝の件数と先頭の値です。記録を夕方の `[9]` に差し替えると、`first` は `9` を返します。最後の行には `snapshot` が保存した朝の値が残ります。

`cerune run-vm examples/borrowed_record.ceru --array-heap-limit 16` では、朝の `i64` 2 件で 16 バイトを使い切ります。件数と先頭の値を出力した後、`return batch;` の `batch` でコピー用の領域が必要になり、`allocation-limit-exceeded` で停止します。40 バイトあれば、元の 16 バイト、保存した 16 バイト、差し替える直前の 8 バイトを同時に保持できます。

`cerune emit-ir examples/borrowed_record.ceru` では、積型ごとに一つの仮引数と借用位置を確認できます。保存したプログラムでも[引数とソースの対応](owned-routes.ja.md#名前付き積型を借りる)を検査します。
