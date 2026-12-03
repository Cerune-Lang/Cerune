# 実行経路とbuild / releaseの責務

[English](owned-routes.en.md) · [Issue #81](https://github.com/Cerune-Lang/Cerune/issues/81)

## 方針と現状

Ceruneが完成成果物と実行契約を定義する経路はIR・VM・Nativeの3つです。
`build`はその経路で利用できる完成成果物を作り、`release`は配布向けに構成します。
実行方式や暗黙の最適化を選ぶ操作ではありません。

現行実装には`run`／`run-ir`、`run-mir`、`run-vm`、各`emit-*`と、[観測bundleを保存する`observe`](observation-bundle.ja.md)があります。
**[Native build](native-build.ja.md)と[Native release](native-release.ja.md)は実装済みです。IR/VMのbuild・release、配布用Imageの読み込み、Lean backendは未実装です。**
以下の図の破線は計画を示します。言語機能の対応状況は経路ごとに別途管理します。
動的配列はIR・MIR・VM・C・LLVM・QBE・WAT・Windows/Linux ASM・自前Objectで対応済みです。[IR段階設計](ir-stages.ja.md)のMIR生成・独立実行は実装済みです。これは新しいbuild／releaseの配布routeを確定するものではありません。

## Issue #81の提案と現在の区別

以下は責務と各操作の実装状況です。

| 操作 | 役割・状態 |
| --- | --- |
| `run`／`run-ir`、`run-mir`（`--ssa`含む）、`run-vm` | 実装済み。選んだ表現を独立した実行器で評価 |
| `emit-*`／`observe` | 実装済み。表現を生成・保存。observe自身は実行しない |
| `show` | 未実装の案。Ceruneの意味を人間向けの別表記で表示。実際のRust等の生成とは別 |
| `run --via` | 未実装の案。追加backendと外部ツールで実行。ツール欠落・生成失敗・build失敗・起動失敗・timeout・言語上の停止を区別 |
| `build native` | 実装済み。明示target・Clangで実行ファイルと生成・リンク記録を構築 |
| `release native` | 実装済み。成功済みbuildを直接runtime要求・SHA-256とともに配布ディレクトリへ保存 |
| IR/VMの`build`・`release` | 未実装。Image・配布契約を別途設計 |

ownedかどうかは外部ツールの有無ではなく、成立条件・成果物・互換性・失敗・実行をCeruneがどこまで管理するかで判断します。**owned・実装済み・この環境で利用可能・指定targetへbuild可能・ここで実行可能は別の状態です。** routeと成果物種別も分けます。

Parsing（読み方）、Semantics（意味）、Realization（意味の具体化）、Execution（実行環境との接続）は責務の区分であり、必ず一度ずつ通る固定工程ではありません。追加backendでも生成結果が共通の意味を守る責任は残ります。Web UIへの接続だけを理由にJavaScript backendを必須にはせず、ホスト接続／WASMとの関係から判断します。

## 経路図

```mermaid
flowchart LR
    S["Cerune source"] --> F["共通frontend<br/>名前・型・generic・match・所有の展開"]
    F --> IR["完成済みCerune IR"]
    IR --> OIR["emit-ir"]
    subgraph Owned["Ceruneが責任を持つ経路"]
        IR --> R["IR Executor<br/>run / run-ir"]
        IR -.-> IB["build ir → IR Image"]
        IB -.-> IL["検証・load → IR Executor"]
        IB -.-> IP["release ir → 配布構成"]
        IR --> BC["Bytecode"]
        BC --> VM["VM<br/>run-vm"]
        BC -.-> VB["build vm → Bytecode Image"]
        VB -.-> VL["検証・load → VM"]
        VB -.-> VP["release vm → 配布構成"]
        IR --> MIR["非SSA MIR"]
        MIR --> RMIR["MIR Executor<br/>run-mir"]
        MIR --> X["x86-64 LIR<br/>命令選択・配置・呼出規約"]
        X --> A["型付きNativeProgram"]
        A --> E["SASHIMIエンコーダ"]
        E --> OBJ["COFF / ELF Object"]
        OBJ --> NB["build native<br/>Clangリンク → 実行ファイル"]
        NB --> NP["release native → 配布ディレクトリ"]
    end
    MIR --> OMIR["emit-mir"]
    BC --> OBC["emit-bytecode"]
    A --> OA["emit-asm"]
    OBJ --> OO["emit-obj"]
    subgraph Emit["emit-only：外部でのビルド・実行・証明検査"]
        IR --> EXIST["C / LLVM / QBE / WAT"]
        EXIST --> OUT["emit-c / emit-llvm / emit-qbe / emit-wat"]
        IR -.-> FUT["Rust / JavaScript / Lean など"]
        FUT -.-> FUTOUT["emit-rust / emit-js / emit-lean など"]
    end
```

実行とImage構築は分岐します。buildのためにプログラムを実行しません。
型付きNativeProgramからAssembly表示とObjectを生成します。Assemblyテキストを再解析せず、外部アセンブラも必須にしません。

## 操作と完成成果物

| 操作 | 契約 |
| --- | --- |
| `emit-*` | 特定段階の表現を明示的に取り出す。観測・後続処理の入力であり、完成品とは限らない |
| `build ir` / `build vm`（計画） | 形式・意味の版、実行入口、必要な定義、資源契約、出自を持つ、load可能なImageを構築 |
| `build native` | 明示target・Clangで実行ファイルを構築し、生成過程とリンク記録を保存。[契約](native-build.ja.md) |
| `release native` | 成功済みbuild、直接runtime要求、SHA-256、実行案内を保存。システムライブラリは対象環境へ要求 |
| IR/VMの`release`（計画） | 各Imageとruntime・互換条件を配布可能に構成 |

生成処理の共有は可能です。ただし、テキスト`.ceir`／`.cebc`やObjectに別名を付けただけでbuildとはしません。
現行のテキスト観測形式を、そのまま安定した入力形式と約束しません。
Imageの拡張子・コンテナ形式・互換性の版付けは、loader設計時に決定します。

IR・VM成果物の実行には互換ランタイムが必要です。releaseにランタイムを同梱するか、利用環境へ要求するかは明示的な配布方式にします。
Native初版の完成成果物は**実行ファイル**です。明示したClang driverでリンクし、対象OSのシステムruntimeを要求します。ライブラリ成果物、別リンカ、自作リンカは今回含みません。

## 外部ツールとの境界

現在のC・LLVM・QBE・WATはemit-onlyで、通常のCLIは後続ツールを管理しません。将来の`run --via`は、生成と外部実行を別の操作として扱う[#81](https://github.com/Cerune-Lang/Cerune/issues/81)の検討事項です。emit-onlyを永久の分類とはせず、対応環境・成果物・失敗・実行契約を管理できるかで判断します。Leanの証明器起動は引き続き別の検証作業です。
一方、**生成結果がCerune IRの意味を守る責任と、その検証はCerune側に残ります。**
Leanも同じ境界で、[意味の対応とプログラムの性質](lean-verification.ja.md)を検証します。

Nativeは外部リンカを使ってもCerune-ownedです。Ceruneが明示したツール・引数・ターゲット・ABI・必要なライブラリと、完成成果物の契約を管理します。
実行中のOSからターゲットや出力方式を黙って選びません。必要なツールの欠落、リンク失敗、対象環境での実行失敗は区別します。

開発用テストが外部ツールを起動することと、利用者向けCLIの責務は別です。
既知の期待値、IR・VMとの比較、対象環境でのNative実行を継続します。未実行の経路を成功とは数えません。

## 小さなIRを保存して読み戻す実験（#81）

試験ではコンパイラが作ったIRをJSONファイルに保存し、読み戻した文と式を既存のIR実行器で実行します。入口はトップレベルの文列です。`i64` と `bool` の値、変数の宣言・参照・再代入、`i64` の加算、`print`、`if`、関数を呼んで値を返す処理を保存できます。

| ソースで試す計算 | 保存前後で照合する結果 |
| --- | --- |
| `print(7);` の後に `print(40 + 2);` | 順に `7`、`42` を表示して終了 |
| `value: i64 = 40; print(value + 2);` | `value` の宣言を参照して `42` を表示。宣言と参照のID・型・ソース位置も保存前と一致 |
| `mut value: i64 = 40; value = value + 2; print(value);` | 右辺で更新前の `40` を読み、更新後の `42` を表示 |
| `fn next(value: i64) -> i64 { return value + 1; }` を `print(next(41));` から呼ぶ | `42` を表示。関数定義、引数、呼出し式、戻り式のソース位置も一致 |
| `7` を表示し、`9223372036854775807 + 1` を計算 | 表示済みの `7\n`、停止理由 `integer-overflow`、加算のNodeIdとSpanが一致。保存した本文から `sum.ceru` の3行7列を復元 |

読み手は形式と意味の版、入口、型付きの操作、重複するNodeId、SourceId、本文内のUTF-8バイト範囲を確認します。実験用の上限はファイル16 KiB、NodeIdは0〜63です。文字列・配列の予算と呼出し深さも保存し、読込み時に検査します。本文は診断位置の照合に使います。保存した本文だけを `10 + 1` に書き換えても、読み戻したIRの `40 + 2` は `42` を返します。[実装と異常系テスト](../../src/ir/image_tests.rs)

変数の宣言を読み込むときは、初期値の型を確認してから、宣言のBindingId（0〜63）・名前・型を登録します。変数を読むときは、記録されたIDで宣言を探し、名前と型を照合します。例えば、`i64` の加算の左辺が `bool` の変数を指すと、読み込み時にエラーになります。テストでは自己参照、後で宣言する変数の参照、IDの重複も検査します。

形式3の代入文は、代入先のID・名前・型と右辺の式を保存します。読み込み時は宣言の `mut` と右辺の型を検査します。実行時に右辺の加算で桁あふれが起きると、加算の位置で停止し、それまでの出力を保持します。形式1の整数表示・加算と形式2の変数宣言・参照も読み戻せます。

形式4では、単一ソースに書いた関数のうち、引数が `i64` または `bool` で、本文が分岐せず最後の `return` で同じ2型のいずれかを返すものを扱います。読み手は全関数のID・名前・引数の型と順番・戻り値の型を先に確認し、各本文とトップレベルの呼出しを照合します。各関数の引数と局所変数は、その関数の本文で参照できます。

`7` の表示後に `next(9223372036854775807)` を呼ぶ例では、保存前後とも出力 `7\n` を保持し、関数内の `value + 1`（2行12列）で `integer-overflow` になります。テストでは引数の左からの評価順と、再帰が保存した呼出し深さ上限で止まることも照合します。

形式5では、`if` の条件式と両側の文を保存します。読み込み時に条件が `bool` であること、各変数が宣言された範囲から参照されること、値を返す関数がどちらに進んでも `return` に達することを確認します。片側だけが `return` する場合は、`if` の後の文も調べます。

例えば、`true` 側で `1` を表示して `n + 1` を返し、`false` 側で `2` を表示して `1 + n` を返す関数に、`i64` の最大値を渡します。保存前後とも、選んだ側の数字まで表示して、その側の加算の位置で停止します。[分岐のテスト](../../src/ir/image_tests/branches.rs)

`cargo test --lib ir::image_tests` で再現できます。配布用の形式とCLIは、繰り返し、`void`・複合値を扱う関数、所有操作、複数ソースの検証を含めて決めます。VMではさらに命令のジャンプ先と各経路のスタック型を照合します。

## Imageの検証と可観測性

外部からloadするImageは、実行前に次を検証します。

- 形式・意味の版、サイズ上限、必須セクション、参照の範囲。
- 型・束縛・関数・制御フロー・bytecodeのスタック整合性。
- 明示されたretain / releaseと所有・借用の不変条件。復号成功だけを妥当性の保証にしない。
- 実行入口、資源予算、必要なruntime機能と実行環境の互換条件。
- NodeId・SourceId・Spanなど、停止理由と出自を追うための対応情報。

所有の検証規則を定義できない段階では、任意のImageを受け付けるloaderを公開しません。
チェックサムは破損検出用であり、この意味検証や実行権限の代用にはなりません。

buildでも各emit境界を観測できるようにし、releaseでも停止コード・出自との対応を失わないようにします。
ソース本文の同梱は別の明示オプションにできます。最適化を導入する場合は、選択したpassと変換前後の観測を独立して設計します。
manifestには入力・Cerune・形式の識別情報、経路、ターゲット、明示オプション、外部ツールと依存物を記録します。

## 依存方向と実装順序

共通frontend・IR・runtime意味論から個別のoptional emitterへ依存させません。
emitterが共通契約を参照し、CLIが利用可能な経路を組み合わせます。現行crateの分割方法やplugin ABIを先行して固定しません。

1. 本文書で責務と未確定事項を整理する。Leanは別の検証実験から開始する。
2. Native buildを実装済み。Native release初版も別変更で実装し、配布構成・直接runtime要求・出自保持を検証。
3. IR・BytecodeのImage形式、検証器、loaderを設計・実装する。
4. IR・VMのbuildを実装し、保存・再読込後の実行を比較する。releaseの詳細は完成成果物の安定後に、最適化の選択・観測設計との関係も整理して決める。最適化pass実装の完了をbuildの条件にはしない。
5. 必要な境界からoptional emitterを分離する。

全体の優先順は[ロードマップ](language-roadmap.ja.md)で管理します。Nativeのbuildは、最適化・再帰・新しい入出力・標準ライブラリ・IR/VMのImage loaderの完成を待つ必要はありません。既存exampleで開始し、入出力を追加した際はruntime依存とmanifestを更新します。

各段階にexample、異常系、観測成果物を含めます。
動的配列は現行の生成経路で対応済みです。入出力失敗などの残る差分は分類の変更だけで解決済みとはしません。

## 未確定事項

Native buildは実行ファイル・明示Clang・対象システムruntime要求で確定しました。Native releaseは対象システムruntimeを要求するディレクトリ形式です。広い配布互換性・依存物同梱、IR/VM Image形式・互換方針・CLIは別途検討します。
`build ir`等は操作を説明する仮の表記で、現行CLIへ追加済みのコマンドではありません。
