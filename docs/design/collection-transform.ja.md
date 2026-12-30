# 荷物の重さを求めて合計する

[English](collection-transform.en.md) · [標準ライブラリ](standard-library.ja.md)

[荷物の例](../../examples/parcel_totals.ceru)では、箱の中身に 1 箱あたり 50 g の包装を加え、外箱 100 g を含めた総重量を求めます。合計だけが必要なら、各組の重さを求めたところで合計に足せます。組ごとの重さも表示するときは、`map` で配列に残し、その配列を `fold` で集計できます。

```sh
cerune run examples/parcel_totals.ceru --array-heap-limit 48 --call-depth-limit 2
```

```text
1650
[500, 550, 500]
1650
```

1 行目は `for` で求めた合計、2 行目は `map` が返した重さの一覧、3 行目は `fold` で求めた合計です。`fold` はまず外箱の 100 g を受け取り、直前の合計に次の組の重さを足します。このように先頭から順に結果を引き継ぐ計算を左畳み込みと呼びます。

| 組 | 箱数と 1 箱あたりの中身 | `map` が求める重さ | `fold` が更新する合計 |
| --- | --- | --- | --- |
| 1 | 2 箱、各 200 g | 2 × (200 + 50) = 500 g | 100 + 500 = 600 g |
| 2 | 1 箱、500 g | 1 × (500 + 50) = 550 g | 600 + 550 = 1,150 g |
| 3 | 2 箱、各 200 g | 2 × (200 + 50) = 500 g | 1,150 + 500 = 1,650 g |

## どの関数を渡すか

`import "std:collections::transform" as transform;` で[二つの関数](../../src/standard/collections_transform.ceru)を読み込みます。固定長配列と動的配列のどちらも `borrow` で渡せます。たとえば `borrow batches[1 .. 3]` は 2 組目と 3 組目を指します。

| 関数 | 各要素で呼ぶ関数 | 空の範囲での戻り値 |
| --- | --- | --- |
| `map<T, U>(borrow items: [T], apply: fn(T) -> U) -> [U]` | `apply(要素)` の戻り値を入力と同じ順に並べる | 長さと容量が 0 の `[U]` |
| `fold<T, A>(borrow items: [T], initial: A, step: fn(A, T) -> A) -> A` | `step(直前の結果, 要素)` の戻り値を次の呼出しに渡す | 初期値 `initial` |

```cerune
weigh: = fn [wrapping: i64](batch: Batch) -> i64 {
    return batch.boxes * (batch.grams_per_box + wrapping);
};
weights: = transform::map(borrow batches, weigh);
print(weights);
print(transform::fold(borrow weights, crate_weight, fn add));
```

`weigh` は作成時に包装の重さを保存します。`Batch` を受け取って `i64` を返すため、`map` の結果は `[i64]` です。`fn add` は合計と次の重さを受け取り、更新した合計を返します。合計の型 `A` には、たとえば件数と重さをまとめたタプルも使えます。[関数値の引数と戻り値](../reference/language.ja.md#関数を値として渡す)には数値、`bool`、文字列、タプル、レコード、列挙型を使えます。配列も一緒に渡したいときは、たとえば `type Row { data: [i64] }` のようにレコードの欄に持たせます。

## 実行順と配列の使用量を確かめる

`apply` と `step` は範囲の先頭から各要素を 1 回ずつ値で受け取ります。同じ値が 2 回現れれば 2 回呼ばれます。空なら呼出しは 0 回です。この例では `map` が全件を処理してから `fold` が始まります。途中でゼロ除算などが起きると、その式の位置で止まり、そこまでの出力が残ります。

[実装](../../src/standard/collections_transform.ceru)では、`array_empty::<U>()` で空の配列を作り、最初の呼出しの前に結果の枠を全件分予約します。この例では `i64` が 3 個で 24 バイトです。戻り値をコピーする間は同じ大きさの配列がもう一つ必要です。上のコマンドで `--array-heap-limit` の値を変えると、この 2 回の割当てを確かめられます。

| 配列の上限 | 結果 |
| --- | --- |
| 23 バイト | `for` の合計を表示した後、`array_reserve(results, size)` で停止 |
| 47 バイト | 3 組の変換を終えて、`return results` のコピーで停止 |
| 48 バイト | 3 行すべてを表示 |

いずれの停止でも理由は `allocation-limit-exceeded` です。`cerune emit-ir examples/parcel_totals.ceru` の `array.reserve` と `array.allocate-elements` で、予約とコピーに使う命令を読めます。

要素数を n とすると、関数呼出しはそれぞれ n 回です。1 回の計算と値のコピーにかかる時間が一定なら、どちらも O(n) 時間です。`map` の配列には O(n) 個の枠が必要です。`fold` で数値の合計だけを持つ場合、追加の作業領域は O(1) です。要素や途中の結果が動的配列を含むレコードなら、値を渡すときに中の配列もコピーされます。見積もりにはその長さも含めます。

[実行順と失敗の試験](../../tests/modules/collection_transform.rs)では IR、MIR、SSA、各最適化後の SSA、VM を照合し、荷物の例を保存した IR と VM でも実行します。[生成コードの試験](../../tests/dynamic_arrays.rs)では、利用できる処理系で C、LLVM、QBE、WAT、x86-64 アセンブリとオブジェクトを実行し、上限 48 バイトと 47 バイトの結果を比べます。

[32 件ずつ測る例](../../experiments/timing/README.md#荷物-32-件の重さを合計する)では、ループの合計と `map` と `fold` の合計がともに 52,800 g になることを確かめてから、処理時間を測ります。表の時間には `map` の予約と戻り値のコピーも含みます。

## 空の配列を作るための初期値を省く

[Git の状態を読む例](../../examples/repolarium/status.ceru)は、子プロセスに渡す空の標準入力を `array_empty::<u8>()` で作ります。以前の `array_repeat::<u8>(0u8, 0)` と同じく、長さも容量も 0 です。[空の配列を検索する例](../../examples/repolarium/search.ceru)でも、検索先と検索語のどちらにも使えます。

たとえば変更の一覧を返す `fn empty_files() -> [Change]` では、`return array_empty::<Change>();` と書けます。パスや変更の種類を仮に埋める手間が省けます。移行の前に、CI と配布先のコンパイラがこの書き方に対応しているか確かめてください。

`array_repeat::<T>(read(), 0)` は `read()` を一度呼びます。読取りや出力が必要な場合は、その処理を残します。[初期値の評価を確かめる試験](../../tests/dynamic_arrays.rs)に、要素数が 0 のときの例があります。

## v0.13.0 で `array_empty` という名前を使っていた場合

v0.14.0 開発版の `array_empty` は空配列を作る組込み関数の名前です。自分で付けた関数名、定数名、型パラメータ名が `array_empty` なら、宣言とその名前を使う箇所を一緒に直します。

たとえば、v0.13.0 の `library.ceru` に `pub fn array_empty<T>(x:T) -> T { return x; }` があるとします。この関数は受け取った値をそのまま返すので、`identity` に改名できます。

| ファイル | v0.13.0 の名前 | 改名後 |
| --- | --- | --- |
| `library.ceru` | `pub fn array_empty<T>(x:T) -> T` | `pub fn identity<T>(x:T) -> T` |
| `app.ceru` | `lib::array_empty::<i64>(8)` | `lib::identity::<i64>(8)` |

`import "./library.ceru" as lib;` の行はそのまま使えます。改名後も戻り値は `8` です。読み込んだファイルの名前は、そこで定義した関数を呼ぶ前に検査します。そのため、`app.ceru` が `42` を表示するだけの場合も、改名前の関数を指す診断に `library.ceru:1:8` と出ます。[読み込み先のテスト](../../tests/modules/collection_transform.rs)と[同じファイル内のテスト](../../tests/dynamic_arrays.rs)で確認できます。
