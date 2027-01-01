# 配列の変換・集計と条件判定

[English](collection-transform.en.md) · [標準ライブラリ](standard-library.ja.md)

要素ごとの結果を配列に残すには `map` を使います。レコードを 1 件ずつ借りて結果を集めるには [`map_rows`](#荷物ごとの重さを記録する)、途中の値を引き継ぐには `fold` を使います。[最初のエラーで集計を終える](#最初のエラーで集計を終える)ときは、途中の値とエラーの型を選べる `try_fold` が使えます。以下の `transform` の関数は v0.14.0 開発版に含まれます。

## 要素ごとの結果と合計

[荷物の例](../../examples/parcel_totals.ceru)では、箱の中身に 1 箱あたり 50 g の包装を加え、外箱 100 g を含めた総重量を求めます。v0.13.0 では `for` で各組の重さを合計に足せます。組ごとの重さも表示するときは、`map` で配列に残し、その配列を `fold` で集計できます。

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

`import "std:collections::transform" as transform;` で[配列を扱う関数](../../src/standard/collections_transform.ceru)を読み込みます。固定長配列と動的配列のどちらも `borrow` で渡せます。たとえば `borrow batches[1 .. 3]` は 2 組目と 3 組目を指します。

| 関数 | 処理と戻り値 | 空の範囲での戻り値 |
| --- | --- | --- |
| `map<T, U>(borrow items: [T], apply: fn(T) -> U) -> [U]` | 各要素を値で `apply` に渡し、戻り値を入力順に並べる | 長さと容量が 0 の `[U]` |
| `map_rows<T: Record, U>(borrow items: [T], apply: fn(borrow T) -> U) -> [U]` | `apply` がレコードを 1 件ずつ借り、戻り値を入力順に並べる | 長さと容量が 0 の `[U]` |
| `fold<T, A>(borrow items: [T], initial: A, step: fn(A, T) -> A) -> A` | `step(直前の結果, 要素)` の戻り値を次の呼出しに渡す | 初期値 `initial` |
| `fold_rows<T: Record, A>(borrow items: [T], initial: A, step: fn(A, borrow T) -> A) -> A` | `step` に直前の結果と借りた行を渡す | 初期値 `initial` |
| `try_fold<T, A, E>(borrow items: [T], initial: A, step: fn(A, T) -> res::Result<A, E>) -> res::Result<A, E>` | 要素を値で渡し、最後の集計値を入れた `Ok` か最初の `Err` を返す | 初期値を入れた `Ok` |
| `try_fold_rows<T: Record, A, E>(borrow items: [T], initial: A, step: fn(A, borrow T) -> res::Result<A, E>) -> res::Result<A, E>` | 行を借りて、最後の集計値を入れた `Ok` か最初の `Err` を返す | 初期値を入れた `Ok` |
| `try_zip_fold<L, R, A>(borrow left: [L], borrow right: [R], initial: A, step: fn(A, L, R) -> A) -> res::Result<A, LengthMismatch>` | 2 列の同じ位置の値を順に集計し `Ok` で返す。長さが違えば `Err` | 両方が空なら初期値を入れた `Ok` |
| `filter<T>(borrow items: [T], matches: fn(T) -> bool) -> [T]` | `matches(要素)` が `true` になる要素を入力順に集める | 長さと容量が 0 の `[T]` |
| `any<T>(borrow items: [T], matches: fn(T) -> bool) -> bool` | 最初の `true` で `true` を返す。最後まで見つからなければ `false` | `false` |
| `all<T>(borrow items: [T], matches: fn(T) -> bool) -> bool` | 最初の `false` で `false` を返す。最後まで全件が当てはまれば `true` | `true` |

```cerune
weigh: = fn [wrapping: i64](batch: Batch) -> i64 {
    return batch.boxes * (batch.grams_per_box + wrapping);
};
weights: = transform::map(borrow batches, weigh);
print(weights);
print(transform::fold(borrow weights, crate_weight, fn add));
```

`weigh` は作成時に包装の重さを保存します。`Batch` を受け取って `i64` を返すため、`map` の結果は `[i64]` です。`fn add` は合計と次の重さを受け取り、更新した合計を返します。合計の型 `A` には、たとえば件数と重さをまとめたタプルも使えます。[関数値の引数と戻り値](../reference/language.ja.md#関数を値として渡す)には数値、`bool`、文字列、タプル、レコード、列挙型を使えます。配列も一緒に渡したいときは、たとえば `type Row { data: [i64] }` のようにレコードの欄に持たせます。

### 畳み込みに使う関数の指定

重さの最大値を求めるなら、これまでで最も重かった荷物と、次の荷物を比べます。v0.14.0 開発版では、[型を指定した関数値](generic-functions.ja.md#型と長さを指定した関数値)として標準ライブラリの `max` をそのまま `fold` に渡せます。

```cerune
import "std:collections::transform" as transform;
import "std:math" as math;

weights: = [500u64, 550u64, 400u64];
print(transform::fold(borrow weights, 0u64, fn math::max::<u64>));
```

`fn math::max::<u64>` の型は `fn(u64, u64) -> u64` です。途中の値は `0 → 500 → 550 → 550` と変わり、最後に `550` を表示します。重さはすべて 0 以上なので、初期値には `0u64` を使えます。空の配列を渡すと、`fold` はこの初期値を返します。

## 実行順と配列の使用量を確かめる

`parcel_totals.ceru` では、`map` の `apply` と `fold` の `step` が先頭から各要素を 1 回ずつ値で受け取ります。同じ値が 2 回現れれば 2 回呼ばれます。空なら呼出しは 0 回です。この例では `map` が全件を処理してから `fold` が始まります。途中でゼロ除算などが起きると、その式の位置で止まり、そこまでの出力が残ります。

[実装](../../src/standard/collections_transform.ceru)では、`array_empty::<U>()` で空の配列を作り、最初の呼出しの前に結果の枠を全件分予約します。この例では `i64` が 3 個で 24 バイトです。戻り値をコピーする間は同じ大きさの配列がもう一つ必要です。`parcel_totals.ceru` の実行時に `--array-heap-limit` の値を変えると、この 2 回の割当てを確かめられます。

| 配列の上限 | 結果 |
| --- | --- |
| 23 バイト | `for` の合計を表示した後、`array_reserve(results, size)` で停止 |
| 47 バイト | 3 組の変換を終えて、`return results` のコピーで停止 |
| 48 バイト | 3 行すべてを表示 |

いずれの停止でも理由は `allocation-limit-exceeded` です。`cerune emit-ir examples/parcel_totals.ceru` の `array.reserve` と `array.allocate-elements` で、予約とコピーに使う命令を読めます。

要素数を n とすると、`map` と `fold` はそれぞれ渡された関数を n 回呼びます。1 回の計算と値のコピーにかかる時間が一定なら、どちらも O(n) 時間です。`map` の配列には O(n) 個の枠が必要です。`fold` で数値の合計だけを持つ場合、追加の作業領域は O(1) です。要素や途中の結果が動的配列を含むレコードなら、値を渡すときに中の配列もコピーされます。見積もりにはその長さも含めます。

[実行順と失敗の試験](../../tests/modules/collection_transform.rs)では IR、MIR、SSA、各最適化後の SSA、VM を照合し、`parcel_totals.ceru` と `parcel_limits.ceru` を保存した IR と VM で実行します。[生成コードの試験](../../tests/dynamic_arrays.rs)では、利用できる処理系で C、LLVM、QBE、WAT、x86-64 アセンブリとオブジェクトを実行し、上限 48 バイトと 47 バイトの結果を比べます。

[32 件ずつ測る例](../../experiments/timing/README.md#荷物-32-件の重さを合計する)では、ループの合計と `map` と `fold` の合計がともに 52,800 g になることを確かめてから、処理時間を測ります。表の時間には `map` の予約と戻り値のコピーも含みます。

## 荷物ごとの重さを記録する

[配送伝票の例](../../examples/parcel_weights.ceru)では、荷物 1 個を `type Parcel { weights: [i64] }` で表します。`weights` には中身の重さがグラム単位で入っています。2 個目は 100 + 150 + 200 + 100 = 550 g です。

```sh
cerune run examples/parcel_weights.ceru --array-heap-limit 112 --call-depth-limit 2
```

`transform::map_rows(borrow parcels, fn weigh)` は、先頭から荷物ごとに 1 回ずつ `weigh` を呼び、`[500, 550, 500]` を返します。空の範囲なら呼び出しは 0 回です。最初のループと最後の `fold` はどちらも外箱の 100 g を加え、`1650` を表示します。

`map` と `map_rows` はどちらも入力範囲を借ります。`map` が荷物を値で渡すと、中の配列もコピーされます。`map_rows` の `T: Record` には `Parcel` のような名前付きレコードを使えます。`fn weigh(borrow parcel: Parcel) -> i64` は 1 件ずつ借りて、呼び出し中だけ元の配列を読み取ります。関数が配列を持つレコードを返す場合、[戻り値には配列のコピーが残ります](../../tests/modules/collection_transform.rs)。

[配列の使用量を比べる試験](../../tests/dynamic_arrays.rs)では、同じ 3 個の荷物を HIR・MIR・SSA・VM で処理します。表の上限は、この入力で各処理を終えるために必要な `--array-heap-limit` の最小値です。中身 8 点の重さに 8 × 8 = 64 バイト、荷物ごとの結果に 3 × 8 = 24 バイト使います。

| 試す処理 | 配列の上限 | 1 バイト下げたときの停止位置 |
| --- | --- | --- |
| 最初の `print(total);` まで | 入力の 64 バイト | 3 個目の `array_copy([250, 250])` |
| 作例どおりの `map_rows` | 入力 64 + 結果 24 + 戻り値のコピー 24 = 112 バイト | 3 個の計算を終えた後の `return results` |
| `map_rows` を `map` に、`borrow parcel: Parcel` を `parcel: Parcel` に変更 | 入力 64 + 結果 24 + 2 個目のコピー 32 = 120 バイト | 2 個目を渡す `items[index]` |

いずれの停止理由も `allocation-limit-exceeded` です。作例の上限を 87 バイトにすると、最初の `1650` を表示した後、`weigh` を呼ぶ前の `array_reserve(results, size)` で止まります。

荷物が n 個、中身が合わせて m 点なら、この例では `weigh` を n 回呼び、m 個の重さを 1 回ずつ読みます。空の荷物も明細に 0 g として残ります。VM がレコードの読み取りに使うメモリの量は、[レコードの読み取りと更新](../../experiments/timing/calls.ja.md#レコードの読み取りと更新)で測れます。

`map_rows` は各行の戻り値を配列に残します。途中の集計値を引き継ぎ、最初の `Err` で集計を終えるには [`try_fold_rows`](#最初のエラーで集計を終える) を使います。どちらも渡した関数でゼロ除算が起きると、その式で実行が止まり、それまでの出力が残ります。

## 箱ごとの記録と 2 列の表から同じ合計を求める

[行と列の例](../../examples/parcel_columns.ceru)では、包装を含めた 5 箱の重さを、組ごとの記録と 2 列の表からそれぞれ求めます。外箱の 100 g を初期値にすると、HIR と VM のどちらでも次の 3 行を表示します。

```sh
cerune run examples/parcel_columns.ceru --array-heap-limit 40
cerune run-vm examples/parcel_columns.ceru --array-heap-limit 40
```

```text
1650
Ok{value: 1650}
Err{error: {left_len: 3, right_len: 2}}
```

- 1 行目の `fold_rows` は、1 組を 1 行とする `Batch` の配列を読みます。各行の `weights: [i64]` に箱ごとの重さが入っています。`weigh_batch` の型は `fn(i64, borrow Batch) -> i64` です。合計を値で受け取り、行を読み取り専用で借りるので、最初の組では `[250, 250]` をコピーせずに 100 + 250 + 250 = 600 g を求めます。
- 2 行目の `try_zip_fold` は箱数の列と 1 箱の重さの列を先頭から 1 組ずつ読みます。`weigh_group` の型は `fn(i64, u8, i64) -> i64` です。合計、箱数、重さを値で受け取り、最初の組では 100 + 2 × 250 = 600 g を求めます。最後の合計は `Ok` の `value` に入ります。
- 3 行目は重さを `borrow weights[0 .. 2]` に絞っています。箱数が 3 件、重さが 2 件なので、`weigh_group` の呼出しは 0 回です。`Err` の `error` に入る `LengthMismatch` は、指定した左右の範囲の長さを `left_len` と `right_len` にそれぞれ `i64` で持ちます。

先頭に `import "std:result" as res;` を加え、最後の `print` を次のように書き換えると、長さを取り出して `(3, 2)` と表示できます。

```cerune
result: res::Result<i64, transform::LengthMismatch> =
    transform::try_zip_fold(borrow counts, borrow weights[0 .. 2], crate_grams, fn weigh_group);
match result {
    res::Result::<i64, transform::LengthMismatch>::Ok { value: grams } => { print(grams); },
    res::Result::<i64, transform::LengthMismatch>::Err { error: lengths } => {
        print((lengths.left_len, lengths.right_len));
    },
}
```

`try_zip_fold` の引数は左から順に評価します。右の範囲が配列をはみ出すと、初期値を計算する前に止まります。両方の範囲が有効なら、初期値と関数値を受け取ってから長さを比べます。長さがそろえば先頭から各組で `step` を 1 回ずつ呼びます。途中でゼロ除算が起きると、その式で止まり、そこまでの出力が残ります。

1 回の計算と値のコピーが一定時間なら、どちらも n 組で O(n) 時間です。長さの比較は O(1) です。例の `weigh_batch` は各箱も読むので、合計 m 箱なら O(n + m) 時間です。

数値の合計に必要な追加領域は O(1) です。`try_zip_fold` は 2 列を直接読むので、組を並べた中間配列は不要です。例で配列用ヒープを使うのは、行に記録した 5 箱分の `i64`、計 5 × 8 = 40 バイトです。どちらの関数も初期値と途中の合計を値で渡すので、合計や列の要素が動的配列を含む場合はそのコピーも見積もります。

## 最初のエラーで集計を終える

要素を読みながら集計と検査を進めるときは、`step` から次の集計値を `Ok` で、問題のある要素の情報を `Err` で返します。`try_fold` と `try_fold_rows` は、選んだ範囲の先頭から順に `step` を呼びます。最初の `Err` がそのまま呼び出し元に届くので、呼び出し元はエラーの内容に応じて処理を続けられます。

[軸の長さから配列の要素数を求める例](../../examples/shape_product.ceru)では、最初にすべての軸の長さを調べます。負の長さが見つかった時点で、先頭から数えた位置と長さを返します。すべての長さが 0 以上で、どれか 1 つが 0 なら要素数は 0 です。すべて正のときにだけ、掛け算の前に積が `i64` に収まるかを確かめます。

```cerune
start: = Scan { axis: 0, has_zero: false };
scan: Scan = transform::try_fold(borrow dims, start, fn inspect)?;
```

`step` は `fn(Scan, i64) -> Checked<Scan>` です。別名 `Checked<Scan>` を展開すると `res::Result<Scan, ShapeError>` になるので、コンパイラはエラーの型 `E` を `ShapeError` と推論します。`?` は `Ok` の中身を取り出し、`Err` なら `element_count` の呼び出し元へ返します。

```sh
cerune run examples/shape_product.ceru --array-heap-limit 0
```

| 入力（M は `i64` の最大値） | 結果 | 理由 |
| --- | --- | --- |
| `[2, 3]` | `Ok` に 6 | 2 × 3 |
| `[]` | `Ok` に 1 | 掛け算の初期値は 1 |
| `[M, 2, 0]` | `Ok` に 0 | 長さ 0 の軸があるので、積を求める処理を省ける |
| `[M, 2, 0, -3, -4]` | `NegativeDimension` | 0 番から数えた 3 番の値は −3。ここで検査を終える |
| `[2, 3, M, 2]` | `ProductOverflow` | 2 番の軸で 6 × M を計算する前に、位置・途中の積・軸の長さを返す |

### 配列を持つ行の借用

[層ごとの入出力数を調べる例](../../examples/layer_chain.ceru)では、`try_fold_rows` が 1 層ずつ `connect` に渡します。`connect` の引数は `(chain: Chain, borrow layer: Layer)` です。直前の層の出力数と次の層が求める入力数を比べます。

```sh
cerune run-vm examples/layer_chain.ceru --array-heap-limit 216
```

```text
(0, 2, 3)
(1, 3, 1)
Ok{value: {layers: 2, width: 1, parameters: 13}}
(0, 2, 3)
(1, 4, 1)
Err{error: {index: 1, expected: 3, actual: 4}}
```

各組は「選んだ範囲での層の番号、入力数、出力数」です。後半 2 層は 2 → 3 → 1 とつながります。全 4 層を先頭から調べると、1 番の層の入力数が 4 なので、残り 2 層を読む前に `Err` が返ります。

4 層のパラメーターは `f64` で合計 27 個あり、動的配列に 216 バイト使います。行を値で渡すには `try_fold_rows` を `try_fold` に、`borrow layer: Layer` を `layer: Layer` に書き換えます。最も大きい行をコピーするときに 9 × 8 バイトが加わり、上限 288 バイトで同じ結果が得られます。どちらも集計値を値で渡すため、集計値に動的配列が入る場合は、そのコピーも見積もります。

### エラーを返す場合と実行が止まる場合

引数は左から順に評価します。入力範囲が配列をはみ出すと、初期値を計算する前にその位置で止まります。`step` 内のゼロ除算も該当する式で止まり、それまでの出力が残ります。上の例の `ProductOverflow` は、プログラム自身が乗算の前に判定して返した値です。[テスト](../../tests/modules/try_fold.rs)では、失敗の位置、直前の出力、保存したプログラムを読み戻した結果を確かめます。

## 500 g を超える荷物を探す

[重さを調べる例](../../examples/parcel_limits.ceru)では、`[500, 550, 700, 480, 550]` の 5 個の荷物を調べます。条件を満たすと `true` を返す関数を述語と呼びます。ここでは `over_limit` が作成時に上限の 500 g を保存し、受け取った重さが上限を超えるかを答えます。

```sh
cerune run examples/parcel_limits.ceru --array-heap-limit 48 --call-depth-limit 2
```

```text
[550, 700, 550]
true
false
```

| 知りたいこと | 関数 | 述語に渡す重さ（g） |
| --- | --- | --- |
| どの重さが上限を超えるか | `filter` | 500、550、700、480、550 |
| 上限を超える荷物が一つでもあるか | `any` | 500、550 |
| すべての荷物が上限を超えるか | `all` | 500 |

各関数は先頭から順に、調べる要素ごとに 1 回だけ述語を呼びます。`filter` は 550 g の荷物を 2 個とも残します。元の配列での位置を知りたいときは、[`positions_if`](../../src/standard/collections_select.ceru) に同じ述語を渡せます。

`any` と `all` は答えが決まるとすぐに値を返します。これを短絡評価と呼びます。たとえば 700 g のときにメッセージを表示する処理を述語に足しても、`any` の判定は最初の 550 g で終わります。空の範囲では、条件を満たす要素が 0 個なので `any` は `false`、条件から外れる要素も 0 個なので `all` は `true` です。

### 選んだ荷物を保存する容量

いまの `filter` は、条件に合う値を追加する空きが足りないときに作業用の配列を広げます。最初に 1 枠を取り、埋まるたびに使用中の枠数の 2 倍に 1 を足した容量まで広げます。残りがすべて一致しても使い切れない枠は省きます。戻り値には一致した個数分をコピーするので、戻り値を変更しても入力の値は保たれます。

この例で `--array-heap-limit` を 7 にすると最初の 550 g、23 にすると 700 g の判定直後に `array_reserve` で止まります。47 では全件を調べた後、`return results` のコピーで止まります。作業用の 3 枠と戻り値の 3 枠に 8 バイトずつ、合わせて 48 バイトあれば 3 行とも表示できます。

`filter` の結果が空のときや `any`、`all` で答えだけを求めるときは、結果用の配列の枠は 0 個です。要素に動的配列が入っている場合は、述語に渡すときにもその配列をコピーします。[試験](../../tests/modules/collection_transform.rs)ではこのコピー、一致した要素の追加、戻り値のコピーで上限に達する例を用意し、停止位置とそれまでの出力を確かめています。

## 借りた行の末尾を除いて文字を確かめる

[Repolarium の入力検査](https://github.com/Cerune-Lang/Repolarium/blob/ae17b666408fb1ae5c7fcb3a880c1bd5a73a7ea5/src/revision.ceru)は、Git が返す 40 桁か 64 桁の小文字の 16 進表記と、その後の改行を確認します。最後の 1 バイトが LF であることを確かめた後、残りの文字の検査を `all` で書くと次のようになります。

```cerune
import "std:collections::transform" as t;

fn digit(b: u8) -> bool {
    return (48u8 <= b && b <= 57u8) || (97u8 <= b && b <= 102u8);
}

fn valid(borrow line: [u8]) -> bool {
    n: = array_len(line);
    if n != 41 && n != 65 { return false; }
    if line[n - 1] != 10u8 { return false; }
    return t::all(borrow line[0 .. n - 1], fn digit);
}
```

長さを先に確認するので、空の行でも安全に検査できます。`digit` は `0` から `9` と `a` から `f` の範囲を調べます。`A` が 2 文字目にあれば 2 回で判定が終わります。行の長さか末尾が不正なら 0 回です。

開発版でこの書き換えを試し、長さ、先頭の全 256 通りのバイト、途中や末尾の文字を変えた 676 件で、元のループと同じ結果を HIR・MIR・SSA・VM で得ました。固定配列から範囲を借りると、どちらも配列用ヒープを 0 バイトに設定して動きます。`main` から `valid` を直接呼ぶ例で必要な深さは、ループなら 2、`all` を通して `digit` を呼ぶなら 4 です。[4 桁に縮めた試験](../../tests/modules/collection_transform.rs)で、読み取る位置と呼出し回数を確認できます。Repolarium が使う v0.12.0 では元のループを利用できます。

## 空の配列を作るための初期値を省く

[Git の状態を読む例](../../examples/repolarium/status.ceru)は、子プロセスに渡す空の標準入力を `array_empty::<u8>()` で作ります。以前の `array_repeat::<u8>(0u8, 0)` と同じく、長さも容量も 0 です。[空の配列を検索する例](../../examples/repolarium/search.ceru)でも、検索先と検索語のどちらにも使えます。

たとえば変更の一覧を返す `fn empty_files() -> [Change]` では、`return array_empty::<Change>();` と書けます。パスや変更の種類を仮に埋める手間が省けます。移行の前に、CI と配布先のコンパイラがこの書き方に対応しているか確かめてください。

`array_repeat::<T>(read(), 0)` は `read()` を一度呼びます。読取りや出力が必要な場合は、その処理を残します。[初期値の評価を確かめる試験](../../tests/dynamic_arrays.rs)に、要素数が 0 のときの例があります。

## 保存した IR と VM の更新

[保存したプログラム](../reference/cli.ja.md#保存した計算を実行する)を読み込むとき、Cerune はファイルに含まれる標準モジュールの本文をコンパイラに同梱した本文と照合します。以前の開発版で `std:collections::transform` を読み込んで保存した場合、今回の関数の追加で本文が変わるため、読み込み時に再作成を促すメッセージが出ます。

次の例では、元の `.ceru` を使って新しい名前で保存し、出力を確認します。`--include-sources` で元のソース全文がファイルに入ります。

```sh
cerune build vm examples/parcel_columns.ceru --include-sources -o parcel_columns.new.vm.json
cerune run-image vm parcel_columns.new.vm.json
```

IR で試すには、両方のコマンドで `vm` を `ir` に置き換えます。荷物の例では、いずれも合計 1,650 g と、2 列の長さが異なる場合の結果を確認できます。

## v0.13.0 で `array_empty` という名前を使っていた場合

v0.14.0 開発版の `array_empty` は空配列を作る組込み関数の名前です。自分で付けた関数名、定数名、型パラメータ名が `array_empty` なら、宣言とその名前を使う箇所を一緒に直します。

たとえば、v0.13.0 の `library.ceru` に `pub fn array_empty<T>(x:T) -> T { return x; }` があるとします。この関数は受け取った値をそのまま返すので、`identity` に改名できます。

| ファイル | v0.13.0 の名前 | 改名後 |
| --- | --- | --- |
| `library.ceru` | `pub fn array_empty<T>(x:T) -> T` | `pub fn identity<T>(x:T) -> T` |
| `app.ceru` | `lib::array_empty::<i64>(8)` | `lib::identity::<i64>(8)` |

`import "./library.ceru" as lib;` の行はそのまま使えます。改名後も戻り値は `8` です。読み込んだファイルの名前は、そこで定義した関数を呼ぶ前に検査します。そのため、`app.ceru` が `42` を表示するだけの場合も、改名前の関数を指す診断に `library.ceru:1:8` と出ます。[読み込み先のテスト](../../tests/modules/collection_transform.rs)と[同じファイル内のテスト](../../tests/dynamic_arrays.rs)で確認できます。
