# Cerune のループを測る

[English](README.en.md) · [ソース](measure.ceru) · [時計の仕様](../../docs/design/standard-modules.ja.md) · [Whitebase で関数を呼ぶ場合](../../docs/design/architecture.ja.md#whitebase)

[登録済みの計測例](Cerune.toml)を名前で選べます。パケットの例では先に固定の時刻列で結果と停止位置を確認し、次に実時計で[優先度の計算を省く効果](../../docs/design/ssa-sccp.ja.md)を測ります。

```sh
cd experiments/timing
cerune project check --manifest Cerune.toml --allow-read .
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
cerune project run packet-flags --manifest Cerune.toml --allow-read . --route ssa-sccp-v1
```

[Whitebase Runner](https://github.com/Hokutaka/Whitebase/blob/ff5deec/crates/compute/whitebase-runner/src/runner.rs) に合わせ、準備と結果の確認を時計の外に置きます。1 回につき `0.25` を 1 万回足し、合計が `2500.0` になることを確かめます。

```text
準備運転 × 3 → [開始時刻 → batch() → 終了時刻 → 検算] × 10 → 集計
```

```sh
cerune run experiments/timing/measure.ceru
cerune run-mir experiments/timing/measure.ceru
cerune run-mir experiments/timing/measure.ceru --ssa
cerune run-mir experiments/timing/measure.ceru --ssa --pass ssa-const-fold-v1
cerune run-vm experiments/timing/measure.ceru
cerune emit-wat experiments/timing/measure.ceru -o target/measure.wat
cargo run --release --locked --manifest-path experiments/wat_host/Cargo.toml --target-dir target/wat-host -- target/measure.wat --
```

出力の最初の配列は各回の所要時間（ns）です。続く 3 行は 1 反復あたりの最小・平均・最大です。同じ時刻を続けて読んだ回があれば、測定単位を増やす目安として `too fast to measure` を表示します。

## 生成したプログラムで経過時間を読む

Linux x64 で実行する例です。結果は `4950` と `true` です。記録を取り直すときは新しいファイル名を指定します。

```sh
cerune emit-llvm examples/time/elapsed.ceru --target x86_64-unknown-linux-gnu --with-trace -o target/elapsed.ll
cerune emit-clock-runtime --with-trace -o target/clock-runtime.c
clang -std=c11 -O2 target/elapsed.ll target/clock-runtime.c -o target/elapsed
./target/elapsed --cerune-runtime-v1 --clock-samples-ns 0,19 --trace target/elapsed.jsonl --
```

生成 C と `build native` には時計が入ります。LLVM・QBE・ASM・Object を自分でリンクするときは上記の C ファイルを加えます。記録が不要なら生成時の両方の `--with-trace` と起動時の `--trace` を省きます。実測するときは `--clock-samples-ns` も省き、引数なしで実行してください。

`scripts/observe-native.cjs` で時計を使うプログラムを比較するときは `--run --clock-samples-ns 0,19` で VM と実行ファイルに同じ値を渡します。

## 実測例

Windows x64、Ryzen 9 5950X、開発版を `cargo build --release --locked --features sqlite,gpu` でビルド。各経路で 1 セットずつ実行しました。関数呼出し、ループ制御、代入と時計を読む費用が含まれます。Whitebase のホストから 1 回ずつ関数を呼ぶ場合は、引数や結果の受渡しも計測対象になります。

| 経路 | 最小 ns | 平均 ns | 最大 ns |
| --- | ---: | ---: | ---: |
| HIR | 1971.45 | 1984.50 | 1990.96 |
| MIR | 919.29 | 925.85 | 936.72 |
| SSA | 1210.98 | 1239.68 | 1250.50 |
| SSA + `ssa-const-fold-v1` | 1199.55 | 1228.38 | 1235.64 |
| VM | 625.42 | 643.51 | 657.43 |

経路ごとの計算結果を検証するには、[短い例](../../examples/time/elapsed.ceru)に `--clock-samples-ns 0,19` を渡します。再生値は動作確認用です。速さの比較には実時計を使ってください。

## 変数を交換する例

[copy_swaps.ceru](copy_swaps.ceru) は、交換の回数が奇数と偶数のときに値がどう並ぶか確認します。[コピー除去の仕組みと実測](../../docs/design/ssa-copy-elimination.ja.md)も参照してください。

```sh
cerune run-mir experiments/timing/copy_swaps.ceru --ssa
cerune run-mir experiments/timing/copy_swaps.ceru --ssa --pass ssa-copy-elim-v1
```

## 分岐を含む例

[packet_samples.ceru](packet_samples.ceru) は 1 万パケットの標本数を数えます。[合流点を通る定数伝播と分岐の簡約](../../docs/design/ssa-sccp.ja.md)で計測手順とメモリ使用量を確認できます。

## 二次元配列の書き換え

上のコマンドで `measure.ceru` を [array_stores.ceru](array_stores.ceru) に替えてください。8 行 16 列の配列を保存してから、元の配列を 1 万回書き換えます。最後に書いた 9999 と保存先の 0 の差を確認します。

```text
cells[1][0] = 7
   ├ 保存した配列と行を共有中 → 変更する行の値をコピーしてから書く
   └ 自分だけが使う行       → その場所に書く
```

変更前の MIR・SSA・VM は、書込みの直前に作った一時参照のために毎回配列をコピーしていました。変更後は変数が持つ配列に直接アクセスします。HIR は以前から変数を直接更新していました。

Windows x64、Ryzen 9 5950X、`cargo build --locked --release --bin cerune`。変更前（`868ee4ec`）と変更後を交互に 5 セットずつ実行しました。左の 2 列は各セットの平均を取り、その中央値を示します。右は [Waves](../../examples/gallery/waves.ceru) に `Q` と LF を渡し、起動から終了までを外で測った中央値です。

| 経路 | 更新前 ns/反復 | 更新後 ns/反復 | Waves 前 ms | Waves 後 ms |
| --- | ---: | ---: | ---: | ---: |
| HIR | 2686.16 | 2546.04 | 3945.35 | 3783.67 |
| MIR | 1721.83 | 1160.72 | 2028.90 | 2019.87 |
| SSA | 2086.00 | 1432.76 | 2618.88 | 2612.22 |
| SSA + `ssa-const-fold-v1` | 2104.90 | 1446.29 | 2712.29 | 2680.88 |
| VM | 1990.06 | 1358.76 | 1290.71 | 1285.34 |

MIR・SSA・VM の書換え例は約 31〜33% 短縮しました。Waves は全 50 回で [同じ 97,405 バイト](../../docs/design/waves-measurements.ja.md) を出力しました。Waves では動的配列への書込みや数値の整形も行います。今回の測定からは、画面全体でも同じ割合で短縮できるとは言えません。
