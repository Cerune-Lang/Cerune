# どの型を使うと何を確かめられるか

[English](type-choices.en.md) · [型の一覧](../reference/language.ja.md#型) · [型を拡充する提案 #763](https://github.com/Cerune-Lang/Cerune/issues/763)

倉庫 12 に荷物 12 が届きました。数が同じでも、倉庫を探す関数に荷物の番号を渡したら、実行前に気付けるでしょうか。まず Cerune v0.13.0 で試せる例を見てから、新しい型がほしくなる場面を考えます。

## 番号の取り違えを見つける

次を `ids.ceru` に保存し、`cerune run ids.ceru` を実行します。12 番の倉庫は港にあります。

```cerune
type WarehouseId { value: u64 }
type ParcelId { value: u64 }

fn at_harbor(id: WarehouseId) -> bool {
    return id.value == 12u64;
}

warehouse: = WarehouseId { value: 12u64 };
parcel: = ParcelId { value: 12u64 };
print(at_harbor(warehouse));
```

出力は `true` です。最後の行を `print(at_harbor(parcel));` に変えると、コンパイラが `parcel` を指し、`expects WarehouseId, found ParcelId` と報告します。フィールドが同じでも、[名前付き積型](product-types.ja.md)の宣言ごとに型が決まるからです。このように値を 1 個包んで用途ごとに型を作る方法を **newtype** と呼びます。番号が実在するかは倉庫の一覧で調べます。

開発版の**型の別名**は既存の型に読みやすい名前を付けます。`type Mass = i64;` と書くと、 `Mass` を受け取る関数に `i64` をそのまま渡せます。グラムとキログラムの混同も検出したい場合は、上の例のように専用の型を定義し、単位を変換する関数で値を渡します。

開発版で `cerune run examples/parcel_types.ceru` を実行します。[荷物を選ぶ例](../../examples/parcel_types.ceru)では、`count_heavy` のループと `filter` が同じ判定関数 `heavy`（`Predicate<Mass>` 型）を使います。どちらも 5 個の荷物を順に 1 回ずつ調べ、500 g を超える荷物は 3 個と分かります。

個数だけなら、`count_heavy` のように条件に合うたびにカウンタを 1 増やせば十分です。重さを後で使うなら、`filter` で `[550, 700, 550]` を入力順に並べた配列 `Batch<Mass>` を受け取れます。この例では作業用と戻り値の配列に合わせて 48 バイト必要です。コマンドの末尾に `--array-heap-limit 47` を付けると、ループの答え `3` を表示した後、`filter` が[戻り値をコピーするところ](collection-transform.ja.md#選んだ荷物を保存する容量)で止まります。

## 記録があるか、いくつ増えたか

リポジトリの先頭で `cerune run examples/lookup_field.ceru` を実行します。[在庫の例](../../examples/lookup_field.ceru)は、倉庫番号を昇順に並べた配列から [`equal_range`](ordered-lookup.ja.md) で一致する範囲を求め、全行を読んだ結果と照合します。数値として読めた 3 件を抜き出します。

| 倉庫 | 入出庫の記録 | 記録があるか | 件数と増減の合計 |
| --- | --- | --- | --- |
| 10 | `4, -3, 8` | ある | `(3, 9)` |
| 11 | なし | ない | `(0, 0)` |
| 12 | `2, -2` | ある | `(2, 0)` |

11 番と 12 番の合計はどちらも 0 です。開発版の[在庫の例](../../examples/inventory_map.ceru)では、**集合** `Set<T>` に記録のある番号を 1 回ずつ登録し、**辞書** `Map<K, V>` に番号ごとの件数と合計を保存します。11 番を引くと `None`、12 番を引くと `Some{value: (2, 0)}` が返ります。

整列済みの配列では二分探索が使えます。開発版の[辞書と集合](collection-map-set.ja.md)は、番号が最初に現れた順に並べ、先頭から `==` で探します。[登録と検索の計測](../../experiments/timing/README.md#在庫の記録を追加して倉庫番号で引く)では、集計値を引く時間が短くなり、更新時にコピーする配列の使用量が増えました。今後 [#671](https://github.com/Cerune-Lang/Cerune/issues/671) でハッシュ表を検討するときは、等しいキーのハッシュ値が一致し、異なるキーのハッシュ値が重なっても両方を引けるか確認します。

Cerune コンパイラにも例があります。Rust で書かれた[関数の登録処理](../../src/semantic.rs)は辞書で名前から関数番号を引き、[列挙型の検査](../../src/sums.rs)は集合で選択肢の重複を見つけます。

## 箱の中の荷物をたどる

箱には荷物が 2 個入り、その一方がまた箱かもしれません。次の `tree.ceru` は、荷物と箱を同じ配列に並べ、箱の中身を添字で表します。

```cerune
enum Load { Parcel { grams: i64 }, Pair { left: i64, right: i64 } }

fn weight(borrow loads: [Load], i: i64) -> i64 {
    return match loads[i] {
        Load::Parcel { grams: g } => g,
        Load::Pair { left: a, right: b } =>
            weight(borrow loads, a) + weight(borrow loads, b),
    };
}

loads: = [Load::Parcel { grams: 500 }, Load::Parcel { grams: 550 },
          Load::Pair { left: 0, right: 1 }];
print(weight(borrow loads, 2));
```

`cerune run tree.ceru` で添字 2 の箱を開くと、0 番の 500 g と 1 番の 550 g が足され、`1050` が出ます。`right: 1` を `right: 0` に変えると、同じ荷物を 2 回数えて `1000` になります。1 個として数えたい場合は、訪れた番号を記録します。

- `right: 3` なら `loads[i]` が範囲外です。`right: 2` なら自分自身をたどり、[呼び出しの深さの上限](recursion.ja.md)で止まります。子の添字を 0 以上、親の添字未満に制限すると、必ず小さい番号に進みます。
- `Pair { left: Load, right: Load }` と子を直接持たせると、値全体に必要な大きさが有限に決まらず、型検査で `infinite size` と報告されます。再帰型を扱う案では、子を指す番号や参照を格納する場所と、子を解放する時期を決めます。
- 今の [`borrow`](slice-parameters.ja.md) は呼び出し中だけ配列を読みます。汎用の参照型で荷物を指し続けるなら、同じ荷物を指す 2 か所からの更新、削除後の参照、配列を広げて置き場所が変わる場合の扱いも必要です。

## エディタで月の絵文字を選ぶ

開発版の[月を探す例](../../examples/scalar_positions.ceru)では、`"港のCafe\u{301}🌙"` を [`std:string::scalars`](standard-library.ja.md) の `next` で順に読みます。「港」は 3 バイトで、先頭のバイトは 230 です。月を表す `Scalar` の `start` は 12、`end` は 16 です。この 2 つの位置を `std:string::slice` に渡すと、UTF-8 の 4 バイト分の `🌙` を取り出せます。

UTF-16 の列番号を使うエディタで月を選ぶ範囲は、行頭を 0 として 7 列目から 9 列目の手前までです。`e` と結合記号 `\u{301}` は各 1 単位、`🌙` は 2 単位を使います。行全体を `fold` で数えると、Unicode スカラー値は 8 個です。

## 新しい型を検討する前に

以下は [#763](https://github.com/Cerune-Lang/Cerune/issues/763) の候補を比べるための例です。右端は採用を決める前に確かめたい点です。

| 候補 | 今の型や関数でできること | 追加で必要になる規則や試験 |
| --- | --- | --- |
| `char`（[関連提案 #675](https://github.com/Cerune-Lang/Cerune/issues/675)） | 文字列を順に読むなら `string` と `next` が使える。`Scalar` は手でも組み立てられ、`value` にサロゲートの `55296`（`U+D800`）も入る | 整数から作った値も常に有効なスカラー値として関数に渡したい場合は、`char` への変換時にサロゲートと `U+10FFFF` を超える値を検出する案を試す |
| `unit` と `never` | `-> void` は値を返さずに終了する。`enum Saved { Done }` なら成功を表す値 `Saved::Done {}` を渡せる | `unit` は値が 1 個で、空の組を関数へ渡せる。`never` は値が 0 個で、呼び出し元へ戻らない処理を表す。分岐の型や関数から戻る経路をどう調べるか決める |
| トレイト・インターフェース、型制約 | [数値の制約](generic-functions.ja.md)は `Integer`、`Float`、`Number`。[名前順の整列](../../examples/symbol_order.ceru)なら比較関数を渡せる | 比較・ハッシュを一組で要求する場合に、実装の選び方、候補が重なったときの診断、実行時に選ぶ場合の費用を調べる |
| `i128`、`u128`、任意精度整数（BigInt） | `u64` の最大値に 1 を足すと桁あふれで止まる。上位・下位の 2 個の `u64` で 128 ビットを保持できる | 128 ビットなら桁上がり、符号、変換と外部への渡し方を確認する。桁数を増やすなら確保量の上限と失敗時の値も決める |
| 十進数（decimal）・複素数（complex） | 金額の 0.10 + 0.20 は 0.01 単位の整数で 10 + 20 = 30。実部・虚部を持つ積型と関数で `i × i = -1` を計算できる | 十進数は小数点の位置と丸め、複素数は精度と比較方法を決め、まず関数で試す |
| `f16`、`bf16`、SIMD ベクトル、テンソル | [並列計算](compute.ja.md)では配列を処理できる。縦 2、横 3 の表なら 6 要素と行列の大きさで表せる | 低精度への丸めと加算時の精度、5 個を 4 個ずつ処理するときの余り 1 個、行列の大きさの不一致、CPU と GPU での並び方を調べる |
| ポインタ、アドレス、配置とアラインメント | [C 関数への転送](c-ffi-bytes.ja.md)では、`u8` の 4 要素を連続した 4 バイトとして渡せる | 外部と値を渡す約束（ABI）に沿って、アドレス幅、フィールドの位置、先頭を何バイト単位にそろえるか、読み書きの権限と解放者を決める |
| タスク（Task）、通信路（Channel）、共有資源 | [非同期の入出力](async-io.ja.md)では `std:task` の受付番号で子プロセスや TCP の結果を 1 回受け取れる | [汎用タスク #676](https://github.com/Cerune-Lang/Cerune/issues/676) では渡した値を誰が持つか、通信路が満杯のときの待機、同時更新、取消と完了が重なるときの回収・解放を調べる |

## どの書き方から試すか

[書き方の比較 #694](https://github.com/Cerune-Lang/Cerune/issues/694) を続ける場合の優先順案です。既存の例で確かめられるものから始めます。

1. **命令型・手続き型、関数型・式指向、ジェネリック。** 開発版の[荷物の例](collection-transform.ja.md)はループでも `map` と `fold` でも 1,650 g です。配列の上限が 48 バイトなら完了し、47 バイトならループの合計を表示した後、`map` の戻り値のコピーで止まります。判定を関数に移したときは呼び出し回数を、整列の対象を変えたときは同じキーの順序を調べます。
2. **データ指向、宣言型・問い合わせ、オブジェクト指向。** 在庫表を列ごとに置き、全行の走査と `GROUP BY` を使う問い合わせで 12 番の 2 件と 11 番の欠落を照合します。操作を続けて書くだけなら開発版の[点の移動](../../examples/point_path.ceru)で `start.move_right(5)` が `move_right(start, 5)` を呼びます。型ごとに同名の操作を選ぶ必要があるかを調べます。
3. **並行・並列、コンパイル時の計算、専用言語とメタプログラミング。** 取消時の解放と並列計算の失敗位置を検査します。[送信長の表](../../examples/packet_sizes.ceru)は定数計算と実行時の計算で `[4, 4, 4, 8]` になります。[入力表からコードを生成](../../experiments/timing/matching_rows.rs)する場合は、診断から元の欄まで戻れるか確かめます。

開発版の[構文プロファイル](syntax-profile.ja.md)で `let`、`infer`、ブロックの表記、条件の括弧を選んでも、ループと関数値を組み合わせられ、型と評価順は共通です。[#654](https://github.com/Cerune-Lang/Cerune/issues/654) に沿って、整形の前後でエラーが同じ式を指すかも確認します。

新しい型は、手計算した期待値を用意し、HIR・MIR・SSA・VM と対応する[生成先](targets.ja.md)で出力、外部操作の順序、停止理由と位置を照合します。未対応の生成先では、自動変換を避け、型と位置を示す診断を求めます。[中間表現](ir-stages.ja.md)から元の式をたどり、最適化前後のコピー、確保・解放、所要時間も比べます。
