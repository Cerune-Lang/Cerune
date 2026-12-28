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

### VM が配列の型を確かめるとき

[計測例](vm_arrays.rs) は、固定長配列の長さを 2、64、1,024 と変えて各操作を1万回繰り返します。読取りでは 2 と 5 を交互に足し、更新では保存したコピーと最後に書いた要素の差を求めます。HIR と VM の出力をそれぞれ 35000、9994 と照合します。二次元配列と動的配列の期待値は 9999 です。

VM は配列の要素型と長さを命令の指定と直接比べ、型が違うときに診断用の型を組み立てます。続けて配列に書き込むときは、前回の添字を消して格納場所を再利用します。関数の呼出しや復帰で実行を中断すると、この領域を解放します。

```powershell
cargo build --release --locked --lib
$lib = @('--extern','cerune_lang=target/release/libcerune_lang.rlib','-L','dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/vm_arrays.rs -o target/array-time.exe
rustc --edition 2024 -O @lib --cfg count_allocs experiments/timing/vm_arrays.rs -o target/array-count.exe
./target/array-time.exe
./target/array-count.exe
```

リポジトリのルートで実行します。時間版は1万回分のナノ秒、確保版は確保要求の回数、要求したバイト数の合計、開始時からの使用バイト数の増加幅の最大値を出力します。最後の列は測定中に同時に確保していた領域から求めます。OS が測るプロセス全体の常駐メモリには、実行前から存在する領域やコードも含まれます。

Windows x64、Ryzen 9 5950X、Rust 1.98.0 で、`685fd214` と変更後の VM を同じプログラムで比べました。各例のコンパイル後に3回の準備運転と10回の測定を行います。実行順を交互に変えて各版6セット、計60回の中央値を1万で割った値を示します。

| 操作 | 1万回分の確保要求（回） | 追加で使用した最大量（バイト） | 1反復の時間（ns） |
| --- | ---: | ---: | ---: |
| 読取り 2要素 | 40,012 → 12 | 1,600 → 1,599 | 562 → 396 |
| 読取り 64要素 | 40,016 → 16 | 13,360 | 566 → 394 |
| 読取り 1,024要素 | 40,020 → 20 | 197,680 | 574 → 405 |
| 更新 2要素 | 50,019 → 16 | 1,712 → 1,719 | 524 → 313 |
| 更新 64要素 | 50,023 → 20 | 13,432 → 13,431 | 519 → 317 |
| 更新 1,024要素 | 50,027 → 24 | 197,752 → 197,751 | 532 → 325 |
| 二次元配列の更新 | 190,042 → 20,031 | 2,088 → 2,031 | 1,346 → 614 |
| 動的配列の更新 | 210,046 → 170,042 | 2,916 | 2,609 → 2,509 |

配列が長いほど、最初に要素を並べるときの使用量が増えます。型の比較と添字の再利用による効果は、主にループ中の確保回数に表れます。

## 関数が同じ文字列を繰り返し読むとき

[文字列の例](literals.ceru) は `byte_len("label") + 1` を返す関数を2万回呼びます。`cerune project run literals --manifest Cerune.toml --allow-read .` をこのディレクトリで実行すると、合計は120000です。

[計測用プログラム](literals.rs) はラベルを指定バイト数の ASCII に置き換え、合計を毎回確かめます。次のコマンドはリポジトリのルートで実行します。`vm` を `hir`、`mir`、`ssa` に、32 を 0、4096、4097 に替えて比べられます。

```powershell
cargo build --release --locked --lib
$lib = @('--extern','cerune_lang=target/release/libcerune_lang.rlib','-L','dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/literals.rs -o target/literal-time.exe
rustc --edition 2024 -O @lib --cfg count_allocs experiments/timing/literals.rs -o target/literal-count.exe
./target/literal-time.exe vm 32
./target/literal-count.exe vm 32
```

時間の出力は経路、文字列のバイト数、実行時間（ns）です。確保を数える実行ファイルは、経路、文字列のバイト数、確保要求の回数、要求サイズの合計（バイト）を出します。再確保は新しいサイズを加算します。各測定には関数呼出しや出力の準備も含みます。

### Windows x64 での測定例

Rust 1.98.0、32バイトの文字列。左が [変更前](https://github.com/Cerune-Lang/Cerune/commit/ac1dee1cb8dda93bd6dd9edf6fe6af01ef08b208)、右が[短いリテラルを再利用する実装](../../src/runtime/string_heap.rs)です。コンパイルと各経路の準備を終えた後、3回の準備運転と10回の測定を行いました。時間は実行順を逆にした回も含む20回の中央値です。

| 経路 | 1実行の確保要求（回） | 実行時間（ms） | プロセスのピーク常駐量（KiB） |
| --- | ---: | ---: | ---: |
| HIR | 100,009 → 60,012 | 36.546 → 35.102 | 6,404 → 6,336 |
| MIR | 60,097 → 20,100 | 19.691 → 17.492 | 6,396 → 6,340 |
| SSA | 100,315 → 60,318 | 25.632 → 23.976 | 6,428 → 6,384 |
| VM | 60,008 → 20,011 | 11.749 → 10.274 | 6,896 → 6,844 |

VM では4,096バイトの文字列で要求サイズの合計が86,721,497から3,846,409バイトになりました。4,097バイトは再利用対象から外れ、どちらも86,741,497バイトでした。ピーク常駐量にはコンパイルや各経路の準備も入ります。時間計測中の各プロセスから10 msごとに `PeakWorkingSet64` を読み、最大値を示しました。常駐量は測定ごとにばらつきがあり、この差から削減の効果を判断するには追加の計測が必要です。

再利用する候補は1実行で32枠、1枠最大4,096バイトです。命令の出自を使って候補を選び、内容の全バイトが一致したときだけ共有します。同じ枠を使う別の文字列が来ても、すでに変数が持つ値は残ります。実行中に `concat` で確保した文字列は従来どおり最後の所有者が手放すと解放されます。

## Rust API が実行結果の文字列を返すとき

CLI は出力先に順次書き込みます。Rust から `ir_executor::run` などを呼ぶと、呼出し元が出力をまとめて受け取れます。途中で停止した場合は、エラーの `output()` からそれまでの出力を読めます。VM は `vm_error().output()` を使います。エラーのデバッグ表示では本文を省きます。以前は実行器が文字列全体を複製して渡していました。現在は最後に[出力用の領域](../../src/runtime/output.rs)を取り出し、余った容量の縮小を要求してから渡します。

[計測用プログラム](capture.rs) は1行につき ASCII 4,096 バイトと LF を出力します。リポジトリのルートから次のように実行します。

```powershell
cargo build --release --locked --lib
$lib = @('--extern','cerune_lang=target/release/libcerune_lang.rlib','-L','dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/capture.rs -o target/capture.exe
foreach ($n in 0,2047,2048,2049) { ./target/capture.exe $n }
```

HIR・MIR・SSA・VM で正常終了と出力直後のゼロ除算を試します。期待する文字列と各経路のプログラムを用意し、条件ごとに1回慣らしてから1回計測します。出力全体と、停止時の理由、ノード番号、ソース位置を照合します。

`peak_live_delta` は実行開始時を基準に、Rust が確保中のバイト数が最大でどれだけ増えたかを示します。[計測用のカウンター](allocations.rs) は再確保時に旧サイズを新サイズで置き換えます。再確保の内部で一時的に使われる領域や OS の管理費用は対象外です。`requested` は新サイズを毎回足した累計、`returned_capacity` は正常終了時に受け取った文字列の容量です。

Windows x64、Rust 1.98.0。[変更前](https://github.com/Cerune-Lang/Cerune/commit/48c76125a74f15edf22c741a78b99b13bdc661db)と変更後に同じ計測用プログラムをリンクしました。各行は4経路と終了条件2通りの最小値から最大値までを示します。

| 行数 | 出力バイト数 | 確保中の最大増分（前、バイト） | 確保中の最大増分（後、バイト） |
| ---: | ---: | ---: | ---: |
| 2,047 | 8,386,559 | 16,782,127 | 8,405,008〜8,410,064 |
| 2,048 | 8,390,656 | 16,786,224 | 8,405,008〜8,410,064 |
| 2,049 | 8,394,753 | 25,180,977 | 16,795,664〜16,800,720 |

2,049 行目で出力用の容量が 16,781,312 バイトに増え、返却時には 8,394,753 バイトになりました。2,047 行と 2,049 行では確保要求の回数と累計は変更前と同じでした。ちょうど容量を使い切る 2,048 行では、どの経路でも確保要求が1回減り、累計は出力バイト数の分だけ減りました。

`stream` の行は、`run_with_output` などで受け取ったバイトをその都度、用意しておいた期待値と照合した結果です。3通りの行数すべてで、変更前後とも `peak_live_delta` は 14,352〜19,408 バイトでした。出力を後で読み返すときは文字列を受け取る API、その場で比較を終えられるときは逐次出力を選べます。

プロセス全体も各版2回、5 ms 間隔で `PeakWorkingSet64` を読みました。観測した最大値は 2,047 行で 32,276 → 24,012 KiB、2,049 行で 32,260 → 32,316 KiB でした。後者は出力の作成中に領域が広がるため、プロセス全体での削減は確認できませんでした。

## 1,000 行をつなぐ

[計測例](string_join.ceru)は、各行に `[concat のループ, join]` の所要時間をナノ秒で表示します。Windows で生成 C と VM を比較するには、リポジトリの先頭で次のコマンドを実行します。[測定結果と使用量](../../docs/design/strings.ja.md)に入力と測定回数を記載しています。

```sh
cerune run-vm experiments/timing/string_join.ceru
cerune emit-c experiments/timing/string_join.ceru -o target/string-join.c
clang -O2 target/string-join.c -o target/string-join.exe
./target/string-join.exe
```

## 1,000 か所を比較する

[文字列の範囲比較](string_range.ceru)は、入力の準備を終えてから、同じ 32 バイトの候補を取り出して比較する方法と、直接比較する方法を交互に実行します。各行の単位はナノ秒で、左が `slice` 後の比較、右が `range_equals` です。[測定結果](../../docs/design/strings.ja.md)には一時配列と文字列の使用量も載せています。開発版の Cerune を使って実行します。

```sh
cerune run-vm experiments/timing/string_range.ceru
cerune emit-c experiments/timing/string_range.ceru -o target/string-range.c
clang -O2 target/string-range.c -o target/string-range.exe
./target/string-range.exe
```
