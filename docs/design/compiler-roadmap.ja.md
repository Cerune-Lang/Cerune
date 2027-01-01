# コンパイラと検証の進め方

[English](compiler-roadmap.en.md) · [ロードマップ](language-roadmap.ja.md) · [実行経路](architecture.ja.md) · [実験テーマ集](../idea/idea-catalog.ja.md)

## 現行の実行経路と生成先

```text
ソース → HIR ┬→ run / run-ir
             ├→ Bytecode → run-vm
             ├→ C / LLVM / QBE / WAT → 外部ツール
             └→ MIR ┬→ run-mir
                    ├→ SSA → run-mir --ssa
                    ├→ SSA → compute（CPU） / WGSL → GPU
                    ├→ SSA → コピーを挿入した MIR ┐
                    └→ 通常の MIR ───────────────┴→ LIR → Sashimi → Object → Clang → 実行ファイル
```

[観測ファイル](observation-bundle.ja.md)には通常の MIR と SSA 経由の変換を残せます。[LIR](lir-observation.ja.md) は表示・検査・コード生成に使います。直接実行は保留中です。[Native のビルド](native-build.ja.md)では、対象とリンカを指定し、Object とリンク記録を保存します。

## 最適化を進める順序（案）

[CLI](../../src/ssa_cli.rs) で [定数畳み込み](ssa-constant-folding.ja.md)、[コピー除去](ssa-copy-elimination.ja.md)、[合流点を通る定数伝播と分岐の簡約](ssa-sccp.ja.md)、[ループの前に移せる計算](ssa-licm.ja.md)から 1 つを指定できます。指定を省くと元の SSA を使います。HIR、VM、C・LLVM・QBE・WAT の出力は従来どおりです。

| 順序 | 調べること | 変更を採用する前の検査 |
| --- | --- | --- |
| 1. コンパイル時間（#268） | 名前の検索、HIR の作成、SSA の作成と検査で、表のコピー件数、時間、最大メモリを測る。 | 下の例と実アプリで `check` と生成の成否、同名の変数が指す宣言、診断の位置を照合する。 |
| 2. 実行器（#133・#469） | [固定長配列の更新と文字列リテラルの再利用](../../experiments/timing/README.md)を計測。32バイトの例では、VM で2万回の関数呼出しを含む実行の確保要求が60,008回から20,011回に減少。[Waves](waves-measurements.ja.md) では先頭の ASCII を 8 バイトずつ調べ、Linux で一括送信にかかる時間を 9.8〜13.7% 短縮。 | 同じ 140 命令を HIR・MIR・SSA・VM で比較。命令列、要求・受理バイト数、停止位置、解放回数を確認する。 |
| 3. SSA（#60・#94） | 合流点の入力が一致する場合に定数を伝え、条件が確定した分岐で元の真偽を記録する。 | 変換ごとに元の命令、変更理由、変換後の参照先を保存。分岐、ループの初回と次の周回、短絡、到達しない停止を試す。 |
| 4. 不要な計算（#131） | [未使用の比較・否定・ビット演算](ssa-sccp.ja.md)、整数・真偽値の定数、スカラーのコピー、合流点の引数を除去。対象拡大時は停止・外部操作・確保・解放・上限の消費を検査。 | 下の反例と自動生成例で、変換前後と独立の期待値を比較。消した命令もソースから追えるようにする。 |
| 5. 反復処理と Native | [ループの外へ移した計算](ssa-licm.ja.md)と[再利用したレジスタ](native-encoder.ja.md)を元の命令から追う。 | 反復 0 回、最大値、途中の停止、呼出し深さ、同じ配列を指す引数、浮動小数点の丸めを比較する。 |
| 6. CPU の並列計算 | [SSE2 の例](compute.ja.md)では画素を 4 個ずつ処理する。 | 5 画素なら最後の 1 個を含めて元の SSA と比べる。対象の型と命令、起動を含む時間も確認する。 |

[定数畳み込みの計測](ssa-constant-folding.ja.md)では、同じ整数式を 20 万回計算する例が 256.95 ms から 228.63 ms に短縮し、ピークメモリは 8,196 KiB から 8,272 KiB に増えました。実アプリでは変換にかかる時間も含めて確かめます。

各変換は明示的に選び、元の MIR と SSA も読める状態を保ちます。速度は同じ入力、対象機器、ビルド設定で比較し、起動、変換、実行、転送、ピークメモリを記録します。[並列計算の例](compute.ja.md)では 65,537 要素の Vulkan 計算が 0.39 ms、準備が 277 ms でした。機器を再利用する案は初回と連続実行の両方で測ります。

### 変数の数と型検査の時間

v0.11.0 の `cerune check` を Windows x64、Ryzen 9 5950X、release ビルドで測りました。各ファイルを 1 回予備実行し、8 件の実行順を毎回反転した 7 回の中央値です。プロセス起動から終了までを含みます。

| 宣言の総数 | 一つのブロック（ms） | 50 件ずつ（ms） |
| ---: | ---: | ---: |
| 250 | 18.14 | 15.48 |
| 500 | 26.18 | 17.34 |
| 1,000 | 59.21 | 20.30 |
| 2,000 | 189.00 | 24.23 |

`v0000: i64 = 1;` から番号を 1 ずつ増やし、1 行に 1 件の宣言を書きます。全件または 50 件ごとに `if true { ... }` で囲み、最後にブロックの外で `print(7);` を 1 回実行します。8 件とも `run` の出力は 7 でした。

v0.11.0 では 2,000 件で約 7.8 倍の差がありました。当時の型検査では `check_statements` が文ごとに `visible_bindings` を呼び、その時点で見える名前と型の情報をコピーしていました。HIR の作成時にも同じコピーがありました。ブロック数も異なるので、次の表では入力をそろえて変更の効果を測りました。

### 名前を探す処理の改善結果（#268）

型検査と HIR 作成は、式が参照した名前を内側のブロックから探します。例えば `x: i64 = x + 1;` の右辺は外側の `x` を読み、次の文から新しい `x` が見えます。従来は 2,000 宣言の型検査で、各文の前に 0 + 1 + … + 1,999 = 1,999,000 件の名前と型を表へコピーしていました。この表の作り直しを省きました。`match` が取り出した値と、引数の評価中に借りた配列は、その式で増えた名前と借用情報だけを記録します。[スコープと借用の試験](../../tests/borrowed_slices.rs)

同じ Windows 機で v0.11.0 と変更後を交互に起動しました。両方とも `--release --features sqlite,gpu` でビルドし、[Whitebase](https://github.com/Hokutaka/Whitebase) の既定に合わせて予備 3 回の後に 10 回測定しました。表は起動から終了までの平均時間です。各回の出力を計測後に照合しました。

| 入力 | `check` 変更前 → 後（ms） | `emit-ir` 変更前 → 後（ms） |
| --- | ---: | ---: |
| 2,000 宣言・1 ブロック | 248.49 → 34.78 | 441.62 → 38.80 |
| 2,000 宣言・50 件ずつ | 38.76 → 34.86 | 47.85 → 41.03 |
| [Waves](../../examples/gallery/waves.ceru) | 39.29 → 39.23 | 57.95 → 55.41 |

同じブロックに多数の変数を置いた例で特に効果がありました。Waves の `check` はほぼ同じです。1 ブロックの `emit-ir` で、2 ms ごとに取得したピークワーキングセットの中央値は 13,092 → 9,926 KiB でした。短い実行では終了直前の値を取りこぼすことがあり、全 10 回の値を得られなかった `check` のメモリは比較から外しています。

### 分岐の多いプログラムの検査（#268）

`x` の値を読む前に、どちらの道を通っても `x` に値が入ることを確かめます。

```text
         条件
        ↙    ↘
   x に代入   x に代入
        ↘    ↙
        x を読む
```

MIR の検査では変数ごとに 1 ビットを使います。左右から来るビットの AND を取ると、どちらでも初期化済みの変数が残ります。SSA の検査では、入口からある処理に行くとき必ず通る場所を木にまとめます。木をたどる順番を使うと、値を作った場所の下に使用箇所があるかを 2 つの番号で判定できます。ループも含む 4 ブロックの 14,641 通りについて、途中の 1 ブロックを取り除いても目的地へ行けるかを調べ、結果を照合しました。

| 入力 | 変更前 ms | 変更後 ms | 変更前 KiB | 変更後 KiB |
| --- | ---: | ---: | ---: | ---: |
| 100 `if` | 214.47 | 40.38 | 33,070 | 10,496 |
| 300 `if` | 1,448.87 | 65.95 | 146,530 | 17,948 |
| Waves | 219.58 | 155.44 | 39,574 | 38,406 |

`mut total:i64=0;` に続けて `if total < 1 { total=total+1; } else { total=total-1; }` を書き、比較する数を 1 ずつ増やして最後に `print(total);` を置きます。実用例は [Waves](../../examples/gallery/waves.ceru) です。

Windows x64、Ryzen 9 5950X、`cargo build --release --locked --bin cerune`。変更前（`868ee4ec`）と変更後で `cerune emit-mir <file> --ssa` の実行順を交互に替えました。各 3 回の準備運転後、10 回の起動から終了までの平均時間と、2 ms ごとに取得したプロセスのピーク常駐メモリの中央値を示します。全回で出力が一致しました。

### Native ビルドで機械命令と出自を記録するときのメモリ使用量（#268）

[Ribuné](https://github.com/Cerune-Lang/Ribune/tree/79af48343fadec50a2d3c0214a9cf721762607d8) をビルドすると、機械命令の一覧とオブジェクトの位置表だけで 1 GiB を超えます。[3種類の記録を順に書き出す](native-build.ja.md)と、全行を文字列として保持していたときよりも、ピーク時に約 1.2 GiB 少ないメモリでビルドできました。

| Windows x64 で各4回 | 変更前 [d1878e07](https://github.com/Cerune-Lang/Cerune/tree/d1878e0710b6f2d6ca9b507ff7f7d16224e78568) | 変更後 | 減少率 |
| --- | ---: | ---: | ---: |
| ビルド時間の平均 | 28.820 秒 | 22.305 秒 | 22.6% |
| Cerune のピークメモリの中央値 | 1,850 MiB | 626 MiB | 66.2% |

両版を `cargo build --release --locked --bin cerune` で作成します。Ribuné のルートで `<clang>` に Clang のパス、`<out>` に毎回新しい出力先を指定します。

```text
cerune project build native ribune --manifest Cerune.toml --allow-read . --target x86_64-pc-windows-msvc --linker <clang> -o <out>
```

各版で1回予行し、先に測る版を交互に変えました。時間は Cerune の起動から終了までで、リンクを含みます。メモリは Cerune プロセスの `PeakWorkingSet64` です。計測後に `manifest.json` の `artifacts` に並ぶ10件の名前と SHA-256 を照合し、全回で一致しました。計測時の両版では、`release native` が入力サイズの上限で停止しました（[#600](https://github.com/Cerune-Lang/Cerune/issues/600)）。

[配布処理を変更](native-release.ja.md)した後、[Ribuné #12](https://github.com/Cerune-Lang/Ribune/tree/e9436ec682301d0f6a30a8c3b34103207be959dc) の Windows x86-64 版で、計 2,549,244,065 バイトの入力を梱包しました。`program.machine.txt` は 1,069,148,965 バイト、`program.object-map.txt` は 1,081,703,117 バイトです。両方とも元のバイト列を保持します。

- `release native` は 29.04 秒、Cerune の最大ワーキングセットは約 48.2 MiB でした。元のビルドと配布先の全ファイルを SHA-256 で照合しました。
- `project release package` で 116,149,630 バイトの `tar.gz` を作り、展開後の実行ファイルの SHA-256 と `--check` の結果（13命令）が検証記録に一致しました。

これは開発版 [4283e8c5](https://github.com/Cerune-Lang/Cerune/tree/4283e8c560cbd7980352623ddd89c5e2b6d009ab) でビルドした同じ入力を使った各1回の動作確認です。梱包に使う Cerune には上記の変更を含めています。

### Native の一覧を 1 件 1 行で書くときの容量と時間（#696）

[Ribuné](https://github.com/Cerune-Lang/Ribune/tree/b825a9f8d55d588aaa94aefac1fa75b660436ad3) の命令やシンボルを[1 件ごとに 1 行で書く](native-build.ja.md)と、配布時に容量を検査する記録 8 件が 3,634,853,475 バイトから 1,734,987,829 バイトになりました。圧縮後の配布ファイルも約 35% 小さくなりました。

| 実行順 | 書式 | ビルド（秒） | 梱包と展開検査（秒） | tar.gz（バイト） |
| ---: | --- | ---: | ---: | ---: |
| 1 | 変更前 | 40.844 | 30.647 | 168,691,235 |
| 2 | 変更後 | 15.515 | 14.091 | 109,217,860 |
| 3 | 変更後 | 14.227 | 13.980 | 109,217,622 |
| 4 | 変更前 | 45.330 | 51.166 | 168,657,991 |

WSL2 の Ubuntu 24.04 x86-64、Clang 22.1.8、Rust 1.98.0 の release ビルドで、[変更前](https://github.com/Cerune-Lang/Cerune/tree/3b10cf8cb34e4c279501cec544c71af941547dd9)と変更後を 2 回ずつ測りました。同じ PC で他の試験も実行しており、所要時間は目安です。Ribuné のルートで出力先を毎回変え、下の 1 番目と 3 番目のコマンドを起動から終了まで測ります。

```sh
cerune project build native ribune --manifest Cerune.toml --allow-read . --target x86_64-unknown-linux-gnu --linker /usr/bin/clang-22 -o stage
cerune project release verify --manifest Cerune.toml --tests Cerune.test.toml --release Cerune.release.toml --target x86_64-unknown-linux-gnu --allow-read . --build stage --receipt receipt.json
cerune project release package --receipt receipt.json --build stage --archive ribune.tar.gz --json
```

全 4 回でオブジェクト、実行ファイル、出所を記録する JSON の SHA-256 が一致しました。展開後の `--check` は毎回 13 命令を報告しました。配布物にはリンク時の記録も含むため、各回のアーカイブは個別にハッシュを検査しました。

### 出自を付けた Object を生成する時間（#268）

[Ribuné のソース](https://github.com/Cerune-Lang/Ribune/tree/3b9a23a4f70f63f8e90a6fef39f9a09c105a96f9)から Windows 向けの Object を作ると、951,208個のシンボルと17,868件の再配置が入ります。[Sashimi #16](https://github.com/Cerune-Lang/Sashimi/pull/16) では、再配置に必要な番号を、名前順に並べたシンボル表から二分探索で求めます。

| 生成先 | 更新前 | 更新後 | Object のバイト数 |
| --- | ---: | ---: | ---: |
| Windows x86-64（COFF） | 22.661秒 | 4.411秒 | 55,942,771 |
| Linux x86-64（ELF） | 22.780秒 | 4.423秒 | 61,859,888 |

[同じ Cerune](https://github.com/Cerune-Lang/Cerune/tree/a3860d60edfd74d2aa16657e3ec248f61acf3fac) で Sashimi の参照先を [06b9737](https://github.com/Cerune-Lang/Sashimi/tree/06b9737451d9492e59d498f5b1d290461dc12e43) から [3cf82f1](https://github.com/Cerune-Lang/Sashimi/tree/3cf82f19b8a81baa4177f54b92e546303011e640) に変更しました。両版を `cargo build --release --locked --bin cerune` で作り、Windows x64 から各3回ずつ実行した中央値です。計測は起動からファイル出力を終えて終了するまでです。各回の終了後に SHA-256 を照合し、同じ生成先で全回一致しました。

Ribuné のルートで `<target>` に `x86_64-pc-windows-msvc` または `x86_64-unknown-linux-gnu` を指定して再現できます。

```text
cerune emit-obj src/main.ceru --annotate-origins --target <target> -o <output.o>
```

### 出自を残したまま100万件を超える

[Ribuné の再現手順](https://github.com/Cerune-Lang/Cerune/issues/610) で、元のプログラムに Windows 用は5,421文、Linux 用は5,425文を加えると、どちらもシンボルが1,000,001件になります。以前は100万件で打ち切っていました。[Sashimi #20](https://github.com/Cerune-Lang/Sashimi/pull/20) を組み込むと、次の両方で Object を生成できました。

| 出力 | バイト数 | 起動から終了まで | 最大ワーキングセットの観測値 |
| --- | ---: | ---: | ---: |
| Windows x64 COFF | 59,126,530 | 4.677 秒 | 1,302 MiB |
| Linux x64 ELF | 65,415,024 | 4.629 秒 | 1,305 MiB |

Windows x64 の release ビルドで上のコマンドを各1回実行し、30ミリ秒ごとにプロセスの最大ワーキングセットを読みました。ELF の件数は先頭の空行を除きます。各 Object を Windows と Linux でそれぞれリンクし、生成した Ribuné で `examples/harbour.ceru` をコンパイルしました。両方で出力は順に `17`、`-3` でした。

[Lean の検査](../../experiments/lean/ObjectTables.lean) は ELF の先頭行と COFF の長い名前の終端を含めて表に収まる条件を扱います。利用できるメモリ、各セクションのサイズ、COFF の再配置件数も、実際に扱える入力の大きさに影響します。

### 未使用の加算を残す理由

```cerune
fn sample(x: u8) -> u8 {
    unused: u8 = x + 1;
    return x;
}
print(7);
print(sample(255));
```

v0.11.0 で `--diagnostic-format runtime-v1` を指定し、HIR・MIR・SSA・定数畳み込み後の SSA・VM で確認しました。すべて 7 を表示した後、2 行目の `x + 1` で `integer-overflow` になり、終了コードは 1 です。LF 保存時の記録は `node=1 bytes=42..47` です。加算を消すと 255 が表示され、停止理由と位置が失われます。

## 次の実験と判断材料

| 作業 | 現在地 | 次に比較するもの |
| --- | --- | --- |
| 開発ツール | 保存済みのファイルは[プロジェクトのコマンド](project-core.ja.md)で調べる。[編集時の検査](../reference/cli.ja.md)では `project lsp` で登録名を指定すると import 先の編集も反映できる。開発版の [`cerune repl`](../reference/cli.ja.md#対話入力で一つずつ実行する) は `:run` または入力の終わりまでを一つのプログラムとして実行する。 | 実アプリでエディタ連携を確かめる。将来、入力をまたいで定義を使えるようにする場合は、変数をいつまで保持するか、前の入力で行った出力をどう扱うかを決める。 |
| 保存したプログラム | [IR と VM の保存・読込み](owned-routes.ja.md)は数値・真偽値・文字列の連結・配列のコピーと容量予約・[多次元配列の代入と解放](../../src/ir/image/tests/nested.rs)・[`type` のコピーと更新](../../examples/packet_counter.ceru)・[フィールドの既定値](../../examples/product_update_order.ceru)・[`enum` と条件付き `match`](../../examples/match_guards.ceru)・[整数定数とレコードの固定長配列](../../examples/generic_functions.ceru)・関数・分岐・反復に対応。[登録アプリの停止位置](../../tests/modules/project_images.rs)は依存先のファイルまでたどれる。VM は読込み時に[飛び先とスタックの型](../../src/ir/image/machine/verify.rs)を確認する。 | [破損したファイルを実行前に拒む試験](../../tests/main_entry/images.rs)を続ける。フィールドごとに文字列と配列の保持・解放を検査し、配布時の互換性を検討する。 |
| セルフホスト | 研究案。Rust 版が比較の基準。 | 小さな処理を移植して同じ入力と診断で比較する。Rust 版が作る第 1 世代と、その処理系が作る第 2 世代の IR・出力・停止を照合する。PR は代表経路、定期試験は組合せを増やす。 |
| 新しい CPU と OS | x86-64 の Object 生成が基準。 | Sashimi の RV64I 符号化と ELF 試験から、MIR の命令選択、ABI、Linux 実行へ進む。OS 向けのメモリ配置と機器 I/O は LiseOS で個別に確かめる。 |

## GPU を使う二つの段階

```text
v0.10.0  Cerune の描画命令 → CPU と GPU で同じ場面を描く → 画像と転送時間を照合
v0.11.0  Cerune の数値計算 → GPU 向け命令を生成して並列実行 → CPU の計算結果と照合
```

[Waves](../../examples/gallery/waves.ceru) の同じ時刻と視点で、[CPU・Vulkan・Direct3D 12 の全画素と所要時間](gpu-rendering.ja.md)を照合しました。[配列の各要素を計算する例](compute.ja.md)で、元の式、生成命令、実行順、転送量と誤差をたどります。最適化を試すときも元の MIR と通常の実行結果を残します。

## 並行できる研究

- **[Lean と K による検証](lean-k-verification.ja.md)** — `choose` の短絡と `advance` 5 例の更新順・停止位置・入れ子の反復を K で検証しました。各例の全 256 入力で Lean の仕様と 8 通りの実行が一致しました。Lean の証明では `ceru8%` で入力範囲を検査できます。内側の `break` や `continue` が外側へ飛ぶ誤りを再現し、結果の差を確認しました。
- **Cranelift** — 研究候補です。他の外部向け生成と同じ HIR から CLIF を保存し、専用ツールで読み戻す案です。まず `choose` の結果と停止位置、ターゲット、ABI、ツール版を照合します。
- **FPGA** — [#93](https://github.com/Cerune-Lang/Cerune/issues/93) では小さな仮想 CPU を使い、各クロックの入力、レジスタと出力をソフトウェアの計算と照合します。
- **変換の自動化** — 候補を生成する側と採否を検査する側を独立させます。原本と候補、反例と再現手順を保存できたら、リンク前の最適化や自動修正の比較に使えます。

### [Ouroboros #249](https://github.com/Cerune-Lang/Cerune/issues/249) と Ribuné

配布版と開発版の [Cerune で Ribuné の第1世代を作り](https://github.com/Cerune-Lang/Ribune/pull/9)、[梱包と展開を経た実行ファイル](https://github.com/Cerune-Lang/Ribune/pull/13)でも動作を確かめています。[今回試した第1世代](https://github.com/Cerune-Lang/Ribune/tree/24cebf23519e6997a0996f670bde360e1e439454)は、自身の7モジュールにある17関数をコンパイルできます。

| 再コンパイルに使う機能 | 確認できる動作 |
| --- | --- |
| [関数](https://github.com/Cerune-Lang/Ribune/pull/10)、[型とフィールド](https://github.com/Cerune-Lang/Ribune/pull/11)、[列挙型と `match`](https://github.com/Cerune-Lang/Ribune/pull/12) | 命令を調べ、関数呼出しなら呼出し先の番号を返す。 |
| [文字列](https://github.com/Cerune-Lang/Ribune/pull/14)、[添字と `u8` 演算](https://github.com/Cerune-Lang/Ribune/pull/15) | 演算子の優先順位を求め、ソースをバイト単位で読み、空白や入れ子のコメントを飛ばす。 |
| [文字列の連結](https://github.com/Cerune-Lang/Ribune/pull/17)、[バイト配列](https://github.com/Cerune-Lang/Ribune/pull/18)、[剰余と範囲コピー](https://github.com/Cerune-Lang/Ribune/pull/20) | `directive_bytes` が `"港\0A"` をアセンブリ用の `230,184,175,0,65,10` に変換する。最後の 10 は表示用の改行。 |

Windows x64 で配布版・開発版から作った Native 版2本と、配布版の HIR・MIR・SSA・VM に同じソースを渡しました。生成した81本のアセンブリと178件の拒否理由・位置が一致しました。[実行試験](https://github.com/Cerune-Lang/Ribune/actions/runs/50612832824)では正常終了する44本と、指定した理由・式の位置で停止する37本の出力を照合します。異常時には停止直前までの出力も必要です。

Sashimi と Symnexa の Cerune 実装を使い、算術7か所の機械語を1バイトずつ変えると、161件すべてを検出できました。[周辺プロジェクトの検証例](ecosystem.ja.md)では、同じ開発版で Object の生成からリンクまでを試しています。

次の世代を作るには、Ribuné 自身が使う配列操作の残りとファイル入出力を順に扱い、コンパイラ全体を再コンパイルする必要があります。Ouroboros では、各世代の入力と生成物、比較した実行経路、起動回数を記録します。
