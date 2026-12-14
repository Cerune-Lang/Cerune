# v1.0.0 に向けて何を確かめるか

[English](v1-readiness.en.md) · [親 Issue #498](https://github.com/Cerune-Lang/Cerune/issues/498) · [作業一覧](issue-triage.ja.md) · [ロードマップ](language-roadmap.ja.md)

2026-12-14 時点の案です。[v0.11.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0) と調査時の master は [c990908c](https://github.com/Cerune-Lang/Cerune/commit/c990908ca41e5ac36dc3c7b22b0d602f7f4548e0) で一致し、未統合 PR は 0 件でした。[v0.10.0 からの変更](https://github.com/Cerune-Lang/Cerune/compare/v0.10.0...v0.11.0)には [SSA の定数畳み込み #497](https://github.com/Cerune-Lang/Cerune/pull/497) と [並列計算 #499](https://github.com/Cerune-Lang/Cerune/pull/499) が入っています。

**v1.0.0 の判断は保留です。** 例えば、非同期で Git を照会するアプリは `run` で動きますが、現在の `build native` は非同期操作を検出すると生成を止めます。利用者が選べる配布方法、対応する API、更新後も動く例をそろえてから、どこまで互換性を約束するか決めます。

## 着手順

```text
型と失敗の規則 → 実用的な標準 API → 実アプリのテスト・配布 → 旧版からの移行試験
    ↑                    ↑                      ↑
性能の基準値 → コンパイルと実行の改善 → 同じ入力で出力・停止・負荷を再測定
```

| 順序 | 最初の作業 | 次へ進む目安 |
| --- | --- | --- |
| 1. v0.12.0 の候補 | ユーザー定義の `type` で型引数を明示する書き方を試す。並行して [#268 の計測と SSA の検査](compiler-roadmap.ja.md)を進める。 | 二つのモジュールで同じ `Pair<T>` を受け渡す。コピー後の更新、型違いの位置、型を具体化した命令を追える。 |
| 2. 標準 API | #341・#342 で失敗の返し方を決める。Repolarium の Git レコードと Symnexa の ELF を使い、検索・切出し・整形の重複を調べる。 | 空入力、NUL、途中で切れたデータ、容量上限を試し、読んだ量・残る値・再試行の可否を説明できる。 |
| 3. 実行環境と配布 | #338〜#340 で実アプリを登録し、依存を固定する。非同期・FFI を使う場合に必要な権限と配布方法を選ぶ。 | 新しい作業場所で編集、診断、テスト、ビルド、展開、実行を再現し、許可不足や未対応操作を起動前に判別できる。 |
| 4. 安定化 | 旧版のソース、設定、観測記録、配布物を使う試験を継続する。 | 下の判定表に対象版と結果を記入し、未解決の必須項目を 0 件にする。 |

段階ごとに必要な版数を見直します。型を省いた呼出しは明示指定した関数と同じ実装を使うことを確かめます。既存のアプリでの計測と回帰試験は最初から続けます。

## 実装状況と優先度の案

「必須」は v1.0.0 で保証したい振る舞い、「目標」は実例を基に採否を決める追加機能、「研究」は独立に検証する課題です。右端に次の確認作業を示します。

| 分野 | v0.11.0 の機能と公開後の実装 | 優先度 | 確認作業と担当候補 |
| --- | --- | --- | --- |
| 型・所有 | [型引数付き関数](generic-functions.ja.md)と [enum](sum-types.ja.md)、[読取り専用の引数](slice-parameters.ja.md)、[再帰呼出し](recursion.ja.md)は実装済み | 必須 | 評価順、コピー、借用終了後の値、呼出し深さ、容量不足を照合する。 |
| 型引数の拡張 | v0.11.0 公開後に [`type Pair<T>`](../../examples/generic_pairs.ceru) と、[引数から型と長さを求める呼出し](../../examples/generic_inference.ceru)に対応。 | 目標・優先 | [数値の型制約](../../examples/generic_constraints.ceru)を実装。次は関数を値として渡す書き方を検証する。 |
| 抽象化と記法 | trait・型制約、関数値、入れ子パターン、再帰的な値型は未実装。`match` はガードと網羅性検査に対応。 | 目標 | コレクションの比較関数、コールバックの寿命、再帰値の格納と解放を検討。記法は #105・#198・#306。 |
| 演算と失敗 | 検査付き整数演算、`Option`・`Result`、[対応する式の attempt](runtime-diagnostics.ja.md) は実装済み | 必須 | #341 で停止、呼出し側に返せる失敗、途中までの更新を例示。v0.11.0 以降の変更で [明示的な加減乗算](../../examples/wrapping.ceru) に対応。[型を書いた宣言の末尾の `?`](error-handling.ja.md) で `Err` や `None` を呼出し元に返せる。 |
| 標準ライブラリ | [v0.11.0 は 26 モジュール、開発版は 32 モジュール](runtime-roadmap.ja.md)。文字列・バイト列、数値読取り、ファイル入出力などを提供。 | 必須 | #342 で公開する関数ごとに型・上限・失敗・対応経路・変更時の移行例を記録する。 |
| 追加ライブラリ | [集計・数値計算・時刻・疑似乱数・パス操作](standard-modules.ja.md)に対応。`std:test` で真偽・等値・不等・誤差を検査できる。汎用の辞書・集合は検討中。 | 目標 | 数値整形・エンコーディングも含めて複数の利用例を集める。時刻と乱数は入力を固定して再生。JSON は外部パッケージ案と比較。 |
| 外部操作 | 同期 I/O は下表の範囲で実装。[非同期](async-io.ja.md)は子プロセスと TCP 各 1 件。[FFI](c-ffi.ja.md) はファイル指定。 | 必須 | 対応を公表する操作で許可、時間切れ、部分送信、取消後の回収を検査。#89・#104・#153。 |
| 接続先の拡張 | [TLS 接続と HTTPS GET](secure-clients.ja.md) を実装。外部からの通知・再入、非同期の生成先拡大は検討段階 | 目標 | 証明書の検査、登録解除後の通知、終了順と必要なランタイムを実例で確認。 |
| 最適化と観測 | 下表の SSA 変換 4 種から 1 つを指定。[変換前後を保存](observation-bundle.ja.md)できる。 | 必須 | #60・#94・#131 で入力、変換理由、出自と反例を保存。新しい変換の採用には[速度とメモリの比較](compiler-roadmap.ja.md)も使う。 |
| GUI・描画 | [入力と再生](gui-interaction.ja.md)、[CPU/GPU 比較](gpu-rendering.ja.md)を実装。実機確認は一部。 | 目標 | #472 の IME、倍率の異なる画面、Retina、WSLg を実機で試す。安定対象に選ぶ操作には回帰試験を付ける。 |
| 開発と配布 | [CPS](project-core.ja.md) の依存固定、テスト、[Native ビルド](native-build.ja.md)と配布は実装済み | 必須 | #338〜#340・#81。旧プロジェクトを読み込み、依存の変更、権限不足、破損した配布物を検出する。 |
| 保存形式とツール | [IR・VM の保存と実行](owned-routes.ja.md)は単一ファイルのスカラー計算を実装。 | 目標 | 命令の参照先と型を検査。Tint*・VS Code で編集後の位置を照合し、LSP、DAP、REPL を個別に判断。 |
| 並列計算 | [CPU 並列実行と WGSL](compute.ja.md)は対象を限定して実装。Metal 実機は未確認。 | 目標 | Nerune・Quantelia で数値誤差、最初の失敗、準備と転送を含む時間を測る。 |
| 長期研究 | [個別の実験と提案](compiler-roadmap.ja.md) | 研究 | Ouroboros、RISC-V・FPGA、JIT、独自 GPU 接続、学習型最適化、Lean・K、ニューラルネットワーク向け生成。反例は本体の試験に戻す。 |

## 操作ごとの対応表

○ は記載した操作を実装済み、診 は生成時に位置付きで拒否、― はその変換を通らない経路です。C・LLVM・QBE は外部ツール、WAT はホストを使います。

| 操作 | HIR | MIR | SSA | VM | C | LLVM | QBE | WAT | Native | 条件・確認先 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| [行入力](standard-modules.ja.md)・[ファイル](file-io.ja.md) | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | 行の上限、ファイル用の許可ディレクトリ、[標準入力の試験](../../tests/standard_input.rs) |
| [同期の子プロセス](subprocess-execution.ja.md)・[TCP](tcp-client.ja.md)・[SQLite](sqlite.ja.md) | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | 接続先を明示。生成先に応じたランタイムのリンクまたはホストが必要。 |
| [TLS 接続と HTTPS GET](secure-clients.ja.md) | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | 同期。各ホストで `tls` を有効にして[ローカルで照合](../../tests/tcp_client/tls.rs)。 |
| [非同期の子プロセス・TCP 送受信](async-io.ja.md) | ○ | ○ | ○ | ○ | 診 | 診 | 診 | 診 | 診 | [取消と回収の試験](../../tests/tcp_client/tasks.rs)。接続と切断は同期。 |
| [登録した C 関数](c-ffi.ja.md) | ○ | ○ | ○ | ○ | 診 | 診 | 診 | 診 | 診 | [型と登録の試験](../../tests/modules/ffi.rs)。[生成時の検査](../../src/codegen/support.rs)・[Native の検査](../../src/codegen/x86_64/lower.rs)。 |
| [SSA の定数畳み込み](../../tests/ssa_cli/fold.rs) | ― | ― | ○ | ― | ― | ― | ― | ― | ○ | `--ssa --pass ssa-const-fold-v1` で指定。[Native 試験](../../tests/ssa_native.rs)。 |
| [整数と真偽値のコピー除去](ssa-copy-elimination.ja.md) | ― | ― | ○ | ― | ― | ― | ― | ― | ○ | `--ssa --pass ssa-copy-elim-v1`。[並列計算](compute.ja.md) でも指定可能。 |
| [合流点を通る定数伝播と分岐の簡約](ssa-sccp.ja.md) | ― | ― | ○ | ― | ― | ― | ― | ― | ○ | `--ssa --pass ssa-sccp-v1`。[回帰試験](../../tests/ssa_cli/sccp.rs) |
| [ループの前に移せる計算](ssa-licm.ja.md) | ― | ― | ○ | ― | ― | ― | ― | ― | ○ | `--ssa --pass ssa-licm-v1`。[回帰試験](../../tests/ssa_cli/licm.rs) |

- **配布と OS**　[次回の配布対象](../distribution/compiler/README.md)は Windows x64、Linux x64・ARM64、macOS Apple Silicon。[v0.11.0 の試験](https://github.com/Cerune-Lang/Cerune/actions/runs/49169383107)には Intel Mac も含まれます。Native と子プロセス用ランタイムの検証対象は Windows x64 MSVC・Linux x86-64 GNU。[QBE の Windows 制限](qbe-windows.ja.md)を確認してください。
- **描画と計算**　GUI ホストは描画命令とイベントを扱います。`compute` は選んだ関数の SSA から各要素を計算します。呼出し、ループ、I/O は対象外で、`f32` は CPU または比較で使用します。[計算試験](../../tests/compute.rs)と機器別の記録を参照してください。

### 配布先を選ぶときに分かること

v0.11.0 で [TCP](../../examples/network/async_echo.ceru)、[子プロセス](../../examples/process_execution/async_registered.ceru)、[静的な C 関数](../../examples/ffi/hypot.ceru)、[動的な呼出し](../../examples/ffi/dynamic.ceru) の 4 例はすべて `check` を通りました。各例を `emit-c`、`emit-llvm`、`emit-qbe`、`emit-wat`、`emit-asm` に渡すと、20 件すべてで未対応の操作と位置が報告されました。WAT 以外の対象は `x86_64-pc-windows-msvc` です。

v0.11.0 では TCP の診断位置が `std:net::tcp::task:5:12` でした。開発版では [同じ例の10行目](async-io.ja.md)にある `jobs::wait` を示します。静的な C 関数と `std:ffi` でも呼出し位置を[生成前に検査](../../tests/modules/executor_sites.rs)します。配布計画の表示では設定ファイルだけを読みます。

## リリース判定に残す記録

1. **仕様と互換性**　安定対象の言語機能・標準 API・CLI・成果物形式ごとに、契約版、対象 OS、廃止の予告方法、旧版からの移行例を日英で公開する。
2. **実装と試験**　操作ごとにコミット、実行例、独立に求めた期待値、試験結果を対応表からたどれるようにする。正常時、上限の前後、異常時の停止理由・位置・先行出力、観測の有無を照合する。
3. **権限と安全性**　比較には経路ごとに隔離したデータか記録の再生を使う。実サービスへの書込みは 1 回に限る。取消後の回収、秘密値を含む記録の扱い、入力上限を検査する。
4. **実用例**　複数のアプリで編集から展開後の実行まで確認する。例えば stelle の操作順、Repolarium の照会取消、Symnexa の不正な入力を再現し、不一致の最小例を本体に残す。
5. **候補と配布物**　対象コミットごとに [CI](https://github.com/Cerune-Lang/Cerune/actions/runs/49166522372)・[CodeQL](https://github.com/Cerune-Lang/Cerune/actions/runs/49166522068)・配布試験を確認する。検証した候補と公開物の一覧・SHA-256 を照合し、残件と担当 Issue を公開判断に添える。

この表は初回の調査です。各リリース候補で [#498](https://github.com/Cerune-Lang/Cerune/issues/498) から対象コミットと表の差分をたどれるようにし、未確認の操作と必須項目を見直します。
