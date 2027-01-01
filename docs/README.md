# Ceruneの文書

[English](README.en.md)

作業に合わせて、次の文書から読み始めてください。

| 目的 | 最初に読む文書 |
| --- | --- |
| Cerune を導入する | [インストール、最初の実行、更新と削除](getting-started.ja.md) |
| プログラムを書く | [言語仕様](reference/language.ja.md)・[型・用途別サンプル](../examples/README.md) |
| コマンドを選ぶ | [CLI](reference/cli.ja.md) |
| アプリを作ってテストする | [カウンタの作成、読取り許可、テスト](design/project-core.ja.md) |
| 絵を描く、ボタンを動かす | [GUI の実行手順](../examples/gui/README.md)・[作品ギャラリー](../examples/gallery/README.md) |
| 開発に参加する | [期待値の決め方と経路比較](design/verification.ja.md)・[CI の担当と所要時間](design/ci.ja.md)・[開発への参加](../CONTRIBUTING.md) |
| 実験の目的と結果を読む | [実験テーマ集](idea/idea-catalog.ja.md)・[検証実験と結果](../experiments/README.md) |

## ビルド・配布

アプリの実行ファイルを作る手順と、Cerune 自体を配布する手順を案内します。

- アプリ　[実行経路と成果物](design/owned-routes.ja.md)・[実行ファイルの作成とリンク記録](design/native-build.ja.md)・[配布先の要件と SHA-256](design/native-release.ja.md)
- [コンパイラと GUI の配布ファイル・試験方法](distribution/compiler/README.md)
- [子プロセス用ランタイムのリンク・配布・試験方法](distribution/process-runtime/README.md)

## バージョン別の変更点

各版のリンクからリリースノートを読めます。

| 版 | 主な内容・検証記録 |
| --- | --- |
| [v0.13.0](distribution/v0.13.0-notes.ja.md) | ユーザーごとの導入、プロジェクトの表記設定、タプル、定数関数、保存したプログラムの配布 |
| [v0.12.0](distribution/v0.12.0-notes.ja.md) | [バイト列と UTF-8](../examples/packet_fields.ceru)、[IR・VM 命令の保存と実行](design/owned-routes.ja.md) |
| [v0.11.0](distribution/v0.11.0-notes.ja.md) | [CPU と GPU での並列計算](design/compute.ja.md)、[SSA の定数畳み込み](design/ssa-constant-folding.ja.md) |
| [v0.10.0](distribution/v0.10.0-notes.ja.md) | [CPU と GPU の画素比較](design/gpu-rendering.ja.md)、[子プロセスと TCP の非同期実行](design/async-io.ja.md) |
| [v0.9.2](distribution/v0.9.2-notes.ja.md) | ドラッグの取消、時間軸の選択、連続描画とコマごとの診断 |
| [v0.9.1](distribution/v0.9.1-notes.ja.md) | Linux・macOS の GUI、入力と描画の改善・[確認状況 #472](https://github.com/Cerune-Lang/Cerune/issues/472) |
| [v0.9.0](distribution/v0.9.0-notes.ja.md) | 描画と入力・[検証記録](distribution/v0.9.0-readiness.ja.md) |
| [v0.8.0](distribution/v0.8.0-notes.ja.md) | バイト列と C 関数・[検証記録](distribution/v0.8.0-readiness.ja.md) |
| [v0.7.0](distribution/v0.7.0-notes.ja.md) | 配列、SQLite、TCP |
| [v0.6.0](distribution/v0.6.0-notes.ja.md) | アプリの配布試験・[公開判定 #371](https://github.com/Cerune-Lang/Cerune/issues/371) |
| [v0.5.0](distribution/v0.5.0-notes.ja.md) | プロジェクト管理 |
| [v0.4.0](distribution/v0.4.0-notes.ja.md) | 登録したアプリを名前で起動 |
| [v0.3.0](distribution/v0.3.0-notes.ja.md) | 実行トレースの記録と比較 |
| [v0.2.0](distribution/v0.2.0-notes.ja.md) | [配布試験記録](distribution/release-readiness.ja.md) |

## 設計

### 全体像・開発方針

- [コンパイラ構成](design/architecture.ja.md)
- [本体のロードマップ](design/language-roadmap.ja.md)・[v1.0.0 に向けた優先順位と対応表](design/v1-readiness.ja.md)・[Issue 一覧](design/issue-triage.ja.md)
- [標準モジュールと外部関数](design/runtime-roadmap.ja.md)・[コンパイラと検証](design/compiler-roadmap.ja.md)
- [2026-10-11時点の実行経路と調査記録](design/development-status.ja.md)
- [言語名・拡張子・形式名](design/naming.ja.md)
- [本体と周辺プロジェクトの役割](design/ecosystem.ja.md)
- [利用例から進める引数と数値の読取り](design/dogfooding-inputs.ja.md)

### 言語機能・型・構文

- [関数](design/functions.ja.md)
- [型・長さを引数にする関数](design/generic-functions.ja.md)
- [関数を値として渡す](reference/language.ja.md#関数を値として渡す)
- [再帰の設計・呼出し領域](design/recursion.ja.md)
- [束縛のinfer省略](design/infer-omission.ja.md)
- [構文プロファイルでプロジェクトの表記をそろえる](design/syntax-profile.ja.md)
- [optional letとソース整形](design/formatting.ja.md)
- [コンパイル時定数](design/constants.ja.md)
- [明示的な整数読取り](design/integer-parsing.ja.md)
- [同じキーの範囲を二分探索する](design/ordered-lookup.ja.md)
- [10進文字列を f32・f64 として読む](design/float-parsing.ja.md)
- [浮動小数点演算の丸めと経路比較](design/float-rounding.ja.md)
- [丸め方と飽和](design/rounding-conversions.ja.md)
- [小数部分の切り捨て](design/truncating-conversions.ja.md)
- [u64](design/u64.ja.md)
- [文字列](design/strings.ja.md)
- [固定長配列](design/fixed-arrays.ja.md)
- [配列型の定数長](design/constant-array-lengths.ja.md)
- [配列の反復](design/array-iteration.ja.md)
- [所有する動的配列](design/owned-arrays.ja.md)
- [配列の一部を借りて関数に渡す](design/slice-parameters.ja.md)
- [名前付き積型を借りて読む](design/borrowed-records.ja.md)
- [動的文字列とデータ](design/dynamic-data.ja.md)
- [用途に合わせて型を選ぶ](design/type-choices.ja.md)
- [型に名前を付けて用途を伝える](design/type-aliases.ja.md)
- [名前付き積型](design/product-types.ja.md)
- [積型のフィールドを更新する式](design/product-updates.ja.md)
- [直和型と分岐](design/sum-types.ja.md)
- [入力の誤りを呼出し元で扱う](design/error-handling.ja.md)
- [途中で関数を抜けるときの解放順](design/scope-exit.ja.md)
- [複合値とmatch式](design/aggregate-values.ja.md)
- [モジュール・名前空間・公開範囲](design/modules.ja.md)
- [複数ソースと出自](design/source-files.ja.md)
- [コンパイル入力の上限](design/frontend-limits.ja.md)

### IR・実行器・検証

- [IR段階と変換の観測](design/ir-stages.ja.md)
- [IRの直接実行](design/ir-executor.ja.md)
- [MIRの独立実行](design/mir-executor.ja.md)
- [MIRのSSA変換（段階実装）](design/mir-ssa.ja.md)
- [LIRの観測・構造検証と直接実行の採否](design/lir-observation.ja.md)
- [VMの埋め込み実行](design/vm-embedding.ja.md)
- [AST直接実行の調査](design/ast-executor-study.ja.md)
- [配列の計算を WGSL に変換し、CPU の結果と比べる](design/compute.ja.md)
- [SSA の定数畳み込みと検証](design/ssa-constant-folding.ja.md)
- [整数と真偽値のコピー除去](design/ssa-copy-elimination.ja.md)
- [合流点を通る定数伝播と分岐の簡約](design/ssa-sccp.ja.md)
- [可観測性の契約](design/observability.ja.md)
- [観測結果の一括保存](design/observation-bundle.ja.md)
- [実行時停止の共通記録](design/runtime-diagnostics.ja.md)
- [Lean と K で短絡評価とループの進み方を確かめる](design/lean-k-verification.ja.md)
- [Lean で IR の変換とプログラムの性質を証明する](design/lean-verification.ja.md)

### コード生成・外部ホスト

- [出力経路とターゲット](design/targets.ja.md)
- [MIRからNativeへの変換](design/native-mir.ja.md)
- [ネイティブコードの観測](design/native-code.ja.md)
- [自前オブジェクトエンコーダ](design/native-encoder.ja.md)
- [Linux x86-64 で Cerune の関数を C から呼ぶ](design/native-library.ja.md)
- [Native全体の型付きProgram構築](design/native-typed-runtime.ja.md)
- [QBEのWindows対応](design/qbe-windows.ja.md)
- [WAT子プロセスhost契約とABI試験](design/wat-process-host.ja.md)
- [WATライブラリの関数公開](design/wat-library.ja.md)
- [WATライブラリのJS/TS API](design/wat-js-bindings.ja.md)
- [WATのプログラム引数host契約 v1](design/wat-arguments-host.ja.md)
- [WAT出力host契約 v1](design/wat-output-host.ja.md)
- [WATの版付き入力host](design/wat-input-host.ja.md)
- [WAT入力領域の分割・再結合の評価](design/wat-input-storage.ja.md)
- [WATの版付きファイルhost](design/wat-file-host.ja.md)
- [WAT のデータベース操作](design/wat-database-host.ja.md)
- [JS/TSからの型付き関数呼出し](design/typed-host-calls.ja.md)

### 描画と入力

- [描画命令、入力イベント、設定保存と再生](design/gui.ja.md)
- [Waves の個別送信と一括送信を比較する](design/waves-measurements.ja.md)

### 標準モジュール・外部接続

- [標準入出力：実行・制御・観測（設計）](design/standard-io.ja.md)
- [CLI・生成C・LLVM・QBEの実stdin接続](design/stdin-connections.ja.md)
- [上限付きUTF-8行入力](design/line-input.ja.md)
- [標準ライブラリの使い方と追加の基準](design/standard-library.ja.md) · [仮想標準モジュールと出自](design/standard-modules.ja.md)
- [辞書と集合](design/collection-map-set.ja.md) · [ハッシュ表とキーの照合](design/collection-hash.ja.md)
- [限定的なファイル入出力](design/file-io.ja.md)
- [SQLite の接続とトランザクション](design/sqlite.ja.md)
- [TCP の接続・待受け・送受信](design/tcp-client.ja.md)
- [TLS 接続と HTTPS GET](design/secure-clients.ja.md)
- [C 関数の登録](design/c-ffi.ja.md)・[バイト列の受け渡しと解放](design/c-ffi-bytes.ja.md)
- [行入力の保持容量とメモリ上限](design/input-memory.ja.md)
- [完成した入力行の余剰容量を減らす](design/input-compaction.ja.md)
- [子プロセス実行（共通runtime・4実行器）](design/subprocesses.ja.md)
- [子プロセスのCLI設定](design/subprocess-cli.ja.md)
- [子プロセスの共通IRと4実行器](design/subprocess-execution.ja.md)
- [生成経路の子プロセス接続とABI](design/subprocess-generated.ja.md)
- [子プロセスの公開データ型](design/subprocess-values.ja.md)
- [子プロセスの進行中転送と取消し](design/subprocess-transfers.ja.md)
- [子プロセス結果の起動前予約](design/subprocess-storage.ja.md)
- [子プロセスの実OS接続](design/subprocess-os.ja.md)
- [Linux子プロセスBackend](design/subprocess-linux.ja.md)
- [Windows子プロセスBackend](design/subprocess-windows.ja.md)
- [生成Cの子プロセス接続](design/subprocess-c.ja.md)
- [生成LLVMの子プロセス接続](design/subprocess-llvm.ja.md)
- [生成QBEの子プロセス接続](design/subprocess-qbe.ja.md)
- [Nativeの子プロセス実行](design/subprocess-native.ja.md)

## 文書の確認

リポジトリ直下で次を実行します。CIでも同じ検査を行います。

```sh
node scripts/check-docs.cjs
node --test scripts/check-docs.test.cjs
```

Git管理対象と未追跡・非除外ファイルのMarkdownについて、リンク先のファイル／ディレクトリ、旧Cerune URL、日英ペアを確認します。公開ガイドは `.ja.md`／`.en.md`、READMEは `README.md`／`README.en.md` に揃えます。行動規範、貢献方法、セキュリティ、アクセシビリティの4文書は、ルートの日本語版と `translations/` の英語版を照合します。

検査は本文のインラインリンク・画像・参照リンク定義を対象とし、コード例は除外します。外部URLの到達性、見出しアンカー、日英の内容一致、実装状況の正しさは人が確認します。構文全体を解析するMarkdown検証器ではありません。
