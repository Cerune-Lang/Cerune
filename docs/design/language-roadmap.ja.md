# Cerune のロードマップ

[English](language-roadmap.en.md) · [言語仕様](../reference/language.ja.md) · [Issue 一覧](issue-triage.ja.md) · [周辺プロジェクト](ecosystem.ja.md)

**[公開版を入手する](https://github.com/Cerune-Lang/Cerune/releases/latest)** · **[実機での確認項目（#472）](https://github.com/Cerune-Lang/Cerune/issues/472)**

## 公開版と開発計画

| 版 | テーマ | 何を確かめるか |
| --- | --- | --- |
| [v0.9.0](../distribution/v0.9.0-notes.ja.md) 公開済み | GUI・2D・3D・CPU 描画 | [ギャラリー](../../examples/gallery/README.md)で波面を動かし、操作を再生する。CPU で惑星を描いて PNG に保存する。 |
| [v0.9.1 公開済み](../distribution/v0.9.1-notes.ja.md) | GUI・描画・実行器、統合インストーラーと CLI | 同じアプリを Windows・Linux・macOS で操作し、入力、描画命令、画素、所要時間を比べる。 |
| [v0.9.2](../distribution/v0.9.2-notes.ja.md) 公開済み | CPU 描画の再現性と GUI 操作 | コマを指定したときと順に再生したときの命令と画素を照合する。[操作の取消](gui-interaction.ja.md)と映像入力が途切れたコマの診断を確認する。 |
| [v0.10.0](../distribution/v0.10.0-notes.ja.md) | GPU 描画・非同期処理・通信 | 同じ命令列を CPU と GPU で描く。通信中も画面を操作し、許可、完了順、取消、時間切れを追う。 |
| [v0.11.0](../distribution/v0.11.0-notes.ja.md) | GPU 向けコード生成・並列計算・最適化 | Cerune の式から生成した GPU 命令をたどる。CPU の計算や最適化前の結果と比べ、数値誤差を示す。 |
| [v0.12.0](../distribution/v0.12.0-notes.ja.md) 公開済み | 開発ツール・標準ライブラリ・言語機能 | 公開キットで[7プロジェクトの9項目](ecosystem.ja.md)が Windows と Linux で通った。[CI の所要時間](ci.ja.md)も導入前後で比較した。 |
| 続く 0.x | 型と標準 API、実行環境、配布の安定化 | [保存した IR・VM](owned-routes.ja.md) で行入力、引数の取得、[ファイルの読取りと新規保存](owned-routes.ja.md#保存したアプリにファイル操作を許可する)を試せる。[複合値の比較](../../experiments/images/section.ceru)も再生できる。Symnexa の `apply` を[上限の 2 MiB 以内で保存](owned-routes.ja.md#大きな-ir-を保存する仕組み)できた。Sashimi の [Object](owned-routes.ja.md#列挙値の中の配列をコピーする) を読み、[Symnexa で再配置した命令と ELF](owned-routes.ja.md#標準モジュールを含めて32-kibを超える場合) を再現できた。[機械語と式の対応](owned-routes.ja.md#機械語から元の式をたどるアプリを保存する)を1,141関数のアプリでも再現できた。Paletta の検証アプリ3本を保存し、許可したコンパイラで検証を再実行できた。stelle と Tocori で[次の入力を待つ前の返信](owned-routes.ja.md#次の入力を待つ前に返信する)を確認した。[資料検索を拡張した Luve の3本](owned-routes.ja.md#複数ファイルのアプリを保存する)は IR 49・VM 43 を使った。[Paletta #19 採用後](https://github.com/Cerune-Lang/Luve/blob/4c96835d9c723ef32d5b9dfabc901b767adc54d1/README.md#サーバーを保存して起動を確かめる開発版)は3本とも関数が 2,048 個を超え、IR 50・VM 44 を使った。`luve-exports` はソースが合計 64 KiB を超え、IR 47・VM 41 を使った。[Ribuné](owned-routes.ja.md#複数ファイルのアプリを保存する) では保存した IR・VM から Windows・Linux 向けに同じアセンブリを生成できた。次は[旧版からの移行](v1-readiness.ja.md)を検証する。 |
| v1.0.0 目標 | 言語仕様・公開 API・互換性・信頼性 | [全 Issue の判断](issue-triage.ja.md)と実機試験を揃え、互換性を約束する範囲を公開する。正式タグと公開にはプロジェクト責任者の明示的な承認が必要。 |

v0.10.0 では [Waves の画素と転送時間](gpu-rendering.ja.md)、[Git の読取りと TCP 送受信の取消](async-io.ja.md)を追えます。v0.11.0 では[配列の計算を WGSL に変換](compute.ja.md)し、CPU と照合できます。[映像2本](https://cerune.hokutaka.dev/examples/gallery/#one-star)の制作記録はギャラリーに残します。

## 同じ処理をどう書けるか

[複数の書き方を比較する方針（#694）](https://github.com/Cerune-Lang/Cerune/issues/694)を言語機能の開発に使います。たとえば、数列から条件に合う値を数えるとき、ループに判定を直接書くことも、[判定関数を渡す](../../examples/thresholds.ceru)こともできます。入力と呼出し上限をそろえると、関数をもう1段呼べるときに結果が一致し、上限が低いとどの呼出しで止まるかを確かめられます。

| 優先する問い | 比較する例 | 次に試す用途 |
| --- | --- | --- |
| 複数の値を渡して取り出すには（#673） | [桁を取り出す例](../../examples/tuple_bindings.ceru)と名前付きの値を比較する。分解する式の評価回数と取り出した配列の独立性を調べる | [検索結果の位置](../../examples/line_sizes.ceru)（#671）から[文字列の分割](../../examples/split_fields.ceru)（#675）へ。改行位置だけを使う例と、両側の文字列を使う例を比べる |
| 条件から一つの値を得るには（#105） | `if` 文と式で、条件を調べる順と実行した側を比べる | 開発版の [`const fn`（#678）](constants.ja.md) で[送信長の表](../../examples/packet_sizes.ceru)を作る。同じ関数を実行時に呼び、4 件とも `[4, 4, 4, 8]` と一致することを確かめる |
| 失敗を呼出し元へ返すには（#341） | [ポート番号の読取り](../../examples/modules/port.ceru)で、`match` と `?` が返す値、停止した式、そこまでの出力を比べる | 途中までの読取り・書込み（#677） |
| 取得済みの資源をいつ解放するか（#672） | [予約の例](scope-exit.ja.md)で2件目の取得に失敗した場合の解放順を確かめ、次の呼出しで使える容量を調べる | タスクの取消（#676）、OS のハンドル（#669） |

各例に期待値と読者向けの説明を添えます（#699・#700）。同じソースを複数経路で動かすときは、値、外部操作の順、停止理由と位置を照合します。違う書き方では対応する演算をたどり、生成命令、コピー、確保量、処理時間が変わる理由を記録します（#103・#133・#268）。

## 次の配布版で何を揃えるか

1. **周辺プロジェクトで必要な操作を確かめる。** [型引数付きの宣言](../../examples/generic_pairs.ceru)や[関数値](../../examples/thresholds.ceru)を試す。Sashimi が書いた Object を Symnexa で読み、Ribuné が生成した命令から元の式をたどる。[Paletta の保存例](owned-routes.ja.md#保存したアプリで子プロセスを実行する)で起動を許可した対象と実行結果を確かめ、Luve で同じ記録を読む。
2. **本体を修正し、元の例を再実行する。** 不具合を再現する短い例を残す。Parallax で経路間の差、Fracta で停止位置を検査する。命令や条件を意図的に変え、試験が誤りを検出できるか確かめる。[Lean と K で調べた規則](lean-k-verification.ja.md)には、証明や比較が及ぶ範囲を添える。
3. **同じ候補で旧版からの移行を試す。** [公開版と開発版](v1-readiness.ja.md)で同じ入力を使い、実行結果と[コンパイル時間・メモリ](compiler-roadmap.ja.md)を比べる。関連するコードを整理し、日英の説明と Issue に再現手順、結果、残件を記録する。
4. **検証した 0.x を配布する。** 候補の CI、CodeQL、展開後の実行、旧版からの移行を確認する。公開後は [setup-cerune](https://github.com/Cerune-Lang/setup-cerune) で版を指定して通常の試験を実行する。開発版が必要な試験には、使ったコミットと理由を残す。

[親 Issue #498](https://github.com/Cerune-Lang/Cerune/issues/498) に候補ごとの結果と残件を集めます。次の 0.x の内容は、実アプリで必要になった操作と回帰試験の結果から決めます。

## [v0.9.2 の配布試験](https://github.com/Cerune-Lang/Cerune/actions/runs/49126421252)

1. [Halo](../../examples/gallery/halo.ceru) で時刻から結晶を描きます。36 コマ進めた絵と、巻き戻して 36 コマ目に移動した絵の描画命令を照合します。
2. [GUI の入力試験](gui-interaction.ja.md)で文字と時間軸の選択を試し、ドラッグを途中で取り消したときの表示と保存結果を確認します。
3. [Pulse](../../examples/gallery/README.md#96-コマで花を回す) で同じ 96 コマを複数の実行経路から出力し、命令と画素を照合します。
4. 観測の有無で RGB 出力が一致すること、入力が途中で切れても完成したコマが残り、診断から失敗位置が分かることを確かめます。映像編集ツール、作画の途中データ、動画エンコーダーは配布キットの対象外です。

## v0.9.1 の結果と実機での確認項目

| 環境 | いま試せること | 次の確認 |
| --- | --- | --- |
| Windows x64 | 非表示の 2 窓へ確定文字を送り、100〜300% の 5 段階で画素と入力位置を照合 | 日本語 IME の候補選択と、倍率の異なる画面をまたぐ操作 |
| Linux x64・WSL 2 | [Wayland と X11 の操作を再生](../../examples/gui/README.md)。専用の表示先で Counter の 152,000 画素が PNG と一致 | 通常のデスクトップと WSLg での操作、日本語変換、表示倍率 |
| macOS Apple Silicon | CI で[作例を再生](../../tools/gui/native/tests/replay.rs)。非表示の AppKit ウィンドウでリサイズと確定文字を試験 | 実機での IME、Retina の表示、ウィンドウ間の移動 |
| ブラウザ | [Bloom](https://cerune.hokutaka.dev/examples/gallery/) の操作と命令列を確認。変換中の選択範囲、貼付け、再描画と保存の順序を試験 | OS のクリップボードと連携するアプリでの操作 |

1. **表示と入力**を[共通の描画処理](gui.ja.md)で試します。Studio で設定を保存して次の起動で復元し、書込みに失敗した後も操作できるかを確かめます。
2. **描画時間**を [Waves](../../examples/gallery/waves.ceru) で測ります。[整形から送信までの計測](waves-measurements.ja.md)では、先頭の ASCII を8バイトずつ検査すると Linux の一括送信が9.8〜13.7%短縮しました。初回は4実行器とも個別送信が速いため、直接転送を試す際も同じ命令列を両方式と比べます。
3. **実用画面と作例**を増やします。[Repolarium](https://github.com/Cerune-Lang/Repolarium/pull/5) で差分を検索し、スクロールして表示設定を保存・復元します。[Koi と Armillary](../../examples/gallery/README.md) で2Dの変形、画像、3Dの奥行きと材質を試せます。[周辺6例](../../experiments/gui/README.md)のうち、[stelle の地図](https://github.com/Cerune-Lang/stelle/pull/19)を第1章に組み込み、19画面分の命令を4経路で照合しました。

[配布試験](https://github.com/Cerune-Lang/Cerune/actions/runs/49070626216)を経て v0.9.1 を公開しました。[進捗表](https://github.com/Cerune-Lang/Cerune/issues/472)に実機での確認項目を残しています。

## 版をまたいで進める研究

[コンパイラと検証](compiler-roadmap.ja.md)では Ouroboros による多経路セルフホスト、RISC-V、FPGA、探索・学習型最適化、Lean と K による検証、LiseOS での自立動作を扱います。[標準モジュールと外部呼出し](runtime-roadmap.ja.md)では入力・権限・外部への作用を追います。実験で得た反例は各版の回帰テストに使います。

## 変更ごとに残す記録

1. 小さな実行例、入力、許可した操作、期待する出力を用意する。観測の有無を切り替えても呼出し回数と結果が一致することを試す。
2. [各経路](owned-routes.ja.md)で同じ初期状態を用意する。正常時は戻り値・出力・更新内容、異常時は**停止理由・元の位置・停止までの出力**を照合する。未対応の経路と理由も記載する。
3. 変更した生成物からソースへたどる例、日英の説明、回帰テストを添える。[v0.9.0 の検証記録](../distribution/v0.9.0-readiness.ja.md)を参考に、対象版の計測条件と結果を残す。

## これまでの公開版

| 版 | 使い方 |
| --- | --- |
| [v0.3.0](../distribution/v0.3.0-notes.ja.md) → [v0.4.0](../distribution/v0.4.0-notes.ja.md) | プロジェクトに登録したアプリを名前で起動する。 |
| [v0.5.0](../distribution/v0.5.0-notes.ja.md) → [v0.6.0](../distribution/v0.6.0-notes.ja.md) | カウンタで試した Native アプリの配布手順を他のプロジェクトにも使う。計画、試験、梱包、展開後の SHA-256 と実行結果を照合する。 |
| [v0.7.0](../distribution/v0.7.0-notes.ja.md) | 依存先と権限を指定し、TCP で受け取ったデータを SQLite に保存する。配列の容量を予約し、引数でスライスを読む。対応する式の失敗を値で受け取る。 |

[パケット保存例](../../examples/sqlite)では、HIR・MIR・SSA・VM にそれぞれ同じ初期行を入れた DB と通信相手を用意します。受信した `00 FF 0D 0A`、コミット後の返信、保存した **2 行**のハッシュを比較します。DB ファイルの配置が異なっても行の内容を照合できます。

### v0.8.0 で試せること

[公開前の確認項目](../distribution/v0.8.0-readiness.ja.md) · [#456](https://github.com/Cerune-Lang/Cerune/issues/456)

1. 動的配列のフィールドを直接借りる。[Repolarium](https://github.com/Cerune-Lang/Repolarium) と [Symnexa の ELF 読取り](https://github.com/Cerune-Lang/Symnexa)で `std:bytes` の `find` と `starts_with` を使う。
2. [`extern "C"` と `std:ffi`](c-ffi.ja.md) で登録した C 関数を呼ぶ。[OS のプロセス ID](../../examples/ffi/README.md)では許可した名前と呼出し位置を、バイト列では処理済みの長さと解放を追う。
3. 同じリポジトリで libgit2 と [Git CLI の例](../../examples/repolarium/README.md)を照合する。失敗の後も次の登録先を調べられることを確かめる。

[従来の機能別一覧と検証記録（v0.7.0 固定）](https://github.com/Cerune-Lang/Cerune/blob/v0.7.0/docs/design/language-roadmap.ja.md)
