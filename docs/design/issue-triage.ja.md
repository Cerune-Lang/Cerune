# Issue 一覧と次の作業（2026-12-14）

[English](issue-triage.en.md) · [ロードマップ](language-roadmap.ja.md) · [現在の一覧](https://github.com/Cerune-Lang/Cerune/issues?q=is%3Aissue+is%3Aopen)

[v1.0.0 の優先順位と経路別の対応表](v1-readiness.ja.md)を基に、未完了 38 件を下表に 1 回ずつ掲載します。先に着手する項目、実アプリで確かめる項目、研究を順に並べています。

| Issue | 状況 | 更新案 |
| --- | --- | --- |
| [#498](https://github.com/Cerune-Lang/Cerune/issues/498) | v1.0.0 の親 Issue | 版ごとに対応表を更新し、互換性を約束する操作、未確認の環境、公開前に解消する問題を明記する。 |
| [#103](https://github.com/Cerune-Lang/Cerune/issues/103) [#133](https://github.com/Cerune-Lang/Cerune/issues/133) [#268](https://github.com/Cerune-Lang/Cerune/issues/268) | 実装と測定 | [型検査の計測](compiler-roadmap.ja.md)で 2,000 件の宣言に差が出た。変数表の全件コピーを解消。次に SSA 作成時のメモリと配列・文字列の費用を測る。check と実行の判定も照合する。 |
| [#60](https://github.com/Cerune-Lang/Cerune/issues/60) [#94](https://github.com/Cerune-Lang/Cerune/issues/94) | 変換の観測 | [定数畳み込み](ssa-constant-folding.ja.md)と観測形式 v5 は公開済み。コピー除去、定数伝播、分岐の簡約で変更・削除した命令を元の式まで追う。 |
| [#131](https://github.com/Cerune-Lang/Cerune/issues/131) | 調査。差分試験 | Parallax の独立した期待値を残し、型付き生成と不一致例の縮小を試す。 |
| [#469](https://github.com/Cerune-Lang/Cerune/issues/469) | 実行器の描画性能 | [作例ごとの CI 計測](https://github.com/Cerune-Lang/Cerune/pull/470)と [Waves の改善](waves-measurements.ja.md)は完了。個別送信より遅い原因を数値整形、配列更新、UTF-8 検査、書込みの順に測る。 |
| [#341](https://github.com/Cerune-Lang/Cerune/issues/341) [#342](https://github.com/Cerune-Lang/Cerune/issues/342) | 一部実装。標準 API と失敗 | Option・Result・attempt の範囲を記載。各操作で、失敗後に続行できる条件と残る更新を表にする。 |
| [#338](https://github.com/Cerune-Lang/Cerune/issues/338) [#339](https://github.com/Cerune-Lang/Cerune/issues/339) [#340](https://github.com/Cerune-Lang/Cerune/issues/340) | 一部実装。プロジェクト、テスト、CLI | 依存固定・権限・テスト行列・配布計画の例を各親 Issue にリンクする。検出規則と外部ツール向けの出力を残件にする。 |
| [#104](https://github.com/Cerune-Lang/Cerune/issues/104) [#118](https://github.com/Cerune-Lang/Cerune/issues/118) [#153](https://github.com/Cerune-Lang/Cerune/issues/153) | 継続。外部操作と記録 | 経路ごとの DB・通信相手を手本に試験を隔離。記録の秘密値、公開ファイル、読込み量、生成 C の検査を追う。 |
| [#81](https://github.com/Cerune-Lang/Cerune/issues/81) | 一部実装。成果物 | Native の実行ファイルと配布記録は利用可能。保存 IR・VM の検査と互換性を追う。 |
| [#89](https://github.com/Cerune-Lang/Cerune/issues/89) [#173](https://github.com/Cerune-Lang/Cerune/issues/173) | 更新候補。入出力と実例 | 引数・数値読取り・ファイル・子プロセス・DB・TCP の実装記録へ更新。固定 seed から生成、保存、実行、比較まで試し、不足があれば個別化する。 |
| [#243](https://github.com/Cerune-Lang/Cerune/issues/243) | 完了範囲を再確認。バイナリ入出力 | [ELF 読書き試験](file-io.ja.md)を要件と照合し、言語側の不足が解消したら閉じる。リンカと OS の起動は各プロジェクトで追う。 |
| [#472](https://github.com/Cerune-Lang/Cerune/issues/472) | v0.9.1 公開済み | [項目 4 の実機確認](language-roadmap.ja.md)が残る。IME の候補選択、複数画面、Retina、WSLg の結果を記録する。 |
| [#254](https://github.com/Cerune-Lang/Cerune/issues/254) [#255](https://github.com/Cerune-Lang/Cerune/issues/255) [#256](https://github.com/Cerune-Lang/Cerune/issues/256) [#257](https://github.com/Cerune-Lang/Cerune/issues/257) | GUI の調査 | #254 はイベント順、#255 は言語機能、#256 は表示方法、#257 は OS ごとの実装を扱う。[実装済みの入力と再生](gui.ja.md)を基に、通知の取消と終了時の扱いを検討する。 |
| [#161](https://github.com/Cerune-Lang/Cerune/issues/161) [#258](https://github.com/Cerune-Lang/Cerune/issues/258) | 一部実装。Web と Native | WAT の i32/f64 公開を起点に、追加型・CLI・Tarot の再現例を個別に検証する。 |
| [#88](https://github.com/Cerune-Lang/Cerune/issues/88) [#105](https://github.com/Cerune-Lang/Cerune/issues/105) [#198](https://github.com/Cerune-Lang/Cerune/issues/198) [#306](https://github.com/Cerune-Lang/Cerune/issues/306) | 提案。演算と構文 | [加減乗算の wrapping](../../examples/wrapping.ceru) に対応。飽和演算と繰上がりを返す関数は検討中。通常の infer 省略と else if は実装済み。配列反復、条件式、コメント、波括弧は独立に構文・fmt・出自を検討する。 |
| [#92](https://github.com/Cerune-Lang/Cerune/issues/92) | 上流確認。QBE | [Windows の引数制約](qbe-windows.ja.md)を最小例で再検証する。上流版と対象コミットを記録して判断する。 |
| [#235](https://github.com/Cerune-Lang/Cerune/issues/235) [#249](https://github.com/Cerune-Lang/Cerune/issues/249) | 研究。セルフホスト | Rust 版からの再生成と、PR ごとに照合する経路の選び方を試す。 |
| [#284](https://github.com/Cerune-Lang/Cerune/issues/284) [#244](https://github.com/Cerune-Lang/Cerune/issues/244) | 設計。CPU と OS | RV64 は Sashimi の符号化が先。LiseOS の I/O は対象機器、許可と観測方法から決める。 |
| [#93](https://github.com/Cerune-Lang/Cerune/issues/93) [#325](https://github.com/Cerune-Lang/Cerune/issues/325) | 研究。回路とリンク前の変換 | 回路には CPU の参照結果、Object の変換には元の命令と出自を用意し、個別に比較する。 |

[#337](https://github.com/Cerune-Lang/Cerune/issues/337)・[#371](https://github.com/Cerune-Lang/Cerune/issues/371)・[Repolarium の初期検証 #456](https://github.com/Cerune-Lang/Cerune/issues/456) は完了しました。

## 新しい Issue の候補

- **関数に渡せる型の指定**では、[型や配列長の推論](generic-functions.ja.md)で得た型を、明示した型と同じ規則で検査する。
- [v0.11.0 の移行試験](../distribution/compiler/README.md)に続き、旧設定を変更する必要がある項目の変換例を追加する。

最適化は #94、処理時間の調査は #268・#469 から始めます。実装単位が決まったら元の Issue に検証例と差分をひも付けます。

## 今後の検討項目

1. [既存の FFI 試験](runtime-roadmap.ja.md)を基に、通知登録・再入・取消後の到着・終了順を検証する。実サービスへの送信は一度に限り、他経路では記録を再生する。
2. [Linux 配布試験](../distribution/compiler/README.md)が記録する glibc の参照と実行環境を確認し、追加で試す OS を選ぶ。

## 関連プロジェクトの参照先

- [Sashimi#11](https://github.com/Cerune-Lang/Sashimi/issues/11) は RV64I と ELF、[Sashimi#2](https://github.com/Cerune-Lang/Sashimi/issues/2) は Cerune への移植。命令ごとのバイト照合を共有する。
- [Nerune#1](https://github.com/Cerune-Lang/Nerune/issues/1) はモデルの編集、[Nerune#2](https://github.com/Cerune-Lang/Nerune/issues/2) は操作列の差分検証、[Nerune#3](https://github.com/Cerune-Lang/Nerune/issues/3) はモデルの機能追加に使う容量の研究。Nerune 側で実験条件と反例を記録する。
- [stelle#17](https://github.com/Cerune-Lang/stelle/issues/17) は画像素材。ゲーム側で管理する。
