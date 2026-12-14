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
cerune observe experiments/timing/pixels.ceru --ssa --pass ssa-licm-v1 --lir --target x86_64-unknown-linux-gnu -o pixel-steps
cerune run-mir experiments/timing/scanline.ceru --ssa
cerune run-mir experiments/timing/scanline.ceru --ssa --pass ssa-licm-v1
```

1. `pixel-steps/program.licm.json` の `functions` で関数を選び、`moves` の各行でループの先頭 `header`、移動元 `from`、移動先 `to` を読みます。番号は関数内の SSA ブロックを指します。入れ子のループでは同じ命令が二度移動することがあります。
2. `instruction` の番号を `mir-i` の後に付けて、`program.ssa.txt` と `program.hoisted.ssa.txt` を検索します。`value` は同じ SSA 値、`origin` は元の式のノードとファイル、バイト位置を示します。
3. 検証器は保存した MIR から SSA と移動先を作り直し、命令の順序と出自も照合します。

## 1 万画素の試験

Windows x64、Ryzen 9 5950X、rustc 1.98.0、release ビルドで両版を交互に測りました。各版 10 プロセスで、起動ごとに 3 行の準備運転後、10 行の計算を `std:time` で測りました。各行の検算は計測後です。メモリは外から 5 ms ごとに取得したプロセスのピーク作業セットです。

| 各プロセスで計算した値の中央値 | 元の SSA | 移動後 |
| --- | ---: | ---: |
| 1 画素あたりの平均時間 | 1,633 ns | 1,100 ns |
| ピーク作業セット | 8,880 KiB | 9,132 KiB |

時間には関数呼出しと画素の合計が含まれます。コンパイルと変換の時間は計測開始前です。小さいループや入力ごとに色が変わる処理では、同じ効果が出るか個別に確認してください。
