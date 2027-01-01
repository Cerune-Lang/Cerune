# 型に名前を付けて用途を伝える

[English](type-aliases.en.md) · [型の選び方](type-choices.ja.md) · [言語リファレンス](../reference/language.ja.md#型)

Cerune v0.14.0 開発版で、500 g より重い荷物の個数を調べます。次を `weights.ceru` に保存し、`cerune run weights.ceru` を実行すると `2` と表示されます。

```cerune
type Mass = i64;
type Batch<T> = [T];
type Predicate<T> = fn(T) -> bool;

fn above_limit(weight: Mass) -> bool {
    return weight > 500;
}

fn count(borrow weights: Batch<Mass>, test: Predicate<Mass>) -> i64 {
    mut n: = 0;
    for (weight: Mass in borrow weights) {
        if invoke(test, weight) {
            n = n + 1;
        }
    }
    return n;
}

weights: = [500, 600, 700];
print(count(borrow weights, fn above_limit));
```

## 引数の読み方

| ソースに書いた型 | 型検査で使う型 | この例での使い方 |
| --- | --- | --- |
| `Mass` | `i64` | 重さをグラムで渡す。ちょうど 500 g の荷物は数から外す |
| `Batch<Mass>` | `[i64]` | `borrow` で 3 個の重さを呼出し中に読む |
| `Predicate<Mass>` | `fn(i64) -> bool` | 重さを受け取って数えるかどうか決める |

`Mass` と `i64` は同じ型です。`Mass` に `i64` の値をそのまま渡せます。数値の型を変えるときは `convert<Mass>(12u8)` と書きます。`Mass(12u8)` と書くと、処理系は `Mass` という関数を探します。

グラムとキログラムの取り違えを実行前に見つけたいときは、[倉庫番号と荷物番号の例](type-choices.ja.md#番号の取り違えを見つける)のように `type Grams { value: i64 }` と `type Kilograms { value: i64 }` を宣言します。

## 型引数と公開範囲

- `type Batch<T> = [T];` の `T` は、使う場所で指定します。右辺にはすべての型引数を使い、型を明記します。`infer` は値から型を決める変数宣言で使えます。
- 型引数の制約はレコード、列挙型、関数の宣言に書きます。たとえば、別名を `type Reader<T> = fn(borrow T) -> i64;` と書くと、[レコードを借りる関数](generic-functions.ja.md#レコードの借用と操作の指定)で `T: Record` を指定し、読み取りに使う関数を `read: Reader<T>` と宣言できます。
- `pub type Batch<T> = [T];` を `batch.ceru` に置いた場合、ほかのファイルで `import "./batch.ceru" as w;` と書いて `w::Batch<i64>` を参照できます。公開する別名の右辺で使う型も公開します。右辺の型名は宣言したファイルで解決します。
- `type Boxed = Cell<i64>;` と書けば、レコード `Cell<T>` の値を `Boxed { value: 3 }` のように作れます。列挙型の別名は値の作成にも `match` のパターンにも使えます。`type BoxedOf<T> = Cell<T>;` から値を作るときは `BoxedOf::<i64> { value: 3 }` のように型を指定します。

## 名前と処理をたどる

```sh
cerune emit-sources weights.ceru -o weights.json
cerune emit-ir weights.ceru
cerune run-vm weights.ceru
```

`weights.json` の `type_aliases` には宣言順に `name`、`public`、名前の位置 `definition`、右辺の位置 `target`、その名前を直接書いた位置の一覧 `uses` が入ります。各位置は `file` でファイルを指し、`start` から `end` の直前までを UTF-8 のバイト数で表します。例えば `Batch<Mass>` は `Batch` と `Mass` の両方の使用箇所に現れます。Rust では `modules::Compilation::type_aliases()` から宣言と使用箇所を参照できます。

処理系は型推論の前に別名の右辺を展開します。生成した IR では重さは `i64` です。同じ型に付けた名前を変えても、生成する関数の種類、値のコピー、借用の終了、呼出しの深さ、計算が止まる条件は同じです。[荷物の作例](../../examples/parcel_types.ceru)では同じ判定関数をループと `filter` に渡せます。選んだ重さも必要なら `filter` が結果の配列を確保します。

たとえば `type Pair<T> = (T, T);` を宣言して `Pair<i64>` を使うと、二つの要素はどちらも `i64` です。生成するタプル型がこの別名から決まったとき、保存した IR と VM では、各要素から右辺の一つ目と二つ目の `T` をそれぞれたどれます。`Pair<i64>` を書いた場所は別名の使用箇所に残ります。[入れ子の例と検証](../../src/ir/image/tests/tuples.rs)

Rust API で [`ast::AppliedType`](../../src/ast.rs) を直接組み立てる場合は、新しい `tuple_span` 欄に、ソースに書いたタプル型の丸括弧を含む範囲を `Some` で指定します。通常のジェネリック型や型推論で得たタプルには `None` を指定します。

## 開発版での検査

`type A = [B]; type B = A;` のような循環は、値を作る前に参照元で診断します。例えば `type Pair<T> = (T, T);` を何重にも使うと、右辺を展開した後の型は急速に大きくなります。現在の[展開処理](../../src/modules/resolve/aliases.rs)では、同時に解決する宣言を 16 件までとし、展開中の型の入れ子にもパーサーの上限を適用します。1 回のコンパイルで複製する型の要素は 65,536 個、そこに含む名前の合計は 4 MiB までです。上限を超えたときは展開を求めた位置を報告します。

[回帰試験](../../tests/modules/type_aliases.rs)では、別名を使った版と同じ位置に型を直接書いた版の IR、他のファイルの型を使うときの公開範囲、保存した IR・VM の動作も照合します。
