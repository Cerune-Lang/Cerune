# 荷物の重さを集計し、制限を超えた荷物を探す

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

`import "std:collections::transform" as transform;` で[配列を扱う関数](../../src/standard/collections_transform.ceru)を読み込みます。固定長配列と動的配列のどちらも `borrow` で渡せます。たとえば `borrow batches[1 .. 3]` は 2 組目と 3 組目を指します。

| 関数 | 処理と戻り値 | 空の範囲での戻り値 |
| --- | --- | --- |
| `map<T, U>(borrow items: [T], apply: fn(T) -> U) -> [U]` | `apply(要素)` の戻り値を入力と同じ順に並べる | 長さと容量が 0 の `[U]` |
| `fold<T, A>(borrow items: [T], initial: A, step: fn(A, T) -> A) -> A` | `step(直前の結果, 要素)` の戻り値を次の呼出しに渡す | 初期値 `initial` |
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

`apply` と `step` は範囲の先頭から各要素を 1 回ずつ値で受け取ります。同じ値が 2 回現れれば 2 回呼ばれます。空なら呼出しは 0 回です。この例では `map` が全件を処理してから `fold` が始まります。途中でゼロ除算などが起きると、その式の位置で止まり、そこまでの出力が残ります。

[実装](../../src/standard/collections_transform.ceru)では、`array_empty::<U>()` で空の配列を作り、最初の呼出しの前に結果の枠を全件分予約します。この例では `i64` が 3 個で 24 バイトです。戻り値をコピーする間は同じ大きさの配列がもう一つ必要です。上のコマンドで `--array-heap-limit` の値を変えると、この 2 回の割当てを確かめられます。

| 配列の上限 | 結果 |
| --- | --- |
| 23 バイト | `for` の合計を表示した後、`array_reserve(results, size)` で停止 |
| 47 バイト | 3 組の変換を終えて、`return results` のコピーで停止 |
| 48 バイト | 3 行すべてを表示 |

いずれの停止でも理由は `allocation-limit-exceeded` です。`cerune emit-ir examples/parcel_totals.ceru` の `array.reserve` と `array.allocate-elements` で、予約とコピーに使う命令を読めます。

要素数を n とすると、`map` と `fold` はそれぞれ渡された関数を n 回呼びます。1 回の計算と値のコピーにかかる時間が一定なら、どちらも O(n) 時間です。`map` の配列には O(n) 個の枠が必要です。`fold` で数値の合計だけを持つ場合、追加の作業領域は O(1) です。要素や途中の結果が動的配列を含むレコードなら、値を渡すときに中の配列もコピーされます。見積もりにはその長さも含めます。

[実行順と失敗の試験](../../tests/modules/collection_transform.rs)では IR、MIR、SSA、各最適化後の SSA、VM を照合し、荷物の例を二つとも保存した IR と VM で実行します。[生成コードの試験](../../tests/dynamic_arrays.rs)では、利用できる処理系で C、LLVM、QBE、WAT、x86-64 アセンブリとオブジェクトを実行し、上限 48 バイトと 47 バイトの結果を比べます。

[32 件ずつ測る例](../../experiments/timing/README.md#荷物-32-件の重さを合計する)では、ループの合計と `map` と `fold` の合計がともに 52,800 g になることを確かめてから、処理時間を測ります。表の時間には `map` の予約と戻り値のコピーも含みます。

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

## v0.13.0 で `array_empty` という名前を使っていた場合

v0.14.0 開発版の `array_empty` は空配列を作る組込み関数の名前です。自分で付けた関数名、定数名、型パラメータ名が `array_empty` なら、宣言とその名前を使う箇所を一緒に直します。

たとえば、v0.13.0 の `library.ceru` に `pub fn array_empty<T>(x:T) -> T { return x; }` があるとします。この関数は受け取った値をそのまま返すので、`identity` に改名できます。

| ファイル | v0.13.0 の名前 | 改名後 |
| --- | --- | --- |
| `library.ceru` | `pub fn array_empty<T>(x:T) -> T` | `pub fn identity<T>(x:T) -> T` |
| `app.ceru` | `lib::array_empty::<i64>(8)` | `lib::identity::<i64>(8)` |

`import "./library.ceru" as lib;` の行はそのまま使えます。改名後も戻り値は `8` です。読み込んだファイルの名前は、そこで定義した関数を呼ぶ前に検査します。そのため、`app.ceru` が `42` を表示するだけの場合も、改名前の関数を指す診断に `library.ceru:1:8` と出ます。[読み込み先のテスト](../../tests/modules/collection_transform.rs)と[同じファイル内のテスト](../../tests/dynamic_arrays.rs)で確認できます。
