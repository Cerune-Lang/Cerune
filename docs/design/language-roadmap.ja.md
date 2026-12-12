# 言語機能の整理と今後の順序

[English](language-roadmap.en.md)

公開済みの機能、v0.6.0 の正式タグ候補、v0.7.0 に向けた作業を示します。[言語仕様](../reference/language.ja.md)・[関連プロジェクト](ecosystem.ja.md)

## v0.7.0 の開発順

出発点は、登録アプリをテストし、展開した実行ファイルでも結果を照合できる [v0.6.0 候補](../distribution/v0.6.0-notes.ja.md)です。各項目に開発版で使える操作と確認方法を示します。

| 順 | 開発版でできること | 確認する例 |
| --- | --- | --- |
| 1 | 文字列のバイト添字、[Unicodeスカラー値の個数](../../examples/string_scalar_count.ceru)、各幅の符号付き・符号なし整数と f32・f64 への変換 | 同じ UTF-8 入力で結合文字・NUL・数値の上下限・書式不正を比較する |
| 2 | [プロジェクト管理](project-core.ja.md)ではローカル、固定 Git コミット、ソースパッケージを利用できる。HTTPS の一覧から名前と版の範囲で選び、`Cerune.lock` に固定できる | [温度変換](../../examples/project_dependencies/Cerune.toml)のアプリとライブラリを移動して Native で再ビルドし、入口・依存ロック・ソース・出力を比較する |
| 3 | [配列の予約と再試行](../../examples/dynamic_arrays/reserve_retry.ceru)、[ループ中の借用](../../examples/dynamic_arrays/borrowed_range.ceru)、[関数に渡す読み取り専用スライス](slice-parameters.ja.md)、汎用 `Option`・`Result`、停止理由の捕捉 | コピー元への変更、借用中の操作、下表の失敗を確かめる |
| 4 | [SQLite](sqlite.ja.md) の接続先を起動時に指定し、SQL に値をバインドする | 各経路で同じ初期行を持つ新しい DB を使い、値・型・順序・ロールバック後の行、`--trace-db` の呼出し位置と実行順を照合する |
| 5 | [TCP](tcp-client.ja.md) の登録先への接続・送受信・切断と、[待受け](../../examples/network/echo_server.ceru)での順次受付 | [対話例](../../examples/network/echo.ceru)で分割受信・切断を試し、出力と `--trace-tcp` の位置・転送数・EOF・成否を照合する |

### 登録アプリで確かめること

- `project check --sources` で得た SHA-256 を `project run --source-sha256` に渡すと、読み込んだソースを起動前に照合できます。[プロジェクト管理 #338](https://github.com/Cerune-Lang/Cerune/issues/338)
- テストに SQLite の初期行・期待行と [TCP の相手](../../examples/network/README.md) を指定できます。[パケット保存例](../../examples/sqlite/app/tcp_blob.ceru)は受信した4バイトを BLOB として保存し、コミット後に返信します。
- TCP は HIR・MIR・SSA・VM・生成 C・LLVM・QBE・WAT・Native で比較します。Native のビルド・配布記録にはリンクした TCP ランタイムの対象と SHA-256 が残ります。

### 数値や真偽値を求める途中の失敗を捕捉する例

[実行時診断](runtime-diagnostics.ja.md)では、各経路で評価順と失敗直前までの出力・理由・ソース位置を照合します。[エラーと回復 #341](https://github.com/Cerune-Lang/Cerune/issues/341)

| 例 | 呼出し側で確認すること |
| --- | --- |
| [真偽値と短絡評価](../../examples/runtime_boolean.ceru) | 判定結果が偽なら `Ok` に `false`、判定中のゼロ除算なら `Err` に理由と位置が入る |
| [整数演算とシフト](../../examples/runtime_arithmetic.ceru)、[条件式とループの更新](../../examples/runtime_conditions.ceru) | 数値を返す関数の初期化・再代入・整数表示・戻り値の計算で、どの演算が失敗したか |
| [整数変換](../../examples/runtime_conversion.ceru)、[浮動小数点変換](../../examples/runtime_float.ceru) | 範囲外や精度の損失が起きた位置 |
| 配列の[読み取り](../../examples/runtime_index.ceru)と[代入](../../examples/runtime_assignment.ceru) | 最初に範囲外となった位置 |

SQLite とネットワークの試験では、実行が外部へ行った操作を記録します。記録の表示や再読込みで SQL を再実行したり、データを再送したりすることを防ぎます。各項目には日本語・英語の仕様、実行できる小さな例、成功と失敗の期待値を添えます。[外部操作の比較 #104](https://github.com/Cerune-Lang/Cerune/issues/104)

## v0.6.0 の配布試験

v0.6.0 の候補では、各アプリの作者が配布計画・必須テスト・入力と期待結果を宣言できます。次の4点を [#371](https://github.com/Cerune-Lang/Cerune/issues/371) で確認しています。

| 順 | 作業 | 確認すること |
| --- | --- | --- |
| 1 | 配布するアプリと必須テストを指定する | 入口、ケース、経路、候補に渡す入力と期待結果を実行前に読める。未登録の名前は計画時に診断する。 |
| 2 | 指定したアプリの候補を試す | 必須テストを全件実行し、候補とテストのソースが一致することを確かめる。部分実行、別アプリ、古いビルドでは合格にしない。停止を期待するケースでは先行出力・理由・ソース位置を照合する。 |
| 3 | 検証した候補を梱包し、展開先で試す | 既存のNative配布処理を使う。実行ファイルとビルド記録のSHA-256を照合し、展開先でも指定した入力に対する出力と終了結果を確認する。 |
| 4 | 第2のプロジェクトで公開判定する | カウンタと異なる登録名・入口・入力・期待値を使い、両方の例をWindows・Linuxのx64で実行する。配布版CLIは5対象、子プロセスruntimeは2対象で試験する。 |

実際の設定ファイルとコマンドは[カウンタと行のバイト数を数えるアプリの実行手順](project-core.ja.md)にあります。

## v0.3.0で使える機能

| やりたいこと | 実装と例 |
| --- | --- |
| プログラムを書く | [束縛と整形](formatting.ja.md)、[型推論の短縮表記](infer-omission.ja.md)、[再帰](../../examples/recursion/README.md) |
| 入出力を扱う | [引数](../../examples/arguments/README.md)、[整数読取り](../../examples/integer_parsing/README.md)、[行入力](line-input.ja.md)、[テキストとバイナリの読取り・新規保存](../../examples/files/README.md)、[子プロセスの起動](../../examples/process_execution/README.md) |
| 実行を追跡する | `run <file> --trace <new-file>` で呼出し・分岐・戻り・停止と元の式の位置を記録する。[CLIの使い方](../reference/cli.ja.md) |
| プロジェクトを検査する | `project list` と `project check` で入口を確認し、`project test plan` と `project test` で期待値と各経路の結果を照合する。[設定とカウンタ例](project-core.ja.md) |
| Native実行ファイルを配布する | [Sashimi](native-encoder.ja.md)で生成したObjectを[指定したClangでリンク](native-build.ja.md)し、[配布用にまとめる](native-release.ja.md) |

正式タグの配布試験では、コンパイラ5対象と子プロセスruntime 2対象を展開して実行し、公開ファイルのSHA-256を照合しました。[v0.3.0の変更点](../distribution/v0.3.0-notes.ja.md)・[マージ条件 #262](https://github.com/Cerune-Lang/Cerune/issues/262)・[実行トレース #282](https://github.com/Cerune-Lang/Cerune/issues/282)・[配布試験の結果 #312](https://github.com/Cerune-Lang/Cerune/issues/312)

## v0.4.0で加わったプロジェクト起動

配布版のCLIで、登録したアプリを名前で起動できます。カウンタ例では、`project plan count` で入口 `src/main.ceru`、ソースの読取り範囲、実行経路を確認します。`project run count` に引数 `-2` を渡すと `-1` を出力します。配布した5対象のCLIで、この入口と出力を確認しました。[公開判定 #360](https://github.com/Cerune-Lang/Cerune/issues/360)・[実装 #358](https://github.com/Cerune-Lang/Cerune/pull/358)

保存したIRの実行は #81 で研究を続けます。テスト内で、保存前後の出力・停止理由・ソース位置を比較します。公開用の `build ir` は後続リリースで扱います。[IR・VM Imageの設計 #81](https://github.com/Cerune-Lang/Cerune/issues/81)・[IRの保存実験 #359](https://github.com/Cerune-Lang/Cerune/pull/359)

Tint-Stのトレース表示とSymnexaのELFリンクは、各プロジェクトで使用したCeruneのコミットと利用側のコミットを記録して検証します。Cerune本体のバイナリI/Oはv0.3.0で利用できます。[Symnexaでの利用 #243](https://github.com/Cerune-Lang/Cerune/issues/243)

## KとCraneliftを試す順序

[Leanで検証している分岐例](../../experiments/lean/branch.ceru)を共通の題材にします。次の試験で採用を判断します。

| 順 | 試すこと | 次に進む判断材料 |
| --- | --- | --- |
| 1 | VMの実行順をHIR・MIR・SSAと照合する。 | 短絡評価、正常な復帰、桁あふれで出力・終了状態・ソース位置付きイベントを比較し、後の試験でも使えるようにする。 |
| 2 | 完成済みHIRの `choose` をKの項に写し、検査付きu8加算・短絡評価・分岐・復帰の規則を独立に書く。 | 全256入力をLeanの仕様と各実行器に照合する。128は130を返す。254は右辺を飛ばし、else側の加算で止まる。停止コード・NodeId・Spanまで確認する。必要だった規則と、規則を変えたときに差を検出できる試験を記録してから対象を広げる。 |
| 3 | C・LLVM・QBE・WATのemitterと同じく、完成済みHIRを入力にする。生成したCLIFを保存し、専用のCranelift実行ツールで読み込んで動かす。 | ターゲット・ランタイムABI・ツールの版を記録する。全256入力で結果を4実行器と照合し、分岐と停止の位置を元のソースまで追えることを確認する。HIRからの変換と実行ツールの保守に必要な作業を見積もり、任意の `emit-clif` として公開するか判断する。 |

手順1は実装済みです。`cargo test --test execution_output_cli executors_match_hir_events_output_and_stops` で、`choose` の全256入力を含む4実行器の比較を再現できます。

手順2も完了しました。Kで `choose` の全入力を実行し、Leanと4実行器に照合しました。短絡規則を変えると、入力128で差が出ます。生成C・LLVM・QBE・WAT・Nativeでも同じ256入力を試し、分岐・復帰・停止を含む `trace-v1` がHIRとバイト単位で一致しました。Nativeでは通常のMIRから生成したObjectと、SSAを経て生成したObjectの両方で確認しました。[Kの実験結果](../../experiments/k/README.md)

Leanでは引き続きプログラムの性質と変換前後の対応を証明します。将来Ceruneでコンパイラを書けたら、NativeとCraneliftの両方でそのコンパイラを動かし、同じソースから出力したIRと、そのIRを実行した結果を比較できます。

## Ceruneが持つべき性質

Ceruneでは、書いた計算の意味と、それが実行される表現へ変わる過程を説明できることを優先します。機能を増やす際も、次を維持します。

- 型、評価順、短絡評価、異常停止の条件を明示する。暗黙の数値変換で値を失わない。
- 値をコピーした後の独立性を保つ。`mut`による更新と、別の値への隠れた変更を混同しない。
- 文字列は不変なUTF-8の値とし、日本語・NUL・CR/LFを保持する。Unicodeを正規化しない。
- ソース、Cerune IR、生成物の対応を観測できるようにする。観測のために実行中の状態を書き換える窓口は作らない。
- ターゲット、生成物を処理する外部ツール、対応機能を明示する。実行中のOSから仕様を黙って選ばない。

## 現在の言語機能

| 項目 | 現在持っているもの | 使うときの条件 | 実行できる例 |
| --- | --- | --- | --- |
| 符号付き整数 | `i8`、`i16`、`i32`、`i64`、算術・比較・ビット演算 | 範囲外演算は停止。小さい型も現在の格納領域は64ビット | [sensor_calibration](../../examples/sensor_calibration.ceru)、[integer_limits](../../examples/integer_limits.ceru) |
| 符号なし整数 | `u8`、`u16`、`u32`、`u64` | `u64`は0〜18446744073709551615。暗黙の符号変換や折り返しなし | [u64_values](../../examples/u64_values.ceru)、[packet_counter](../../examples/packet_counter.ceru) |
| 浮動小数点 | `f32`、`f64` | 演算には各精度の丸めがある。`convert`は値を保持、整数化では丸め方と飽和を明示 | [floating_point](../../examples/floating_point.ceru) |
| 真偽値 | `bool`、比較、`!`、短絡評価する`&&`・`||` | 数値との暗黙変換なし | [short_circuit](../../examples/short_circuit.ceru) |
| 文字列 | `string`、表示、`==`・`!=`、`byte_len`、`concat` | `text[i]` は UTF-8 の1バイトを読み、`std:string::scalar_count` は Unicode スカラー値を数える | [string_byte_length](../../examples/string_byte_length.ceru)、[string_lookup](../../examples/string_lookup.ceru) |
| 固定長配列 | `[T; N]`、`array_len`、`for … in`、入れ子、値渡し、`mut`な要素の更新 | 長さは型の一部。添字は`i64`。動的長には`[T]`を使う。`in borrow a[start..end]` で範囲を走査 | [array_iteration](../../examples/array_iteration.ceru)、[heat_diffusion](../../examples/heat_diffusion.ceru) |
| 動的配列 | `[T]`、明示コピー・範囲コピー・repeat、独立した入れ子、表示・比較・反復 | IR・MIR・VM・C・LLVM・QBE・WAT・ASM・自前Object対応。`array_repeat`も共通IRへ展開 | [copy](../../examples/dynamic_arrays/copy.ceru)、[nested](../../examples/dynamic_arrays/nested.ceru) |
| 名前付きproduct type | フィールド、既定値、更新式、入れ子、値渡し | フィールドの直接代入なし。新しい値を構築して全体を再代入 | [product-point](../../examples/product-point.ceru)、[packet_counter](../../examples/packet_counter.ceru) |
| 関数と制御構文 | 型付き引数・戻り値、型・長さの明示パラメーター、`void`、`if`・`else if`・`else`、`while`・`for`、`break`・`continue`・`return` | 引数数の固定上限なし。CLIの呼出し深さは既定128 | [function_values](../../examples/function_values.ceru)、[loop_control](../../examples/loop_control.ceru)、[else_if](../../examples/else_if.ceru) |
| 束縛と変換 | 既定で不変、`mut`、明示的な`infer`、`T(value)`と`convert<T>(value)` | `infer`は実行時型ではない。浮動小数点から整数への全5丸め方と明示的な飽和に対応 | [integer_conversions](../../examples/integer_conversions.ceru) |
| 直和型 | `enum`の値付き選択肢、網羅的な`match`文・式とガード | 型引数を指定して `std:option` と `std:result` の値を作り、選択肢に応じて処理する | [sum_lookup](../../examples/sum_lookup.ceru)・[option_result](../../examples/modules/option_result.ceru) |
| コンパイル時定数 | 型付き`const`、依存式の評価、配列型の長さ、`pub const` | 関数呼び出し・ブロック内宣言なし | [constants](../../examples/constants.ceru) |
| モジュール | 明示的なimport・名前空間・関数/型/定数のpub指定 | 循環・非公開参照を診断。再export・モジュール変数・パッケージ配布なし | [modules](../../examples/modules/README.md) |

型の数値範囲と用途別サンプルは[examplesの型別表](../../examples/README.md#型から探す)にまとめています。配列・構造体・直和型全体の[等値比較と表示](aggregate-values.ja.md)にも対応します。

## 言語機能と出力経路を分ける

動的配列を含む上記機能を[IR Executor](ir-executor.ja.md)、[MIR Executor](mir-executor.ja.md)、VM、生成C、LLVM、QBE、WAT、Windows/Linuxの直接ASM、および自前エンコーダのオブジェクトで扱えます。Windows/Linuxはターゲットの違い、ASM/オブジェクトは成果物の違いです。[経路とターゲットの表](targets.ja.md#現在の構成)を基準に数えます。

NativeはLIRからSASHIMIの型付きProgramを構築し、同じProgramからASMとCOFF/ELFを生成します。Object生成にASMの再解析はありません。命令選択・ABI・runtime・ソース出自の意味はCeruneが保持し、符号化・再配置・Object形式はSASHIMIが担当します。リンクは外部ツールです。将来の自前リンカはコンパイラ実装の候補であり、新しい言語機能ではありません。[自前エンコーダの設計](native-encoder.ja.md)を参照してください。

言語機能を扱えることと、観測の詳しさが等しいことは別です。言語の検査失敗は全経路で共通の停止理由・ソース位置・先行出力を照合できます。ただし、LLVM/ASMの出自注釈は全経路・全最適化段階のデバッグ情報を保証するものではありません。

## 実行・配布・証明の基盤

言語機能と、コンパイラの段階・配布・証明を分けて管理します。新しい分類や証明実験だけで、言語機能や生成経路の未対応を実装済みとはしません。

| 状態 | 基盤 | 到達点・残る作業 |
| --- | --- | --- |
| 実装済み | [MIR](ir-stages.ja.md)・[独立実行器](mir-executor.ja.md) | 非SSAの型・変換・検証・`emit-mir`・`run-mir`。既存経路と出力・停止理由・出自・所有の寿命を比較 |
| 実装済み | [NativeのMIR入力](native-mir.ja.md) | 旧経路との実行比較、MIR→LIR→ASM/Objectの出自対応を検証 |
| 初期範囲を実装 | [観測bundle](observation-bundle.ja.md) | 同一コンパイルのsources・HIR・MIR・注釈付きASM・manifestを保存。`--ssa`でSSA・変換後MIR・対応・SSA経由ASMも追加。その他の成果物は後続（[#60](https://github.com/Cerune-Lang/Cerune/issues/60)） |
| 一部実験済み | [Lean検証](lean-verification.ja.md) | u8のincrement・choose・advanceでHIR→Lean／HIR→MIRの対応と性質を検証。if・短絡・while／for・break／continue・入れ子・更新停止出自と明示上限内の完了まで対象。全言語・全lowering・処理系全体の証明や公開`emit-lean`は未実装 |
| 一部実装済み | [SSA変換](mir-ssa.ja.md)・後続の最適化pass | scalar SSAと残存slotの表現・構造検証・観測テキスト・自動変換・Rust APIでの直接実行を実装。公開CLI・bundleもSSAに対応。SSA→MIR／Nativeも対応。MIR→SSA→MIRの有限例のLean検証も対応。定数畳み込みは設計済み・未実装で当面保留。一般の証明も後続 |
| 実装済み | [LIRの観測・構造検証](lir-observation.ja.md) | `emit-lir`・`observe --lir`・検証器・両targetのexample比較。直接実行は調査を終えて保留 |
| 配布済み | コンパイラのバイナリ v0.5.0 | Windows x64、Linux x64/arm64、macOS x64/arm64向けに公開。Ceruneプログラムのbuild/releaseやDarwin Native backendの実装とは別 |
| 一部実装 | [IR・VM・Nativeのbuild / release](owned-routes.ja.md)。Native build/release初版を実装済み | [#81](https://github.com/Cerune-Lang/Cerune/issues/81)の責務整理を基準に、完成成果物・配布を最適化と分ける |

## 着手順と技術的依存・後続候補

各機能の技術的な前提は次のとおりです。配列成長など、表に含めていない機能の着手順はまだ決めていません。

| 着手条件 | 作業・現在の状態 | 完了条件・判断すること |
| --- | --- | --- |
| build実装済み | [Native build](native-build.ja.md)。明示target・Clangで実行ファイルを構築 | exampleの実行をIR/MIR/VMと照合し、生成過程・出自・リンク記録を保存。release初版で配布構成・直接runtime要求・ハッシュを保存 |
| 各成果物の安定後 | IR/VM Image・releaseは未実装。Native配布初版は実装済み | 版・型・参照・所有・予算を検証してloadし、保存前後で比較。各経路の完成成果物が安定した段階で配布構成・互換条件・停止出自を検証する |
| 順序未定の後続 | 配列の成長・借用、文字列操作の拡張、モジュール配布 | 借用の寿命・更新規則、再export・依存の版・再現性を用途ごとに設計する |
| 保留・実験 | 最適化pass、証明範囲の拡張、AST／LIR直接実行の追加、GPU／FPGA | 具体的な必要性から再開。言語機能・入出力・buildの着手条件にはしない |

Native buildは新しい入力や標準ライブラリがなくても、現在のプログラムを対象に進められます。`array_repeat`は実装済みです。新しい調査課題をすべて入出力の前提にはしません。releaseは最適化の別名ではありません。IR/VMのImage検証を省略して、観測テキストを実行可能な完成品と扱うこともしません。

SSAは構築・直接実行・Nativeへの変換・有限例のLean検証までで一区切りにします。[定数畳み込み](ssa-constant-folding.ja.md)は設計と基準exampleを保存し、passの実装は当面の優先作業から外します。非最適化MIR、明示的なSSA選択、既存の観測と比較テストは維持します。

## 完了した区切り

以下は次の着手順には数えません。「初版完了」はIssue全体の完了を意味せず、残件は各行とIssue一覧で管理します。

| 状態 | 作業 | 到達点・残件 |
| --- | --- | --- |
| 完了 | [LIR観測・構造検証と直接実行の採否](lir-observation.ja.md)（[#123](https://github.com/Cerune-Lang/Cerune/issues/123)） | 基準／SSA経由のLIR表示・保存・構造検証とexample比較を実装。直接実行器は保留し、次の言語機能へ戻る |
| 実装済み | [動的配列の `array_repeat`](owned-arrays.ja.md)（[#122](https://github.com/Cerune-Lang/Cerune/issues/122)） | 実行時の個数、0個・負の個数、評価順、予算超過、入れ子の独立コピーを実装。example・生成過程・既存経路の比較テストを追加 |
| 完了 | 文書とIssueの整合性（[#130](https://github.com/Cerune-Lang/Cerune/issues/130)） | 現行状態と監査履歴を分離し、リンク・日英ペアを自動確認する |
| 完了 | 文字列ヒープの所有者検証（[#134](https://github.com/Cerune-Lang/Cerune/issues/134)） | 同じIDでも異なるヒープの値を拒否し、retain/release失敗で所有数・liveバイト数・内容を変えない。通常のソースからの再現は未確認 |
| 初版完了 | [標準入出力](standard-io.ja.md)（[#89](https://github.com/Cerune-Lang/Cerune/issues/89) / [#104](https://github.com/Cerune-Lang/Cerune/issues/104)） | 4実行器の出力・flush・行入力と、CLI/C/LLVM/QBE/WAT/Nativeの接続・失敗・対話試験を実装。Windows consoleや生成経路の成功操作の共通記録は後続 |
| 完了 | [浮動小数点の丸め](float-rounding.ja.md)（[#156](https://github.com/Cerune-Lang/Cerune/issues/156)） | PR #163で統合。最小例・ビット列・生成ASMでFMA差分を確認し、Clang/GCCの生成Cへ収縮禁止と回帰テストを追加 |
| 初版実装済み | [コンパイル入力の上限](frontend-limits.ja.md)（[#153](https://github.com/Cerune-Lang/Cerune/issues/153) / [#135](https://github.com/Cerune-Lang/Cerune/issues/135)） | 構文・式の深さ、個別／合計バイト数、ファイル数を診断。import探索は順序を保って反復化。#153の隔離・C・CI候補は残件 |
| 初版の判断・実装済み | [入力容量の測定](input-memory.ja.md)。行入力の確保容量とメモリ上限（[#154](https://github.com/Cerune-Lang/Cerune/issues/154) / [#133](https://github.com/Cerune-Lang/Cerune/issues/133)） | 全経路で容量・使用バイト数・解放を測定し、同じexampleの出力を比較。[Rust/C/LLVM/QBE/Nativeの縮小](input-compaction.ja.md)を実装。[WATの比較](wat-input-storage.ja.md)で分割・再結合は導入せず、既存の再利用を維持と判断。広いメモリ調査は#133へ |
| i32/f64公開実装済み | [JS/TSから型付き関数を呼ぶ](typed-host-calls.ja.md)（[#161](https://github.com/Cerune-Lang/Cerune/issues/161)） | [WATライブラリAPI](wat-library.ja.md)で宣言保持・明示選択・全体検査・i32/f64 wrapperを実装。元IRと型変換を観測可能。[検査付きJS/TS生成](wat-js-bindings.ja.md)とHTML例も実装済み |

### 標準入出力と標準ライブラリの現状

現在できることと、次の設計で決めることを分けます。

| 項目 | 現状 | 次に決めること |
| --- | --- | --- |
| 標準出力 | `print`で値を表示できる。`run`／`run-mir`／`run-vm`は実行中に接続先へ出力し、最後にflush。収集型のRust APIも維持 | `flush();`は実装済み。C・LLVM・QBE・WAT・Nativeの書込み失敗も実装済み。質問を表示してから入力を待つ対話テストも実装済み |
| 標準エラー | 処理系の診断に使用。プログラム用の一般的な書込みAPIはない | プログラムの出力と処理系の停止診断を区別し、書込み失敗も定義する |
| 標準入力・引数 | io::read_lineと行／EOFのenumを4実行器・CLI・生成C・LLVM・QBE・Native、WATの版付きhostで利用可能 | Windows console対応が残る。引数は4実行器・CLI・生成C・LLVM・QBE・WAT・Nativeに接続済み。ファイル操作の対象は[ファイル入出力の設計](file-io.ja.md)を参照。FFI・ネットワークは後続 |
| 標準ライブラリ | `std:option`・`std:result`・`std:db`・`std:db::run`・`std:io`・`std:env`・`std:num`・`std:num::float`・`std:string`・`std:fs`・`std:fs::bytes`・`std:process`・`std:process::run` はコンパイラに同梱する。`emit-sources` で本文と出自を確認できる | 言語の組込み、runtimeの外部接続、Ceruneで書くライブラリを区別する |

[標準入出力の設計](standard-io.ja.md)に責務と実装順を整理しました。[入力値の分岐例](../../examples/io_protocol/README.md)は実行できますが、標準入力は使いません。[行入力の契約と共通Rust接続](line-input.ja.md)を追加しました。初版は行／EOFを返し、異常時停止とします。既存enumで表現でき、汎用Resultは不要です。仮想std:ioのread_line／ReadLineを4実行器へ接続済みです。CLI/C/LLVM/QBE/Nativeの実stdin接続は[初版の範囲](stdin-connections.ja.md)で実装済み、WATの版付き入力hostは実装済み。Native入力も実装済みです。比較テストには同じ入力と制御できる出力先を使い、実環境での接続確認を分けます。record/replayや汎用effect systemの一括実装は前提にしません。

[固定容量の使用数](../../examples/bounded_sequence.ceru)と[範囲コピー](../../examples/array_window.ceru)の例は現行機能で実行できます。動的配列や借用スライスの実装済みサンプルではありません。

既存の基盤は[共通の停止記録](runtime-diagnostics.ja.md)、[ファイルの出自](source-files.ja.md)、[モジュール](modules.ja.md)、[定数](constants.ja.md)、[関数](functions.ja.md)、[構造体更新](product-updates.ja.md)、[直和型](sum-types.ja.md)、[固定長配列](fixed-arrays.ja.md)です。[混在引数](../../examples/function_arguments.ceru)・[配列長](../../examples/array_length.ceru)の例で値渡しと評価順を確認できます。

この表は一括実装の約束ではありません。GPU実験は上記すべての完了を前提にしません。継承、暗黙の共有可変参照、自動GPU振り分け、汎用非同期処理は、現在の例から必要性が確認できていないため先行させません。

## 未完了Issueの一覧

未完了の作業を用途別に示します。[GitHubの未完了Issue](https://github.com/Cerune-Lang/Cerune/issues?q=is%3Aissue+is%3Aopen)

| 分野 | Issue | 未完了の内容 |
| --- | --- | --- |
| 生成過程 | [#60](https://github.com/Cerune-Lang/Cerune/issues/60), [#94](https://github.com/Cerune-Lang/Cerune/issues/94) | コンパイル時の表現と、MIR・LIRでの変換前後を観測する。 |
| プロジェクト管理 | [#337](https://github.com/Cerune-Lang/Cerune/issues/337), [#338](https://github.com/Cerune-Lang/Cerune/issues/338), [#339](https://github.com/Cerune-Lang/Cerune/issues/339), [#340](https://github.com/Cerune-Lang/Cerune/issues/340) | v0.6.0では登録アプリの配布計画と候補検証に取り組む。依存管理・永続許可・独立CLIは後続候補。 |
| 標準ライブラリとエラー | [#341](https://github.com/Cerune-Lang/Cerune/issues/341), [#342](https://github.com/Cerune-Lang/Cerune/issues/342) | 標準モジュールの公開API、失敗を値で返す操作と停止する操作の設計。 |
| 標準I/O・比較用入力 | [#89](https://github.com/Cerune-Lang/Cerune/issues/89), [#104](https://github.com/Cerune-Lang/Cerune/issues/104), [#173](https://github.com/Cerune-Lang/Cerune/issues/173), [#243](https://github.com/Cerune-Lang/Cerune/issues/243) | UTF-8ファイルと子プロセスは利用可能。バイナリI/OはHIR・MIR・SSA・VM・Native・生成C・LLVM・QBE・WATで利用可能。外部操作を繰り返さずに経路を比較する方法が残る。 |
| 演算・ソースの書き方 | [#88](https://github.com/Cerune-Lang/Cerune/issues/88), [#105](https://github.com/Cerune-Lang/Cerune/issues/105), [#198](https://github.com/Cerune-Lang/Cerune/issues/198), [#306](https://github.com/Cerune-Lang/Cerune/issues/306) | 明示的なwrapping演算、配列反復の型推論・条件式、ブロックコメント、インデント形式の各提案。 |
| 配布形式・生成先 | [#81](https://github.com/Cerune-Lang/Cerune/issues/81), [#92](https://github.com/Cerune-Lang/Cerune/issues/92), [#284](https://github.com/Cerune-Lang/Cerune/issues/284) | IR/VMの配布、QBE Windowsでの引数受渡しの再検証、RV64 Linuxの命令選択。 |
| 処理系の保守と検証 | [#103](https://github.com/Cerune-Lang/Cerune/issues/103), [#118](https://github.com/Cerune-Lang/Cerune/issues/118), [#131](https://github.com/Cerune-Lang/Cerune/issues/131), [#133](https://github.com/Cerune-Lang/Cerune/issues/133), [#153](https://github.com/Cerune-Lang/Cerune/issues/153), [#268](https://github.com/Cerune-Lang/Cerune/issues/268) | コード配置、観測ファイルの管理、型付き入力の差分試験、メモリ使用量、入力検査、コンパイル時の処理量。 |
| Webからの関数呼出し | [#161](https://github.com/Cerune-Lang/Cerune/issues/161), [#258](https://github.com/Cerune-Lang/Cerune/issues/258) | WATはi32/f64を公開済み。文字列・配列・専用CLIは候補。Tarot固有の表示・テストはTarot側で扱う。 |
| 調査と将来案 | [#325](https://github.com/Cerune-Lang/Cerune/issues/325), [#93](https://github.com/Cerune-Lang/Cerune/issues/93), [#235](https://github.com/Cerune-Lang/Cerune/issues/235), [#244](https://github.com/Cerune-Lang/Cerune/issues/244), [#249](https://github.com/Cerune-Lang/Cerune/issues/249), [#254](https://github.com/Cerune-Lang/Cerune/issues/254), [#255](https://github.com/Cerune-Lang/Cerune/issues/255), [#256](https://github.com/Cerune-Lang/Cerune/issues/256), [#257](https://github.com/Cerune-Lang/Cerune/issues/257) | FPGA、多経路セルフホストの検証、OSのハードウェアI/O、GUIのAPI・イベント処理、オブジェクトコードの最適化を検討する。 |

## GPUをどう扱うか

GPU計算は将来の実験候補です。対象の型、CPUとの比較方法、停止位置と転送時間の記録は[GPU実験の案](../idea/idea-catalog.ja.md#将来-gpu)にまとめました。

## 機能を追加するときの完了条件

日本語の設計理由、対応する英語文書、型別の小さなexample、既知の期待値、正常・失敗の実行比較を一緒に更新します。正常終了・想定した診断/停止・想定外の失敗・未実行を区別し、単なる非ゼロ終了を成功判定に使いません。

共通言語機能を追加したときは既存経路で意味を揃え、評価順・短絡評価・コピーの独立性・文字列バイト列・出自を検証します。GPUのような限定実験は対応範囲を明示し、未対応の機能を含むまま「全経路対応」と記載しません。
