# Cerune のベンチマーク

[English](README.en.md) · [ソース](measure.ceru) · [時計の仕様](../../docs/design/standard-modules.ja.md) · [Whitebase で関数を呼ぶ場合](../../docs/design/architecture.ja.md#whitebase)

同じ答えが得られることを確かめてから、比べたい処理に合わせて計測方法を選びます。たとえば在庫照会では、ソースを読み込んで 1 回だけ答える場合と、準備した VM で何度も答える場合で、時間のかかる処理が変わります。

| 調べたいこと | 計測例 |
| --- | --- |
| 構文プロファイル、書き方、コンパイルの段階、実行経路を変えるとどうなるか | [在庫の集計と 4 つの SSA 最適化](inventory_stages/README.md)。各段階の所要時間・変換件数・四分位点を CSV で確認 |
| プログラムの一部分にどれだけ時間がかかるか | [ループと時計](#プログラムの中で経過時間を測る)、[分岐](#分岐を含む例)、[表の参照と計算](#表から送信長を読む場合と毎回計算する場合) |
| 関数値を使うと行数に応じて時間がどう変わるか | [直接呼び出し、`invoke`、`try_fold_rows` を比べる](#行数を変えて関数の呼び出し時間を比べる) |
| コピーの回数や必要な容量がどう変わるか | [二次元配列](#二次元配列の書き換え)、[荷物の集計](#集計する行の配列を借りる)、[検索条件](#検索条件の配列を借りる) |
| 配列の渡し方で VM の確保回数はどう変わるか | [動的配列の値渡しと借用](#動的配列の引数と-vm-の確保回数)、[呼び出し領域の再利用](#vm-の呼び出し領域の再利用) |
| 同じ入力で HIR・MIR・SSA・VM の実行時間や確保回数を比べるには | [ソースと期待出力を指定して測る](#作例を指定して測る) |
| 入力の順番を保ちながらマウス移動をまとめる方法は | [両端キューと配列の詰め直し](deque.ja.md)。32 枠・256 枠で実行時間と確保量を比較 |
| ファイル番号と探索の深さの取り違えをどこで検出できるか | [整数と型付きの番号](arena.ja.md)。Ribuné の読み込みで誤代入を試し、MIR の分岐先を記録する時間と使用量を比較 |
| 同じ番号の重複を調べるのに必要な領域は | [ビット集合と真偽値の配列](visited.ja.md)。129 個と 4,096 個で配列の最小上限、実行器の使用量と時間を比較 |
| 検索・集計の手順をどう選ぶか | [最初のエラーで終える集計](#借りた行の検査を途中で終える)、[辞書と二分探索](#在庫の記録を追加して倉庫番号で引く)、[一括登録](#一括登録の結果を-whitebase-で確かめる)、[繰り返し検索](#倉庫の記録を-4-周引く) |
| アプリケーションでの効果をどう確かめるか | [Repolarium の差分検索](#repolarium-の差分検索を比べる)、[Paletta の公開関数の照合](#paletta-の公開関数を名前で照合する) |

ここでは、このリポジトリのコンパイラと作例を一緒に使います。Rust、C++、アセンブリ、Cerune で同じ計算を行い、結果と時間を比較する手順は [Whitebase](https://github.com/Hokutaka/Whitebase) にあります。

## プログラムの中で経過時間を測る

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

Windows x64、Ryzen 9 5950X、測定時の開発版を `cargo build --release --locked --features sqlite,gpu` でビルド。各経路で 1 セットずつ実行しました。関数呼出し、ループ制御、代入と時計を読む費用が含まれます。Whitebase のホストから 1 回ずつ関数を呼ぶ場合は、引数や結果の受渡しも計測対象になります。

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

## 表から送信長を読む場合と毎回計算する場合

[パケット長の計測](packet_sizes.ceru)では、本文の長さに 2 バイトのヘッダーを足し、4 バイトの倍数に切り上げます。本文が 0、1、2、3 バイトなら送信長は順に 4、4、4、8 バイトです。コンパイル時にこの表を作る関数を、実行時にも使います。

Cerune v0.13.0 でリポジトリのルートから実行します。`check` はそれぞれの方法で 4 件を 64 周し、合計バイト数 `[1280, 1280]` を表示します。

```sh
cerune project run packet-sizes --manifest experiments/timing/Cerune.toml --allow-read experiments/timing --route vm -- check
cerune run-vm experiments/timing/packet_sizes.ceru
cerune emit-ir experiments/timing/packet_sizes.ceru
```

引数を省くと各方式を 3 回ずつ試してから、先に測る方式を交互に替えて 10 組測ります。表示順は常に `[表引き, 再計算]` で、単位は 256 件あたりのナノ秒です。表引きにはローカル変数への代入を含みます。合計の確認と表示は両方を測った後です。

`emit-ir` で `TABLE` の初期値を求める命令数と、実行時の `from_table`、`from_function` を見比べてください。前者は数値だけを持つ固定長配列を読み、後者は毎回 `packet_size` を呼びます。実行時間には添字の検査や呼出しにかかる時間も含まれます。

## 整数を文字列にする

[計測例](integer_format.ceru)では、19 桁の ID を 16 件、`9223372036854775792` から `9223372036854775807` まで順に変換します。左の列は `slice` で数字を 1 桁ずつ取り出し、`concat` で先頭に加えた時間です。右の列は [`decimal_i64`](../../docs/design/standard-library.ja.md#整数を文字列にする) が固定長配列に数字を書いてから、一度に文字列を作った時間です。

```sh
cerune project run integer-format --manifest experiments/timing/Cerune.toml --allow-read experiments/timing --route vm -- check
cerune run-vm experiments/timing/integer_format.ceru
```

`check` では 16 件を一つずつ照合し、両方の合計バイト数 `[304, 304]` を表示します。引数を省くと両方を 3 回ずつ実行してから、先に測る方法を交互に替えて 10 組測ります。時計を止めた後に毎回 16 件を照合します。

Windows x64 での実測例です。表は 16 件あたりの中央値で、コンパイルと起動にかかる時間は計測の外です。Native は `build native` で既定の命令列を生成し、Clang でリンクしました。

| 実行方法 | 1 桁ずつ連結 | `decimal_i64` |
| --- | ---: | ---: |
| デバッグ版 VM | 57.224 ms | 17.190 ms |
| Native | 188.50 µs | 37.65 µs |

[Paletta の JSON 出力](https://github.com/Cerune-Lang/Paletta/blob/328651e/lib/json.ceru) でも、`decimal` の本体を `fmt::decimal_i64(value)` に置き換えて比較しました。元の関数と置換後の関数で最大の `i64` を 1 件表示し、文字列用と動的配列用の上限を一方ずつ下げて、成功する最小値を調べました。HIR・MIR・SSA・VM のすべてで文字列は 38 B から 19 B、動的配列は 8 B から 0 B になりました。これらの数値は Cerune が上限の判定に使うバイト数です。計測時の固定長の作業配列は `[u8; 20]` でした。v0.14.0 では、[20 桁にそろえた数字と負号](../../docs/design/standard-library.ja.md#整数を文字列にする)が収まるように `[u8; 21]` を使います。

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

## VM が配列の型を確かめるとき

[計測例](vm_arrays.rs) は、固定長配列の長さを 2、64、1,024 と変えて各操作を1万回繰り返します。読取りでは 2 と 5 を交互に足し、更新では保存したコピーと最後に書いた要素の差を求めます。HIR と選んだ実行経路の両方で、読取りの出力を 35000、更新の出力を 9994 と照合します。二次元配列と動的配列の期待値は 9999 です。

VM は配列の要素型と長さを命令の指定と直接比べ、型が違うときに診断用の型を組み立てます。続けて配列に書き込むときは、前回の添字を消して格納場所を再利用します。関数の呼出しや復帰で実行を中断すると、この領域を解放します。

```powershell
cargo build --release --locked --lib
$lib = @('--extern','cerune_lang=target/release/libcerune_lang.rlib','-L','dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/vm_arrays.rs -o target/array-time.exe
rustc --edition 2024 -O @lib --cfg count_allocs experiments/timing/vm_arrays.rs -o target/array-count.exe
./target/array-time.exe
./target/array-count.exe
```

同じ計測プログラムに `--records` を付けると、[レコードの読み取りと更新](calls.ja.md#レコードの読み取りと更新)や、引数で渡した関数の呼び出しを計測できます。

リポジトリのルートで実行します。時間版は1万回分のナノ秒、確保版は確保要求の回数、要求したバイト数の合計、開始時からの使用バイト数の増加幅の最大値を出力します。最後の列は測定中に同時に確保していた領域から求めます。OS が測るプロセス全体の常駐メモリには、実行前から存在する領域やコードも含まれます。

どちらも `--route hir`、`--route mir`、`--route ssa`、`--route vm` で実行経路を選べます。省略すると VM を使います。[手元のソースと期待出力](#作例を指定して測る)も指定できます。

Windows x64、Ryzen 9 5950X、Rust 1.98.0 で配列処理の変更前後を比べました。前回は `685fd214` → `1d8d56de`、標準 API 追加後の今回は `7e038082` → `583323a7` です。マージ前にビルドしたライブラリを保存し、両版の計測に同じ `vm_arrays.rs` と `allocations.rs` を使いました。各入力をコンパイル後に 3 回慣らし、10 回測ります。先に動かす版を交互に替えて 6 組実行し、計 60 回の中央値を 1 万で割りました。確保要求の回数と使用量の増加幅は、前回と同じ値になりました。

常駐量の測定には時間版のコピーを使いました。`measure` の先頭で指定した入力以外を飛ばし、`main` の末尾で標準入力を待つ間に、Windows の `PeakWorkingSet64` を読みます。入力ごとに新しいプロセスを起動し、各版 6 回の中央値を求めました。ソースのコンパイルや実行コードも含みます。

| 操作 | 確保要求（回） | 使用量の最大増加幅（バイト） | 前回（ns/反復） | 今回（ns/反復） | 最大常駐量（KiB） |
| --- | ---: | ---: | ---: | ---: | ---: |
| 読取り 2要素 | 40,012 → 12 | 1,600 → 1,599 | 562 → 396 | 574 → 403 | 6,136 → 6,176 |
| 読取り 64要素 | 40,016 → 16 | 13,360 | 566 → 394 | 571 → 403 | 6,198 → 6,240 |
| 読取り 1,024要素 | 40,020 → 20 | 197,680 | 574 → 405 | 580 → 415 | 6,636 → 6,686 |
| 更新 2要素 | 50,019 → 16 | 1,712 → 1,719 | 524 → 313 | 537 → 330 | 6,104 → 6,148 |
| 更新 64要素 | 50,023 → 20 | 13,432 → 13,431 | 519 → 317 | 535 → 329 | 6,162 → 6,206 |
| 更新 1,024要素 | 50,027 → 24 | 197,752 → 197,751 | 532 → 325 | 552 → 345 | 6,600 → 6,656 |
| 二次元配列の更新 | 190,042 → 20,031 | 2,088 → 2,031 | 1,346 → 614 | 1,376 → 642 | 6,118 → 6,156 |
| 動的配列の更新 | 210,046 → 170,042 | 2,916 | 2,609 → 2,509 | 2,773 → 2,584 | 6,346 → 6,398 |

確保要求は 1 万回の反復を含む実行 1 回あたりの値です。たとえば 1,024 要素の読取りでは、要求したバイト数の合計が 1,255,893 から 295,893 に減り、同時に使うバイト数の最大増加幅は 197,680 のままでした。最大常駐量の中央値は入力により 38〜56 KiB 増えました。

追加の試験では、動的配列の例で HIR と VM の `array_heap_limit` を 0 から 64 バイトまで 1 バイトずつ変えて再実行しました。両版とも `i64` 2 要素を保持できる 16 バイトから `9999` を出力し、15 バイト以下では出力前に `array_copy([0, 0])` で `allocation-limit-exceeded` になりました。固定長配列と二次元配列の例は上限 0 で完走しました。

今回の計時は他の試験の終了後に行いました。動的配列の更新時間は 6 組とも短くなり、60 回の中央値は 6.8% 下がりました。1 反復の最小〜最大は 2,695〜2,838 → 2,485〜2,818 ns です。他の試験と並行して同じ 6 組を測ると、中央値は 3,052 → 2,730 ns、最小〜最大は 2,752〜6,410 → 2,495〜9,093 ns でした。どちらも外れ値を含めて集計しました。

### 動的配列の引数と VM の確保回数

配列を関数に渡すとき、VM は関数が求める型と受け取った値の型を照合します。たとえば `[i64; 2]` は要素型と長さ、`borrow values: [i64]` は要素型を確認します。[変更後の VM](../../src/vm.rs) は値が持つ型情報を参照し、型が合わないときに診断用の型を作ります。戻り値の型も関数の定義を参照します。

[上の実行手順](#vm-が配列の型を確かめるとき)で使う [`vm_arrays.rs`](vm_arrays.rs) に次の 3 例があります。どれも関数の中で 2 と 5 を交互に 1 万回足します。部分範囲の例では `[13, 2, 5, 17]` から `borrow values[1 .. 3]` を渡します。HIR と VM の両方で出力が `35000` になることを確かめます。

| 読取り方 | VM の確保回数 | 最大増加幅（バイト） | 1 反復あたりの時間（ns） |
| --- | ---: | ---: | ---: |
| 値渡し `owned_read` | 160,071 → 120,043 | 3,668 → 3,556 | 2,418 → 2,112 |
| 全体を借りる `borrow_read` | 340,065 → 200,041 | 5,548 → 5,372 | 4,594 → 3,725 |
| 一部を借りる `slice_read` | 340,098 → 200,052 | 5,948 → 5,772 | 4,594 → 3,747 |

矢印の左が `37b5f053`、右が `e6cc2a1b` です。Windows x64、Ryzen 9 5950X、Rust 1.98.0 で、両方のライブラリに変更後の計測プログラムをリンクしました。各入力を 3 回慣らして 10 回計時し、先に測る版を入れ替えながら 6 組実行しました。表の時間は配列の準備、関数呼び出し、出力文字列の作成を含む実行時間 60 回の中央値を 1 万で割った値です。各組の中央値を比べると、3 例とも 6 組すべてで時間が短くなりました。

確保回数には VM を動かす Rust 側で成功した再確保も含みます。借用すると配列の要素のコピーを省けますが、各添字が範囲内か調べ、元の配列での位置を求める処理が加わります。この例では 2 要素を何度も読むため、値渡しの方が短時間で済みました。Cerune プログラムで必要な動的配列の容量は、[荷物の例](#集計する行の配列を借りる)のように `--array-heap-limit` を変えて確認できます。

### VM の呼び出し領域の再利用

[VM](../../src/vm.rs) は、呼び出し元のスタック末尾から関数の引数を宣言順に受け取ります。呼び出しが終わると値と初期化位置を消し、スタック、ローカル変数、初期化位置の 3 つの領域を次の関数で再利用できます。1 回の実行中に、各領域の容量が 64 要素までの組を最大 10 組保持します。組ごとに 3 つの容量のうち最も大きい値を取り、その合計を 192 以下に保ちます。実行が終わるとすべて解放します。[入れ子の呼び出しの計測](calls.ja.md#vm-が入れ子の呼び出しで使うメモリ)で、どの作例で確保回数が減り、どれだけメモリを保持したかを確認できます。

借りた配列の読取りでは、添字の確認や値の受け渡しに使う補助関数が入れ子になります。空の領域を 1 組残す試作では `borrow_read` の確保回数が 200,041 回から 60,024 回に、3 組を残す実装では 30 回に減りました。使用量の最大増加幅は、どちらの再利用方法でも 5,820 バイトでした。

[計測プログラム](vm_arrays.rs)を変更前の `9ff33443` と [VM の変更](https://github.com/Cerune-Lang/Cerune/commit/bf8f25732cdd659e0d091f37e22a97a111613ddc)を含む開発版に対してビルドしました。Windows x64、Ryzen 9 5950X、Rust 1.98.0 の release 設定で、各入力を 3 回慣らしてから 10 回計測しました。どちらを先に動かすかを入れ替えて 6 組実行し、60 回の中央値を求めました。計測はコンパイルを済ませた後に始めます。`vm::run` 内の初期化、配列の準備、1 万回の反復、出力の文字列化が対象です。確保回数と最大増加幅は、確保を記録するプログラムを別にビルドして 10 回測った中央値です。

| 操作 | 確保回数 | 使用量の最大増加幅（バイト） | VM 実行時間（ms） |
| --- | ---: | ---: | ---: |
| 動的配列を値で渡す `owned_read` | 120,043 → 22 | 3,556 → 4,115 | 21.087 → 14.705 |
| 動的配列を借りる `borrow_read` | 200,041 → 30 | 5,372 → 5,820 | 36.842 → 25.724 |
| 動的配列の一部を借りる `slice_read` | 200,052 → 30 | 5,772 → 6,412 | 37.061 → 25.548 |
| 固定長配列を借りる `fixed_borrow_read` | 200,034 → 29 | 5,088 → 5,280 | 36.823 → 25.528 |
| 固定長配列の一部を借りる `fixed_slice_read` | 200,045 → 27 | 5,488 → 5,552 | 36.919 → 25.616 |
| 動的配列を更新する `dynamic` | 170,026 → 10,015 | 2,780 → 2,780 | 24.279 → 16.475 |

表の 6 例は、6 組すべてで変更後の中央値が小さくなりました。固定長配列を関数に渡さず直接読む 3 例では確保回数が同じで、時間の変化は −1.1% ～ +1.0% でした。空の領域を残すと、確保回数が減っても同時に保持するバイト数が増える場合があります。`--array-heap-limit` は Cerune の動的配列の容量を指定するので、[行を借りた場合とコピーした場合の比較](../../docs/design/collection-transform.ja.md#配列を持つ行の借用)にはこちらを使います。

#### 作例を指定して測る

[上の手順](#vm-が配列の型を確かめるとき)でビルドした 2 本に `--program` でソースと期待出力を渡します。同じ入力で毎回同じ出力になる作例を選び、期待出力を末尾の改行まで含めて UTF-8 で保存します。次の例ではリポジトリのルートから、[層の接続を調べる作例](../../examples/layer_chain.ceru)と[保存済みの出力](../../tests/fixtures/dynamic-arrays/layer-chain.stdout)を使います。`--route` は `--program` の前に置きます。

プログラム引数を固定するには、期待出力のファイル名に続けて `--` と引数を書きます。たとえば[マウス入力の例](deque.ja.md)では `-- update 256` を渡します。引数は計測前に 1 回取り込みます。`--` だけを付けると引数は 0 件、区切りを省くと引数の取得先は未設定です。

```powershell
foreach ($route in 'hir', 'mir', 'ssa', 'vm') {
    Write-Output $route
    ./target/array-time.exe --route $route --program examples/layer_chain.ceru tests/fixtures/dynamic-arrays/layer-chain.stdout
    ./target/array-count.exe --route $route --program examples/layer_chain.ceru tests/fixtures/dynamic-arrays/layer-chain.stdout
}
```

各プログラムは最初に HIR の出力を照合し、選んだ経路の命令を 1 回だけ準備します。3 回慣らした後、10 回測ります。1 回の測定はプログラムの実行から出力文字列の作成までで、MIR と SSA では毎回の命令の検査も含みます。期待出力との照合は毎回の測定後に行います。

次の 2 例ではソースを固定し、同じ方法で変更前後の VM を比較しました。各回の出力は変更前後で一致しました。

| 作例 | 確保回数 | 使用量の最大増加幅（バイト） | VM 実行時間（ms） |
| --- | ---: | ---: | ---: |
| [Quantelia の数値計算](https://github.com/Cerune-Lang/Quantelia/blob/f731944a7cac9e8717fbc273efacb975c3090582/examples/observable_numerics.ceru) | 173,210 → 32,130 | 42,832 → 45,904 | 45.428 → 37.570 |
| [Nerune の推論](https://github.com/Cerune-Lang/Nerune/blob/3770bfb3c82c3951cf6ce9cf3380334579ed83fa/examples/mlp_inference.ceru) | 16,678 → 7,590 | 63,343 → 64,791 | 4.320 → 3.728 |

Nerune の最大増加幅は試行ごとに変わり、変更前は 63,343 ～ 66,447 バイト、変更後は 63,527 ～ 67,679 バイトでした。確保回数は各版で一定でした。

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

[文字列の範囲比較](string_range.ceru)は、入力の準備を終えてから、同じ 32 バイトの候補を取り出して比較する方法と、直接比較する方法を交互に実行します。各行の単位はナノ秒で、左が `slice` 後の比較、右が `range_equals` です。[測定結果](../../docs/design/strings.ja.md)には一時配列と文字列の使用量も載せています。

```sh
cerune run-vm experiments/timing/string_range.ceru
cerune emit-c experiments/timing/string_range.ceru -o target/string-range.c
clang -O2 target/string-range.c -o target/string-range.exe
./target/string-range.exe
```

## 港を含む行の添字を集める

[計測用プログラム](matching_rows.rs) は、架空の時刻表で文字列 `港` を含む行を探します。`bytes` は添字用に全行分の容量を先に確保し、検索語と各行を `to_bytes` でバイト列に変えて `std:bytes` の `find` で検索します。`select` は [行検索の例](../../examples/matching_rows.ceru) と同様に、`std:string::edit` の `contains` で判定し、`std:collections::select` の `positions_if` で添字を集めます。`direct` は `select` と同じ条件で配列を広げ、ループの中から `contains` を直接呼びます。

リポジトリのルートから次のコマンドを実行します。

```powershell
cargo build --release --locked --lib
$lib = @('--extern','cerune_lang=target/release/libcerune_lang.rlib','-L','dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/matching_rows.rs -o target/matching-rows.exe
./target/matching-rows.exe
```

`empty` は空の入力です。残る 3 条件は各 64 行で、`none` は一致なし、`sparse` は添字 `[3, 19, 35, 51]`、`dense` は 0 から 63 まで全件が一致します。毎回、出力された添字の並び全体を期待値と照合します。

コンパイルを終えてから、HIR・MIR・SSA・VM で各方式を 3 回ずつ慣らし、3方式の実行順6通りを2周して各12回測ります。`samples_ns` は入力配列の初期化と出力文字列の作成を含む各回のナノ秒数、`median_ns` はその中央値です。計時後に配列上限を二分探索し、成功する最小バイト数を `min_array_bytes` に示します。これは Cerune が同時に保持する動的配列の要素領域を、予約した空きも含めて数えた値です。正の値なら 1 バイト減らすと `allocation-limit-exceeded` で停止することも確かめます。

Windows x86-64、Rust 1.98.0 の release ビルドで、64 行中 4 行が一致したときの実測例です。

| 実行器 | bytes (ms) | direct (ms) | select (ms) |
| --- | ---: | ---: | ---: |
| HIR | 37.88 | 11.22 | 11.90 |
| MIR | 24.25 | 8.02 | 9.11 |
| SSA | 40.64 | 18.68 | 20.42 |
| VM | 16.40 | 4.15 | 5.36 |

4経路とも、この例が成功する最小の配列上限は `bytes` で824バイト、`direct` と `select` で88バイトです。一致が0件なら順に824、0、0バイト、64件なら1,048、1,024、1,024バイトです。`direct` と `select` を比べると、検索と配列の増やし方をそろえて関数を渡すコストを調べられます。

生成したプログラムを試すには、次のコマンドで4件が一致する入力を新規ディレクトリへ書き出します。

```powershell
./target/matching-rows.exe --export target/rows
```

`target/rows/direct.ceru` と `target/rows/select.ceru` を同じ生成先で試します。`--array-heap-limit 88` では `[3, 19, 35, 51]` を表示し、87 では表示前に `allocation-limit-exceeded` で止まります。原因の `positions` は `direct` の関数本体と、`select` が呼ぶ標準モジュール内にあります。

Windows x64 で生成・リンクを済ませ、各方式を3回動かしてから先に起動する方式を交互に替えて各10回測りました。下表の中央値にはプロセスの起動と終了までの時間が入ります。WAT には Node.js とホストの初期化も入ります。他の試験を並行していたため、わずかな差から優劣は判断できません。

| 実行環境 | direct (ms) | select (ms) |
| --- | ---: | ---: |
| C · Clang 22.1.8 | 19.50 | 20.07 |
| LLVM · Clang 22.1.8 | 20.55 | 21.44 |
| QBE 1.3 · amd64_win | 19.69 | 19.97 |
| WAT · WABT 1.0.39 · Node.js 26.8.1 | 77.65 | 77.96 |
| Native · MIR | 19.88 | 20.45 |
| Native · SSA | 20.95 | 19.56 |

Native は Cerune が生成した x64 COFF を Clang 22.1.8 でリンクし、配布先の実行ファイルで測りました。通常版と `--ssa` の両方で、`main` からたどれる関数には `direct` で57か所、`select` で72か所の `Call` 命令があります。これは LIR に書かれた呼出し箇所の数です。実行回数は入力に応じて変わります。配布した実行ファイル、オブジェクト、LIR はビルド時の内容と一致しました。

## 集計する行の配列を借りる

[5 箱の重さ](../../examples/parcel_columns.ceru)は外箱を含めて 1,650 g です。入力の行を値で渡す `fold` と、行を借りる `fold_rows` で同じ 3 行が出力されることを確かめ、上限を何バイトまで下げられるか調べます。[時刻表の手順](#港を含む行の添字を集める)で `matching-rows.exe` を作り、リポジトリの先頭で実行します。

```powershell
$source = Get-Content -Raw -Encoding utf8 examples/parcel_columns.ceru
$owned = $source.Replace('borrow batch: Batch', 'batch: Batch').Replace('fold_rows(', 'fold(')
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("parcel-" + [guid]::NewGuid() + ".ceru")
try {
    [IO.File]::WriteAllText($tmp, $owned)
    ./target/matching-rows.exe --compare $tmp examples/parcel_columns.ceru
} finally {
    Remove-Item -LiteralPath $tmp
}
```

HIR、MIR、SSA、VM で `min_array_bytes` は `before` が 56、`after` が 40 でした。入力の 5 箱は 40 バイトで、値渡しでは一度に最大 2 箱分、16 バイトのコピーを持ちます。[生成したプログラムの試験](../../tests/dynamic_arrays.rs)でも、55 バイトなら `fold` で行を渡す式、39 バイトなら元の配列を用意する最後の `array_copy` で止まることを確認できます。

## 検索条件の配列を借りる

[回収対象の検索](../../examples/recall.ceru)で、3 箱から商品 110 または 305 が入った箱を探します。前から探すと添字 1、後ろから探すと 2 です。商品番号を記録した配列を判定のたびにコピーすると、実行時間と同時に必要な配列の容量はどう変わるでしょうか。

[時刻表の計測手順](#港を含む行の添字を集める)で `matching-rows.exe` を作り、リポジトリの先頭で次を実行します。一時ファイルでは判定関数と検索関数の両方に条件を値で渡します。

```powershell
$source = Get-Content -Raw -Encoding utf8 examples/recall.ceru
$value = $source.Replace('borrow recall: Recall', 'recall: Recall').Replace('_with(borrow parcels, borrow recall,', '_by(borrow parcels, recall,')
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("recall-" + [guid]::NewGuid() + ".ceru")
try {
    [IO.File]::WriteAllText($tmp, $value)
    ./target/matching-rows.exe --compare $tmp examples/recall.ceru
} finally {
    Remove-Item -LiteralPath $tmp
}
```

Windows x64、Ryzen 9 5950X、Rust 1.98.0 の release ビルドで、実行順を交互に替えて 3 回ずつ慣らし、各 12 回の中央値を求めました。入力の作成、2 方向の検索、出力文字列の作成を含み、コンパイルと結果の照合は計時の外です。

| 経路 | 値渡し（µs） | 借用（µs） |
| --- | ---: | ---: |
| HIR | 595.50 | 507.95 |
| MIR | 732.05 | 630.85 |
| SSA | 2,339.10 | 1,952.60 |
| VM | 236.45 | 201.95 |

4 経路とも、完走できる最小の `--array-heap-limit` は値渡しで 88 バイト、借用で 56 バイトです。条件は `i64` 2 個です。値渡しでは検索関数と実行中の判定関数に各 16 バイト必要です。87 バイトでは判定関数に渡す `query` で、借用して 55 バイトにすると最初に対象の一覧を作る `array_copy([110, 305])` で止まります。容量は Cerune が動的配列に数える量です。時間はこの入力と実行環境での測定値です。

## Repolarium の差分検索を比べる

[Repolarium #18](https://github.com/Cerune-Lang/Repolarium/pull/18) の前後で、同じ差分を検索して一致行を行き来する時間と、配列に必要な容量を測りました。[変更前](https://github.com/Cerune-Lang/Repolarium/blob/ae17b666408fb1ae5c7fcb3a880c1bd5a73a7ea5/src/review.ceru#L43-L59)の `review::search` は検索語と、それ以上のバイト数がある行を `to_bytes` でバイト列に変換し、`find` で探します。[変更後](https://github.com/Cerune-Lang/Repolarium/blob/666a23326d156bdf32b0c305784cb813340c450e/src/review.ceru#L44-L50)は `contains` で各行を調べ、`positions_if` で一致した行の添字を集めます。

それぞれのコミットから `src/review.ceru` と `src/git.ceru` を読み込み、両方で変更後の[同じ試験プログラム](https://github.com/Cerune-Lang/Repolarium/blob/666a23326d156bdf32b0c305784cb813340c450e/tests/review_search.ceru)を実行します。試験用の差分と名前は次のとおりです。

```cerune
lines: = ["skip", "+ 港と港", "港", "さいご", "a\0港", "- 港", "outside 港"];
names: = ["café", "café", "CAFÉ", "café.ceru"];
```

出力は検索欄の番号、一致した行の添字、選択中の一致が何番目かを示す組です。どちらの添字も 0 から数えます。変更前後の HIR・MIR・SSA・VM で 9 行が一致しました。

```text
(41, [0, 1, 3, 4], 0)
(41, [0, 1, 3, 4], 3)
(41, [0, 1, 3, 4], 0)
(42, [4], 0)
(41, [], -1)
(42, [], 0)
(42, [], 0)
(41, [0, 3], 0)
(41, [0, 1, 3, 4], 0)
```

- 1〜3 行目は `lines[1 .. 6]` から `港` を探し、前の一致、次の一致へ進んだ結果です。`+ 港と港` は 1 件と数えます。範囲の先頭を 0 とすると一致は `[0, 1, 3, 4]`、選択は `0 → 3 → 0` と移ります。
- 4〜7 行目は順に、全行から `"\0港"` を検索、検索欄を空にする、`空` を検索、空の範囲 `lines[1 .. 1]` から `港` を検索した結果です。空欄に戻すと選択は `-1`、検索して一致が 0 件なら `0` です。
- 8 行目は `names` から `é` を探します。添字 0 と 3 が一致します。添字 1 は `e` と結合文字 `U+0301` の組、添字 2 は大文字の `É` です。9 行目は最初の検索結果をもう一度表示します。

### 同じ入力で再現する

Cerune リポジトリの先頭から、[前節](#港を含む行の添字を集める)の手順で `target/matching-rows.exe` を作ります。引数を省くと、時刻表の 4 条件 × 3 方式 × 4 経路の 48 件を測ります。`--compare` には変更前後の試験ファイルを順に渡します。`cerune` コマンドと、両コミットを取得済みの Repolarium を用意してください。次の PowerShell コマンドでは 1 行目でその場所を指定し、一時フォルダーに 2 つの版を取り出します。

```powershell
$repo = (Resolve-Path ../Repolarium).Path
$old = 'ae17b666408fb1ae5c7fcb3a880c1bd5a73a7ea5'
$new = '666a23326d156bdf32b0c305784cb813340c450e'
$dir = Join-Path ([IO.Path]::GetTempPath()) ("review-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $dir | Out-Null
git -C $repo archive --format=zip --output="$dir/before.zip" $old src/git.ceru src/review.ceru
git -C $repo archive --format=zip --output="$dir/after.zip" $new src tests Cerune.toml Cerune.test.toml
Expand-Archive -LiteralPath "$dir/before.zip" -DestinationPath "$dir/before"
Expand-Archive -LiteralPath "$dir/after.zip" -DestinationPath "$dir/after"
New-Item -ItemType Directory -Path "$dir/before/tests" | Out-Null
Copy-Item -LiteralPath "$dir/after/tests/review_search.ceru" -Destination "$dir/before/tests/"

cerune project test --manifest "$dir/after/Cerune.toml" --tests "$dir/after/Cerune.test.toml" --allow-read "$dir/after" --target review-search
if ($LASTEXITCODE -ne 0) { throw 'review-search' }
./target/matching-rows.exe --compare "$dir/before/tests/review_search.ceru" "$dir/after/tests/review_search.ceru"
```

`cerune project test` は、変更後の出力と停止位置を [Repolarium の期待値](https://github.com/Cerune-Lang/Repolarium/blob/666a23326d156bdf32b0c305784cb813340c450e/Cerune.test.toml#L18-L33)と照合します。動的配列の上限 128 バイトでは全 9 行を表示します。127 バイトでは 1 行目を表示した後、[`report` の `result.rows`](https://github.com/Cerune-Lang/Repolarium/blob/666a23326d156bdf32b0c305784cb813340c450e/tests/review_search.ceru#L4)（4 行 26 列）で `allocation-limit-exceeded` が起きます。

[`--compare`](matching_rows.rs) は変更前の HIR の出力を基準にして、実行ごとに 9 行を照合します。Windows x64 の release ビルドと `rustc -O` を使いました。両方をコンパイルして各経路で 3 回ずつ慣らし、先に実行する方を交互に替えて各 12 回測りました。表は試験プログラム全体の中央値で、入力の用意と出力文字列の作成を含みます。コンパイル、出力の照合、配列上限の探索は計時の外で行います。

| 実行器 | 変更前 (ms) | 変更後 (ms) |
| --- | ---: | ---: |
| HIR | 6.97410 | 3.54925 |
| MIR | 13.85315 | 12.30800 |
| SSA | 50.91185 | 49.94160 |
| VM | 3.17280 | 1.48605 |

4 経路とも、最後まで実行できる動的配列の最小上限は 328 バイトから 128 バイトに下がりました。ほかのビルドも並行していたため、時間はこの入力と実行環境での一例です。

## 入出庫の 8 欄を整数として読む

[計測例](integer_fields.ceru)では、倉庫名に続く入出庫数を集計します。まずコンマの位置をバイト単位で記録します。`check` と `measure` は各欄で [`slice`](../../src/standard/string.ceru) と [`parse_i64`](../../src/standard/num.ceru) を組み合わせた結果を、元の行を [`std:num::range::parse_i64`](../../src/standard/num_range.ceru) で読んだ結果と照合します。

```text
東京,12,-4,7,,9x,9223372036854775808,-3,0015
```

5 件の合計は 27 です。空欄と `9x` は書式エラー、19 桁の数は `i64` の上限超過です。どの欄でエラーが出ても後ろの欄まで読みます。次のコマンドは `experiments/timing` で実行します。

```sh
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --case integer-fields
cerune run-vm integer_fields.ceru --array-heap-limit 0 --string-heap-limit 0
cerune run-vm integer_fields.ceru --array-heap-limit 152 --string-heap-limit 19 -- check
cerune run-vm integer_fields.ceru -- measure
```

引数を省くと元の行から直接読みます。この実行と `check` の出力はともに `{total: 27, invalid: 2, outside: 1}` です。最長の 19 バイトを切り出すと作業配列に 152 バイト、文字列に 19 バイト必要です。下表の 4 経路で、`check` の各上限を片方ずつ 1 バイト減らすと `slice` 内で `allocation-limit-exceeded` になりました。

`measure` は 1 回につき同じ行を 32 回、計 256 欄読みます。2 方式の実行順を交互に変え、3 回ずつ慣らした後に `[切り出して読む時間, 元の行を読む時間]` をナノ秒で 9 組出力します。区切り位置の記録と結果の照合は計測の外です。表は Windows x64 の `target/debug/cerune.exe` で測った各列の中央値です。

| 経路 | 切り出して読む (ms) | 元の行を読む (ms) |
| --- | ---: | ---: |
| HIR | 542.02 | 330.91 |
| MIR | 194.51 | 119.71 |
| SSA | 258.65 | 157.11 |
| VM | 138.12 | 79.57 |

他の経路では最後のコマンドを `cerune run integer_fields.ceru -- measure`、`cerune run-mir integer_fields.ceru -- measure`、`cerune run-mir integer_fields.ceru --ssa -- measure` に替えます。`std:num::parse_i64` は書式の確認後に数値を組み立て、範囲を受け取る版は両方を同じループで行います。測定値にはこの違いと、文字列を切り出す費用の両方が含まれます。行の長さや不正な欄の割合を変えると、各方法が読むバイト数も変わります。

## 64 件のシンボルを名前順に読む

SASHIMI がオブジェクトファイルを作るときは、元のシンボル番号を使って参照先を探し、名前順に並べた番号を使って同名のシンボルを見つけます。[計測例](symbol_order.ceru)では、挿入ソートと [`stable_indices_by`](../../src/standard/collections_sort.ceru) がそれぞれ入力の添字を並べます。どちらも [`order::less`](../../src/standard/string_order.ceru) で名前の UTF-8 バイト列を比較します。

名前は `cerune_origin_mir_main_bb` に 100〜131 を付けた 32 種類で、各 2 件です。`check` は両方式が返した 64 件の添字をすべて照合し、末尾が 100 の 2 件の入力位置を表示します。添字は 0 から始まり、同名の 2 件は入力での順番を保ちます。

| 入力 | 名前の末尾の並び | `check` の出力 |
| --- | --- | --- |
| 降順を 2 周 | 131, 130, …, 100, 131, 130, …, 100 | `[31, 63]` |
| 整列済み | 100, 100, 101, 101, …, 131, 131 | `[0, 1]` |

Windows x64 では、リポジトリのルートからインストール済みの Cerune v0.13.0 を実行します。Native の出力先には新しいディレクトリ名を指定します。 表の VM 欄はデバッグビルドで測った値です。同じ条件で試すときは、1 行目を `$cerune = '.\target\debug\cerune.exe'` に置き換えます。

```powershell
$cerune = (Get-Command cerune.exe -CommandType Application).Source
& $cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --case symbol-order
& $cerune run-vm experiments/timing/symbol_order.ceru -- check
& $cerune run-vm experiments/timing/symbol_order.ceru
$clang = (Get-Command clang.exe).Source
& $cerune build native experiments/timing/symbol_order.ceru --target x86_64-pc-windows-msvc --linker $clang -o target/symbol-order
.\target\symbol-order\program.exe
```

引数を省くと、各入力について両方式を 3 回ずつ試し、先に測る方式を交互に替えて 10 組測ります。表示は常に `[挿入ソート, stable_indices_by]` の順で、単位は 64 件あたりのナノ秒です。入力の準備と全添字の照合は計測の外です。下表の時間は 10 回の中央値です。比較回数は 64 件を 1 回並べる際に `less` を呼んだ回数です。

| 入力 | 方式 | 比較回数 | デバッグ版 VM (ms) | Native (µs) |
| --- | --- | ---: | ---: | ---: |
| 降順を 2 周 | 挿入ソート | 1,520 | 1,302.14 | 1,505.85 |
| 降順を 2 周 | `stable_indices_by` | 223 | 227.66 | 246.90 |
| 整列済み | 挿入ソート | 63 | 68.10 | 69.40 |
| 整列済み | `stable_indices_by` | 192 | 209.07 | 206.15 |

挿入ソートは、新しい名前を挿入する位置を直前の名前から順にさかのぼって探します。整列済みなら、直前の名前と比べるだけで挿入位置が決まります。今回の `stable_indices_by` は 1 件ずつの列から始め、隣り合う列を 6 段階で併合しました。

比較回数は `check` の[実行記録](../../docs/design/observability.ja.md)から数えます。新しいファイル名を指定してください。各 `batch` で `less` を呼んだ回数が表の上から順に表示され、末尾の `complete` で記録が最後まで揃ったことを確認できます。

```powershell
$tracePath = 'target/symbol-order.jsonl'
& $cerune run-vm experiments/timing/symbol_order.ceru --trace $tracePath --trace-event-limit 200000 --trace-byte-limit 33554432 -- check
$events = Select-String -LiteralPath $tracePath -Pattern '_batch"|_less"|"event":"end"' |
    ForEach-Object { $_.Line | ConvertFrom-Json }
foreach ($e in $events) {
    if ($e.function -like '*_batch' -and $e.event -eq 'call') { $count = 0 }
    if ($e.function -like '*_less' -and $e.event -eq 'call') { $count++ }
    if ($e.function -like '*_batch' -and $e.event -eq 'return') { $count }
    if ($e.event -eq 'end') { $e.status }
}
```

### SASHIMI のオブジェクトファイルで確かめる

[SASHIMI 3da39eb](https://github.com/Cerune-Lang/Sashimi/tree/3da39eb) の `object-pair` は、呼び出し側のシンボル 4 件と定義側の 2 件を ELF64 と COFF でそれぞれ並べます。元の `cerune/object.ceru` では `by_name` が添字の列を併合し、`before` が名前を比べます。

同じ版を 2 部用意し、片方だけに次のインポートを加え、`before` と `by_name` を `compare_symbols` に置き換えます。`emit` の `by_name(borrow symbols)` を `sort::stable_indices_by(borrow symbols, fn compare_symbols)` に変更します。

```cerune
import "std:collections::sort" as sort;
import "std:string::order" as name_order;

fn compare_symbols(a: Symbol, b: Symbol) -> bool {
    return name_order::less(a.name, b.name);
}
```

`cerune --version` が `cerune 0.13.0` と表示することを確認し、両方のルートで `bash scripts/check-object-pair.sh --images` を実行します。スクリプトは HIR、MIR、SSA、VM と保存した IR、VM の再実行を照合します。両版の HIR 出力も `cmp` で比べます。`first.o`、`second.o`、`first.obj`、`second.obj` は変更前後の全経路でバイト単位で一致しました。変更後は HIR と保存した IR 70、VM 63 の再実行で、174,795 バイトの実行記録も一致しました。

次の値は 4 回の並べ替えの合計です。比較回数は実行記録で `before` または `compare_symbols` の呼び出しを数えます。

| 方式 | 名前の比較 | 文字列のバイト読み出し | 添字配列全体のコピー | 配列の割り当て | 累計割り当て量 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `by_name` | 10 | 96 | 10 | 18 | 448 B |
| `stable_indices_by` | 10 | 76 | 4 | 12 | 256 B |

残りの列は Windows x64 で `cerune emit-c cerune/object_pair.ceru --target x86_64-pc-windows-msvc` の出力を `pair.c` に保存し、カウンターを加えて測りました。並べ替え中に `cerune_string_byte_at` を呼んだ回数と、`cerune_array_live_bytes` に加算した回数・バイト数を記録します。割り当て時の `origin` が `next` または `order` を指す場合が全体のコピーです。`clang -std=c11 -O0 pair.c -o pair.exe -lshell32 -ladvapi32` でビルドし、空の `out` ディレクトリを作って `./pair.exe --cerune-runtime-v1 --file-root out --` を実行します。

元の版は併合の各段階で `order = next` により配列全体をコピーします。標準関数は左側の列だけを一時保存し、全体のコピーは結果を返す 4 回です。プログラム全体で同時に使った配列の最大容量は両版とも 21,776 B でした。

## 通知を受信順に処理する

[計測例](fifo_notifications.ceru)では、1、74、147、… と届く 256 件の通知番号を 32 枠と 128 枠の配列にそれぞれ入れます。満杯なら最も古い 1 件を処理し、同じ番号の追加をやり直します。最後の番号を入れた後は、空になるまで取り出します。

`shift` は 1 件取り出すたびに後ろの番号を左に詰めます。`std:collections::fifo` では、`plan_push` が書き込む枠を、`plan_pop` が読み出す枠を示します。どちらも配列の読み書きを終えてから `next` でカーソルを更新します。

リポジトリのルートで実行します。`check` は両方式で全番号の順序と再試行の回数を照合し、`[処理件数, 満杯で再試行した回数]` として、32 枠で `[256, 224]`、128 枠で `[256, 128]` を表示します。

```sh
cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --case fifo-notifications
cerune run-vm experiments/timing/fifo_notifications.ceru
```

引数を省くと両方式を 3 回ずつ試し、先に測る方式を交互に替えて 10 組測ります。表示は `[左に詰める時間, fifo で枠を再利用する時間]` の順で、単位は 256 件あたりのナノ秒です。各回の時間には配列の用意と処理順の記録を含みます。入力の作成と結果の照合は計測の外です。

Windows x64 上で、測定当時の開発版のデバッグビルドで動かした VM と、次のコマンドで作成した Native の実行時間を測りました。出力先は新しいディレクトリを指定します。

```powershell
$clang = (Get-Command clang.exe).Source
cerune build native experiments/timing/fifo_notifications.ceru --target x86_64-pc-windows-msvc --linker $clang -o target/fifo-notifications
.\target\fifo-notifications\program.exe
```

| 枠数 | 左詰めで移した件数 | VM 左詰め (ms) | VM FIFO (ms) | Native 左詰め (µs) | Native FIFO (µs) |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 7,440 | 163.12 | 97.57 | 239.25 | 296.20 |
| 128 | 24,384 | 495.66 | 93.50 | 626.50 | 270.65 |

時間は 10 回の中央値です。32 枠の Native では左詰めが速く、128 枠では FIFO が速くなりました。VM ではどちらも FIFO が速い結果です。移した件数は取り出すたびに後ろに残る件数を足した値です。FIFO では残りの番号を元の位置に置いたまま、次に読む位置を進めます。

## 荷物 32 件の重さを合計する

[計測例](parcel_totals.ceru)では、[荷物の例](../../docs/design/collection-transform.ja.md)と同じ 3 組の箱で 1 件分の重さを求めます。`for` はその場で合計に足します。`map` は各組の重さを配列に残し、`fold` がその配列を読みます。どちらも 1 件で 1,650 g、32 件で 52,800 g です。

リポジトリのルートで実行します。テストでは `check` で両方の合計を、`loop` で配列の上限が 0 バイトのときのループの合計を確かめます。さらに、決めておいた時刻を順に渡して、先に測る方法を交互に替えても表示の列が同じ順に並ぶことを確かめます。

```sh
cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --target parcel-totals
cerune run-vm experiments/timing/parcel_totals.ceru
```

引数を省くと両方を 3 回ずつ試してから、10 組を測ります。表示は 32 件あたりのナノ秒で、左がループ、右が `map` と `fold` です。入力の用意と合計の照合、表示は計測の外です。

Windows x64 の Ryzen 9 5950X で、開発版のデバッグビルドの VM と、次のコマンドで作った実行ファイルを使いました。リンクには Clang 22.1.8 を使いました。出力先には新しいディレクトリを指定します。

```powershell
$clang = (Get-Command clang.exe).Source
cerune build native experiments/timing/parcel_totals.ceru --target x86_64-pc-windows-msvc --linker $clang -o target/parcel-totals
.\target\parcel-totals\program.exe
```

| 32 件あたりの中央値 | ループ | `map` と `fold` |
| --- | ---: | ---: |
| VM | 4.976 ms | 14.486 ms |
| Native | 16.05 µs | 50.05 µs |

この入力で合計だけが必要なら、ループで 3 組を 1 回ずつ読む方が速く、動的配列の使用量は 0 バイトでした。各組の重さを残す方は、1 件ごとに変換と加算の関数を 3 回ずつ呼びます。`map` の結果を返す間は、3 個の `i64` を入れる 24 バイトと、コピー先の 24 バイトを合わせて 48 バイト使います。表の時間にはこの予約とコピーも含みます。

## 行数を変えて関数の呼び出し時間を比べる

[`call-counts`](call_counts.ceru) は、各層を 1 行ずつ借りて同じ `connect` で検査します。行数を変えながら、ループで直接呼ぶ方法、関数値を `invoke` で呼ぶ方法、`try_fold_rows` に渡す方法を比べます。リポジトリのルートで実行してください。

```sh
cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --target call-counts
cerune project run call-counts --manifest experiments/timing/Cerune.toml --allow-read experiments/timing --route vm -- check
cerune run-vm experiments/timing/call_counts.ceru
```

`project test` は 4 経路に同じ時刻列を渡し、表示順を確かめます。時刻の個数や配列の容量が足りない場合の停止位置も検査します。`-- check` は 4 行だけを実時計で試し、結果がそろうと `all checks passed` と表示します。最後のコマンドで行数ごとの時間を測ります。[測定順と結果の読み方](calls.ja.md)も参照してください。

## 借りた行の検査を途中で終える

[層の接続を調べる例](layer_checks.ceru)では、ループから `connect` を直接呼ぶ方法と、`try_fold_rows` に `fn connect` を渡す方法を比べます。どちらも各行を借り、`connect` から `Err` が返ると、その位置で検査を終えます。行に含まれる配列をコピーするときの費用は[値渡しの作例](../../docs/design/collection-transform.ja.md#配列を持つ行の借用)で確かめられます。

後半の 2 層だけを調べると、入力数と出力数が 2 → 3 → 1 とつながり、パラメーターは 13 個です。4 層を先頭から調べると、0 番の出力 3 と 1 番の入力 4 が合わず、1 番で終わります。これを 1 組として 32 組の個数と位置を合計すると、`(416, 32)` です。どちらの方法も動的配列は 27 個の `f64` を収める 216 バイトで足ります。

```sh
cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --target layer-checks
cerune run-vm experiments/timing/layer_checks.ceru
```

`project test` は 4 つの実行器で合計と表示順を検査します。時刻を記録順に与えると、先に測る方法が交互に替わっても、表示は `[1, 2]` になります。`run-vm` で実際にかかった時間を測るときも、左がループ、右が `try_fold_rows` です。表示の単位は 32 組あたりのナノ秒です。

Windows x64 で実行ファイルも比べるには、新しい出力先を指定します。

```powershell
$clang = (Get-Command clang.exe).Source
cerune build native experiments/timing/layer_checks.ceru --target x86_64-pc-windows-msvc --linker $clang -o target/layer-checks
.\target\layer-checks\program.exe
```

Ryzen 9 5950X、Windows x64、release ビルドの開発版を使い、Native のリンクには Clang 22.1.8 を使いました。プログラムは 3 回慣らして 10 回測り、計測の前に入力を用意し、計測後に両方の合計を照合します。経路の順番を交互に反転して 6 回ずつ起動し、各方法の 60 回の中央値を求めました。

| 32 組あたり | ループ | `try_fold_rows` |
| --- | ---: | ---: |
| HIR | 6.610 ms | 7.863 ms |
| MIR | 4.640 ms | 5.538 ms |
| SSA | 5.685 ms | 6.809 ms |
| VM | 2.127 ms | 2.694 ms |
| Native | 40.60 µs | 46.35 µs |

この入力では、5 経路とも 6 回の起動すべてでループの中央値が小さくなりました。`try_fold_rows` を使うと、先頭から順に読み最初の `Err` を返す処理を複数の検査で共有できます。短い検査を繰り返すときは、関数値を介して呼び出す費用も含めて比べてください。

## 在庫の記録を追加して倉庫番号で引く

[計測例](stock_lookup.ceru)は、[在庫の例](../../examples/lookup_field.ceru)の 6 行を倉庫番号の昇順で受け取り、4、10、11、12 番をこの順に調べます。毎回、記録の有無を `[true, true, false, true]` と照合します。`rows` と `map` では件数と増減の合計も確かめます。11 番には記録がなく、12 番では 2 件の増減が相殺して合計が 0 になります。

リポジトリの先頭で開発版を使って実行します。

```sh
cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --target stock-lookup
cerune run-vm experiments/timing/stock_lookup.ceru
cerune run-vm experiments/timing/stock_lookup.ceru --array-heap-limit 288 --clock-samples-ns 0,3,8 -- map
```

引数を省くと各方式を 3 回ずつ慣らし、実行順を毎回逆にして 10 組測ります。出力の各行には 2 個の配列が並びます。左は 6 行の登録時間、右は 4 件の検索時間です。単位はナノ秒で、どちらも表の上から順に値が並びます。入力の準備、検算、表示は計測の外です。

Windows x64、Ryzen 9 5950X で開発版をデバッグビルドし、VM で測りました。時間はそれぞれ 10 回の中央値です。

| 引数 | 登録と検索の方法 | 登録 6 行 (ms) | 検索 4 件 (ms) | 動的配列の最小上限 (バイト) |
| --- | --- | ---: | ---: | ---: |
| `rows` | 番号と増減を 2 列に追加し、`equal_range` で見つけた範囲を集計 | 0.243 | 1.332 | 96 |
| `map` | `Map` の件数と合計を更新し、`get` で取得 | 2.826 | 0.700 | 288 |
| `ids` | 番号だけを追加し、`lower_bound` の位置を確認 | 0.159 | 0.645 | 48 |
| `set` | `Set` に番号を登録し、`contains` で確認 | 1.718 | 0.665 | 96 |

ここでは 4 方式とも新しい表に 6 行を順に登録します。配列は列ごとに 6 行分を予約し、昇順で受け取った番号をそのまま二分探索に使います。手元の固定長配列を直接借りて読む場合は、`cerune run-vm examples/lookup_field.ceru --array-heap-limit 0` で動作を確かめられます。

`rows` は検索時に増減を足し、`map` は登録のたびに合計を更新します。この開発版の `Map` と `Set` は先頭から順に番号を探します。上限を 6 種類に設定し、計時後に 3 種類の番号が残っていることを確かめます。

最後のコマンドでは `map` だけを実行します。時計に 0、3、8 を順に渡すと、表示は `[3, 5]` です。表の右端は各方式を単独で実行できる最小の `--array-heap-limit` です。予約した空きやコピー中の配列も含め、同時に使う動的配列の要素領域を数えます。各値から 1 バイト引くと `allocation-limit-exceeded` で止まります。

例えば `map` が 6 行目で 12 番の在庫を更新するとき、表には倉庫 3 件の番号・件数・合計が入っています。1 件あたり 24 バイトで、表一つに 72 バイト使います。更新前の表、`try_insert` の戻り値、`Ok` から取り出した `next`、`stock = next` のコピー先が一時的にそろい、合計 288 バイトになります。

## 一括登録の結果を Whitebase で確かめる

[計測プログラム](whitebase_index.rs)では、[入出庫 6 件](../../examples/inventory/stock.ceru)から倉庫ごとの最新の記録を辞書に、倉庫番号を集合に登録します。最初に現れた順は `[10, 4, 12]`、最後の増減は `[8, 1, -2]` です。10 番の[増減の合計](../../docs/design/inventory-paradigms.ja.md)は +9 ですが、最後の入庫は +8 です。

同じ 6 件を繰り返すたびに倉庫番号に 20 を足します。`limit` は倉庫の数です。毎回 `try_insert` の戻り値で表を更新する場合と、[辞書](../../src/standard/collections_map.ceru)に `try_index_by`、[集合](../../src/standard/collections_set.ceru)に `try_collect` で一括登録する場合を比べます。表の矢印の左が 1 件ずつ、右が一括です。

| 表 | 入力行数 | 倉庫数 | VM 実行 (ms) | 動的配列の最小上限 (バイト) | 要素の初期化回数 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `Map` | 6 | 3 | 0.561 → 0.341 | 288 → 144 | 54 → 9 |
| `Map` | 24 | 12 | 4.319 → 2.460 | 1,152 → 576 | 594 → 36 |
| `Map` | 96 | 48 | 43.652 → 23.344 | 4,608 → 2,304 | 8,424 → 144 |
| `Set` | 6 | 3 | 0.589 → 0.436 | 96 → 48 | 45 → 9 |
| `Set` | 24 | 12 | 3.644 → 2.431 | 384 → 192 | 504 → 36 |
| `Set` | 96 | 48 | 27.933 → 18.594 | 1,536 → 768 | 7,200 → 144 |

96 行を一括登録すると、倉庫 48 件分を最初に予約できます。1 件ずつ登録した場合は更新のたびに表をコピーします。一括でも倉庫番号の照合は先頭から順に行います。[計測用の処理](vm_array_cost.rs)は計時後に `array.initialize-next` の実行回数を数えます。追加とコピーによる初期化を含み、登録済みの行の上書きは対象外です。動的配列の上限は 1 バイト下げると `allocation-limit-exceeded` で止まる値を求めました。

HIR と VM で全行を期待値と照合し、順序と辞書のキー、記録にある番号と増減を確認します。次に VM が出力した数値の列を [Whitebase Runner](https://github.com/Hokutaka/Whitebase/blob/1e35e0823f6bb082253eb6de9b7e09368504210c/crates/compute/whitebase-runner/src/runner.rs) の `run_sum_f64` に渡します。`RustScalar` と `RustSimd` は許容誤差 0 で一致しました。6・24・96 行の順に、辞書と集合の番号の合計は 26・464・7,616、辞書の最新の増減の合計は 7・28・112 です。

Windows x64、Ryzen 9 5950X、Rust 1.98.0 の最適化ビルドで測りました。各方式を 3 回ずつ試し、実行順を毎回入れ替えて 10 回ずつ測った中央値です。時間には Cerune の VM での入力配列の作成、登録と出力文字列の作成を含みます。コンパイル、出力の照合と Whitebase の計算は計時の外で行います。ほかのビルドも動く環境で同じ計測を繰り返すと、96 行で辞書は 31.777 → 17.002 ms、集合は 37.600 → 26.265 ms でした。配列の最小上限と初期化回数は 2 回とも同じです。

Cerune の先頭から、[Whitebase の開発環境](https://github.com/Hokutaka/Whitebase/blob/1e35e0823f6bb082253eb6de9b7e09368504210c/CONTRIBUTING.md)を用意した Windows x64 の PowerShell で実行します。最初の行は Whitebase の配置場所に合わせてください。計測時はビルド済みの Runner と Core を使いました。

```powershell
$whitebase = (Resolve-Path ../../Whitebase).Path
$release = "$whitebase/target/release"
& "$whitebase/scripts/ops.bat" c-api-release-build
cargo build --manifest-path "$whitebase/Cargo.toml" --locked --release -j1 -p whitebase-runner -p whitebase-core
cargo build --locked --release --lib -j1
$win = (Get-ChildItem -Path "$HOME/.cargo/registry/src/*/windows_x86_64_msvc-*/lib/windows.0.52.0.lib" | Select-Object -First 1).DirectoryName
$lib = @('--extern', 'cerune_lang=target/release/libcerune_lang.rlib', '-L', 'dependency=target/release/deps')
$wb = @(
    '--extern', "whitebase_runner=$release/libwhitebase_runner.rlib",
    '--extern', "whitebase_core=$release/libwhitebase_core.rlib",
    '-L', "dependency=$release/deps",
    '-L', "native=$whitebase/native/Whitebase.Cpp/x64/Release",
    '-L', "native=$win"
)
rustc --edition 2024 -O @lib @wb -C link-arg=/LTCG experiments/timing/whitebase_index.rs -o target/whitebase-index.exe
./target/whitebase-index.exe
```

## 倉庫の記録を 4 周引く

[計測例](hash_lookup.rs)は、上の一括登録と同じ入出庫 6 行を 1 組、4 組、16 組ずつ使います。組ごとに倉庫番号を 20 増やし、倉庫 3 件、12 件、48 件の表を作ります。1 組目では 4・10・11・12 番の順に調べます。全組を 4 周するので、検索は合計 16 回、64 回、256 回です。枠の番号は 0 から数えます。

| 方式 | 表の作り方と検索の始め方 |
| --- | --- |
| `linear` | `map::try_index_by` で登録し、`map::get` で先頭のキーから比べる |
| `spread` | `hash::try_index_by` で登録し、`hash::get` で番号ごとに決めた枠から探す。1 組目では 10・12・4 番を枠 0・2・4 に置き、11 番は空いている枠 1 で検索を終える |
| `collision` | 同じ件数と枠数でハッシュ値をすべて 0 にする。どの番号も枠 0 から順に探す |

`spread` はこの入力で衝突が起きないように、倉庫番号 `id` から `(id / 20) * 6 + id % 5` を計算します。`/` は整数の商、`%` は余りを求めます。`collision` はこの値と 0 のビット AND を取ります。実際のデータでは、番号の並び方やハッシュ関数によって衝突の回数が変わります。

リポジトリの先頭で次のコマンドを実行します。

```powershell
cargo build --release --locked --lib
$lib = @('--extern', 'cerune_lang=target/release/libcerune_lang.rlib', '-L', 'dependency=target/release/deps')
rustc --edition 2024 -O @lib experiments/timing/hash_lookup.rs -o target/hash-lookup.exe
./target/hash-lookup.exe
```

HIR と VM で、登録順、各キーと行の倉庫番号、最後の増減、全検索の結果を照合します。1 組目の登録順は `[10, 4, 12]`、最後の増減は `[8, 1, -2]` です。11 番は未登録です。

- `build_ns` は辞書の準備と全行の登録を始めてから `Ok` の中身を受け取るまで、`lookup_ns` は 4 周分の検索と固定長配列への結果の記録にかかった時間です。VM で各方式を 3 回ずつ慣らし、実行順 6 通りを 2 周して各 12 回の中央値をナノ秒で示します。入力と結果を入れる配列の準備、表示、照合は計時の外で行います。
- `min_array_bytes` はプログラムが完走できる動的配列の最小上限です。予約した空きとコピー中の配列も含みます。計時後に[配列の計測用プログラム](vm_array_cost.rs)で上限を 1 バイト下げたときの停止を確認します。
- `initialized_slots` は `array.initialize-next` の実行回数です。空き枠に `-1` を入れる処理、要素の追加、配列のコピーを数えます。登録済みの行の更新には通常の代入を使います。
- `build_collisions` と `lookup_collisions` は、登録時と検索時に等価判定関数 `same` が異なる倉庫番号を比べた回数です。ハッシュを使う 2 方式を計時後にもう一度実行して数えます。

例えば `collision` で 1 組を登録すると、先にある別の番号を順に 0・1・2・0・2・0 件通過するため、衝突は計 5 回と予想できます。検索では 4・10・11・12 番の順に 1・0・3・2 件通過します。4 周では 24 回です。プログラムは各入力で数えた回数を、この手順で計算した予想と照合します。

### VM で測った登録時間と検索時間

Windows x86-64 で v0.14.0 開発版を `--release` でビルドしたときの例です。時間の欄は「登録 / 全検索」の中央値をミリ秒で示します。右端は、動的配列に必要な最小上限を「線形検索 / ハッシュ表」の順に示します。ハッシュ表の 2 方式で上限は同じでした。

| 倉庫数 | 検索回数 | 線形検索 (ms) | 衝突なし (ms) | 全件同じ枠から (ms) | 配列 (B) |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 3 | 16 | 0.220 / 0.648 | 0.357 / 1.056 | 0.430 / 1.432 | 144 / 240 |
| 12 | 64 | 1.438 / 4.751 | 1.252 / 4.134 | 3.188 / 11.215 | 576 / 960 |
| 48 | 256 | 16.867 / 57.304 | 5.115 / 17.820 | 40.933 / 144.502 | 2,304 / 3,840 |

3 件では線形検索が最も短く、48 件では衝突のない[ハッシュ表](../../docs/design/collection-hash.ja.md)が最も短くなりました。48 件をすべて同じ枠から探すと、検索中に異なる番号を 7,584 回比較します。利用するキーが分かっていれば、実際の件数と分布で計測して選べます。

## Paletta の公開関数を名前で照合する

[Paletta の `compare`（f560b836）](https://github.com/Cerune-Lang/Paletta/blob/f560b83608a7ab8b92efd65053bbd990d7dedb69/lib/exports.ceru#L155-L188) は、Native の公開関数ごとに WAT の一覧を先頭から探します。照合は最大 32 件で、各名前を引くのは 1 回です。`std:collections::hash` は配布版 v0.13.0 より後に加わった機能なので、変更は試験用のコピーに限定しました。

同じコミットのコピーを 3 組用意し、1 組目は元のまま使います。残る 2 組の `lib/exports.ceru` で `std:collections::hash` を `hash` として読み込み、`key_of` で `Function` の `name` を返します。行数が一致したら、次の式の `Ok` から索引 `by_name` を取り出します。

```ceru
hash::try_index_by(borrow right, fn key_of, hash::string_keys(), 32)
```

`check` の第 2 引数を `borrow others: hash::HashMap<string, Function>` に替え、`borrow by_name` を渡します。`hash::get(borrow others, a.name)` の `Some` から行 `b` を取り出し、`None` なら `"name"` を返します。3 組目では `hash::string_keys()` を `hash::keys(fn zero, fn same)` に替え、`zero` は常に `0u64`、`same` は文字列の `==` の結果を返します。

各コピーの先頭で[登録試験](https://github.com/Cerune-Lang/Paletta/blob/f560b83608a7ab8b92efd65053bbd990d7dedb69/Cerune.test.toml#L82-L98)を実行します。

```sh
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --case exports
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --case export-cases
```

Windows x64 で v0.14.0 開発版の `--release` ビルドを使うと、3 方式 × 2 試験 × 4 経路（HIR・MIR・SSA・VM）の 24 件すべてが 1 件 10 秒の制限内に合格しました。先に試したデバッグビルドでは、元の `export-cases` の HIR が 10 秒で時間切れになりました。

32 件の試験では、[`tests/exports.ceru`](https://github.com/Cerune-Lang/Paletta/blob/f560b83608a7ab8b92efd65053bbd990d7dedb69/tests/exports.ceru) に Native と WAT の JSON を 1 行ずつ渡します。Native は `step_00` から `step_31`、WAT は逆順に並べます。名前の末尾の数を `i` とし、両方で `function` を `3*i+1`、宣言位置をファイル 1 のバイト範囲 `[16+12*i, 23+12*i)` とします。偶数の関数は引数 0 個、奇数は `f64` が 1 個で、戻り値はすべて `i32` です。WAT の `wrapper` は行順に `cerune_export_0` から付けます。`cerune run-vm tests/exports.ceru` は 3 方式とも `match`、`32` の順に表示しました。

| 方式 | 登録時にキーを自分自身と比較 | 登録時に他のキーと比較 | 検索時の比較 | 合計 |
| --- | ---: | ---: | ---: | ---: |
| 先頭から検索 | 0 | 0 | 528 | 528 |
| FNV-1a | 32 | 0 | 32 | 64 |
| ハッシュ値を 0 に固定 | 32 | 496 | 528 | 1,056 |

名前の比較ごとに 1 行表示し、登録と検索でそれぞれ数えました。FNV-1a では `ops` に `hash::string_keys()` を受け取り、`hash::keys(ops.hash, fn same)` の `same` で表示します。64 枠のうち 32 枠に 1 件ずつ入りました。この表に加えて、[読込み時の重複検査](https://github.com/Cerune-Lang/Paletta/blob/f560b83608a7ab8b92efd65053bbd990d7dedb69/lib/exports.ceru#L132-L135)で各方式とも一覧ごとに 496 回、合計 992 回名前を比べます。実行時間にはハッシュの計算や配列の確保も影響します。

同じコミットで、[検索する行と条件を両方借りる](../../docs/design/standard-library.ja.md#一覧と検索条件の両方を借りる)方法も試しました。Native 側の各行を `borrow left[i]` で渡し、`search::position_with(borrow others, borrow a, fn same_name)` で WAT 側から同名の行を探します。見つけた行も添字で借り、元の順で関数番号、宣言位置、引数、戻り値を調べます。検索時に名前だけを比べると、名前が一致して引数の型が違う場合も、どの欄が違うのかを伝えられます。

元の処理と借用を使う処理で、登録試験 2 件 × 4 経路がそれぞれ通りました。32 件の VM 試験ではどちらも `match`、`32` を表示しました。WAT 側の `step_31` を `step_XY` に替えると `different`、`name`、`31`、元に戻して `step_01` の引数を `i32` に替えると `different`、`parameter`、`1` を同じ順で表示しました。
