# Cerune と周辺プロジェクト

[English](ecosystem.en.md) · [本体のロードマップ](language-roadmap.ja.md) · [Issue 整理案](issue-triage.ja.md)

2026-12-20 に [Organization](https://github.com/Cerune-Lang) の公開リポジトリ20件を確認しました。下表から、Cerune の変更を試すアプリや比較に使うツールを選べます。

| リポジトリ | 用途と確認例 |
| --- | --- |
| [Cerune](https://github.com/Cerune-Lang/Cerune) | 言語仕様、IR、実行器、生成コード、標準モジュール、配布。各アプリで試した版を記録する。 |
| [setup-cerune](https://github.com/Cerune-Lang/setup-cerune) | GitHub Actions で公開キットを入手し、SHA-256 と版を確かめる。[導入時間](ci.ja.md) |
| [Paletta](https://github.com/Cerune-Lang/Paletta) | 計画に登録した作例を HIR・MIR・SSA・VM で実行し、期待値と4経路の結果を照合する。 |
| [Luve](https://github.com/Cerune-Lang/Luve) | MCP クライアントで手元の仕様書を引き、Paletta の作例を名前で選ぶ。[実行例と制限](dogfooding-inputs.ja.md) |
| [Repolarium](https://github.com/Cerune-Lang/Repolarium) | 複数リポジトリの Git 状態を読む。Git CLI と libgit2 の結果、失敗、解放を照合する。[起動時の HEAD と CI が確認したコミット](https://github.com/Cerune-Lang/Repolarium/blob/ad7cc4d87604bc5b52e2a267aa4dc48aa1c0878e/docs/ci.md)も比べる。[差分内の行検索](https://github.com/Cerune-Lang/Repolarium/pull/18)で文字列を直接照合し、[4 経路の処理時間と配列の使用量](../../experiments/timing/README.md#repolarium-の差分検索を比べる)を測る。 |
| [Sashimi](https://github.com/Cerune-Lang/Sashimi) | 型付きの x86-64 命令から ASM・ELF64・COFF を生成。出自ごとに命令とバイト範囲を照合する。 |
| [Symnexa](https://github.com/Cerune-Lang/Symnexa) | ELF64 リンカ。Cerune で相対アドレスを計算し、リンク後の命令と出自を照合する。 |
| [Ribuné](https://github.com/Cerune-Lang/Ribune) | Cerune 製の Native コンパイラ。自身の関数を再コンパイルし、命令と元の式、停止理由を比較する。 |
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

## 公開キットで何が動くか

同じ入力で [v0.11.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0)（Windows x64）と [v0.12.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.12.0)（Windows x64 と WSL 上の Ubuntu 24.04 x64）を試しました。表の「テスト」は登録した HIR・MIR・SSA・VM の実行、「検査」は `project check` によるソースと依存の確認です。

| プロジェクトと版 | 操作 | v0.11.0 での結果または最初に止まる箇所 | v0.12.0 両 OS |
| --- | --- | --- | --- |
| [Sashimi `0f2a7a30`](https://github.com/Cerune-Lang/Sashimi/tree/0f2a7a300064c806c3586d908e3c3c76dd23c541) | テスト | 合格 | 合格 |
| [Sashimi `0f2a7a30`](https://github.com/Cerune-Lang/Sashimi/tree/0f2a7a300064c806c3586d908e3c3c76dd23c541) | テスト `Cerune.object.test.toml` | binding-else | 合格 |
| [Symnexa `671a23c7`](https://github.com/Cerune-Lang/Symnexa/tree/671a23c7cce8fbde841a1343f18150cc5bb68fa4) | テスト | `array_heap_limit` | 合格 |
| [Ribuné `e5d406b0`](https://github.com/Cerune-Lang/Ribune/tree/e5d406b079ad1bddea30b27856381da31a48a09c) | テスト | 合格 | 合格 |
| [Ribuné `e5d406b0`](https://github.com/Cerune-Lang/Ribune/tree/e5d406b079ad1bddea30b27856381da31a48a09c) | 検査 `Cerune.bytes.toml` | `bytes::encode_u32_le` | 合格 |
| [Paletta `6f74ba2c`](https://github.com/Cerune-Lang/Paletta/tree/6f74ba2caf956fc060acca9f0d680ab7381b27cf) | テスト | `str::slice` | 合格 |
| [Luve `c9a09564`](https://github.com/Cerune-Lang/Luve/tree/c9a0956491688d4a6b7669f66c881442ecf35121) | テスト | 同梱の Paletta が使う `str::slice` | 合格 |
| [Cisa `b624f002`](https://github.com/Cerune-Lang/Cisa/tree/b624f002a3229208f3ebb070af30500493f828ec) | テスト | 合格 | 合格 |
| [LiseOS `63922ec2`](https://github.com/Cerune-Lang/LiseOS/tree/63922ec2eedc7366c790da0e1c22a2eecc9a049e) | 検査 | 合格 | 合格 |

各行のコミットを開き、プロジェクトのルートで該当するコマンドを実行します。表にファイル名がある行は該当する引数を置き換えます。Luve は Git のサブモジュール、Ribuné の機械語検査は [CI 手順](https://github.com/Cerune-Lang/Ribune/blob/e5d406b079ad1bddea30b27856381da31a48a09c/.github/workflows/native.yml)で指定する Sashimi と Symnexa のソースが必要です。

```text
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
cerune project check --manifest Cerune.toml --allow-read .
```

v0.11.0 では4項目、v0.12.0 では両 OS で各9項目が通りました。Ribuné は v0.11.0 で試した `24cebf23` と統合後の `e5d406b0` で全ファイルが一致します。[キットのサイズと SHA-256](https://github.com/Cerune-Lang/setup-cerune/blob/24c96657c764d3f2a61749d9f3815464ad10cae2/kits.json)、[各プロジェクトの CI の所要時間](ci.ja.md)、[次の候補での確認手順](v1-readiness.ja.md)を参照してください。リンクや対話操作は各プロジェクトの試験で確かめます。

Windows では開発版 [`1cf49dad`](https://github.com/Cerune-Lang/Cerune/commit/1cf49dad7ed7fd65decccac6416f10ef6f3fcb0f) でも9項目が通りました。[PR #614 の Windows キット](https://github.com/Cerune-Lang/Cerune/actions/runs/50612600365) を展開しても9項目が通りました。この試験用キットと公開版 v0.11.0 の `--version` はどちらも `0.11.0` です。試験用アーカイブ（`.tar.gz`）は SHA-256 `29e0b70e5cea15ea17444b02d4ae2ae589c998d7239f2ff494f10c90c78bb2ae` で特定できます。

### 同じコンパイラで生成からリンクまで試す

1. 経路ごとに空のフォルダを作り、Sashimi の [`object-pair`](https://github.com/Cerune-Lang/Sashimi/blob/0f2a7a300064c806c3586d908e3c3c76dd23c541/cerune/object_pair.ceru) で呼出し元と呼出し先を ELF と COFF に書き出します。
2. 同じフォルダで Symnexa の [`pair-exec`](https://github.com/Cerune-Lang/Symnexa/blob/671a23c7cce8fbde841a1343f18150cc5bb68fa4/examples/pc32/README.md) に ELF 2個を渡します。4経路で、計4個の Object と `pair.elf` の内容がそれぞれ一致しました。
3. LiseOS 向けの `pair.elf` は、Rust 版 Symnexa が出力した入口とロード先 `0xffffffff80001000`、整列、再配置後の42バイトと一致しました。Linux では同じ `first.o` と `second.o` を Clang でリンクして起動し、4経路で終了値 37 を確認しました。LiseOS での起動確認には、ブートローダーが読むデータも必要です。

## Linux の環境を変えて試す

[コンテナでの比較手順](../../experiments/containers/README.md)は Docker を使いたいときに選べます。公開キット v0.12.0 では、Cordette・Paletta・Luve・Cisa・Nerune の選択した 72 件が Ubuntu と Debian の両方で通りました。Alpine では配布キットの起動に必要な GNU ローダーが見つからず、同じ Object を現地でリンクした作例が動きました。

| 次に調べたいこと | 使うプロジェクトと手順 |
| --- | --- |
| 実行ファイルを作るとき、どの段階で差が出るか | Ribuné の関数呼出しと Sashimi の 2 個の Object で再配置と終了値を比較。Symnexa のカーネル用 ELF は LiseOS の起動試験で確認する。 |
| 外部ライブラリの版でファイルの判定が変わるか | Repolarium の試験用 Git リポジトリで、Git CLI と libgit2 が返す状態と解放結果を比較する。 |
| OS を変えても失敗した式と出力を追えるか | Parallax と Fracta の固定例で各経路の出力、停止理由、ソース位置を照合する。 |
| 浮動小数点関数の呼び方が一致するか | Whitebase の外部関数で戻り値のビット列を照合する。速度の比較にはホスト側の測定を使う。 |

## GUI をアプリで試す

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
