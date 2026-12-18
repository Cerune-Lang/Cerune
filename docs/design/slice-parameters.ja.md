# 配列の範囲を関数に渡す

[English](slice-parameters.en.md)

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
| `borrow packet.body.bytes[2 .. 4]` | 名前付き変数の動的配列フィールドを借りる。変数全体の再代入は呼出しやループの後に行う。固定長配列のフィールドを関数に渡すときは、先にローカル変数に取り出す。 |
| `borrow readings[first .. end]` | `first`、`end` の順に一度ずつ評価し、`0 <= first <= end <= array_len(readings)` を検査する。両端が等しければ長さ0。 |
| `values[i]`、`array_len(values)` | 添字は範囲の先頭を0とする。長さ2のスライスで `values[2]` を読むと、元の配列の続きに要素があっても添字エラーで停止する。 |
| `borrow values[a .. b]` | 受け取った範囲を基準に、別の関数へその一部を渡す。 |
| `array_copy(values)`、`array_copy_range(values, a, b)` | 選んだ要素を所有する配列を作る。これを変数やフィールドに保存したり、関数から返したりできる。 |

借用は呼出し元が `borrow` の対象を選んだ時点から、関数が戻るまで続きます。両端の式や後続引数がその配列に追加しようとすると、型検査で該当箇所を示します。同じ配列を複数の引数から読むことはできます。呼出し前に評価済みの引数の副作用と、関数から戻った後の再代入は従来どおりです。

### 配列から選んだ行の値を読む

`borrow rows[index()].values` と書くと、診断は `[index()]` を指します。`borrow` に続く角括弧には `[開始 .. 終了]` と範囲を書きます。1行だけを選ぶときは、先にその行の配列を変数に取り出します。

```cerune
type Row { values: [i64] }
fn index() -> i64 { print(7); return 0; }
fn count(borrow values: [i64]) -> i64 { return array_len(values); }

rows: = array_copy([Row { values: array_copy([2, 3]) }]);
selected: = rows[index()].values;
print(count(borrow selected));
for (v: infer in borrow selected[0 .. 1]) { print(v); }
```

最初の出力は `index()` が1回だけ表示する `7` です。次に要素数の `2`、先頭の値の `2` が続きます。`selected` への束縛で配列をコピーするため、その分のメモリが必要です。関数とループはどちらも `selected` を借りて読みます。

### 実行経路の照合項目

- 配列3要素に使う24バイトだけで `sum` が50を返すことを確認する。`keep` は2要素の独立コピーを作るので、さらに16バイトが必要になる。
- 範囲の検査に失敗したら後続引数と関数本体を実行する前に停止する。関数内の相対添字が範囲外なら、その添字式の位置で停止する。どちらも停止前の出力を比較する。
- HIR で引数ごとの借用・所有、範囲の検査、相対添字の変換、明示コピーを読めるようにする。MIR・SSA・VM・生成 C・LLVM・QBE・WAT・ASM・Object で同じプログラムを実行する。
