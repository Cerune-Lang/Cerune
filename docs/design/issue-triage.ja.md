# Issue 一覧と次の作業（2026-12-13）

[English](issue-triage.en.md) · [ロードマップ](language-roadmap.ja.md) · [現在の一覧](https://github.com/Cerune-Lang/Cerune/issues?q=is%3Aissue+is%3Aopen)

[v0.9.1 の進捗表](https://github.com/Cerune-Lang/Cerune/issues/472)で各 OS の試験と公開準備を追います。下表には同日時点の未完了 37 件を 1 回ずつ掲載しています。[#337](https://github.com/Cerune-Lang/Cerune/issues/337)・[#371](https://github.com/Cerune-Lang/Cerune/issues/371)・[Repolarium の初期検証 #456](https://github.com/Cerune-Lang/Cerune/issues/456) は完了しました。

| Issue | 状況 | 更新案 |
| --- | --- | --- |
| [#472](https://github.com/Cerune-Lang/Cerune/issues/472) | v0.9.1 全体 | [計画](language-roadmap.ja.md)に沿って、最初に Linux の対話表示を試す。完了した項目には PR と試験結果を添える。 |
| [#469](https://github.com/Cerune-Lang/Cerune/issues/469) | 実行器の描画性能 | [#470](https://github.com/Cerune-Lang/Cerune/pull/470) で作例ごとの所要時間を CI に記録。次に HIR・MIR・SSA・VM で数値の整形と配列操作を測る。 |
| [#338](https://github.com/Cerune-Lang/Cerune/issues/338) [#339](https://github.com/Cerune-Lang/Cerune/issues/339) [#340](https://github.com/Cerune-Lang/Cerune/issues/340) | 一部実装。プロジェクト、テスト、CLI | 依存固定・権限・テスト行列・配布計画の例を各親 Issue にリンクする。検出規則と外部ツール向けの出力を残件にする。 |
| [#341](https://github.com/Cerune-Lang/Cerune/issues/341) [#342](https://github.com/Cerune-Lang/Cerune/issues/342) | 一部実装。標準 API と失敗 | Option・Result・attempt の範囲を記載。各操作で、失敗後に続行できる条件と残る更新を表にする。 |
| [#89](https://github.com/Cerune-Lang/Cerune/issues/89) [#173](https://github.com/Cerune-Lang/Cerune/issues/173) | 更新候補。入出力と実例 | 引数・数値読取り・ファイル・子プロセス・DB・TCP の実装記録へ更新。固定 seed から生成、保存、実行、比較まで試し、不足があれば個別化する。 |
| [#243](https://github.com/Cerune-Lang/Cerune/issues/243) | 完了範囲を再確認。バイナリ入出力 | [ELF 読書き試験](file-io.ja.md)は実装済み。Symnexa の実行ファイル比較と LiseOS 起動の記録を照合し、本体に残る項目を確認してから閉じる。 |
| [#104](https://github.com/Cerune-Lang/Cerune/issues/104) [#118](https://github.com/Cerune-Lang/Cerune/issues/118) [#153](https://github.com/Cerune-Lang/Cerune/issues/153) | 継続。外部操作と記録 | 経路ごとの DB・通信相手を手本に試験を隔離。記録の秘密値、公開ファイル、読込み量、生成 C の検査を追う。 |
| [#161](https://github.com/Cerune-Lang/Cerune/issues/161) [#258](https://github.com/Cerune-Lang/Cerune/issues/258) | 一部実装。Web と Native | WAT の i32/f64 公開を起点に、追加型・CLI・Tarot の再現例を個別に検証する。 |
| [#254](https://github.com/Cerune-Lang/Cerune/issues/254) [#255](https://github.com/Cerune-Lang/Cerune/issues/255) [#256](https://github.com/Cerune-Lang/Cerune/issues/256) [#257](https://github.com/Cerune-Lang/Cerune/issues/257) | GUI の調査 | #254 はイベント順、#255 は言語機能、#256 は表示方法、#257 は OS ごとの実装を扱う。[実装済みの入力と再生](gui.ja.md)を基に、通知の取消と終了時の扱いを検討する。 |
| [#88](https://github.com/Cerune-Lang/Cerune/issues/88) [#105](https://github.com/Cerune-Lang/Cerune/issues/105) [#198](https://github.com/Cerune-Lang/Cerune/issues/198) [#306](https://github.com/Cerune-Lang/Cerune/issues/306) | 提案。演算と構文 | 検査付き演算を基準に wrapping の用途を確認。通常の infer 省略と else if は実装済み。配列反復、条件式、コメント、波括弧は独立に構文・fmt・出自を検討する。 |
| [#60](https://github.com/Cerune-Lang/Cerune/issues/60) [#94](https://github.com/Cerune-Lang/Cerune/issues/94) | 一部実装。変換の観測 | SSA・LIR の観測例をリンクし、最適化前後の対応と保存対象を追う。 |
| [#103](https://github.com/Cerune-Lang/Cerune/issues/103) [#133](https://github.com/Cerune-Lang/Cerune/issues/133) [#268](https://github.com/Cerune-Lang/Cerune/issues/268) | 継続。実装と測定 | check と実行の判定を照合する。配列・文字列と SSA の処理時間、使用メモリを測ってから重複箇所を直す。 |
| [#81](https://github.com/Cerune-Lang/Cerune/issues/81) | 一部実装。成果物 | Native の実行ファイルと配布記録は利用可能。保存 IR・VM の検査と互換性を追う。 |
| [#92](https://github.com/Cerune-Lang/Cerune/issues/92) | 上流確認。QBE | [Windows の引数制約](qbe-windows.ja.md)を最小例で再検証する。上流版と対象コミットを記録して判断する。 |
| [#131](https://github.com/Cerune-Lang/Cerune/issues/131) | 調査。差分試験 | Parallax の独立した期待値を残し、型付き生成と不一致例の縮小を試す。 |
| [#235](https://github.com/Cerune-Lang/Cerune/issues/235) [#249](https://github.com/Cerune-Lang/Cerune/issues/249) | 研究。セルフホスト | Rust 版からの再生成と、PR ごとに照合する経路の選び方を試す。 |
| [#284](https://github.com/Cerune-Lang/Cerune/issues/284) [#244](https://github.com/Cerune-Lang/Cerune/issues/244) | 設計。CPU と OS | RV64 は Sashimi の符号化が先。LiseOS の I/O は対象機器、許可と観測方法から決める。 |
| [#93](https://github.com/Cerune-Lang/Cerune/issues/93) [#325](https://github.com/Cerune-Lang/Cerune/issues/325) | 研究。回路とリンク前の変換 | 回路には CPU の参照結果、Object の変換には元の命令と出自を用意し、個別に比較する。 |

## 今後の検討項目

1. [既存の FFI 試験](runtime-roadmap.ja.md)を基に、v0.10.0 で通知登録・再入・取消後の到着・終了順を検証する。実サービスへの送信は一度に限り、他経路では記録を再生する。
2. **Linux 配布版の必要な glibc を記録する試験**。x64・ARM64 の配布ファイルが参照する版を記録し、サポート対象として合意した環境で起動する。

## 関連プロジェクトの参照先

- [Sashimi#11](https://github.com/Cerune-Lang/Sashimi/issues/11) は RV64I と ELF、[Sashimi#2](https://github.com/Cerune-Lang/Sashimi/issues/2) は Cerune への移植。命令ごとのバイト照合を共有する。
- [Nerune#1](https://github.com/Cerune-Lang/Nerune/issues/1) はモデルの編集、[Nerune#2](https://github.com/Cerune-Lang/Nerune/issues/2) は操作列の差分検証、[Nerune#3](https://github.com/Cerune-Lang/Nerune/issues/3) はモデルの機能追加に使う容量の研究。Nerune 側で実験条件と反例を記録する。
- [stelle#17](https://github.com/Cerune-Lang/stelle/issues/17) は画像素材。ゲーム側で管理する。
