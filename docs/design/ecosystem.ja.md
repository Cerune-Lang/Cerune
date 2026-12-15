# Cerune と周辺プロジェクト

[English](ecosystem.en.md) · [本体のロードマップ](language-roadmap.ja.md) · [Issue 整理案](issue-triage.ja.md)

2026-12-15 に [Organization](https://github.com/Cerune-Lang) の公開リポジトリ 19 件を確認しました。表は各プロジェクトの用途と、Cerune を更新したときに試せる例です。

| リポジトリ | 用途と確認例 |
| --- | --- |
| [Cerune](https://github.com/Cerune-Lang/Cerune) | 言語仕様、IR、実行器、生成コード、標準モジュール、配布。各アプリで試した版を記録する。 |
| [setup-cerune](https://github.com/Cerune-Lang/setup-cerune) | GitHub Actions で公開キットを入手し、SHA-256 と版を確かめる。[導入時間](ci.ja.md) |
| [Paletta](https://github.com/Cerune-Lang/Paletta) | 計画に登録した作例を HIR・MIR・SSA・VM で実行し、期待値と4経路の結果を照合する。 |
| [Luve](https://github.com/Cerune-Lang/Luve) | MCP クライアントで手元の仕様書を引き、Paletta の作例を名前で選ぶ。[実行例と制限](dogfooding-inputs.ja.md) |
| [Repolarium](https://github.com/Cerune-Lang/Repolarium) | 複数リポジトリの Git 状態を読む。Git CLI と libgit2 の結果、失敗、解放を照合する。[起動時の HEAD と CI が確認したコミット](https://github.com/Cerune-Lang/Repolarium/blob/ad7cc4d87604bc5b52e2a267aa4dc48aa1c0878e/docs/ci.md)も比べる。 |
| [Sashimi](https://github.com/Cerune-Lang/Sashimi) | 型付きの x86-64 命令から ASM・ELF64・COFF を生成。出自ごとに命令とバイト範囲を照合する。 |
| [Symnexa](https://github.com/Cerune-Lang/Symnexa) | Rust の実験用 ELF64 リンカ。Cerune で再配置を 1 件適用する例を Rust と照合する。 |
| [LiseOS](https://github.com/Cerune-Lang/LiseOS) | 通常のリンクは ld.lld。Symnexa の試験で x86-64 カーネルの起動を比較する。 |
| [Cisa](https://github.com/Cerune-Lang/Cisa) | Cerune 製仮想 CPU。32 ビット固定長命令からメモリ、スタック、I/O の例を得る。 |
| [Tint-St](https://github.com/Cerune-Lang/Tint-St) | Tint* はデスクトップの CLI とブラウザの Wasm を使う。画面から変換結果と診断をたどる。 |
| [Cerune-vscode](https://github.com/Cerune-Lang/Cerune-vscode) | 構文色分けとスニペット。文法や整形を変更したときの編集例を確認する。 |
| [Tarot](https://github.com/Cerune-Lang/Tarot) | Web の Wasm と Windows アプリ。UI と Cerune の呼出し、入力と表示を比較する。 |
| [stelle](https://github.com/Cerune-Lang/stelle) | 対話式 RPG とブラウザのプレビュー。同じ操作列でゲームの状態を確認する。 |
| [Quantelia](https://github.com/Cerune-Lang/Quantelia) | f32・f64 の配列と shape による Tensor、形状検査と数値演算。値・誤差と失敗例を残す。 |
| [Nerune](https://github.com/Cerune-Lang/Nerune) | Cerune の機械学習ライブラリと、プログラム・中間表現・ネットワークの相互変換の研究。 |
| [Parallax](https://github.com/Cerune-Lang/Parallax) | 固定 seed から生成した例の出力・終了状態・停止理由を比較する。 |
| [Fracta](https://github.com/Cerune-Lang/Fracta) | 検査付き演算や添字で停止する小さな例を保存し、期待した位置と理由を再確認する。 |
| [website](https://github.com/Cerune-Lang/website) | 利用者向けの解説。例の対象版とコマンドを公開版で照合する。 |
| [.github](https://github.com/Cerune-Lang/.github) | Organization の案内。各プロジェクトの入口を更新する。 |

## v0.9.1 でアプリを使って確かめること

[Repolarium の画面](https://github.com/Cerune-Lang/Repolarium/blob/main/docs/board.md)では実際の Git 操作をテスト用の作業ツリーで試します。[6つの描画実験](../../experiments/gui/README.md)は、各プロジェクトのコードやデータを小さな画面で試すところまで進んでいます。

| 使う例 | 次に確かめること |
| --- | --- |
| Repolarium | 長い差分を検索し、表示倍率を変えても選択行を追えるか。閉じて再度開くとテーマが戻るか。 |
| stelle・Tarot | 同じキー入力と時刻を再生したとき、移動先とアニメーションの順序が一致するか。 |
| Nerune Studio・Tint*・Cisa | 選んだ点や命令から、数値、ソース位置、実行時の状態をたどれるか。 |
| LiseOS | OS に依存しない描画処理で、行の間隔が異なる画素バッファに同じ図を描けるか。 |
| Whitebase | 同じ入力とビルド条件で、経路ごとの計算時間、転送量、最大メモリを比較できるか。 |

## Nerune の研究記録

[Nerune の研究概要](https://github.com/Cerune-Lang/Nerune/blob/main/docs/research-overview.ja.md)では、Rust の双方向コンパイラと Studio、Python・NumPy による監査、PyTorch の学習実験、Lean 4 による検証をたどれます。モデル、学習条件、変換前後の値、反例は Nerune で記録します。Cerune 本体で再現できる演算の差は、入力と期待値を添えた小さなテストにします。

## 経路の比較に使うもの

| 知りたいこと | 手順 |
| --- | --- |
| 最適化で停止位置が変わったか | [Parallax](https://github.com/Cerune-Lang/Parallax/blob/99fbbec2afbcb8bbcb336331c758121312d6f4a8/README.md) の `--verify-ssa` で、停止前の出力、理由、式のバイト位置、イベント列を照合する。 |
| 停止を小さな例で再現できるか | [Fracta の5例](https://github.com/Cerune-Lang/Fracta/blob/753ee76b/cases/expectations.json)で試し、Cerune のコミット、入力、経路、停止位置を添える。 |
| どの処理に時間がかかるか | [Whitebase](architecture.ja.md#whitebase) で準備を終えた関数の呼出しを36通り計測する。[Cerune の計測例](../../experiments/timing/README.md)ではループの前後で時計を読む。 |
