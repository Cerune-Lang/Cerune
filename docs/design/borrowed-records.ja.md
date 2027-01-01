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
- 呼び出し側では、ローカル変数、仮引数、またはそこからたどれるフィールドを指定します。配列の要素を渡すときは、`row: = rows[i];` と値を取り出し、`borrow row` と書きます。この取り出しには値のコピーが伴います。
- 借りた値は読み取り専用です。呼び出しが終われば、呼び出し元の `mut` 変数に次の値を代入できます。`defer` で後から使う値は引数として保存するため、値渡しの関数を使います。
- `borrow readings: [T]` は[スライス](slice-parameters.ja.md)です。配列の一部を選べます。選んだ範囲を後に残すには `array_copy(readings)` を使います。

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
