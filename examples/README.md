# Ceruneサンプル

[English](README.en.md)

このディレクトリ直下の `.ceru` は、単独で実行できる例です。[Cerune をインストール](../docs/getting-started.ja.md)したら、リポジトリのルートで `cerune run examples/hello.ceru` を実行してみましょう。`42` と表示されます。

[v0.13.0 の配布版](https://github.com/Cerune-Lang/Cerune/tree/v0.13.0/examples)を使う場合は、同じ版の作例を選んでください。`master` では [空席を探す](formatting/blocks.ceru)、[点を動かす](point_path.ceru)、[荷物を量る](parcel_totals.ceru)、[在庫を調べる](inventory_map.ceru)、[パケット番号を桁ぞろえする](packet_log.ceru)例を追加しました。Rust と Cargo を用意し、`cargo run --locked --bin cerune -- run examples/point_path.ceru` で v0.14.0 開発版を試せます。

| 場所 | 内容 |
| --- | --- |
| このディレクトリ | 一括実行できるプログラム |
| [並列計算](compute/cells.ceru) | 色、分岐、熱拡散を[CPU と GPU で照合する](../docs/design/compute.ja.md) |
| [プロジェクトの入口](../docs/design/project-core.ja.md) | 製品とテストの入口を一覧にして、同じ関数を2つのプログラムから呼ぶ |
| [許可したファイルをコピーする](project_permissions/Cerune.toml) | 読取りと新規作成の名前を確認してから、UTF-8 ファイルをコピーしてバイト数を表示する。[実行手順](../docs/design/project-core.ja.md#アプリが使うファイルと子プロセスを確認する) |
| [別プロジェクトのライブラリを使う](project_dependencies/Cerune.toml) | `pkg:units::degrees` の温度変換を4経路でテストし、Native 配布物の展開後も `68` を確認する。 [版の範囲から選ぶ例](project_dependencies/Cerune.catalog.toml)・[Git の固定コミットを使う例](project_dependencies/Cerune.git.toml)。 |
| [温度変換ライブラリ](project_library/Cerune.toml) | `degrees` を検査し、アプリ `weather` から呼び出して摂氏20度を華氏68度に換算する。 |
| [テストする経路と順番](project/Cerune.matrix.toml) | カウンタの桁あふれを SSA と HIR で、引数 `-2` を VM で試す。 |
| [行のバイト数と配布計画](project_line_size/Cerune.release.toml) | `line-size` に `桜\r\n` を渡し、改行を含む5バイトを数える。[計画の読み方](../docs/design/project-core.ja.md) |
| [配列と文字列の上限](project_limits/Cerune.test.toml) | [配列のコピーと文字列の連結](project_limits/src/main.ceru)に必要な量から1バイト減らし、止まる式とそれまでの出力を比べる。[手順](../docs/design/project-core.ja.md#配列と文字列の上限を試す) |
| [最適化と時計の再生](project_timing/Cerune.test.toml) | [合計を求めるアプリ](project_timing/src/main.ceru)を時刻列 `0,77` と `0` で試し、計算結果と停止位置を比べる。[手順](../docs/design/project-core.ja.md#最適化の前後で同じ時刻を読む) |
| [入出庫 6 件を集計する](inventory/README.md) | 同じ 4 件の問い合わせに、ループ、値を先に書く呼出し、`fold`、倉庫番号と増減の 2 列、`filter` で答える（開発版） |
| [recursion](recursion/README.md) | 直接・相互再帰、genericの再利用、所有値と深さ上限 |
| [call_frames](call_frames/README.md) | 入れ子呼出し、コピーの独立性、早期return、WATの呼出し領域を観測 |
| [host_calls](host_calls/README.md) | 外部ホスト呼出しの比較にも使う小さな数値関数と、通常のCerune実行例 |
| [dynamic_arrays](dynamic_arrays/README.md) | 動的配列の作成・範囲コピー・入れ子。IR・MIR・VM・C・LLVM・QBE・WAT・ASM・自前Objectで実行 |
| [arguments](arguments/README.md) | プログラム引数・空文字・UTF-8バイト数・seed指定。全既存経路対応 |
| [build_native](build_native/README.md) | Native実行ファイルのbuild・引数付き実行・リンク記録の観測 |
| [整形](formatting/README.md) | [バスの空席を探す例](formatting/blocks.ceru)を字下げから波括弧に変換する。`let`、`infer` と[入れ子のコメント](formatting/comments.ceru)も試せる |
| [integer_parsing](integer_parsing/README.md) | 文字列全体や指定した範囲からの整数読取り・書式不正・範囲外 |
| [files](files/README.md) | テキストの保存と読戻し、整数のバイナリ書込み、ELFヘッダのコピーと再配置の読取り |
| [stdin](stdin/README.md) | 実stdinの行・空行・EOF、promptのflush、UTF-8バイト数。全経路で比較 |
| [描画と GUI](gui/README.md) | 手描きの模様、立方体の投影、ボタン、設定保存を試す |
| [作品ギャラリー](gallery/README.md) | 再帰で花を描き、粒子の流れを動かし、光線から PNG を作る |
| [io_protocol](io_protocol/README.md) | 出力と評価順、明示flush、入力値での操作分岐。EOF・空行・失敗を区別（標準入力は未使用） |
| [ir_stages](ir_stages/README.md) | 短絡・loop・関数呼出しを実行し、HIR→MIR→LIR→Nativeの変換とtarget別ABIを観測 |
| [network](network/README.md) | TCP の送受信と EOF、TLS 接続、HTTPS GET の応答コードと本文サイズを確認 |
| [process_execution](process_execution/README.md) | 明示登録した子を呼び、出力・終了・失敗を値として受け取って継続 |
| [C 関数](ffi/README.md) | `hypot` で斜辺を求める。OS からプロセス ID を取得する |
| [Repolarium](repolarium/README.md) | Git のブランチ名と変更件数を登録先ごとに表示 |
| [process_results](process_results/README.md) | 子プロセスの結果型を構築し、非0終了・部分出力・後始末・コピーを処理。実際の起動はしない |
| [modules](modules/README.md) | import、単一ファイル版との比較、意図した停止 |
| [runtime_conversion.ceru](runtime_conversion.ceru) | −1、0、255、256 を `u8` に変換し、範囲外の値を判別する |
| [runtime_float.ceru](runtime_float.ceru) | 正確な変換・丸め・飽和を比較し、精度の損失や NaN を受け取る |
| [runtime_index.ceru](runtime_index.ceru) | 範囲外の読み取りを捕捉し、動的配列を更新してコピー元と見比べる |
| [runtime_boolean.ceru](runtime_boolean.ceru) | 短絡評価で省かれた呼出しと、実行してゼロ除算になった呼出しを出力で確かめる |
| [runtime_slice.ceru](runtime_slice.ceru) | 関数へ渡す範囲の誤りと、関数内で読む添字の誤りを見分ける |
| [runtime_assignment.ceru](runtime_assignment.ceru) | 配列に代入するとき、行・列・右辺のどこまで実行したかを表示で確かめる |
| [runtime_conditions.ceru](runtime_conditions.ceru) | 短絡評価と `continue` 後の更新を追い、ゼロ除算を受け取る |
| [runtime_capture.ceru](runtime_capture.ceru) | 除算の成功値または停止理由を受け取り、処理を続ける |
| [runtime_arithmetic.ceru](runtime_arithmetic.ceru) | パケットのサイズを計算し、桁あふれと不正なシフト量を判別する |
| [runtime_failures](runtime_failures/README.md) | 停止前の出力と失敗する式を追う5例 |
| [source_files](source_files/README.md) | 型・関数のファイルを別々に解析し、出自を比較するRust API例。importは使わない |

## IRから直接実行

`cargo run --quiet -- run-ir examples/ir_execution.ceru`で、関数・配列のコピー・反復・文字列連結を試せます。`run`は同じ実行経路で、VMとの比較には`run-vm`を使います。`emit-ir`で共通の処理を確認できます。

| 例 | 出力 |
| --- | --- |
| [ir_execution.ceru](ir_execution.ceru) | `Hello, IR` → `Hello, 世界` → `["Cerune", "世界"]` |

他の正常例も`run-ir`で実行できます。一括スクリプトは`run`によるIR直接実行を使い、`cargo test --test examples --test ir_executor`で両経路と期待値を照合します。

## まとめて実行

リポジトリのルートで実行します。サブディレクトリは一括実行の対象外です。

| 環境 | 全件実行 | 対象を絞る／ビルド済み実行ファイルを使う |
| --- | --- | --- |
| PowerShell | `.\scripts\run-examples.ps1` | `-Pattern "matrix*.ceru"`／`-SkipBuild` |
| WSL / Bash | `bash scripts/run-examples.sh` | `--pattern 'matrix*.ceru'`／`--skip-build` |

名前・出力・終了状態・集計を表示します。WSLにはWSL側のRust環境が必要です。Bashのビルド先は既定で`target/unix`、指定時は`CARGO_TARGET_DIR`です。ビルドを省く場合は、同じ出力先で一度ビルドしてください。

個別実行や各段階の表現を見るときは、次のファイル名を置き換えます。

```sh
cargo run --quiet -- run examples/linear_regression.ceru
cargo run --quiet -- emit-ir examples/linear_regression.ceru
cargo run --quiet -- emit-bytecode examples/linear_regression.ceru
cargo run --quiet -- emit-c examples/linear_regression.ceru
```

## 固定seedで再現する

[deterministic_seed.ceru](deterministic_seed.ceru)はi64の整数演算で同じ数列を再現します。seed=1の最初の3値は48271、182605794、1291394886です。0・最大seed・0回も確認します。

`cargo run --quiet -- run examples/deterministic_seed.ceru`で実行できます。seedはソース内の固定値で、CLI引数の取得やOS乱数は使いません。[引数対応の設計](../docs/design/dogfooding-inputs.ja.md)の基準例です。

## 意図が伝わるプログラムを書く

[時刻表の検索](matching_rows.ceru)で、検索欄を消すと全行を選ぶように変えるには、どこを直すでしょうか。次に読む人がその場所を見つけられるように、名前やコメント、関数の役割を考えます。

| 読む人の疑問 | 書き方の例 |
| --- | --- |
| 元の行をどう探すか | `lines: [string; 5]` は行の本文、`rows: [i64]` は表示する行の添字です。部分配列で検索したときは、元の配列での開始位置に `first_row` と名前を付けると、`first_row + row` で元の行を選ぶ理由が伝わります。 |
| 空欄のときの動作は誰が決めるか | `matching_rows` は検索語が空なら、`array_empty::<i64>()` で添字の空配列 `[]` を返します。直前のコメントは「検索欄を消すと強調表示も消す」という理由を伝えます。`contains` は空の検索語に `true` を返すので、この分岐とコメントを外すと見出しを含む全行を選べます。 |
| どこまで共通化できるか | 文字列の照合は `contains` に任せます。一致した行の添字をすべて集めるなら `std:collections::select` の `positions_if`、[最初の 1 件](first_alert.ceru)で探索を終えるなら `std:collections::search` の `position_if` を選びます。 |
| 数字の意味をどう示すか | [`trim_ascii` の空白判定](../src/standard/string_edit.ceru)は、バイト値の 32 を [`ascii::SPACE`](../src/standard/ascii.ceru) と書きます。空白の種類は定数名から、単位は引数 `byte: u8` から読めます。 |
| 失敗したらどうするか | [`replace_all`](../docs/design/standard-library.ja.md#時刻表から一致する行を集める) に空の検索語を渡すと `Err` の中に `EmptyNeedle` が入ります。[入力の誤りを扱う例](lookup_field.ceru)のように、`match` で結果ごとに表示する内容や次の操作を決めます。 |

表記は[構文プロファイル](../docs/design/syntax-profile.ja.md)に合わせ、[整形](../docs/design/formatting.ja.md)後も「港」で `[1, 3, 4]`、空欄で `[]`（変更後は `[0, 1, 2, 3, 4]`）になるか確かめます。実装を変えるときは[判定の順と止まる式](../tests/modules/stable_order.rs)を確認し、[同じ 64 行](../experiments/timing/README.md#港を含む行の添字を集める)で時間と配列の使用量を比べます。

## 型から探す

数値範囲と用途を型ごとにまとめます。`infer`は値の型ではなく型推論の指定、`void`は値を返さない関数の戻り方です。[floating_point.ceru](floating_point.ceru)と[functions.ceru](functions.ceru)で確認できます。

### 符号付き整数：負数と正数

| 型 | 数値範囲 | サンプル | 確認すること |
| --- | --- | --- | --- |
| `i8` | −128〜127 | [sensor_calibration.ceru](sensor_calibration.ceru) | 小さな負の補正量を、計算前に`i16`へ広げる |
| `i16` | −32768〜32767 | [sensor_calibration.ceru](sensor_calibration.ceru) | 正負の測定値を保持し、集計時には`i32`へ広げる |
| `i32` | −2147483648〜2147483647 | [maximum_subarray.ceru](maximum_subarray.ceru) | 正負の増減を足し、大小を比較する |
| `i64` | −9223372036854775808〜9223372036854775807 | [integer_limits.ceru](integer_limits.ceru) | 最小値・最大値と、桁あふれ前の判定 |

### 符号なし整数：非負の数とビット列

| 型 | 数値範囲 | サンプル | 確認すること |
| --- | --- | --- | --- |
| `u8` | 0〜255 | [color_blending.ceru](color_blending.ceru)、[bit_flags.ceru](bit_flags.ceru) | 色の値と、8個のビットの設定・解除・反転 |
| `u16` | 0〜65535 | [color_blending.ceru](color_blending.ceru) | `u8`の色を加算前に広げ、平均を求めて戻す |
| `u32` | 0〜4294967295 | [population_statistics.ceru](population_statistics.ceru) | 30億前後の値を保持し、集計時には`i64`へ広げる |
| `u64` | 0〜18446744073709551615 | [u64_values.ceru](u64_values.ceru), [packet_counter.ceru](packet_counter.ceru) | 最大値、最上位ビット、符号なし比較・除算、関数・配列・コピー、正確な変換 |

通常の整数演算は範囲を超えると停止します。[wrapping.ceru](wrapping.ceru) では32ビット加算の繰上がりと、下位32ビットを使うハッシュを計算します。型を混ぜるときは`i64(value)`や`convert<i64>(value)`で明示変換します（[両表記の例](integer_conversions.ceru)）。型情報のない整数と配列の添字は`i64`です。ビット幅は数値範囲を表し、現在の生成先では小さい整数も64ビット領域に格納します。[u64の表現](../docs/design/u64.ja.md)も参照できます。

`cerune run examples/integer_format.ceru` を実行してみましょう。コードの開始位置 `6896` を [`hex_u64`](../docs/reference/language.ja.md#整数を文字列に変換する) に渡すと `"1af0"` が返り、`concat` で `"0x"` を付けて表示できます。コードの大きさは 1024 バイトから 960 バイトに減ったので、`decimal_i64` で表す増減は `"-64"` です。

### 浮動小数点：小数と精度

| 型 | 表現 | サンプル | 確認すること |
| --- | --- | --- | --- |
| `f32` | 32ビット浮動小数点 | [floating_point.ceru](floating_point.ceru)、[logistic_map.ceru](logistic_map.ceru) | `f64`との丸め・計算結果の違い |
| `f64` | 64ビット浮動小数点 | [floating_point.ceru](floating_point.ceru)、[small_values.ceru](small_values.ceru) | 小さい値の表示と計算時の丸め。型情報のない浮動小数点は`f64` |

[10進文字列の読取り](float_parsing/values.ceru)では、f32 のちょうど中間にある2つの値を丸め、負のゼロ・範囲超過・書式不正の結果も表示します。

[区切りの間の数値](float_parsing/ranges.ceru)は、`parse_f64_in` と `parse_f32_in` で `星|1.5|-0.5|0.25` の各数値を元の行から直接読みます。

[measurement_statistics.ceru](measurement_statistics.ceru)と[normalized_histogram.ceru](normalized_histogram.ceru)では整数と浮動小数点を行き来します。`convert<T>`は値を保てる場合だけ成功します。`trunc<T>`は小数部分をゼロ方向へ切り捨てます。通常の浮動小数点演算で生じる丸めとは別の規則です。

| 変換の例 | 確認すること |
| --- | --- |
| [truncating_conversions.ceru](truncating_conversions.ceru) | `3.7 → 3`、`-3.7 → -3`、`u8`の境界、`u64`、定数と型引数 |
| [truncating_evaluation_order.ceru](truncating_evaluation_order.ceru) | 引数を左から一度だけ評価、短絡で変換を省略、配列コピーの独立性 |
| [rounding_conversions.ceru](rounding_conversions.ceru) | 全5丸め方で、正負の中間値を比較 |
| [rounding_quantities.ceru](rounding_quantities.ceru) | floorで区画、ceilで必要な箱数。定数の元の式と結果も観測 |
| [saturating_conversions.ceru](saturating_conversions.ceru) | 色をu8へ収める、NaN・無限大・型の端 |
| [rounding_evaluation_order.ceru](rounding_evaluation_order.ceru) | 引数の順序・短絡・配列コピーを保つ |

[生成手順の確認](../docs/design/rounding-conversions.ja.md#試す)では、IR・bytecode・注釈付きLLVM/ASMを同じソースから出力します。

### 真偽値と文字列

| 型 | 値 | サンプル | 確認すること |
| --- | --- | --- | --- |
| `bool` | `true` / `false` | [boolean_comparisons.ceru](boolean_comparisons.ceru)、[short_circuit.ceru](short_circuit.ceru) | 比較・否定と、評価を省く短絡評価 |
| `string` | 内容が不変のUTF-8文字列 | [string_values.ceru](string_values.ceru)、[string_byte_length.ceru](string_byte_length.ceru)、[string_scalar_count.ceru](string_scalar_count.ceru)、[string_concat.ceru](string_concat.ceru) | 日本語・比較・バイト数・連結・再代入とコピーの独立性 |

[string_range.ceru](string_range.ceru) は、`海|print|printf|星|print` から `print` に一致する項目の開始位置 `4` と `21` を出力します。

[string_join.ceru](string_join.ceru) は、駅名の配列から「品川・川崎」を作ります。空の項目があるときも区切り文字の数を確認できます。

`cerune run examples/matching_rows.ceru` を実行すると、`std:string::edit` の `contains` で「港」を含む行を調べ、`std:collections::select` の `positions_if` で添字を集めます。範囲を `lines[2 .. 5]` に絞ると、元の添字 3 と 4 は範囲内の 1 と 2 になります。[行の選択と、`trim_ascii` や `replace_all` を使った文字列の編集](../docs/design/standard-library.ja.md#時刻表から一致する行を集める)も参照してください。

`cerune run examples/symbol_order.ceru` を実行すると、[`std:string::order`](../docs/reference/language.ja.md#文字列の順序を調べる) で名前を比べ、[`std:collections::sort`](../docs/reference/language.ja.md#元の配列を保ったまま添字を並べる) で添字を名前順に並べる例を試せます。二つの `add` はソースに現れた順に 7 行目、12 行目と表示されます。

[string_origins.ceru](string_origins.ceru)は文字列の処理をCerune IRと出自注釈付きLLVMで辿る例です。文字列の内容は不変ですが、mutな束縛への再代入はできます。

### 配列と構造体：型を組み合わせる

| 型の形 | サンプル | 確認すること |
| --- | --- | --- |
| 動的配列 `[T]` | [copy.ceru](dynamic_arrays/copy.ceru)、[nested.ceru](dynamic_arrays/nested.ceru) | 空範囲、独立コピー、入れ子・関数・enum・反復。[repeat](dynamic_arrays/repeat.ceru)は実行時の個数から作成 |
| SQL の値と行 | [sqlite_values.ceru](sqlite_values.ceru) | SQL 文の5個のプレースホルダーに渡す NULL・整数・実数・文字列・バイト列を作り、型ごとに取り出す |
| SQLite で SELECT | [query.ceru](sqlite/query.ceru) | 5種類の値をバインドし、返された行を読む。同じ例を IR・MIR・SSA・VM、生成 C・LLVM・QBE・WAT、Native で実行できる。[接続設定](../docs/design/sqlite.ja.md) |
| DB のテーブル数 | [table_count.ceru](sqlite/app/table_count.ceru) | 登録アプリの計画で読取りの申告を確認し、起動時に選んだ DB のテーブル数を表示する。[名前で実行する手順](../docs/design/sqlite.ja.md#登録したアプリを名前で実行する) |
| TCPで受け取った4バイトをSQLiteに保存 | [tcp_blob.ceru](sqlite/app/tcp_blob.ceru) | `peer` から届いたバイト列を `packets(payload BLOB)` に保存し、コミット後に同じ4バイトを返信する |
| 保存前の形式検査 | [checked_packet.ceru](sqlite/app/checked_packet.ceru) | `Cerune.locked.toml` で `packet-store` を選び、末尾が CR・LF のときだけ保存する。[試し方](../docs/design/sqlite.ja.md#保存前に4バイトの末尾を検査する) |
| タプル `(i64, u8)` | [tuple_bindings.ceru](tuple_bindings.ceru) | `123` を 10 で割った商と末尾の数字の ASCII コードを受け取る。結果は `(12, 51)`。3桁を並べると `[49, 50, 51]` |
| 固定長配列 `[T; N]` | [fixed_arrays.ceru](fixed_arrays.ceru)、[bubble_sort.ceru](bubble_sort.ceru) | 添字、要素の更新、コピー後の独立性 |
| 構造体 `type Point { ... }` | [product-point.ceru](product-point.ceru)、[product_arrays.ceru](product_arrays.ceru) | フィールド・既定値と、構造体を要素にする配列 |
| 入れ子の配列・構造体 | [function_values.ceru](function_values.ceru)、[u64_values.ceru](u64_values.ceru)、[string_lookup.ceru](string_lookup.ceru) | 数値や文字列を組み合わせ、関数へ値として渡す |
| 固定容量と使用数 | [bounded_sequence.ceru](bounded_sequence.ceru) | 空・満杯・不正な使用数を扱う。動的配列ではなく容量4の値 |
| 関数へ渡す所有と寿命 | [owned_arguments.ceru](owned_arguments.ceru) | 固定長配列の独立性、引数の評価順、未使用引数と返却値の寿命。文字列予算22バイトで反復 |
| 読み取りと値コピー | [borrowed_reads.ceru](borrowed_reads.ceru) | 配列の表示・比較、一時値の抽出、コピー後の更新。文字列予算30バイトで実行 |
| 入れ子のコピーと寿命 | [array_copy_lifetimes.ceru](array_copy_lifetimes.ceru) | 固定長配列に動的文字列を格納し、返却後の生存・範囲コピー・更新の独立性を確認 |
| 固定容量への範囲コピー | [array_window.ceru](array_window.ceru) | 空・不正範囲、評価順・短絡、元の更新後も独立。借用スライスではない |
| 複合値の等値比較 | [aggregate_comparison.ceru](aggregate_comparison.ceru) | 配列・構造体・直和型、左右の評価順、定数とジェネリック関数 |
| 複合値の表示 | [aggregate_display.ceru](aggregate_display.ceru) | 入れ子の値、最大u64、文字列の引用、NUL・CR/LFを保持 |

### 直和型：選択肢に応じた値

| サンプル | 型・確認すること |
| --- | --- |
| [sum_lookup.ceru](sum_lookup.ceru) | `enum Lookup`：文字列とu64を持つ成功、値を持たない未登録 |
| [sum_divide.ceru](sum_divide.ceru) | `enum Division`：成功値・ゼロ除算・範囲外を値で返して処理を続ける |
| [sum_values.ceru](sum_values.ceru) | 配列・構造体を持つ選択肢、コピー、構築順と分岐内の再代入 |
| [option_result.ceru](modules/option_result.ceru) | 配列の先頭を `Option<T>` で返す。`Result<T, string>` に変換し、値があれば `42`、空なら `empty` を表示 |
| [checks.ceru](modules/checks.ceru) | 中点の計算で、許容差内の実測値と範囲を外れた理由を `std:test` で確かめる |
| [port.ceru](modules/port.ceru) | ポート番号を検査。`?` で書式の誤りを呼出し元へ返し、最後の `443` まで読み進める |
| [total.ceru](modules/total.ceru) | 数字の行だけを合計。書式が違う行や範囲外の行を `binding-else` と `continue` で飛ばす |
| [modules/sum_lookup.ceru](modules/sum_lookup.ceru) | 公開enumのimport・構築・網羅的な分岐 |
| [match_values.ceru](match_values.ceru) | match式の戻り値、ガード、型引数、定数で配列長を決める |
| [match_guards.ceru](match_guards.ceru) | 対象を一度評価、ガードの順と省略、コピーの独立性、continue・break |
| [modules/aggregate_match.ceru](modules/aggregate_match.ceru) | 公開enum・定数の比較と表示、別ファイルのmatch式 |

[比較・表示・分岐の規則と生成手順](../docs/design/aggregate-values.ja.md)。

### コンパイル時定数

| サンプル | 確認すること |
| --- | --- |
| [constants.ceru](constants.ceru) | u64の上限、文字列、f32・構造体・配列の定数、コピーと短絡評価 |
| [standard_constants.ceru](standard_constants.ceru) | 標準定数を使って秒針の角度と1分間の記録に必要なバイト数を計算する |
| [packet_sizes.ceru](packet_sizes.ceru) | `const fn` で送信長を4バイトの倍数に切り上げて表にし、実行時にも同じ関数で確かめる |
| [packet_offsets.ceru](packet_offsets.ceru) | 4個の送信長を配列にまとめ、`const fn` に値として渡す。戻り値の配列には各パケットの開始位置と合計バイト数が入る。 |
| [modules/constants.ceru](modules/constants.ceru) | 非公開の補正定数から計算した公開設定をimportして利用 |

### 構造体の更新式

| サンプル | 確認すること |
| --- | --- |
| [product_update.ceru](product_update.ceru) | u64・文字列・配列・入れ子を更新し、元の値が変わらないこと |
| [point_path.ceru](point_path.ceru) | `start.move_right(5).climb(2)` と `climb(move_right(start, 5), 2)` で同じ点に着くことを確かめる |
| [product_update_order.ceru](product_update_order.ceru) | 元の値を一度だけ評価、フィールドの記述順、既定値を再評価しないこと、短絡・ループ |
| [modules/product_update.ceru](modules/product_update.ceru) | importした型・関数を使った更新 |

[更新式の規則](../docs/design/product-updates.ja.md)。

### 多い引数を組み合わせる

[function_arguments.ceru](function_arguments.ceru)は7引数の入れ子呼び出しと、11引数の値の受け渡しを比較します。

| 型 | 確認すること |
| --- | --- |
| `i64` | `observed(1)`〜`observed(7)`を順に一度だけ実行し、入れ子の呼び出しの後も合計は`28` |
| `u64` | 最大値と最上位ビットを、5個目以降の引数でも保持 |
| `f32`・`f64`・`bool` | 整数と混ぜても`1.5`・`2.5`・`true`を保持し、比較結果は`true` |
| `string` | 日本語・NUL・CR/LFをそのまま渡す |
| 配列・構造体 | 関数内の配列コピーを更新しても元は不変。構造体の戻り値も独立 |

引数の個数と型は宣言に一致させます。個数の固定上限はありません。[関数の配置と検証](../docs/design/functions.ja.md)も参照できます。

## 基本と制御

| サンプル | 内容 |
| --- | --- |
| [hello.ceru](hello.ceru) | 整数に名前を付け、足し算の結果を`print`で表示する最初の例 |
| [greeting.ceru](greeting.ceru) | `string`の名前を関数へ渡し、`concat`で挨拶を作る |
| [shopping_total.ceru](shopping_total.ceru) | `u64`の価格配列を`for … in`で足し、合計とお釣りを表示 |
| [integer_format.ceru](integer_format.ceru) | `std:num::format` でコードの開始位置、バイト数、前回からの増減を `code offset=0x1af0 bytes=960 delta=-64` と表示する |
| [packet_log.ceru](packet_log.ceru) | `std:num::format` でパケット番号を 4 桁、フラグを 16 進 2 桁、バイト数の増減を符号の後に 3 桁で表示する |
| [countdown.ceru](countdown.ceru) | `mut i64`と`while`で3・2・1を表示して終了 |
| [short_circuit.ceru](short_circuit.ceru) | `&&`・`\|\|`で条件を組み合わせ、不要な割り算・配列参照・関数呼び出しを省略する |
| [conditional.ceru](conditional.ceru) | `if` / `else`とscope |
| [else_if.ceru](else_if.ceru) | `else if`の連鎖、上から順の条件判定、最後の`else`省略 |
| [value_selection.ceru](value_selection.ceru) | `if` 式で商と余りを選ぶ。容量が正のときだけ `divide` を呼ぶ |
| [scope_exit.ceru](scope_exit.ceru) | 2 件の予約を試す。2件目で `?` が失敗を返すとき、`defer` で1件目を解放する順序を見る |
| [loop_control.ceru](loop_control.ceru) | `while`、`break`、`continue` |
| [for_sum.ceru](for_sum.ceru) | `for`と開始文の再代入 |
| [generic_functions.ceru](generic_functions.ceru) | 型・長さを指定して集計・コピーを共用。文字列・u64・構造体・直和型 |
| [generic_pairs.ceru](generic_pairs.ceru) | 文字列の組の入れ替え、配列の組をコピーした後の更新 |
| [generic_inference.ceru](generic_inference.ceru) | 型と配列長を引数から求め、明示指定した呼出しと比べる |
| [generic_constraints.ceru](generic_constraints.ceru) | 整数の下位ビット、小数の半分、値を指定範囲に収める関数 |
| [split_fields.ceru](split_fields.ceru) | `tags=海::🌙::::A::` から名前と各項目のバイト数を取り出す。途中と末尾の空欄も数える |
| [line_sizes.ceru](line_sizes.ceru) | CRLF を検索し、改行の前後のバイト数を組にして返す |
| [first_alert.ceru](first_alert.ceru) | 基準値を超える最初の測定値を探し、借りた範囲の先頭から数えた位置を返す |
| [matching_rows.ceru](matching_rows.ceru) | 時刻表から「港」を含む行の添字を集め、元の行を順に表示する |
| [scalar_positions.ceru](scalar_positions.ceru) | v0.14.0 開発版の `std:string::scalars` を使う。`next` で店名を先頭から読み、🌙 のバイト範囲を切り出す。`fold` に関数を渡して店名全体の Unicode スカラー値を数える |
| [parcel_types.ceru](parcel_types.ceru) | [型の別名](../docs/design/type-aliases.ja.md)を使い、500 g より重い荷物をループで数え、同じ条件で重さを集める |
| [borrowed_record.ceru](borrowed_record.ceru) | [名前付き積型を借りて](../docs/design/borrowed-records.ja.md)測定値を読み、朝の記録をコピーして残す |
| [borrowed_operations.ceru](borrowed_operations.ceru) | 配送伝票に載せる個数と総重量を求める。記録の形式に合わせて 2 つの関数を選び、`BatchOps<T>` に入れて `manifest` に渡す。どちらも `fn(borrow T) -> i64` と宣言し、[記録を借りて](../docs/design/borrowed-records.ja.md)元の配列を読む（v0.14.0 開発版） |
| [search_rows.ceru](search_rows.ceru) | 指定した個数以上の品物が入った箱を[先頭と末尾から検索](../docs/design/standard-library.ja.md#レコードを借りて条件に合う位置を探す)する。`position_by` と `rposition_by` が呼ぶ判定関数に、箱ごとの記録を借りて渡す（v0.14.0 開発版） |
| [recall.ceru](recall.ceru) | [検索条件も借りて](../docs/design/standard-library.ja.md#一覧と検索条件の両方を借りる)、回収対象の商品が入った箱を両端から探す（v0.14.0 開発版） |
| [parcel_limits.ceru](parcel_limits.ceru) | 同じ判定を [`filter`、`any`、`all`](../docs/design/collection-transform.ja.md) に渡し、該当する重さ、1 個でもあるか、すべて当てはまるかを調べる |
| [symbol_lookup.ceru](symbol_lookup.ceru) | 名前順の一覧で[文字列とレコードを比較](../docs/design/ordered-lookup.ja.md)し、同じ名前を定義した行をすべて読む |
| [symbol_keys.ceru](symbol_keys.ceru) | 同じ名前の宣言を[先頭から探す方法と名前をキーに登録する方法](../docs/design/collection-map-set.ja.md#検索条件と登録キー)を比べる（開発版） |
| [symbol_keys_by_type.ceru](symbol_keys_by_type.ceru) | [型を指定した関数値](../docs/design/generic-functions.ja.md#型と長さを指定した関数値)を使い、関数と定数の宣言をファイル番号と名前で探す（開発版） |
| [symbol_index.ceru](symbol_index.ceru) | [ハッシュ表](../docs/design/collection-hash.ja.md)に名前ごとの宣言を登録し、参照先が見つからない名前を表示する |
| [parcel_totals.ceru](parcel_totals.ceru) | 3 組の荷物をループで合計し、各組の重さを [`map` で配列に残して `fold` で足した結果](../docs/design/collection-transform.ja.md)と比べる |
| [parcel_weights.ceru](parcel_weights.ceru) | [`map_rows` で荷物の記録を 1 件ずつ借り](../docs/design/collection-transform.ja.md#荷物ごとの重さを記録する)、配送伝票に載せる荷物 3 個の重さを求める（v0.14.0 開発版） |
| [parcel_columns.ceru](parcel_columns.ceru) | [行を借りる `fold_rows` と 2 列を読む `try_zip_fold`](../docs/design/collection-transform.ja.md#箱ごとの記録と-2-列の表から同じ合計を求める) で同じ 5 箱の重さを求め、片方の列が短い場合も試す |
| [shape_product.ceru](shape_product.ceru) | [`try_fold` で軸の長さを検査し](../docs/design/collection-transform.ja.md#最初のエラーで集計を終える)、最初に負の長さが現れる軸や、要素数が `i64` に収まらなくなる軸を報告する（開発版） |
| [layer_chain.ceru](layer_chain.ceru) | [`try_fold_rows` で各層の記録を借り](../docs/design/collection-transform.ja.md#最初のエラーで集計を終える)、2 → 3 → 1 とつながる層のパラメーターを数える。出力が 3 個で次の層が入力を 4 個求める場合も試す（開発版） |
| [ordered_lookup.ceru](ordered_lookup.ceru) | 同じ分に届いた荷物を二分探索でまとめて探し、重さを合計する |
| [symbol_order.ceru](symbol_order.ceru) | 名前順に添字をたどり、同じ名前の行番号を出現順に表示する |
| [packet_fifo.ceru](packet_fifo.ceru) | 送信待ちの 2 枠が埋まったら、先頭を届けてから同じパケットを再登録する |
| [task_deque.ceru](task_deque.ceru) | 両端キューで急ぎの仕事を先頭に入れ、末尾の仕事を取り消して空いた枠を使う |
| [block_arena.ceru](block_arena.ceru) | ブロックの番号を先に決め、本体から入口に戻るループを組み立てる |
| [reachable_blocks.ceru](reachable_blocks.ceru) | `for_sum.ceru` の MIR をたどり、両端キューとビット集合を使って未到達のブロックを探す |
| [lookup_field.ceru](lookup_field.ceru) | 読点で区切った倉庫番号を読み、二分探索と全件走査で入出庫の集計を比べる |
| [inventory_map.ceru](inventory_map.ceru) | [辞書と集合](../docs/design/collection-map-set.ja.md)に入出庫順で登録し、記録がない倉庫と増減が 0 の倉庫を見分ける（開発版） |
| [lookup_binding.ceru](lookup_binding.ceru) | 同じ名前の変数を末尾から探し、位置と格納先の番号を返す |
| [sample_window.ceru](sample_window.ceru) | 配列の一部を借りて合計・位置を調べ、初期値から数列を再現する |
| [path_record.ceru](path_record.ceru) | NULを探し、UTF-8文字列を切り出してファイル名と拡張子を読む |
| [generic_evaluation_order.ceru](generic_evaluation_order.ceru) | ジェネリック関数の転送、引数の評価順、短絡 |
| [functions.ceru](functions.ceru) | 型付き関数、parameter、戻り値、`void`関数 |

## データ構造

| サンプル | 内容 |
| --- | --- |
| [constant_array_lengths.ceru](constant_array_lengths.ceru) | 定数で固定サイズを共有。前方参照、型の同一性、関数、文字列・u64・enumとコピー |
| [modules/constant_array_lengths.ceru](modules/constant_array_lengths.ceru) | importした寸法と、公開型の内部で使う非公開定数 |
| [array_iteration.ceru](array_iteration.ceru) | `for … in`による集計・検索、添字、途中終了、走査中のコピー |
| [array_iteration_values.ceru](array_iteration_values.ceru) | 文字列・u64・入れ子配列・構造体・直和型の反復と`mut`な要素コピー |
| [array_length.ceru](array_length.ceru) | 要素数を使った集計。定数、入れ子、文字列・u64・構造体・直和型の配列とコピー |
| [array_length_order.ceru](array_length_order.ceru) | 長さが既知でも関数・要素を一度ずつ評価。短絡評価とループ条件 |
| [ring_buffer.ceru](ring_buffer.ceru) | `%`で保存位置を循環させ、直近4件の値と平均を保つ |
| [string_lookup.ceru](string_lookup.ceru) | 文字列をキーに構造体の配列を線形探索し、対応する表示や既定値を返す |
| [product-point.ceru](product-point.ceru) | 点の座標を構造体にまとめる。フィールドの既定値と読み取り |
| [fixed_arrays.ceru](fixed_arrays.ceru) | 固定長配列の要素を読み、合計と線形探索を行う。コピーした配列が独立した値であることも確認する |
| [product_arrays.ceru](product_arrays.ceru) | 構造体を配列に並べ、最も近い点を探す。配列のコピーも確認する |
| [function_values.ceru](function_values.ceru) | 構造体と入れ子の固定長配列を、関数へ値として渡して受け取る |
| [count_matching.ceru](count_matching.ceru) | 数え方を選ぶ関数を渡し、同じ配列で偶数と正の数を数える |
| [thresholds.ceru](thresholds.ceru) | 同じ無名関数に異なる基準値を取り込み、それぞれを超える測定値を数える |
| [visit_lines.ceru](visit_lines.ceru) | `visit` に渡す関数を替えて、各行の本文を表示した後にファイル名と行番号を添えて表示する（[保存と再実行](../docs/reference/cli.ja.md#保存した計算を実行する)） |
| [packet_counter.ceru](packet_counter.ceru) | u64の最上位ビット、u8のフラグ、不変の文字列を構造体で渡し、自前エンコーダで実行する |
| [packet_fields.ceru](packet_fields.ceru) | 先頭の4バイトから名前の長さを読み、UTF-8 の文字の途中で切れる場合とヘッダーが短い場合を見分ける |
| [native_values.ceru](native_values.ceru) | u64・整数・小数・文字列・構造体を混在する4引数で渡し、Windows/Linuxの実行と機械語までを辿る |

## 数値計算

| サンプル | 内容 |
| --- | --- |
| [float_rounding.ceru](float_rounding.ceru) | f32/f64の演算ごとの丸め、FMAとの差、負のゼロと非有限値 |
| [time/elapsed.ceru](time/elapsed.ceru) | 1 から 99 までの合計と単調時計の確認。[反復計測](../experiments/timing/README.md) |
| [measurement_statistics.ceru](measurement_statistics.ceru) | 整数の測定値から小数の平均・分散を求め、値を変えずに`f32`へ保存する |
| [normalized_histogram.ceru](normalized_histogram.ceru) | 整数の回数を小数の割合へ変換し、保存した割合から元の回数を復元する |
| [square_root.ceru](square_root.ceru) | 手順を展開した平方根の近似 |
| [while_square_root.ceru](while_square_root.ceru) | `while`で繰り返す平方根の近似 |
| [logistic_map.ceru](logistic_map.ceru) | `f32`と`f64`で生まれる計算結果の違い |
| [matrix_vector_product.ceru](matrix_vector_product.ceru) | 入れ子の固定長配列を使った3×3行列と3要素ベクトルの積 |
| [matrix_composition.ceru](matrix_composition.ceru) | 構造体と入れ子配列を関数で受け渡し、2×2行列の合成とベクトル変換を行う |
| [population_statistics.ceru](population_statistics.ceru) | `u32`の大きな値を`i64`へ広げて集計し、平均と最大値を構造体で返す |
| [heat_diffusion.ceru](heat_diffusion.ceru) | 棒の熱が広がる4段階の計算。更新前の配列から次の温度を求める |
| [linear_regression.ceru](linear_regression.ceru) | 5点から直線を学習し、傾き・切片・誤差の変化を追う |

## アルゴリズム

| サンプル | 内容 |
| --- | --- |
| [color_blending.ceru](color_blending.ceru) | `u8`の色を足す前に`u16`へ広げ、平均を求めて混ぜる |
| [sensor_calibration.ceru](sensor_calibration.ceru) | `i16`の測定値を`i8`の補正量で調整し、`i32`へ広げて集計する |
| [maximum_subarray.ceru](maximum_subarray.ceru) | `i32`の増減から連続区間の最大合計を求める。`u32`の位置を添字へ変換する |
| [subset_sum_bits.ceru](subset_sum_bits.ceru) | シフトとビットORで、選んだ重さから作れる合計を一度に求める |
| [euclidean_gcd.ceru](euclidean_gcd.ceru) | ユークリッドの互除法による最大公約数 |
| [fibonacci.ceru](fibonacci.ceru) | Fibonacci数列と複数の値の更新順 |
| [factorial.ceru](factorial.ceru) | `for`による階乗 |
| [collatz.ceru](collatz.ceru) | Collatz予想と条件ごとの状態遷移 |
| [prime_check.ceru](prime_check.ceru) | 試し割りによる素数判定と早期終了 |
| [integer_square_root.ceru](integer_square_root.ceru) | 二分探索による整数平方根 |
| [exponentiation_by_squaring.ceru](exponentiation_by_squaring.ceru) | 繰り返し二乗法による累乗 |
| [pythagorean_triples.ceru](pythagorean_triples.ceru) | 入れ子の`for`によるピタゴラス数の探索 |
| [bubble_sort.ceru](bubble_sort.ceru) | `mut`な固定長配列の要素をその場で入れ替えるバブルソート |
| [xor_neural_network.ceru](xor_neural_network.ceru) | 固定長配列の重みを使う小さなニューラルネットのXOR推論 |
| [coin_change.ceru](coin_change.ceru) | 少ない金額の答えを使い回して最少枚数を求め、使った硬貨も復元する動的計画法 |
| [shortest_paths.ceru](shortest_paths.ceru) | 途中で寄れる町を増やして、全組み合わせの最短距離を求める |

## 出力と計算途中の読み方

`\0`・`\r`・`\n`はNUL・CR・LF、矢印とカンマは出力行の区切りです。各ソースの日本語コメントでも順序を説明しています。

| サンプル | 出力と確認内容 |
| --- | --- |
| `u64_values.ceru` | 冒頭は`u64 → 18446744073709551615 → 9223372036854775808 → 0`。再代入後もコピーを保持し、最上位ビットも正の数として扱う |
| `sum_lookup.ceru` | `空\0\r\n\n6\n未登録\n`。IRでは選択肢のタグ・対象コピー・分岐を確認 |
| `constants.ceru` | 冒頭は`128 → 18446744073709551615 → 9`（文字列のバイト数）。配列のコピーを`99`に変えても、二つの構造体定数は`10`。IRでは定義式と評価済みの値を確認 |
| `standard_constants.ceru` | `30 → half turn → 480` ASCII の「30」は30秒。秒針は半回転、角度を毎秒1個ずつ `f64` で記録すると480バイト |
| `packet_sizes.ceru` | `[4, 4, 4, 8] → true`。ペイロードが3バイトなら合計5バイトに3バイト足して8バイト。実行時に `packet_size` が計算した長さと `TABLE` の全4件が一致します。 |
| `packet_offsets.ceru` | `[0, 4, 8, 12, 20] → true → [0, 4, 12, 16, 24] → [4, 4, 4, 8]`。実行時の計算結果は定数 `OFFSETS` と一致します。コピーした配列で2個目の送信長を4バイトから8バイトに変えると、合計は20バイトから24バイトになります。最後の行は元の送信長 `SIZES` です。 |
| `product_update.ceru` | 元／更新後の番号は`9223372036854775808 / 9223372036854775809`、配列要素は`10 / 99` |
| `point_path.ceru` | `(10, 20) → (15, 22) → true`。出発点を保ちながら、右へ 5、上へ 2 移動する |
| `product_update_order.ceru` | 冒頭は`base → default → replacement → 2`。既定値は元の構築時だけ実行し、更新・コピーでは再実行しない |
| `function_arguments.ceru` | 冒頭は`引数の評価順`、`1`〜`7`、`28` |
| `string_origins.ceru` | `日本語\0\ntrue\nfalse\n`。`skipped`は出ない。IRと注釈付きLLVMで比較`#7`・短絡評価`#14`から呼び出し・分岐へ辿る（[手順](../docs/reference/cli.ja.md#llvmの出自を辿る)） |
| [string_byte_index.ceru](string_byte_index.ceru) | `桜` の3バイト、NUL・CR・LFを添字で読み、文字列と添字の評価順を確かめる |
| `string_byte_length.ceru` | `0, 9, 3, 2, 3, 4, 7, 3, 9, left, right, 9, false, false, 6, 10`に各LF。`left`・`right`は一回ずつ、`skipped`は出ない。`byte_len`でUTF-8長・コピー・関数・配列・既定値を確認 |
| `generic_functions.ceru` | 合計`6 → 9223372036854775809 → 4`、元の文字列と更新後のコピー、構造体・直和型の値 |
| `generic_pairs.ceru` | `海 → 空 → 3 → 5 → 9` |
| `generic_inference.ceru` | `空 → 3 → 3 → 255` |
| `count_matching.ceru` | 偶数が4個、正の数が2個 |
| `thresholds.ceru` | 18を超える値が4件、22を超える値が2件 |
| `visit_lines.ceru` | `add` → 空行 → `load` → `("ops.txt", 1, "add")` → `("ops.txt", 2, "")` → `("ops.txt", 3, "load")` |
| `generic_constraints.ceru` | `100 → 1 → 1.5 → 0.25` |
| `split_fields.ceru` | `tags → 3 → 4 → 0 → 1 → 0` |
| `line_sizes.ceru` | `Some{value: (3, 3)} → Some{value: (0, 3)} → None{}` |
| `first_alert.ceru` | `Some{value: 1} → Some{value: 1} → None{}` |
| `matching_rows.ceru` | `[1, 3, 4] → -港 08:30 → +港 08:45 → +空港 09:30 → [1, 2] → []` |
| `scalar_positions.ceru` | `(12, 16) → Some{value: "🌙"} → 8`。バイト位置 12 から 16 の手前までが 🌙。`e` と結合アクセント `\u{301}` は 2 個のスカラー値として数える |
| `parcel_types.ceru` | `3 → [550, 700, 550] → 3`。数えた個数と配列の長さが一致する |
| `borrowed_record.ceru` | `2 → 12 → 9 → {name: "morning", readings: [12, 17]}`。夕方の記録に替えたあとも朝の値を読める |
| `borrowed_operations.ceru` | `(3, 900) → (5, 1200)`。1 便目は 300、200、400 g の 3 箱。2 便目は 300 g が 2 箱、200 g が 3 箱。動的配列の上限を `--array-heap-limit 56` にすると、元の配列 2 個分のメモリで両方の便を集計できる |
| `search_rows.ceru` | `Some{value: 1} → Some{value: 0} → Some{value: 1} → None{}`。3 個以上入っているのは 2 箱目。1 個以上なら両方が該当し、4 個以上の箱はない。`--array-heap-limit 32` で 4 個分の重さを保存した配列を使い回せる |
| `recall.ceru` | `Some{value: 1} → Some{value: 2}`。2 箱目に 110、3 箱目に 305 が入っている。`--array-heap-limit 56` で箱の中身と回収対象の一覧を使い回せる |
| `parcel_limits.ceru` | `[550, 700, 550] → true → false`。500 g ちょうどは含まれない |
| `symbol_lookup.ceru` | `(3, 5) → 3 → 10 → (3, 3)`。`size` は 3 行目と 10 行目、`remove` の一致は 0 件 |
| `symbol_keys.ceru` | 12 行目の `add` を指定すると `b.ceru`、名前だけで探すと `a.ceru`。先頭 2 件を調べると、12 行目の宣言には `false`、名前 `add` には `true` を返す。[辞書と集合の出力](../tests/fixtures/dynamic-arrays/symbol-keys.stdout) |
| `symbol_keys_by_type.ceru` | `l` の `tick` は 6 行目、`limit` は `None{}`。`r` の `tick` は 9 行目、`limit` の値は `30` |
| `symbol_index.ceru` | `["add", "size"]` の順を保ち、`add` は 12 行目に更新。`unused` は `None{}` で、未登録の名前として 1 回表示する |
| `parcel_totals.ceru` | `1650 → [500, 550, 500] → 1650`。どちらの合計にも外箱の 100 g が入る |
| `parcel_weights.ceru` | `1650 → [500, 550, 500] → 1650`。2 個目は 100 + 150 + 200 + 100 = 550 g |
| `parcel_columns.ceru` | `1650 → Ok{value: 1650} → Err{error: {left_len: 3, right_len: 2}}`。外箱は 100 g。最後は 3 組目の重さが欠けている |
| `ordered_lookup.ceru` | `(1, 4) → 15 → (4, 4) → (0, 2)` |
| `symbol_order.ceru` | `(1, "add", 7) → (4, "add", 12) → (3, "append", 11) → (0, "size", 3) → (2, "size", 10) → {name: "size", line: 3}` |
| `packet_fifo.ceru` | `("full", 9) → (7, 2) → (8, 1) → (9, 3)` |
| `task_deque.ceru` | `("cancel", 20) → ("run", 90) → ("run", 10) → ("run", 30)` |
| `block_arena.ceru` | `0 → 1 → 2` |
| `reachable_blocks.ceru` | `0 → 1 → 2 → 5 → 4 → 3 → 6 → 7 → ("unreachable", 8)` |
| `packet_log.ceru` | `packet=0007 flags=0x0a delta=-003`。64 バイトから 61 バイトに減ったので、増減は `-003` |
| `lookup_field.ceru` | `{warehouse: 10, rows: 3, net: 9} → ("invalid format", 5, 11) → {warehouse: 11, rows: 0, net: 0} → ("out of range", 19, 39) → {warehouse: 12, rows: 2, net: 0}` |
| `inventory_map.ceru` | `[10, 4, 12]` は倉庫番号の初出順。11 番は `None{}`、12 番は `Some{value: (2, 0)}`。[5 通りの集計](inventory/README.md)では 4 番の 1 件も表示する |
| `lookup_binding.ceru` | `Some{value: (2, 30)} → Some{value: (0, 10)} → Some{value: (1, 30)} → None{}` |
| `sample_window.ceru` | `59 → 80 → 0 → 4294967295 → 2 → 12 → 1 → 64538327 → 1478294467` |
| `path_record.ceru` | `12 → src/星.ceru → none → 星.ceru → ceru → true → true → true` |
| `generic_evaluation_order.ceru` | `評価順 → 配列 → 添字 → 2 → 末尾 → false → true`。「呼ばれない」は出ない |
| `constant_array_lengths.ceru` | 寸法`2 → 3`、行の合計`6 → 15`。コピー変更後も元は`6`、コピーは`99`。続いてu64の境界値、文字列のバイト数と内容 |
| `array_iteration.ceru` | 正数の合計`15`、検索結果の添字`2`と`未登録`。元を変更しても走査は`1 → 2 → 3`、元の二番目は`99` |
| `array_iteration_values.ceru` | 文字列の添字・バイト数・内容、u64の境界値。コピー変更後も元の行は`1 → 3`、元の構造体は`10`。直和型は`空 → 海` |
| `array_length.ceru` | 集計は`4 → 20 → 4 → 118 → 20`。コピーを変更しても元は不変。型別の長さは`2 → 3 → 2 → 9 → 2 → 2 → 2`（`9`だけ文字列のバイト数） |
| `array_length_order.ceru` | `make → 10 → 20 → 2`。二度目の呼び出し後に`later → 5`。短絡した`skipped`は出ず、ループ条件の`2`は終了判定も含め3回 |
| `coin_change.ceru` | 1〜6円の最少枚数、その後に使う硬貨の`3 → 3` |
| `shortest_paths.ceru` | 町0→3の距離の変化、その後に4×4の距離表を行順で表示。`-1`は到達不能 |
| `heat_diffusion.ceru` | 5区間の温度を4段階分、その後に保存した初期の中央温度 |
| `linear_regression.ceru` | 学習前の誤差、10回ごとの回数・傾き・切片・誤差、最後に入力3の予測値 |
| `integer_limits.ceru` | 通常は成功。末尾の式のコメントを外すと桁あふれと診断位置を確認できる |

`linear_regression.ceru`の`rate`（一回の更新幅）や繰り返し回数を変えると、学習の進み方を比較できます。勾配降下法で傾き・切片を学ぶ例です。`xor_neural_network.ceru`は固定した重みによる推論だけで、XORの学習は含みません。

## 生成と検証

VM・C・LLVM・QBE・WAT・Windows/Linux ASM・自前オブジェクトで、動的配列を含む上記の型と言語機能を扱います。可変配列によるその場でのソートや動的計画法も可能です。[再帰](recursion/README.md)では親の値の独立性と深さ上限も確認できます。

| 経路 | 実行条件・確認内容 |
| --- | --- |
| C | 外部Cコンパイラでコンパイルして実行（下記） |
| LLVM | Windows/Linuxのターゲットを明示（[コマンド例](../docs/reference/cli.ja.md#llvmのターゲット指定)） |
| QBE | Linux x86-64のターゲットを明示 |
| WAT | 出力用ホスト関数を備えたWebAssembly環境 |
| ASM／自前オブジェクト | Windows x64／Linux x86-64のターゲット・ツールを明示。`native_values.ceru`で混在引数と値渡しを確認（[外部ツールの手順](../docs/design/native-code.ja.md)、[自前エンコーダ](../docs/design/native-encoder.ja.md)） |

```sh
cargo run --quiet -- emit-c examples/string_lookup.ceru -o target/string_lookup.c
clang -std=c11 target/string_lookup.c -o target/string_lookup
```

Bashでは`./target/string_lookup`、Windowsでは`.\target\string_lookup.exe`で実行します。注釈付きLLVMの生成例：

```sh
cargo run -- emit-llvm examples/string_byte_length.ceru --target x86_64-unknown-linux-gnu --annotate-origins -o target/string-byte-length.ll
```

| 検証 | コマンド・内容 |
| --- | --- |
| 一括実行 | 冒頭のスクリプト。終了状態を確認 |
| 配列反復 | `cargo test --test array_iteration`。exampleの期待出力、コピー・制御・診断位置 |
| 期待出力 | `cargo test --test examples` |
| Cの文字列 | `cargo test --test c_strings`。最適化あり・なしでVMと比較 |
| LLVMの文字列 | `cargo test --test llvm_strings`。VM・C・LLVMのバイト列を比較 |
| QBE・WAT・ASMの文字列 | `cargo test --test string_routes`（[ツールと検証範囲](../docs/design/strings.ja.md#検証範囲)） |
| 全体 | `bash scripts/test.sh`。fmt・clippy・全テスト |

`u64_values.ceru`は全経路で既知の出力と比較します。文字列のバイト数も期待バイト列と照合し、小さい入力と各経路の表現は[観測fixture](../tests/fixtures/observation/string-byte-length/)で確認できます。

既定コンパイラがなければ実行比較を省略する場合があります。`CERUNE_TEST_CC`・`CERUNE_TEST_LLVM_CLANG`で指定すると必須になります。CIではClangを必須とし、AddressSanitizer・UndefinedBehaviorSanitizerでも検査します。
