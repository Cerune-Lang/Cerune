# Lean検証実験

[English](README.en.md)

実験用の生成器で `increment`・`choose`・`advance`・`swap` の各 `u8` 関数を検証します。対象は Cerune が生成した HIR、MIR、SSA、SSA から戻した MIR です。呼出し側の `print` や他の関数は証明の対象外です。

[短絡評価を K と照合する例](../../docs/design/lean-k-verification.ja.md) · [Lean の検証範囲と設計](../../docs/design/lean-verification.ja.md)

## ファイル

証明・入力・生成ツールはここにまとめます。`examples/`はCeruneの実行サンプル一覧として保ちます。

| ファイル | 内容 |
| --- | --- |
| [increment.ceru](increment.ceru) | checked u8の加算 |
| [Model.lean](Model.lean) | HIRの引数・定数・加算・overflowと出自 |
| [MirModel.lean](MirModel.lean) | 独立した型付き局所値・命令列・CFGの評価 |
| [branch.ceru](branch.ceru)・[BranchModel.lean](BranchModel.lean) | if・短絡とそのHIR参照モデル |
| [branch.rs](branch.rs)・[BranchProperties.lean](BranchProperties.lean) | HIRの分岐を写す生成器と独立した仕様 |
| [emit.rs](emit.rs) | HIRから参照項と直接Lean定義を別々に生成 |
| [mir.rs](mir.rs) | 渡されたMIR snapshotを写す。HIRから再構成しない |
| [Properties.lean](Properties.lean) | 生成器と独立した仕様とHIR/MIRへの移送 |
| [loop.ceru](loop.ceru)・[LoopModel.lean](LoopModel.lean) | 4回の加算と、構造化while・可変局所値のHIR評価 |
| [LoopCorrespondence.lean](LoopCorrespondence.lean) | 各ループ例で共通の対応・完了定理 |
| [loops.rs](loops.rs)・[LoopProperties.lean](LoopProperties.lean) | 評価上限を明示する生成器と単純whileの独立仕様 |
| [loop_control.ceru](loop_control.ceru)・[LoopControlProperties.lean](LoopControlProperties.lean) | if内のbreak／continue、本文とreturnの停止位置 |
| [nested_loop_control.ceru](nested_loop_control.ceru)・[NestedControlProperties.lean](NestedControlProperties.lean) | 最も内側のループへの作用 |
| [for_control.ceru](for_control.ceru)・[ForProperties.lean](ForProperties.lean) | 初期化、continueの更新、breakでの更新省略 |
| [for_update_failure.ceru](for_update_failure.ceru)・[ForFailureProperties.lean](ForFailureProperties.lean) | 更新と本文のoverflowを区別する異常停止例 |
| [ImageSlots.lean](ImageSlots.lean) | 保存済みの VM 命令を読み込むときに、どの変数を読み出せるか調べる |
| [Instruction.lean](Instruction.lean) | 32ビットの命令に格納した命令番号と値を取り出す |
| [ImageNodes.lean](ImageNodes.lean) | 式・文の番号、ソース位置、命令の並びを復元し、IR 40・42・43 の容量を計算する |
| [ImageFields.lean](ImageFields.lean) | レコード内の要素数、動的な行のバイト数、保持・解放するフィールドの訪問回数 |
| [SliceWindow.lean](SliceWindow.lean) | 借りた範囲の一部を読むときの位置、長さ、範囲外の判定 |
| [FileRead.lean](FileRead.lean) | Native が一度に要求するバイト数、上限での EOF 確認、配列への書込み位置 |
| [FileWrite.lean](FileWrite.lean) | 短い書込みの後に続ける位置と、不正な応答から保存量が確定できない理由 |
| [LittleEndian.lean](LittleEndian.lean) | 読取り位置と保持されるビット、相対分岐の飛び先 |
| [ObjectTables.lean](ObjectTables.lean) | ELF64 の行番号、COFF の行と文字列の配置 |
| [CheckedI64.lean](CheckedI64.lean) | `i64` の四則演算と符号反転で、計算結果と停止条件を証明する |
| [main.rs](main.rs)・[lean-toolchain](lean-toolchain) | 開発ツールと固定Lean版 |

## 64 ビットの計算で値を保存できる条件

たとえば、`-17 / 4` は 0 に向かって端数を切り捨てるので −4 です。−2⁶³ を −1 で割ると、商は 64 ビットの上限を 1 超えます。x86-64 の[命令選択](../../src/codegen/x86_64/lower.rs)では、除算の前に停止条件を調べます。加減算、乗算、符号反転では、演算の直後に桁あふれを調べます。

[Lean のモデル](CheckedI64.lean)は、任意の 64 ビット入力に対し、下表の判定と結果が整数で計算してから範囲 −2⁶³〜2⁶³−1 を調べた結果に一致することを証明します。

| 計算 | どこで止まるか | 定理 |
| --- | --- | --- |
| `x + y` | 入力が同符号で、結果の符号が `x` と逆 | `add_correct` |
| `x - y` | 入力が異符号で、結果の符号が `x` と逆 | `sub_correct` |
| `x * y` | 両方を 128 ビットに符号拡張して求めた積が範囲外 | `mul_correct` |
| `-x` | `x` が −2⁶³ | `neg_correct` |
| `x / y` | `y` が 0 ならゼロ除算。−2⁶³ を −1 で割るときは除算の桁あふれ | `div_correct` |

128 ビットの積は、乗算の桁あふれ条件を記述するために使います。実際の[機械語出力](../../src/codegen/x86_64/emit.rs)は `imul` のフラグを読みます。[実行試験](../../tests/support/runtime_cases.rs)では、停止位置とそれまでの出力を各経路で比べます。[証明の試験](../../tests/lean_verification.rs)では、符号拡張をゼロ拡張にする、ゼロ除算の理由を変える、商を負の無限大へ丸めるなど、計 9 種類の誤りを一つずつ入れます。

## 分岐の後で読める変数

たとえば、左の経路で変数 63 と 64、右の経路で変数 64 と 255 に値を入れたとします。合流後、どちらを通っても値が入っているのは 64 だけです。

[VM の読込検査](../../src/ir/image/machine/verify.rs)は変数 0〜255 の初期化を 64 ビットずつ 4 語に記録します。Lean ではこの記録方法をモデル化し、次の性質を証明します。

| 定理 | 読み出せる変数 |
| --- | --- |
| `read_empty` | 空の記録では 0 件 |
| `read_insert` | すでに値が入っていた変数と、今回書き込んだ変数 |
| `read_join` | 両方の経路で値が入っていた変数 |

証明の対象は 4 語のモデルです。Rust のテストでは 65,536 通りの変数の組を使い、記録位置、書込み、読出し、合流を検査します。[Lean のテスト](../../tests/lean_verification.rs)では、片方の経路だけで書き込んだ変数を合流後に認めるなど、4 通りの誤りを入れると証明が失敗することも確かめます。

## 命令の組立てと読取り

[命令の例](../images/instruction.ceru)では、シフトとマスクの結果を `u8` と `u16` に変換します。[extract](Instruction.lean) はすべての命令番号と値について、変換前の32ビットの時点で元の値と一致することを示します。読込み時の型と停止位置は [Rust の試験](../../tests/main_entry/images.rs) で照合します。

## レコード一つを何要素と数えるか

点には二つの座標があります。64点とラベル一つを持つレコードなら、次のように数えます。

| フィールド | 個数 | 1個あたりの要素数 | ここまでの合計 |
| --- | ---: | ---: | ---: |
| 点 | 64 | 2 | 128 |
| ラベル | 1 | 1 | 129 |

[読込み処理](../../src/ir/image/records.rs)はフィールドごとに個数と要素数を掛け、合計が4,096を超えた時点で止まります。空のレコードも1要素と数えます。

[ImageNodes](ImageNodes.lean) の `restore` は、5項目を順に記録して読み戻すと、元の番号、位置、命令とその順序が復元されることを示します。`fits` は、各項目の値と区切りに同じバイト数を使うとき、1件につき31バイト減り、冒頭の項目名で37バイト増えることを使って上限を判定します。JSON の実際の長さ、形式の混在、停止位置に使う情報は [Rust のテスト](../../src/ir/image/tests/compact.rs)で確認します。

IR 42 の `read_fits` は変数の読取り1回あたり17バイト減り、項目順の宣言で16バイト増える場合の判定を扱います。`source_step` は、ファイルの種類が決まった後で、追加する本文が残りの容量に収まることと、追加後の両方の合計がそれぞれ上限以内であることの同値性を示します。[Rust のテスト](../../src/ir/image/tests/sources.rs)で標準モジュールの識別名、版、本文も照合します。

IR 43 の `bind_fits` は、借用する変数とそれ以外の宣言数から、保存結果が指定バイト数以内に収まる条件を求めます。従来は借用がないときに省いた `false,` の6バイトも数えます。[宣言の試験](../../src/ir/image/tests/bindings.rs)で実際の JSON の長さと照合します。

[ImageFields](ImageFields.lean) の証明は、各フィールドの型と大きさが決まった後の計算を扱います。`count_expanded` は、点を一つずつ並べて数えた場合と、掛け算でまとめて数えた場合に、合計と上限超過の判定が一致することを示します。`step_fits` は、足す前の合計、個数、1個あたりの要素数がそれぞれ4,096以下なら、判定直前の計算結果が符号なし32ビットに収まることを示します。

[予報の例](../images/forecast.ceru)では、`sky` の文字列をコピー先でも保持します。`visits_once` は、保持が必要なフィールドを指定すると、宣言順の列とその逆順の列で各対象が一度ずつ現れ、対象外のフィールドはどちらにも現れないことを示します。実際の IR と VM の命令がその順序に従うかは[読込み試験](../../src/ir/image/tests/records.rs)で確認します。

[パケットの例](../images/packet.ceru)では、データがあるときだけバイト列をコピーします。`dispatch_count` は、すべての選択肢を順に調べると、有効なタグに対応する書込みが一度だけ起きることを示します。`copy_transfers` は、各項目が属する選択肢を与えたとき、そのタグの対象だけを逆順に一度ずつ渡すことを示します。実際のタグ検査と書込み先は [IR・VM の読込み試験](../../src/ir/image/tests/enum_arrays.rs)で確かめます。

次に、座標を二つ持つ点 `P` を使い、`[[[P; 64]]; 3]` を考えます。外側には動的配列が3本あり、その各要素が64点の行です。

| 何を数えるか | 計算 | 対応する Lean の定理 |
| --- | --- | --- |
| レコード内に置く動的配列の参照の個数 | 外側の長さと同じ3組。各行に入る点の数は行ごとに数える | `descriptor_count` |
| 外側の値が持つ参照と長さ | 3組 × 16バイト = 48バイト | `first_dynamic`、`fixed_width` |
| 動的配列の1行に含まれる座標 | 64点 × 2個 = 128個 | `last_dynamic`、`fixed_copies` |

[Lean の試験](../../tests/lean_verification.rs)では、フィールドの掛け算を省く、4,096ちょうどで止める、空のレコードを0要素と数える、外側の個数を内側まで掛ける、参照と長さの代わりに点の幅を使う、という変更を一つずつ加え、証明が失敗することを確かめます。[Rust の試験](../../src/ir/image/tests/static_data.rs)では実際の保存ファイルで型と個数を、[CLI の試験](../../tests/main_entry/images.rs)では配列の上限と停止位置を照合します。

## 借りた範囲の何バイト目を読むか

元の配列に 9 バイトあり、関数が `[2..7]` の 5 バイトを借りたとします。[添字を計算する処理](../../src/ir/builder/slices.rs)は、まずこの 5 バイトに収まるかを調べます。

| 関数が読む範囲 | 元の配列での位置 | 結果 |
| --- | --- | --- |
| `[1..4]` | `[3..6]` | 3 バイト |
| `[5..5]` | `[7..7]` | 空の範囲 |
| `[1..6]` | 終点が 7 を超える | 範囲外で停止 |

[Lean のモデル](SliceWindow.lean) は任意の要素型を扱います。例えば `rows[2 .. 5]` を受け取った関数で添字 `0` を指定すると、元の配列の `rows[2]` を読みます。`same_row` は、元の配列を直接読む場合と、借りた範囲をコピーしてから読む場合で、選ぶ行と範囲外の判定が一致することを示します。`same_elements` は、その範囲からさらに一部を選ぶときも、得られる要素列と範囲外の判定が一致することを示します。`range_fits` は借りた範囲の終点が `i64` に収まるとき、選んだ範囲の両端も `i64` に収まり、長さが変わらないことを示します。

証明の対象は添字の計算です。[実行試験](../../tests/support/utf8_cases.rs)では選んだバイト列の UTF-8 復号と、元の配列を書き換えた後の文字列を確認します。空の範囲は有効な UTF-8 ですが、[Git の例](../../examples/repolarium/README.md)では空のブランチ名を入力の欠落として報告します。

## 短い読取りの後にどこから書き足すか

[FileRead.lean](FileRead.lean) は [Native のバイナリ読取り](../../docs/design/file-io.ja.md)の計算を扱います。`buffer_fits` は通常の要求が作業領域と残量に収まること、`probe` は上限で確認する1バイトが配列に入らないこと、`slot_fits` は受け取ったバイトの読取り元と書込み先が範囲内にあることを示します。

既に5バイトを読み、今回3バイト届いた場合、累計は8バイトです。`same_address` は `(3 − 8) × 8` による先頭からの移動で、添字5の位置から順に書けることを任意の受理数について64ビット演算で証明します。実際の命令選択は [Native の実行試験](../../src/codegen/x86_64/files/tests.rs)で検査します。

## 短い書込みの続きをどこから送るか

[FileWrite.lean](FileWrite.lean) は [書込みループ](../../src/runtime/files.rs)のうち、接続先がバイト数を返す1回分の計算を扱います。`accepted` は、要求した範囲が入力に収まり、接続先がその範囲内で正の受理数を返すとき、受理した部分を追記すると先頭から新しい位置までのバイト列になることを示します。

`unconfirmed` は、要求数より大きな応答を受けた場合の記録と、今回の範囲を全く保存しなかった場合とすべて保存した場合でファイルの内容が異なることを示します。[WAT の試験](../../tests/file_io/wat.rs)では同じ記録に対して1バイトと3バイトのファイルが実際に残ります。証明する対象は位置とバイト列の関係です。OS の動作は[実ファイルの試験](../../tests/file_io/partial_write.rs)で調べます。

[検証プログラム](../../tests/lean_verification.rs)では、続きの先頭を1バイト飛ばす変更と、不正な受理数を確認済みと扱う変更をそれぞれ加え、証明が通らなくなることも確かめます。

## バイト列に書いた整数を読み戻す

[ObjectTables.lean](ObjectTables.lean) は ELF64 で行番号 0 を予約したときの再配置先と最初の非ローカル行を調べます。COFF では1行18バイトと、名前に必要な末尾のゼロを数えます。試験では最初の非ローカル行の上限を緩める、予約行を落とす、行を1バイト長く読む、名前の終端を除くという4つの変更を加え、それぞれで証明が失敗することを確認します。

[LittleEndian.lean](LittleEndian.lean) では、`positions` が 1〜8 バイトの読取りで使う位置の判定と添字の範囲を証明します。`selected_bits` は 64 ビットの整数の下位から順に書いたバイトを逆順に読むと、書いた幅のビットが残り、それより上がゼロになることを示します。`roundtrip` は 8 バイトで元の値に戻ることを示します。

このモデルの幅、終点、読書きのシフト量を変えると証明が失敗します。[実行試験](../../tests/dynamic_arrays.rs)は [Cerune の実装](../../src/standard/bytes.ceru)に 100 組の位置と幅を渡し、Rust の結果と照合します。

### 相対分岐の飛び先を求める

位置 100 から始まる 2 バイトのジャンプ命令を考えます。位置 101 に書くのは、次の命令が始まる位置 102 から飛び先までの差です。位置 90 に戻るなら、`90 − 102 = −12` を `0xf4` と書きます。これを符号付きで読み戻すと、飛び先は `102 − 12 = 90` になります。

`relative_target` は、差が符号付き 1 バイトまたは 4 バイトに収まるとき、書いて読み戻すと指定した位置に着くことを示します。証明の対象は [Sashimi](https://github.com/Cerune-Lang/Sashimi/blob/6dfe177c6374b3011549725d7341f332566ead16/cerune/x64.ceru) の分岐命令と [Symnexa](https://github.com/Cerune-Lang/Symnexa/blob/8815585fb10ef1ca5f86157c80e7dbe21a3ba0ec/examples/pc32/lib/pc32.ceru) の 4 バイトの相対参照（加数 −4）で使う計算とバイトの並びです。基準位置をずらす、上限より 1 大きい値を許す、負数の変換を 1 ずらす、という変更を一つずつ加えると、いずれも証明が失敗します。実際の命令列は [Ribuné](https://github.com/Cerune-Lang/Ribune/pull/19) で Clang の出力と照合します。

## 証明で `u8` の値を書く

[U8Literals.lean](U8Literals.lean) では、`⟨254, by decide⟩ : Fin 256` を `ceru8% 254` と書けます。Lean の証明を書くときだけ使える記法です。下のコマンドで生成する `target/lean-verification/U8Literals.lean` には、`Verified.lean` と同じ関数と定理が入ります。

| 入力 | 検査すること |
| --- | --- |
| `ceru8% 254` | `increment_exact` を使って、加算の結果が 255 になることを示す |
| `ceru8% 255` | 255 は有効な入力。桁あふれを検出した加算の位置が `rootOrigin` に一致する |
| `ceru8% 256` | Lean が値を作る時点で `256` の 3 桁を指摘する。`#guard_msgs` で位置と診断文を検査する |

Lean 4.34.1 で `#eval (256 : Fin 256).val` を実行すると 0 になります。入力を取り違えたまま証明が通るのを防ぐため、`ceru8%` は数値を読んだ直後に 0〜255 に収まるか検査します。

## 実行

リポジトリのルートから実行します。実行例の出力は`1 → 42 → 255`です。

`branch.ceru`は`1 → 127 → 129 → 130 → 255`を出力します。`value < 128 && value + 128 < 255`により、128以上ではoverflowする右辺を省きます。全入力の仕様は次のとおりです。

| 入力 | 結果 |
| --- | --- |
| 0–126 | `input + 1` |
| 127–253 | `input + 2` |
| 254–255 | else側`value + 2`でoverflow |

`loop.ceru`は`4 → 5 → 254 → 255`を出力します。`advance`は値を4回増やし、入力0〜251では`input + 4`、252〜255では`current + 1`の途中でoverflowします。

追加した制御例の全入力仕様と、正常サンプルの出力は次のとおりです。

| 入力例 | 全入力の仕様 | サンプル出力 |
| --- | --- | --- |
| `loop_control.ceru` | 0–249: +6、250–253: returnの加算でoverflow、254–255: 本文の加算でoverflow | `6 → 7 → 254 → 255` |
| `nested_loop_control.ceru` | 0–253: +2、254–255: 内側の本文の加算でoverflow | `2 → 3 → 254 → 255` |

forの2例は、次の結果を期待します。

| 例 | 入力別の仕様 | 実行例 |
| --- | --- | --- |
| `for_control.ceru` | 0–250: +5、251–253: returnでoverflow、254–255: 本文でoverflow | `5 → 6 → 254 → 255` |
| `for_update_failure.ceru` | 0–254: continue後の更新でoverflow、255: 本文でoverflow | 入力1は更新で停止、出力なし、終了コード1 |

異常停止例はプログラムの正常終了を期待しません。テストは停止コードと出自が仕様に一致した場合に成功します。

`Cargo --example lean_verification`は開発用Rustツールの名前で、言語backendではありません。通常のCerune実行にはLean不要です。`+toolchain`はelan用で、直接Leanを使う場合は固定版を事前に用意し`CERUNE_TEST_LEAN`へパスを渡せます。テストは自動インストールしません。

```sh
cargo run --quiet -- run experiments/lean/increment.ceru
cargo run --quiet -- run-mir experiments/lean/increment.ceru
cargo run --quiet -- run-vm experiments/lean/increment.ceru
cargo run --quiet -- run experiments/lean/branch.ceru
cargo run --quiet -- run-mir experiments/lean/branch.ceru
cargo run --quiet -- run-vm experiments/lean/branch.ceru
cargo run --quiet -- run experiments/lean/loop.ceru
cargo run --quiet -- run-mir experiments/lean/loop.ceru
cargo run --quiet -- run-vm experiments/lean/loop.ceru
cargo run --quiet -- run experiments/lean/loop_control.ceru
cargo run --quiet -- run-mir experiments/lean/loop_control.ceru
cargo run --quiet -- run-vm experiments/lean/loop_control.ceru
cargo run --quiet -- run experiments/lean/nested_loop_control.ceru
cargo run --quiet -- run-mir experiments/lean/nested_loop_control.ceru
cargo run --quiet -- run-vm experiments/lean/nested_loop_control.ceru
cargo run --quiet -- run experiments/lean/for_control.ceru
cargo run --quiet -- run-mir experiments/lean/for_control.ceru
cargo run --quiet -- run-vm experiments/lean/for_control.ceru
# 異常停止の例。終了コード1を期待する
cargo run --quiet -- run experiments/lean/for_update_failure.ceru
cargo run --quiet --example lean_verification
lean +leanprover/lean4:v4.34.1 target/lean-verification/Verified.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/U8Literals.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/BranchVerified.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/LoopVerified.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/LoopControlVerified.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/NestedControlVerified.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/ForVerified.lean
lean +leanprover/lean4:v4.34.1 target/lean-verification/ForFailureVerified.lean
cargo test --test lean_verification
cargo test --test lean_verification -- --include-ignored
```

生成先`target/lean-verification`に`Generated.lean`（モデル・参照項・生成関数・対応定理）、`Verified.lean`（独立した性質を追加）、`increment.ceir`、`increment.mir.txt`、`lean-toolchain`を保存します。元の表現、命令順・局所値、定理の前提を照合できます。生成関数とMIRモデルはHIRの`eval`を呼びません。

分岐例も同じディレクトリに`BranchGenerated.lean`、`BranchVerified.lean`、`branch.ceir`、`branch.mir.txt`を保存します。HIRの構造化された条件と、MIRでのblock・jump・branchへの展開を比較できます。

ループ例は`LoopGenerated.lean`、`LoopVerified.lean`、`loop.ceir`、`loop.mir.txt`を保存します。生成定義には`hirFuel = 16`、`mirFuel = 11`も残します。

制御例も`LoopControl{Generated,Verified}.lean`・`loop_control.{ceir,mir.txt}`、`NestedControl{Generated,Verified}.lean`・`nested_loop_control.{ceir,mir.txt}`として保存します。各定義の上限は次のとおりです。

| 例 | HIRの文評価 | MIRのblock評価 |
| --- | --- | --- |
| 単純while | 16 | 11 |
| break／continue | 22 | 22 |
| 入れ子 | 28 | 23 |

forの生成物は`For{Generated,Verified}.lean`・`for_control.{ceir,mir.txt}`と`ForFailure{Generated,Verified}.lean`・`for_update_failure.{ceir,mir.txt}`です。上限は通常例がHIR 23文／MIR 25block、更新停止例が8文／5blockです。

対応・完了証明は`LoopCorrespondence.lean`を各定義に付けて検査します。実行比較と上限直前の検査では、証明済みファイルから同じ定義をそのまま取り出し、重複した対応証明の検査を省きます。証明対象の定義を別に作り直すことはありません。

## 証明とテスト

対象と依存は次のとおりです。

| 対象 | 保証 | 公理 |
| --- | --- | --- |
| HIR→直接Lean | 全有効入力での対応、255未満の正確な加算とHIRへの移送、255のoverflow | 既存4定理は空 |
| HIR→MIR | `∀ x : Fin 256, evalMir mirReference x.val = .completed (eval reference x.val)` | `propext` |
| MIRの性質 | 同じ正確な加算とoverflowを対応証明から移す | `propext` |
| 分岐HIR→MIR | 全256入力で`evalMir = .completed (evalBranch …)` | `propext` |
| 分岐の仕様 | 上の入力表をHIRで証明 | 空 |
| 分岐MIRの性質 | 対応定理から入力表の仕様を移す | `propext` |
| ループ対応・完了・MIRの性質 | 全入力で同じ結果になり、両経路とも明示上限内で完了 | `propext` |
| ループの仕様 | while・break／continue・入れ子・forの入力別仕様 | `propext` |

frameを加えたHIRモデルでは、以前は依存が空だった単純whileの仕様定理も`propext`を使います。検査を緩めず、現在の出力と公理一覧を一致させます。

MIRの定理は有限入力について`decide`で証明し、Lean kernelで検査します。`propext`は有限量化・等値性の決定手続きで使うLean標準の命題外延性公理です。依存を完全一致で検査し、`sorryAx`・独自公理・native評価への追加信頼は許容しません。実行結果の比較だけを証明として出力するものではありません。

テストは全256入力をHIR・MIR・VM・生成Lean・Lean MIRモデルと既知値で照合し、overflowのFailureCode／NodeId／SourceId／Span・空の先行出力を確認します。HIRを固定し、MIRの定数・NodeId・SourceId・Span・戻り先を改変すると対応証明が失敗します。命令順の破損や未対応操作は生成前に拒否します。既存の生成値・出自・利用者仕様の改変検査も残します。

分岐例でも全256入力をHIR・MIR・VM・LeanのHIR/MIRモデルと既知値で照合します。分岐先の逆転、短絡右辺の無条件実行、比較の左右逆転、停止NodeIdの改変、独立仕様の127境界の改変を拒否します。`||`への置換例の対応も検査します。

ループ例も全256入力を比較します。反復回数・更新store・戻り辺・停止NodeIdを壊したMIR、条件blockで循環するMIR、独立仕様の252境界の改変を拒否します。HIR/MIRの上限を1減らす場合と両方0にする場合も拒否し、fuel不足同士の一致を成功にしません。誤変換は上限付きモデルで検査し、停止しない実行ファイルを起動しません。

制御例・入れ子例でも全256入力を比較します。continueを出口へ、breakを条件へ、内側の制御を外側へ飛ばすMIR、ifの分岐先逆転、独立仕様の入力境界の変更を拒否します。各上限の1つ手前では未完了であること、ループ外のbreak／continueが不正状態になることも検査します。

forの全256入力でも値と停止出自を比較します。初期化の省略、continue／本文末尾から更新を飛ばすjump、breakから更新へのjump、更新の停止NodeId改変、独立仕様の境界変更を拒否します。有限で終了する誤変換にはMIRの上限を増やしても対応が成立しないことを検査します。

Lean起動テストは通常実行ではignored、専用CIでは必須です。証明・改変・MIRの観測結果は`target/lean-verification-test`に残します。

## 未対応と信頼する部分

`Nat`は数学的な計算領域で、入力は`Fin 256`、定数は0〜255、各加算は範囲検査します。`u8`を無制限整数には変えません。MIRはu8/boolのliteral・copy・scalar store・add・less、jump・branch・return・unreachableを写します。直列・分岐のexporterは未到達blockも含めて循環CFGを拒否します。ループ実験だけは循環を許し、別々の明示上限と完了証明を要求します。

非循環例のMIRモデルはblock数をfuelとします。循環がなければ経路上のblock数の上界になり、対応定理は全入力で`.completed`へ到達することも検査します。`.completed (.error …)`はCeruneの停止、`.invalid`は不正状態、`.exhausted`はfuel不足です。後二者を言語上の停止や証明成功として扱いません。

HIRのframeは最も内側のループを先頭に、条件への再開先とループ後の文を保持します。ifはframeを増やしません。whileの本文末尾とcontinueは条件へ、forでは更新を一度通って条件へ進みます。breakは更新を飛ばしてそのループ後へ進みます。frameの復帰は管理処理なので文のfuelを消費しません。MIRの飛び先からHIRのframeを作ることはありません。

forは初期化・条件・更新・本文を`forLess`に保持します。初期化後はモデル内部の`forNext`で反復し、初期化を繰り返しません。HIRのfuelではforの開始状態、初期化、各条件判定、更新を別々に数えます。

ループ例ではHIRは文（while／ifの条件判定、break／continueを含む）の訪問数、MIRはblockの訪問数を数えます。式・block内の有限命令列はそれぞれ構造的に評価します。16と11は単位が異なり、同じfuel値や実行時間の比較ではありません。全256入力で両モデルの完了を証明しますが、任意のloopの停止性・上限を求めるアルゴリズムの証明ではありません。

一般のloop停止性・call・出力trace・heap・所有・他整数・float等は未対応です。ここまでの有限例を非最適化MIRの基準とし、SSAの有限例の検証は下記の実験で行います。heap等の証明拡張は別途追跡します。小さな実験を最終的な言語サブセットには固定しません。

RustのHIR/MIRとモデルの対応、exporter、Lean kernelと明記した公理は信頼する部分に残ります。個々の実際の変換結果に対するtranslation validationであり、全loweringアルゴリズム・全処理系・Nativeの証明ではありません。

## SSAの検証

元MIR・SSA・変換後MIRをそれぞれ実際のsnapshotからLeanへ写します。SSAのCFG評価はMIRへの変換を呼ばず、辺の値をすべて読んでからblock引数へ束縛します。演算と命令列の評価はMIRモデルを共有します。

追加ファイルの役割は次のとおりです。

| ファイル | 内容 |
| --- | --- |
| [ssa.rs](ssa.rs)・[SsaModel.lean](SsaModel.lean) | SSAの実際の値・命令・辺を写すexporterと独立した制御評価 |
| [SsaCorrespondence.lean](SsaCorrespondence.lean) | 元MIR＝SSA＝変換後MIRと全入力での完了 |
| [ssa_join.ceru](ssa_join.ceru)・[SsaJoinProperties.lean](SsaJoinProperties.lean) | 更新値の合流と独立仕様。出力は3 → 130 → 130 → 255 |
| [ssa_swap.ceru](ssa_swap.ceru)・[SsaSwapProperties.lean](SsaSwapProperties.lean) | 3回の入替えと独立仕様。出力は0 → 127 → 255 |
| [lean_ssa.rs](../../tests/lean_ssa.rs) | 全入力の証明・実行比較と誤変換拒否 |

既存7例＋合流＋入替え＋header引数を直接交換するSSA API例の10ケース、各256入力を検査します。元MIRとSSAは64、変換後MIRは128のblock訪問を上限とし、正常終了か言語上のoverflowへの到達を別定理で確認します。元MIRの完了を証明し、対応定理からSSAと変換後MIRの完了を導きます。全ケースで停止理由とNodeId／SourceId／Spanを保持します。呼出側のprint・heap・一般の停止性・変換器全体の証明は含みません。

リポジトリのルートから実行します。

```sh
cargo run --quiet -- run experiments/lean/ssa_join.ceru
cargo run --quiet -- run-mir experiments/lean/ssa_join.ceru --ssa
cargo run --quiet -- run experiments/lean/ssa_swap.ceru
cargo run --quiet -- run-mir experiments/lean/ssa_swap.ceru --ssa
cargo test --test lean_ssa
# 固定Leanが必要
cargo test --test lean_ssa -- --include-ignored
```

通常テストはLeanを起動せず、生成時の対応範囲と5実行経路のサンプルを確認します。ignoredテストはLean 4.34.1で証明と誤変換拒否を検査し、3つのLeanモデルの実行をHIR・元MIR・SSA・変換後MIR・VMと全入力で照合します。CIでも必ずignoredテストを実行します。各Leanプロセスは120秒で打ち切り、タイムアウトは検証成功に数えません。

観測資料は`target/lean-verification-test/ssa`に保存します。各ケースの`.ceru`、`.ceir`、元MIR、SSA、変換後MIR、両対応表、`Generated.lean`、`Verified.lean`、`Execute.lean`、拒否例、プロセス出力、toolchain版を比較できます。`Parallel`だけは自動生成SSAのbackedgeを等価な直接交換に変更したAPI例で、その変更をSSAと対応表で確認できます。

対応・完了・追加仕様の定理は`decide`で証明し、kernel検査と`#print axioms`の完全一致（標準`propext`のみ）を要求します。`native_decide`や独自公理は使いません。Rust exporterと共有演算モデルは信頼部分として明記し、有限例の証明を一般の意味保存証明と区別します。詳しくは[SSA設計](../../docs/design/mir-ssa.ja.md#leanによる有限例の検証)を参照してください。

## 定数畳み込みの前後を比較する

[adjust](ssa_fold.ceru) では、u8 の加算と乗算を置換し、桁あふれする加算を残します。[追加の定理](SsaFoldProperties.lean)は全256入力で置換前後の SSA と結果を照合します。値・型・停止位置を変えた3例も検査します。

```sh
cargo test --test lean_ssa lean_checks_the_actual -- --ignored
```
