# 型引数を持つ関数と型の宣言

[English](generic-functions.en.md)

## 書き方

```cerune
fn first<T, const N: i64>(values: [T; N]) -> T {
    return values[0];
}
const COUNT: u8 = 2;
print(first::<string, COUNT>(["日本語", "予備"]));
```

| 指定 | 意味 |
| --- | --- |
| `T` | 型の仮引数。数値、`bool`、`string`、タプル、名前付き型、固定長配列、動的配列などを指定できる |
| `const N: i64` | 正の配列長の仮引数。型の`[T; N]`と本文のi64値として使える |
| `::<string, COUNT>` | 宣言順に全引数を明示。長さは接尾辞なしの正の整数リテラル、整数定数名、外側の長さ仮引数 |
| `pub fn` | 通常の公開関数と同じ。`alias::first::<T, N>(values)`で呼ぶ |

型引数の既定値と独自の trait は検討中です。[型引数を持つ enum](sum-types.ja.md) と[再帰呼出し](recursion.ja.md)を使えます。長さは1〜i64の最大値で、配列として使う際には既存の格納量上限も適用します。任意の定数式は引数へ直接書かず、名前付き定数で計算します。

## 値から関数の型と配列長を決める

[generic_inference.ceru](../../examples/generic_inference.ceru) では、同じ配列を二つの書き方で渡しています。

```text
packet: [u8; 3] ──→ count(packet) ──→ [T; N] と照合 ──→ T = u8, N = 3 ─┐
                    count::<u8, 3>(packet) ────────────────────────────┴─→ 同じ関数 → 3
```

| 呼出し | 型の決め方 |
| --- | --- |
| `keep(7u8)`、`keep(packet[2])` | 接尾辞、配列の要素型から `u8` を得る |
| [`count(borrow rows[i].values)`](../../examples/dynamic_arrays/indexed_slice.ceru) | `Row` が `values: [i64]` を持ち、仮引数が `borrow values: [T]` なら `T = i64`。添字は実行時に一度だけ評価する |
| `read(borrow rows[i])` | `rows: = array_copy([Row::<u8> { value: 7 }]);` の場合、要素型は `Row<u8>`。仮引数が `borrow row: Row<T>` なら `T = u8`。[`array_copy_range` と `array_append` でも元の要素型を引き継ぐ](../../tests/support/generic_inference.rs) |
| `first(names)` | `names` の型が `Pair<string>` なら、仮引数 `Pair<T>` の `T` は `string` |
| `keep(first(names))` | 内側の関数の戻り値が `string` に決まってから外側を調べる |
| `pick((1, true), (2u8, false))` | 両引数が同じ `T` なら、対応する位置を照合し、`1` にも `u8` を使う。入れ子も同様に照合する |
| `keep(7)` | 数字だけでは型が決まらない。例えば `keep::<u8>(7)` と書く |
| `same(1u8, 2i64)` | 両引数に同じ `T` が必要なら、二つ目の引数の位置と両方の型を示す |

まず各引数から分かる型と長さを集めます。文字列、真偽値、数値の接尾辞、明示変換、型の決まった名前、配列、具体化済みの型や単一の型名を返す呼出しが手掛かりです。例えば `[u8; N]` に `[7, 8]` を渡すと、要素数から `N = 2` が決まります。`type Cell<T> { values: [T] }` の場合は、`Cell<u8>` の `values` を `[u8]` として照合します。代入先の型や算術式だけが手掛かりのとき、またはフィールドの宣言に `Pair<T>` のような型、タプル型、関数型が直接現れるときは、必要に応じて `::<...>` で全引数を宣言順に指定します。

`cerune emit-ir examples/generic_inference.ceru` の `inferred` 行は、型と長さごとに最初の手掛かりになった引数のファイルとバイト範囲を示します。

## 型と長さを指定した関数値

一つの処理を複数の型で使うとき、v0.14.0 開発版では `fn 名前::<...>` に型と長さを宣言順にすべて書いて、関数を値として渡せます。呼び出し側で処理を選び、受け取る側は引数と戻り値の型を指定します。

```cerune
fn column<T: Integer, const N: i64>(index: T) -> i64 {
    return i64(index) % N;
}

read: fn(u8) -> i64 = fn column::<u8, 4>;
print(column::<u8, 4>(6u8));
print(invoke(read, 6u8));
print(invoke(read, 8u8));
```

表の左上を 0 として、右へ順番にマスに番号を付けます。表を 4 列にすると、6 番のマスは列 2、8 番は列 0 です。最初の二つの `print` は同じ関数を呼ぶので、出力は順に `2`、`2`、`0` になります。

| 式 | 型が決まるとき | 本文を実行するとき |
| --- | --- | --- |
| `fn column::<u8, 4>` | 型引数に `u8`、長さに `4` を指定し、`fn(u8) -> i64` を得る | この関数値を使って `invoke` を呼んだとき |
| `column::<u8, 4>(6u8)` | 同じ型と長さに決まる | この式を評価するとき |
| `invoke(read, 6u8)` | `read` の型から引数と戻り値の型が分かる | `read` と引数を左から一度ずつ評価した後 |

`N` は関数の型に現れないので、`fn(u8) -> i64` だけでは列数を決められません。`fn column::<u8, 3>` に替えると `read` の型を保ったまま、最後の 2 行は `0`、`2` になります。

公開関数には `fn grid::column::<u8, 4>` のようにモジュール名を付けられます。外側の関数にある型や長さの仮引数も指定できます。型の制約と関数の本文は選んだ型ごとにコンパイル時に検査します。たとえば `fn column::<bool, 4>` は、値を作る式の `bool` で `Integer` の条件に合わないことが分かります。引数と戻り値には[関数値の規則](../reference/language.ja.md#関数を値として渡す)が適用されます。

`emit-ir` で上のプログラムを見ると、`instantiate column::<u8, 4>` は一つです。`function value` と `specified` には関数を選んだ式と各引数の位置、`call` には直接呼び出した式の位置が出ます。`lower function-dispatch` からは `invoke` の位置をたどれます。[保存後の確認手順](owned-routes.ja.md#型引数を指定した関数値を保存する)も参照してください。

Rust から調べるときは、[構文木](../../src/ast.rs)の `ExprKind::FunctionRef` にある `generic_arguments` で原文の指定を読み、`GenericOrigin.calls` でどの式がその具体化を選んだかをたどれます。`GenericUse` を組み立てる場合、`function_value` は関数値のときだけ、`inferred` は呼び出しの引数から推論したときだけ `true` にします。`argument_spans` は宣言順に、明示した型や長さ、または推論に使った値引数の位置を示します。

## 関数値から入力と戻り値の型を決める

```cerune
fn apply<T, U>(f: fn(T) -> U, x: T) -> U { return invoke(f, x); }
fn positive(n: u8) -> bool { return n > 0u8; }
print(apply(fn positive, 7));
```

`fn positive` の型から `T = u8` と `U = bool` が決まります。`apply` は `7` を `u8` として `positive` に渡し、`true` を返します。変数に保存した関数値でも同じ結果になります。`fn() -> T` なら戻り値の型から、`fn(T) -> void` なら引数の型から `T` を決められます。

[同名の変数を探す例](../../examples/lookup_binding.ceru)では、`fn [name: string](entry: Binding) -> bool` を渡します。`name` は判定に使う文字列で、検索のたびに渡す引数は `Binding` 一つです。`rposition_if` の `T` は、借りた列の要素型と判定関数の引数型の両方から `Binding` に決まります。

タプルや型引数のあるレコード、列挙値でも、関数の宣言から各要素の型を調べます。[型推論の試験](../../tests/support/generic_callbacks.rs)では、呼出しより後に宣言した `fn flip(pair: (u8, bool)) -> (bool, u8)` を `apply(fn flip, (7, false))` に渡します。`7` は `u8`、戻り値は `(false, 7)` です。別の例では `apply((first(), 255), keep(fn read))` の第2引数から `255` の型が `u8` に決まります。実行時は `first()`、`keep(fn read)` の順に一度ずつ評価します。

たとえば `get<T,U>(p:(T,U), f:fn(T)->u8)` に `(10,id(true))` と `fn read` を渡します。`read` の引数が `u8` なら、先頭の `10` は `u8` です。次の要素は `id(true)` が返す `bool` になります。v0.13.0 で条件式や配列に包んだタプルの型を決められないときは、`(10u8,id(true))` と型を明記できます。

[容量を確かめる試験](../../tests/dynamic_arrays.rs)では、`i64` を二つ持つ動的配列をレコード `x` に入れます。`touch(x)` でも `invoke(fn touch, x)` でも、元の配列に16バイト、引数に16バイトを使います。呼出し先を選ぶ補助関数は、用意した引数をそのまま選んだ関数に渡します。上限を31バイトにすると、どちらも引数 `x` の位置で止まり、`touch` の呼出し前に診断が出ます。

[測定値の検索](../../examples/first_alert.ceru)では `over(18)` が基準値を保存した関数を返します。`position_if` が渡す引数は測定値一つです。基準値を変えても判定関数の型は `fn(i64) -> bool` のままです。

[ループで直接比較する場合と判定関数を使う場合の試験](../../tests/support/generic_callbacks.rs)で、読んだ測定値と結果を照合できます。

| 探す範囲と条件 | 順に調べた値 | 範囲内の位置 |
| --- | --- | --- |
| 全体で 18 を超える | 17、19 | 1 |
| 2 番目から先で 22 を超える | 19、23 | 1 |
| 全体で 26 を超える | 17、19、23、20、26 | 該当なし |

判定関数の呼出しは合計 9 回です。`cerune run examples/first_alert.ceru --call-depth-limit 1` では、`position_if` の中で判定関数を呼ぶ `invoke` の位置で停止します。上限 2 で 3 件とも結果を受け取れます。呼出し先を選ぶためにコンパイラが作る補助関数は、深さに加算する対象から外れます。

### 比較関数の型とエラーの位置

`ordered::equal_range_by` は、整列した配列の要素と検索キーを比べます。要素がキーの前なら負の整数、同じ位置なら 0、後なら正の整数を返す関数が必要です。次の例で `fn less` は「前に来るか」だけを返すので、結果の型が合いません。

```cerune
import "std:collections::ordered" as ordered;
fn less(a: i64, b: i64) -> bool { return a < b; }
items: [i64; 3] = [1, 2, 3];
print(ordered::equal_range_by(borrow items, 2, fn less));
```

v0.14.0 開発版は 4 行目の `fn less` に ``argument `compare` expects fn(i64, i64) -> i64, found fn(i64, i64) -> bool`` と表示します。整数の昇順なら、[整数の制約](#引数に使える数値型を指定する)を持つ `ordered::equal_range(borrow items, 2)` で `(1, 2)` が得られます。レコードと名前のように型の違う値を比べるには、[シンボル表の比較関数](../../examples/symbol_lookup.ceru)を使えます。

コンパイラは引数を読み取るときに式の位置と型を記録し、型引数が決まった後に、呼び出す関数の仮引数と照合します。同じ型を使う別の関数がプログラム中にあっても、ここに渡した関数を検査します。エディタの[診断の試験](../../tests/support/editor_session.rs)では、日本語や絵文字に続く引数を正しく指すことも確認します。

### キーを比べる関数と格納先を選ぶ関数を一緒に渡す

`KeyOps<K>` に二つの関数を入れると、どちらにも同じ型 `K` のキーを渡せます。次の例では、整数の一の位で 10 個の格納先（バケット）から一つを選び、数そのものを比べてキーの一致を調べます。

```cerune
type KeyOps<K> { equal: fn(K, K) -> bool, bucket: fn(K) -> u64 }
fn same(a: u64, b: u64) -> bool { return a == b; }
fn digit(n: u64) -> u64 { return n % 10u64; }

ops: = KeyOps::<u64> { equal: fn same, bucket: fn digit };
print(invoke(ops.bucket, 11u64) == invoke(ops.bucket, 21u64));
print(invoke(ops.equal, 11u64, 21u64));
```

11 と 21 の一の位はどちらも 1 なので、最初の出力は `true` です。二つ目は整数を比べた結果の `false` です。こうして同じバケットに入るキーを見分けられます。逆に `equal` が `true` を返す二つのキーには、`bucket` が同じ番号を返すようにします。

v0.14.0 開発版では、`bucket: fn digit` を `bucket: fn same` に替えると、`bucket` に渡した `fn same` を指して ``field `bucket` expects fn(u64) -> u64, found fn(u64, u64) -> bool`` と報告します。`bucket` の欄を省くと、`KeyOps::<u64> { equal: fn same }` 全体を指して ``missing field `bucket` for type `KeyOps<u64>`` と表示します。[診断の試験](../../tests/support/generic_callbacks.rs)では、ほかの式で `fn digit` を使っていても同じ場所を指すことを確かめます。

## レコードの借用と操作の指定

v0.14.0 開発版の `T: Record` は、`T` に名前付きの積型を指定できることを表します。たとえば配送伝票に記入する荷物の個数と総重量は、箱ごとに重さを記録した便と、同じ重さの箱をまとめた便で求め方が変わります。[配送伝票の例](../../examples/borrowed_operations.ceru)では、どちらの便にも必要な二つの関数を `BatchOps<T>` の欄に書きます。

```cerune
type BatchOps<T: Record> {
    count: fn(borrow T) -> i64,
    grams: fn(borrow T) -> i64,
}

fn manifest<T: Record>(borrow batch: T, ops: BatchOps<T>) -> (i64, i64) {
    return (invoke(ops.count, borrow batch), invoke(ops.grams, borrow batch));
}
```

- `T: Record` と書くと、`borrow batch: T` でレコードを借りて読めます。`Batch<i64>` やその[別名](type-aliases.ja.md)も使えます。必要な欄があるかは、具体的な型を当てはめて関数の本文を検査するときに決まります。
- `fn(borrow T) -> i64` は、同じ型のレコードを借りて整数を返す関数の型です。`count` に値渡しの関数を指定すると、その関数を渡した位置で引数の違いが分かります。
- 呼び出し側が便に合わせて関数を選びます。1 便目は `fn count::<i64>` と `fn sum_weights`、2 便目は `fn count_boxes` と `fn weigh_lots` を渡します。`manifest` は配列を借りたまま両方の集計を行い、順に `(3, 900)`、`(5, 1200)` を返します。

`cerune run examples/borrowed_operations.ceru --array-heap-limit 56` で試せます。1 便目の重さ 3 個に 24 バイト、2 便目の箱数と重さ 2 組に 32 バイトを使います。上限を 55 にすると、2 便目の一覧を作る `array_copy` で止まります。[配列の使用量の試験](../../tests/dynamic_arrays.rs)では、二つの集計値と停止位置を確認します。

## 引数に使える数値型を指定する

[generic_constraints.ceru](../../examples/generic_constraints.ceru) の `low_bit` は整数の一番下のビットを返します。

```cerune
fn low_bit<T: Integer>(bits: T) -> T { return bits & 1; }
print(low_bit(253u8));
```

```text
253u8 ─→ T = u8  ─→ Integer に該当 ─→ low_bit::<u8> ─→ 1
false ─→ T = bool ─→ 引数 false の位置と、宣言の Integer の位置を表示
```

| 指定 | 渡せる型 | 使い方 |
| --- | --- | --- |
| `T: Integer` | `i8`・`u8` から `i64`・`u64` までの整数8種 | ビット演算 |
| `T: Float` | `f32`、`f64` | 小数を保つ割算 |
| `T: Number` | 上の10種 | `type Range<T: Number>` や `enum Reading<T: Number>` |

上の三つの名前は型仮引数の `:` の直後で意味を持ちます。関数、`type`、`enum` で同じ書き方を使えます。条件に使える名前は宣言を読むときに検査します。具体的な型が決まると、呼出しや型の使用箇所で条件を検査し、次に本文の演算を検査します。たとえば `T: Number` の関数で `&` を使った場合、`T = f32` では本文の `&` が型エラーになります。

`emit-ir` の `constraint T: Integer = u8` 行から条件を書いた場所へ、`inferred` 行から型が決まった引数へ戻れます。Rust で AST を作る場合は `GenericParameter.constraint` に条件とその位置を、`GenericOrigin.parameters` に宣言順の仮引数を渡します。条件を省く場合は `None` です。独自の trait や演算子の定義は今後の検討項目です。

## 同じ型の二つの値を組にする

```cerune
type Pair<T> { first: T, second: T }
names: Pair<string> = Pair::<string> { first: "空", second: "海" };
print(names.second);
```

左辺の `Pair<string>` は変数の型です。右辺の `Pair::<string> { … }` は二つの文字列を受け取ります。上の例は `海` を表示します。

[generic_pairs.ceru](../../examples/generic_pairs.ceru) を `cerune emit-ir` で開くと、`instantiate type Pair<string>` の下に定義と各使用箇所のソース位置が並びます。同じ宣言から作った同じ型を複数のファイルで使っても、具体化は一度です。配列長を定数名で書いた場合も、値が同じなら同じ型になります。

型の宣言には型引数を指定できます。長さも変えたいときは、例の `Pair<[i64; 2]>` のように配列を型引数にします。フィールドの既定値が呼び出す関数や、その関数が使う型も順に具体化します。

## 型検査と値の意味

仮引数名の重複、組み込み型名との衝突、同じスコープの型・関数・定数・import別名との衝突を禁止します。関数の値引数やローカル束縛で仮引数名を隠せません。型の仮引数を値に、長さの仮引数を型に使う場合も診断します。

型を指定すると、引数・戻り値・本文の型注釈を置換し、通常の関数と同じ規則で検査します。例えば`a + b`を含む関数はi64では使えても、連結を持たないstringではエラーです。数値変換に型仮引数を使う場合は`convert<T>(value)`と書きます。`T(value)`や`T { ... }`は型仮引数による構築構文として扱いません。

コンパイラはすべてのテンプレートの構文と仮引数の宣言を検査し、モジュールの読み込み時に名前と公開範囲を確認します。実行する関数の生成と本文全体の型検査は、型や長さを指定して具体化するときに行います。短絡評価で呼び出しを飛ばす場合も、その呼び出しに対応する関数を具体化して型検査します。

冒頭の `first<T, const N: i64>` では、`const N` は配列の長さを受け取る仮引数です。v0.13.0 では、渡す長さを [`const fn`](constants.ja.md) で計算して `COUNT` と名付けられます。`first::<string, COUNT>` は実行時に呼び出します。自作の関数を定数の初期化式から呼ぶには、`const fn` で宣言し、引数と戻り値に具体的な数値型や `bool` を指定します。

型引数と長さはコンパイル時に決まります。呼び出すときは引数を左から一度ずつ評価します。短絡評価で呼び出しを飛ばすときは引数も飛ばします。値渡しの引数と戻り値は、受け取った側で配列やレコードを変更しても元の値が保たれます。`borrow` 引数では、呼び出し中に元のレコードや配列の範囲を読み取れます。`invoke` にも同じ規則が適用されます。文字列のバイト列と不変性、数値の正確な変換、異常停止の条件は通常の関数と共通です。

## Rust から関数型を調べる

v0.14.0 開発版で `ast::TypeRefKind::Function` を読むツールは、`parameters` の各要素を `FunctionTypeParameter` として受け取ります。従来の `TypeRef` は `type_ref` にあり、`borrow` には借用を指定した語の位置が入ります。型制約を列挙するコードには `TypeConstraint::Record` を加えます。`parser::SourceSyntax` の `function_type_borrows` を使うと、整形時に関数型の `borrow [T]` と変数を参照する式 `borrow[i]` を見分けられます。

## 具体化と観測

共通フロントエンドで通常の型付き関数へ具体化し、その後に配列長解決、直和型の展開、型検査、Cerune IR生成を行います。VM・C・LLVM・QBE・WAT・Windows/Linux ASM・自前オブジェクトは、同じ具体化済みのIRを使います。

同じテンプレートと確定した型・長さの組み合わせは再利用します。`[i64; COUNT]`と`[i64; 2]`も、COUNTが2なら同一です。名前付き型はモジュールを含めた型の同一性を保ちます。内部関数名の`$generic_*`は利用者の識別子と衝突しません。生成先では使用できる文字へ変換し、関数IDで識別します。

```text
; instantiate first::<u64, 2> [definition source=0 bytes=0..72]
;   call [source=0 bytes=100..146]
;   call [source=0 bytes=185..209]
fn %$generic_0_first@0(%values@0: [u64; 2]) -> u64 {
  ...
}
```

IRには定義のSpan、具体化した引数、各呼び出しのSpanを保持します。構造化IRは型・長さ引数それぞれの記述位置も保持します。型引数の`[i64; COUNT]`も定数長の参照として残し、元のASTから型を問い合わせられます。本文の式のSpanは定義位置のままで、具体化ごとにNodeIdを割り当てます。型エラーには該当する具体化と呼び出し位置を補足します。同じ定義位置に複数の具体化がある場合は候補を併記します。実行時停止は元の本文の失敗式と停止前出力へ戻れます。これらは観測情報であり、実行中の値を書き換える権限ではありません。

再帰に対応します。解決済みの型・長さを本文の処理前に登録し、同じ組合せへの呼出しは処理中でも再利用します。本文は処理待ち一覧から登録順に具体化し、コンパイラの再帰callへ積みません。構造体の既定値からの呼出しも通常の実行時深さ検査を使います。展開は一回のコンパイルで256具体化・深さ64までです。未使用の型引数にも既存の型ごとの格納量制限を適用します。

## 動作例と検証

| 例 | 確認するもの |
| --- | --- |
| [generic_functions.ceru](../../examples/generic_functions.ceru) | 集計、文字列配列の更新、u64・f64・構造体・直和型・入れ子配列 |
| [generic_evaluation_order.ceru](../../examples/generic_evaluation_order.ceru) | 引数の左からの評価、型・長さの転送、短絡 |
| [modules/generic_functions.ceru](../../examples/modules/generic_functions.ceru) | 公開関数・型・定数と、実装内部の非公開サイズ |
| [観測fixture](../../tests/fixtures/observation/generic-functions/source.ceru) | 同じソースのIR・bytecode・C・LLVM・QBE・WAT・ASM |

`cargo test --test generic_functions --test modules`で意味と診断を検査します。共通ケースを各経路で実行し、正常出力はバイト単位、失敗は停止コード・ソース位置・先行出力を比較します。
