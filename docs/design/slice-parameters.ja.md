# 配列の範囲を関数に渡す

[English](slice-parameters.en.md) · [名前付き積型の借用](borrowed-records.ja.md)

`sum(borrow readings[1 .. 3])` は `readings[1]` と `readings[2]` を呼出し中だけ読みます。配列の宣言が `[i64; 3]` でも `[i64]` でも、受け取る関数の書き方は同じです。

```cerune
fn sum(borrow values: [i64]) -> i64 {
    mut total: i64 = 0;
    for (value: infer in borrow values) { total = total + value; }
    return total;
}
fn keep(borrow values: [i64]) -> [i64] { return array_copy(values); }

mut readings: [i64] = array_copy([10, 20, 30]);
print(sum(borrow readings[1 .. 3]));       // 50
saved: [i64] = keep(borrow readings[1 .. 3]);
readings[1] = 90;
print(saved);                             // [20, 30]
```

[実行例](../../examples/dynamic_arrays/slice_argument.ceru) の出力は `50` と `[20, 30]` です。HIRでは元の配列を読むための引数と、範囲の両端を渡します。要素を読むときは、添字がその範囲の長さに収まることを確かめてから、開始位置を足します。固定長配列を渡すと、`emit-ir` の `array.borrow-fixed` に元の束縛と要素数が現れます。[固定長配列の例](../../examples/dynamic_arrays/fixed_slice_argument.ceru) では読み取りに使う動的配列の領域は0バイトです。2件の `i64` を保存するときだけ16バイトを使います。

| 操作 | 約束 |
| --- | --- |
| `borrow readings` | 名前のある配列全体を渡す。呼出し中、要素の所有者は呼出し元に残る。 |
| `borrow packet.body.bytes[2 .. 4]` | `packet.body` の動的配列 `bytes` から 2 要素を借りる。`packet` に新しい値を代入できるのは、呼び出しやループが終わった後。 |
| `borrow readings[first .. end]` | `first`、`end` の順に一度ずつ評価し、`0 <= first <= end <= array_len(readings)` を検査する。両端が等しければ長さ0。 |
| `values[i]`、`array_len(values)` | 添字は範囲の先頭を0とする。長さ2のスライスで `values[2]` を読むと、元の配列の続きに要素があっても添字エラーで停止する。 |
| `borrow values[a .. b]` | 受け取った範囲を基準に、別の関数へその一部を渡す。 |
| `array_copy(values)`、`array_copy_range(values, a, b)` | 選んだ要素を所有する配列を作る。これを変数やフィールドに保存したり、関数から返したりできる。 |
| `array_append(values, item)`（開発版） | 借りた範囲の末尾に 1 件加えた新しい配列を返す。範囲が空なら結果は `[item]`。 |

借用は呼出し元が `borrow` の対象を選んだ時点から、関数が戻るまで続きます。両端の式や後続引数がその配列に追加しようとすると、型検査で該当箇所を示します。同じ配列を複数の引数から読むことはできます。呼出し前に評価済みの引数の副作用と、関数から戻った後の再代入は従来どおりです。

### 借りた範囲に 1 件加えて返す（v0.14.0 開発版）

```cerune
fn extend(borrow values: [i64], item: i64) -> [i64] {
    return array_append(values, item);
}
data: = array_copy([90, 10, 20, 30, 99]);
print(extend(borrow data[2 .. 4], 40));
```

結果は `[20, 30, 40]` です。元の 5 件と結果の 3 件が同時に存在するため、動的配列の要素に `(5 + 3) × 8 = 64` バイトを使います。`--array-heap-limit 63` では `array_append` の位置で停止します。[回帰試験](../../tests/dynamic_arrays.rs)では、範囲をさらに絞ってから追加する場合と、要素も動的配列の場合を確かめます。

### 登録した道だけを探す（v0.14.0 開発版）

[道を探す例](../../examples/dynamic_arrays/borrowed_fields.ceru)では、`type LinkId = i64;` と宣言し、地点の番号を表す型を `LinkId` と書きます。`graph.edges` の 3 枠には順に `1 → 2`、`2 → 3`、`2 → 1` が入っています。登録中の道は先頭から `graph.length` 件、ここでは 2 件です。最後の枠には削除した道の値が残っています。

```cerune
print(scan(borrow graph.edges[0 .. graph.length], 2, 3));
print(search(borrow graph.edges[0 .. graph.length], 2, 3));
print(search(borrow graph.edges[0 .. graph.length], 2, 1));
print(search(borrow graph.edges, 2, 1));
```

`scan` は `for` で出発点と到着点を順に調べ、最初に一致した道の添字を返します。`search` は同じ条件を判定する関数を `std:collections::search` の `position_if` に渡します。どちらも `2 → 3` を添字 1 で見つけます。`2 → 1` は登録した 2 件の中では `None{}`、全 3 枠を調べると `Some{value: 2}` です。

範囲の検査には、選んだフィールドの長さを使います。例えば `g.left` と `g.right` がどちらも 2 要素なら、`borrow g.left[1 .. 2]` で読めるのは `g.left[1]` だけです。`borrow g.left[1 .. 3]` は `left` の長さを超えるので、呼び出し前に範囲エラーになります。

公開版 v0.13.0 で試すには、別名の宣言を省き、`LinkId` と書いた箇所を `i64` にします。最初の `print` の前に `edges: = graph.edges;` を加え、4 か所の `borrow graph.edges` を `borrow edges` に置き換えます。

### フィールドをどこから読んだか確かめる

次の 3 つのコマンドで最初の `.edges` を探します。出力に現れる番号はコンパイルごとに変わることがあります。

```sh
cerune emit-ir examples/dynamic_arrays/borrowed_fields.ceru
cerune emit-mir examples/dynamic_arrays/borrowed_fields.ceru
cerune emit-bytecode examples/dynamic_arrays/borrowed_fields.ceru
```

| 出力例 | 読み方 |
| --- | --- |
| `array.borrow-fixed(%graph@30.edges, 3)` | 変数 `graph` の `edges` が元の配列。`3` は確保した枠数で、続く範囲の検査に使う。 |
| `array.borrow_fixed %1.edges` | MIR の変数 `%1` から同じフィールドを選択。行末に元の式の番号とバイト位置がある。 |
| `array.borrow-fixed 0.edges 3` | VM は 0 番の変数にある `edges` を読む。 |

配列を渡すために `edges` を新しい変数へコピーする処理を省けます。`graph.length` を計算する処理や、関数に `graph` 自体を値で渡す処理は引き続き個別に確認します。あとで同じプログラムを実行するには、[この例を IR または VM 形式で保存](owned-routes.ja.md#固定長配列のフィールドを借りる)できます。

Rust から命令を扱う場合、開発版の `ir::ExprKind::BorrowFixed` と `bytecode::InstructionKind::BorrowFixed` は `path` に外側から順に `ir::FixedField` を並べます。MIR は `Operation::BorrowFixed { source, path }`、LLVM の `Instruction::BorrowFixed` は `path` にフィールド番号を並べます。変数そのものを渡す場合の `path` は空です。WAT の `Module::uses_fixed_field_views` は、フィールドの借用を含むときに `true` です。配列の直前にはほかの値があり得るため、WAT は読み取る位置と長さを呼出し側の専用領域に記録します。

### 配列から選んだ行の値を読む

[行を選ぶ例](../../examples/dynamic_arrays/indexed_slice.ceru) の `Row` は、動的配列 `values` を持ちます。`index()` は `7` を表示して行番号 `0` を返し、`count` は借りた配列の長さを返します。

```cerune
rows: = [Row { values: array_copy([2, 3]) }];
print(count(borrow rows[index()].values));
for (v: infer in borrow rows[0].values[0 .. 1]) { print(v); }
```

```text
rows[index()].values[lo() .. hi()]
     ① 行を選ぶ      ② 開始   ③ 終了
```

添字を一度だけ評価し、行があればその配列から長さを読みます。次に開始と終了を順に一度ずつ求め、範囲を確かめてから次の引数へ進みます。添字が範囲外なら、その添字式で止まります。親の `rows` は添字の評価開始から関数またはループが終わるまで読取り専用です。

| 書き方 | 配列用の領域 | 操作 |
| --- | ---: | --- |
| `count(borrow rows[index()].values)` | 16バイト | 元の2要素を読む |
| `selected: = rows[index()].values;` | 32バイト | 元の2要素とコピーを保持する |

`cerune run examples/dynamic_arrays/indexed_slice.ceru --array-heap-limit 16` の出力は、行を選んだ印の `7`、要素数の `2`、先頭の値の `2` です。`emit-ir` で `index` への呼出し、選んだ配列の読取り、同じ配列の `array_len` を追えます。`borrow cells[i]` で動的配列の要素そのものも借りられます。

公開版 v0.13.0 と v0.14.0 開発版のどちらでも、添字で行を選んで固定長配列を渡すときは、まず `fixed: = rows[i].fixed;` で配列を取り出し、`count(borrow fixed)` と呼びます。行そのものが固定長配列なら `fixed: = rows[i];` と書きます。

### 実行経路の照合項目

- 配列3要素に使う24バイトだけで `sum` が50を返すことを確認する。`keep` は2要素の独立コピーを作るので、さらに16バイトが必要になる。
- 範囲の検査に失敗したら後続引数と関数本体を実行する前に停止する。関数内の相対添字が範囲外なら、その添字式の位置で停止する。どちらも停止前の出力を比較する。
- HIR で引数ごとの借用・所有、範囲の検査、相対添字の変換、明示コピーを読めるようにする。MIR・SSA・VM・生成 C・LLVM・QBE・WAT・ASM・Object で同じプログラムを実行する。
