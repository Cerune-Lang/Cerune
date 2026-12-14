# ループに入る前に一度だけ計算する

[English](ssa-licm.en.md) · [画素を作る例](../../experiments/timing/pixels.ceru) · [計測](../../experiments/timing/scanline.ceru) · [実装](../../src/mir/ssa/licm.rs) · [試験](../../tests/ssa_cli/licm.rs)

横一列の画素に同じ赤と緑を使い、青を 0 から 255 まで繰り返し変えます。色は関数の引数なので、コンパイル時には決まりません。1 行を描く間は同じ色を使えます。

```text
画素ごとの計算                                行の先頭で計算
  color & 0x00ffff00   ──┐                      base = (color & 0x00ffff00) | 0xff000000
  アルファを 255 にする ─┘                              ↓
  x の下位 8 ビットを加える  ───────────→    画素ごとに base | (x & 255)
```

図では桁を読みやすくするため色を 16 進数で示しました。ソースの `16776960u32` が図の `0x00ffff00` です。

## 移動してよい命令

`--ssa --pass ssa-licm-v1` は、ループの外から先頭に向かう経路が 1 つで、直前のブロックから無条件で先頭へ進む場合に使えます。コンパイラは先頭から戻り辺へ必ず通るブロックを、入力値の定義が先に来る順に調べます。移動先で既に値が決まっている整数と真偽値だけを使い、定数、コピー、ビット反転、論理否定、ビット単位の AND・OR・XOR、比較の結果を一時変数に保存します。

たとえば幅が 0 の行では画素の計算は 0 回です。ループ内の `7 / 0` を行の先頭に移すと、この場合にも停止してしまいます。失敗しうる算術、シフト、変換、配列参照、関数呼出し、時計と入出力は元の位置で実行します。変数への代入と浮動小数点の計算も元の位置に残ります。

## 同じ命令の移動前後を調べる

```sh
cerune observe experiments/timing/pixels.ceru --ssa --pass ssa-licm-v1 --lir --target x86_64-unknown-linux-gnu -o target/pixel-steps
cerune run-mir experiments/timing/scanline.ceru --ssa
cerune run-mir experiments/timing/scanline.ceru --ssa --pass ssa-licm-v1
```

1. `target/pixel-steps/program.licm.json` の `functions` で関数を選び、`moves` の各行でループの先頭 `header`、移動元 `from`、移動先 `to` を読みます。番号は関数内の SSA ブロックを指します。入れ子のループでは同じ命令が二度移動することがあります。
2. `instruction` の番号を `mir-i` の後に付けて、`program.ssa.txt` と `program.hoisted.ssa.txt` を検索します。`value` は同じ SSA 値、`origin` は元の式のノードとファイル、バイト位置を示します。
3. 検証器は保存した MIR から SSA と移動先を作り直し、命令の順序と出自も照合します。

## 1 万画素の試験

Windows x64、Ryzen 9 5950X、rustc 1.98.0、release ビルドで両版を交互に測りました。各版 10 プロセスで、起動ごとに 3 行の準備運転後、10 行の計算を `std:time` で測りました。各行の検算は計測後です。メモリは外から 5 ms ごとに取得したプロセスのピーク作業セットです。

| 各プロセスで計算した値の中央値 | 元の SSA | 移動後 |
| --- | ---: | ---: |
| 1 画素あたりの平均時間 | 1,633 ns | 1,100 ns |
| ピーク作業セット | 8,880 KiB | 9,132 KiB |

時間には関数呼出しと画素の合計が含まれます。コンパイルと変換の時間は計測開始前です。小さいループや入力ごとに色が変わる処理では、同じ効果が出るか個別に確認してください。

## 文字列を使うプログラムで整数のループを調べる

[計測アプリ](../../examples/project_timing/src/main.ceru) は、引数に `elapsed` を渡すと経過時間を表示します。引数を読む `std:env` は文字列の領域を確保します。以前はこのモジュールを読み込むと、整数だけを足す `total` にも、値の保持や解放に使う補助関数を生成していました。

```text
total の引数、戻り値、計算途中の値を検査
  ├─ 数値と真偽値だけで計算 → 合計の式をそのまま HIR に残す
  └─ 文字列や配列なども使う → 必要な保持と解放を HIR に書き出す
```

たとえば `concat("a", "b") == "ab"` は真偽値を返します。計算途中で作った文字列の解放が必要なので、後者に当たります。入力や外部呼出しで領域を確保し得る操作も後者に含めます。

```sh
cerune observe examples/project_timing/src/main.ceru --ssa --pass ssa-licm-v1 --lir --target x86_64-unknown-linux-gnu -o target/sum-steps
```

`target/sum-steps/program.licm.json` の移動記録から `(flags & 7)` の位置を引けます。`total(100, 14)` では、毎回同じ値になる `14 & 7` をループの直前で 1 回だけ計算し、0 から 99 の各項に 6 を足します。合計は 5,550 です。

### import の有無による比較

上記と同じ Windows 環境で [変更前の版](https://github.com/Cerune-Lang/Cerune/commit/e85e559446df5b183932e3cc5e89abc16ca02f51) と比較しました。[計測用ループ](../../experiments/timing/scanline.ceru) の画素計算を上の `total(10000, 14)` に差し替え、期待値を `i64` の 50,055,000 にしました。使うモジュールは `std:time` と、表の指定に従って加える `std:env` です。各条件で 3 回の準備運転後、10 回の合計時間を 10 万で割り、起動 6 回の中央値を取りました。

| 1 反復あたりの時間 | 変更前 | 変更後 |
| --- | ---: | ---: |
| SSA、`std:env` あり | 3,830 ns | 1,110 ns |
| SSA + `ssa-licm-v1`、あり | 3,742 ns | 782 ns |
| SSA、`std:env` なし | 1,071 ns | 1,107 ns |
| SSA + `ssa-licm-v1`、なし | 773 ns | 780 ns |

`std:env` があるときに、プログラム全体の `ownership-expression` が 31 個から 23 個に減りました。省略すると前後とも 0 個で、時間はほぼ同じでした。この測定の対象は SSA 実行器です。
