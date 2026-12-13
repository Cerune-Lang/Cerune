# コンパイラと検証の進め方

[English](compiler-roadmap.en.md) · [ロードマップ](language-roadmap.ja.md) · [実行経路](architecture.ja.md) · [実験テーマ集](../idea/idea-catalog.ja.md)

## 現行の実行経路と生成先

```text
ソース → HIR ┬→ run / run-ir
             ├→ Bytecode → run-vm
             ├→ C / LLVM / QBE / WAT → 外部ツール
             └→ MIR ┬→ run-mir
                    ├→ SSA → run-mir --ssa
                    ├→ SSA → コピーを挿入した MIR ┐
                    └→ 通常の MIR ───────────────┴→ LIR → Sashimi → Object → Clang → 実行ファイル
```

[観測ファイル](observation-bundle.ja.md)には通常の MIR と SSA 経由の変換を残せます。[LIR](lir-observation.ja.md) は表示・検査・コード生成に使います。直接実行は保留中です。[Native のビルド](native-build.ja.md)では、対象とリンカを指定し、Object とリンク記録を保存します。

## 次の実験と判断材料

| 作業 | 現在地 | 次に比較するもの |
| --- | --- | --- |
| 最適化 | SSA 化と MIR への変換は実装済み。[定数畳み込み](ssa-constant-folding.ja.md)は設計段階。 | 通常の MIR を保存し、指定した変換ごとに前後の命令と出自を記録する。短絡で飛ばす式、桁あふれ、先行出力を比較する。速度と最大メモリは同じ入力・対象・ツール版で測る。 |
| 開発ツール | [プロジェクト](project-core.ja.md)と診断、整形、観測記録が使える。 | ファイル編集前後のソースと位置を特定できたら LSP、停止位置を再現できたら DAP を検討する。REPL には定義の寿命と外部操作の再実行規則が必要。 |
| 保存したプログラム | [IR の読戻し試験](owned-routes.ja.md)は関数と分岐まで。正式な IR・VM 配布形式は未実装。 | ループ・所有・複数ソースを含む IR、ジャンプ先とスタック型を含む VM の検査を追加し、破損例の拒否を確認してから形式の互換性を決める。 |
| セルフホスト | 研究案。Rust 版が比較の基準。 | 小さな処理を移植して同じ入力と診断で比較する。Rust 版が作る第 1 世代と、その処理系が作る第 2 世代の IR・出力・停止を照合する。PR は代表経路、定期試験は組合せを増やす。 |
| 新しい CPU と OS | x86-64 の Object 生成が基準。 | Sashimi の RV64I 符号化と ELF 試験から、MIR の命令選択、ABI、Linux 実行へ進む。OS 向けのメモリ配置と機器 I/O は LiseOS で個別に確かめる。 |

## GPU を使う二つの段階

```text
v0.10.0  Cerune の描画命令 → CPU と GPU で同じ場面を描く → 画像と転送時間を照合
v0.11.0  Cerune の数値計算 → GPU 向け命令を生成して並列実行 → CPU の計算結果と照合
```

[Waves](../../examples/gallery/waves.ceru) の同じ時刻と視点で、[CPU・Vulkan・Direct3D 12 の全画素と所要時間](gpu-rendering.ja.md)を照合しました。次に配列の各要素を計算する例で、元の式、生成命令、実行順、転送量と誤差をたどります。最適化を試すときも元の MIR と通常の実行結果を残します。

## 並行できる研究

- **意味の比較** — [K](../../experiments/k/README.md) と [Lean](../../experiments/lean/README.md) の `choose` は全 256 入力で照合済みです。128 は 130 を返し、254 は短絡の後で選んだ加算で停止します。4 実行器と生成 C・LLVM・QBE・WAT・Native（通常と SSA 経由）の検証例です。証明の対象と試した入力を例ごとに記録します。
- **Cranelift** — 研究候補です。他の外部向け生成と同じ HIR から CLIF を保存し、専用ツールで読み戻す案です。まず `choose` の結果と停止位置、ターゲット、ABI、ツール版を照合します。
- **FPGA** — [#93](https://github.com/Cerune-Lang/Cerune/issues/93) では小さな仮想 CPU を使い、各クロックの入力、レジスタと出力をソフトウェアの計算と照合します。
- **変換の自動化** — 候補を生成する側と採否を検査する側を独立させます。原本と候補、反例と再現手順を保存できたら、リンク前の最適化や自動修正の比較に使えます。
