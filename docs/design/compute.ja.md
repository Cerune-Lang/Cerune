# 配列の同じ位置にある値を関数へ渡す

[English](compute.en.md) · [ソース](../../examples/compute/cells.ceru) · [定数畳み込み](ssa-constant-folding.ja.md) · [整数と真偽値のコピー除去](ssa-copy-elimination.ja.md) · [合流点を通る定数伝播と分岐の簡約](ssa-sccp.ja.md)

色を混ぜる関数 `channel(left: u8, right: u8)` に、赤、緑、青、不透明度を順に渡してみます。足し算の前に両方を `u16` に広げると、255 同士を足しても桁あふれを防げます。

```text
引数 left      240    40   100   255
引数 right      80   200   180   255
                ↓     ↓     ↓     ↓
             channel を各位置で1回ずつ実行
                ↓     ↓     ↓     ↓
出力           160   120   140   255
```

## 手元で試す

リポジトリの直下で実行します。ソースから GPU 版を作る場合は `cargo build --release --locked --features gpu,sqlite` を実行し、`target/release/cerune` を使います。`cerune doctor` の `compute-gpu` はビルド時の設定です。実際に使った機器は実行記録で確認します。

```sh
cerune run examples/compute/cells.ceru
cerune compute examples/compute/cells.ceru --function channel --input examples/compute/channel.json --workers 2
cerune emit-wgsl examples/compute/cells.ceru --function exposure -o exposure.wgsl
cerune compute examples/compute/cells.ceru --function exposure --input examples/compute/exposure.json --backend compare --gpu-api vulkan --gpu-device hardware --ssa --pass ssa-const-fold-v1 --observe exposure-run
```

| 操作 | 見る場所 |
| --- | --- |
| `run` | トップレベルの3つの呼出しが 160、19、8 を順に表示 |
| `compute` | 指定した関数だけを実行。[引数の列](../../examples/compute/channel.json)から `[160,120,140,255]` を得る |
| `emit-wgsl` | 機器がない環境でも WGSL を読める。コメントに元の MIR 命令番号とソースの位置がある |
| `compare` | `exposure` の定数式 `2 * 3` を畳み込み、元の CPU、変換後の CPU、GPU の順で `[19,-59,2147483647]` を照合。3 番目は分岐で乗算を避ける |

`--backend` は `cpu` が既定です。`gpu` は GPU のみ、`compare` は CPU と GPU を実行し、照合後に GPU の値を返します。GPU を使うときは `--gpu-api vulkan|dx12|metal` と `--gpu-device hardware|software` を指定します。機器や機能が足りない場合はエラーで止まります。CPU は `--workers 1` が既定で、最大64です。

## 画素の明暗差を4個ずつ計算する

[contrast](../../examples/compute/cells.ceru) は画素から周囲の平均値を引きます。正の値は周囲より明るく、負の値は暗いことを表します。[5画素の例](../../examples/compute/contrast.json)を x86-64 の SSE2 で試してみましょう。

```sh
cerune compute examples/compute/cells.ceru --function contrast --input examples/compute/contrast.json --backend compare-simd --observe contrast-run
```

```text
位置          0     1     2     3    │    4
画素         64   160    14   255    │    0
周囲の平均   64   128   128   128    │  255
差            0    32  -114   127    │ -255
              ←  1回の引き算   →    │ 次の組の先頭
```

- `simd` は1スレッドで4個ずつ計算します。最後の組では実際に渡した画素だけを結果と失敗の集計に使います。
- `compare-simd` は元の SSA を1個ずつ実行し、各位置の結果を SIMD と照合します。変換を指定すると、変換後の SSA も1個ずつ検査してから同じ命令を SIMD で実行します。
- `contrast-run/compute.json` で `comparison.exact` は5、`simd.groups` は2、`simd.tail` は1になります。時間は元の SSA が `cpu_ns`、SIMD が `simd_ns`、照合が `compare_ns` です。

対象は1ブロックの関数で、値は `i32`、`u32`、`bool` です。定数、コピー、加減乗算、`wrapping_add`・`wrapping_sub`・`wrapping_mul`、符号反転、大小・等値比較、ビット演算、論理否定を扱います。ほかの命令や SSE2 が使えないビルドでは、理由を表示して終了します。

桁あふれは各位置で最初に失敗した命令を記録します。位置1が加算で、位置0が次の減算で失敗した場合、報告するのは位置0の減算です。比較では停止理由と元の命令番号、NodeId、ソース番号、バイト位置まで照合します。

Windows x64、Ryzen 9 5950X、Rust 1.98.0 の Release 版で、位置 `i` の画素を `(71*i+11)%256`、平均値を `(43*i+59)%256` として65,539組を試しました。3回の準備後、10回の中央値は元の SSA が 645.50 ns/画素、SIMD が 27.10 ns/画素でした。各コマンドを交互に起動し、記録を省いて起動から JSON 出力の回収まで測ると 83.64 ms と 41.79 ms です。SIMD 版では4個ずつ処理するとともに、一時値の領域を使い回し、画素ごとの関数呼出しの準備を省いています。

## 画素の差を二乗して乗算の桁あふれを調べる

[squared_difference](../../examples/compute/cells.ceru) は2枚の画像で同じ位置の画素を引き、その差を二乗します。上の5組を使うと `[0,1024,12996,16129,65025]` が返ります。

```sh
cerune compute examples/compute/cells.ceru --function squared_difference --input examples/compute/contrast.json --backend compare-simd --observe squares
```

```text
入力位置       0     1     2     3   │   4
差             0    32  -114   127   │ -255
差 × 差        0  1024 12996 16129   │65025
              └─── 最初の4画素 ────┘   最後の1画素
```

`i32` の差が 46,340 なら二乗できます。46,341 なら二乗の位置で `integer-overflow` が発生します。減算ですでに範囲を超えていた場合は、その減算の位置を報告します。

SSE2 では偶数位置と奇数位置でそれぞれ64ビットの積を作り、元の4位置に戻します。`u32` は上位32ビットがゼロか、`i32` は符号を補正した上位32ビットが下位32ビットの符号拡張と一致するかを検査します。[`wrapping_mul`](../reference/language.ja.md) を指定すると下位32ビットを採用します。[試験](../../tests/compute/simd.rs)では各位置へ順番に範囲外の値を置き、最後の組が1〜3画素のときも確かめます。

差の二乗も上の65,539組で測りました。3回の準備後に10回測る手順を2セット実施し、`compare-simd` の各中央値は元の SSA が 932.45 と 963.92 ns/画素、SIMD が 37.82 と 33.92 ns/画素でした。各組の出力を独立に計算した二乗と照合しました。

起動から JSON 出力の回収までを含めると、[変更前](https://github.com/Cerune-Lang/Cerune/tree/80eb6e72293abc05fcb2d78f4d3701c428c7e07e)の `cpu` は 146.92 と 211.80 ms、変更後の `simd` は 86.94 と 133.09 ms でした。実行順は毎回入れ替え、観測ファイルの保存を省きました。変更前の `simd` は乗算を含むこの関数を受け付けません。

## CPU と GPU で計算できること

- 1〜16 引数と1個の戻り値を持つ関数を名前で選びます。型は `bool`、符号付き・符号なしの 8、16、32 ビット整数、`f32` です。整数の型変換、四則演算、整数の余り、ビット演算、比較、短絡、分岐を扱います。
- 呼出し、入出力、配列への添字、ループ、シフトは対象外です。検査対象は SSA の到達可能な命令で、上限は 64 ブロック、256 命令、512 個の値です。
- JSON の各配列が1引数です。全列を同じ長さにそろえ、型と値の範囲を検査してから計算します。ファイルは16 MiB、各列は 1,048,576 要素、全体は 4,194,304 要素までです。空の列では GPU の準備まで行い、計算の発行を省きます。

```text
ソース → HIR → MIR → SSA ┬→ CPU で元の結果を計算
                         └→ 選択した SSA（任意で変換を適用）
                              ├→ 変換後の結果を CPU で照合
                              ├→ SSE2 → 4個ずつ計算
                              └→ WGSL → GPU → 要素番号順の結果を回収
```

GPU の1グループは64要素です。入力は引数の順に各列を連続して並べ、1値を32ビットで表します。符号付きは符号を拡張し、真偽値は 0 と 1 で表します。出力の要素ごとに状態と値を32ビットずつ確保します。余った実行単位は読み書きの前に戻ります。各要素は自分の出力欄にだけ書きます。

状態 0 は未書込み、1 は成功、2 以上は `compute.json` の `failures` を引く番号です。複数箇所で失敗したら最小の要素番号を採用し、理由、命令、NodeId、ソース番号、UTF-8 バイト位置を報告します。全要素を照合してから失敗を報告し、途中までの配列を成功結果として出力することを防ぎます。

## 同じ関数に続けて画素を渡す

Rust から複数のフレームを処理する場合は、`gpu` を有効にしたビルドで、関数を選んでから `prepare_gpu` を1回呼びます。下の `kernel` は `contrast` の計算用、`frames` の各要素には画素と周囲の平均の2列が入ります。

```rust
use cerune_lang::codegen::compute::{Backend, Device, Options};

let target = Device { api: "vulkan", software: false };
let mut batch = kernel.prepare_gpu(Options {
    backend: Backend::Compare(target),
    ..Options::default()
})?;
for columns in frames {
    let run = batch.run(&columns);
    println!("{}", run.report);
    let pixels = run.output?;
    // ここで pixels を描画に使います。
}
```

```text
prepare_gpu     機器を選択 → WGSL をコンパイル → 計算用の設定を保持
  ├─ run(1)     入力検査 → 計算 → 出力読取り → 照合 → 1枚目の結果と記録
  └─ run(2)     入力検査 → 計算 → 出力読取り → 照合 → 2枚目の結果と記録
```

`Backend::Compare` は各回の入力を CPU でも実行します。`Backend::Gpu` では GPU だけで計算します。関数、機器、照合方法を変えるときは再度準備します。1回ごとに新しい入出力バッファを用い、読取りの完了後に次の入力を受け付けます。呼出し側は失敗した入力の記録を読んでから、次のフレームを渡すか選べます。

`batch.setup_ns()` は最初の準備時間です。各記録の `prepared_setup_ns` にも同じ値が入ります。合計を求めるときは1回だけ加算します。各回の `setup_ns` は 0 です。従来の `kernel.run` はその都度準備し、各回の `setup_ns` に計上します。

## 熱の伝わり方を比べる

```sh
cerune compute examples/compute/cells.ceru --function heat --input examples/compute/heat.json --backend compare --gpu-api vulkan --gpu-device hardware --observe heat-run
```

両端を 0 度に固定した棒の温度を `[0,0,16,0,0]` とします。[左・中央・右の列](../../examples/compute/heat.json)から内側3点の次の温度 `[4,8,4]` を求めます。元の [f64 の作例](../../examples/heat_diffusion.ceru) はそのまま試せます。

`f32` は CPU または比較で使います。CPU は入力と各計算結果を通常の有限値とゼロに限定します。[WGSL の浮動小数点規則](https://www.w3.org/TR/WGSL/#floating-point-evaluation)により積和の丸め等に差が生じ得ます。既定はゼロの符号を含むビット一致です。比較で `--atol` または `--rtol` に正の有限値を与えた場合だけ、浮動小数点の出力に次の式を使います。

```text
| GPU − CPU | ≤ atol + rtol × | CPU |
```

`comparison` にビット一致数、最大絶対誤差、CPU がゼロ以外の最大相対誤差、CPU がゼロで GPU が非ゼロの数、最初の不一致位置を記録します。整数と失敗位置は常に完全一致で検査します。

## 元の式へ戻る

`--observe` に新しいディレクトリを指定します。`compute.json` の `instructions` で `kernel.wgsl` の1始まりの行番号を引き、`program.ssa-map.txt` と `program.mir.txt` で変換をたどります。`sources.json` はソース本文を含むので、外部へ渡す前に確認してください。入力配列は記録に含めません。定数畳み込みでは元の SSA と変換後の SSA、根拠も保存します。

`--ssa --pass ssa-copy-elim-v1` は整数と真偽値のコピーを省いた SSA から WGSL を生成します。`cpu` と `compare` では変換前後の CPU 計算を照合し、`copy_check` に一致数と最初の差を、`coalesced_cpu_ns` に変換後の実行時間を記録します。

## 計測例

Windows、Ryzen 9 5950X、GeForce RTX 3070、ドライバー 617.42、wgpu 31.0.1、release ビルドで上記の `exposure` を比較しました。0 始まりの位置 i に `i - 64` と「i が偶数か」を渡します。毎回プロセスを起動し、初回を除く5回の中央値をミリ秒で示します。全要素が期待値と一致しました。

| 要素 | CPU スレッド | API | 元の CPU | 変換後の CPU | 機器とシェーダーの準備 | 転送 | 計算 | 回収 |
| ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 129 | 1 | Vulkan | 0.18 | 0.15 | 275 | 18.39 | 0.40 | 0.16 |
| 65,537 | 1 | Vulkan | 60.46 | 58.17 | 288 | 5.25 | 0.46 | 0.26 |
| 65,537 | 4 | Vulkan | 16.60 | 15.90 | 277 | 7.91 | 0.39 | 0.22 |
| 65,537 | 4 | DX12 | 16.30 | 17.20 | 362 | 2.75 | 0.47 | 0.27 |

計算時間はホストが命令を送って完了を待つ時間を含みます。各列の測定値は検証用の一例で、同じ機器でも時刻や負荷で変わります。短い計算を一度だけ試すときは準備の短い CPU が便利です。
