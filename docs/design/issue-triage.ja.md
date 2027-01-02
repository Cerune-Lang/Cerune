# Issue 一覧と次の作業（2026-12-30）

[English](issue-triage.en.md) · [ロードマップ](language-roadmap.ja.md) · [現在の一覧](https://github.com/Cerune-Lang/Cerune/issues?q=is%3Aissue+is%3Aopen)

[ロードマップ](language-roadmap.ja.md#開発の順序と完了の目安)で作業の順序を、この一覧で各 Issue の試験結果と次に試す例を確認できます。[優先順位と経路別の対応表](v1-readiness.ja.md)で、各 0.x の候補に必要な試験を選びます。完了した項目には PR、コミット、試験と利用者向け説明へのリンクを残します。 [v0.13.0 の変更点](../distribution/v0.13.0-notes.ja.md)には、更新後に試せるコマンドと出力例があります。

| Issue | 状況 | 確認したことと次の作業 |
| --- | --- | --- |
| [#755](https://github.com/Cerune-Lang/Cerune/issues/755) [#700](https://github.com/Cerune-Lang/Cerune/issues/700) | 試験の軽量化と再現 | [PR #757](https://github.com/Cerune-Lang/Cerune/pull/757) で34例×5形式の期待値を圧縮し、展開した170件の全文を元のファイルと照合した。[配列のコピー](verification.ja.md)は乱数の種と例番号を指定して再現できる。[旧版の入力](../../tests/modules/upgrade_v012.rs)でも停止位置を照合する。 |
| [#742](https://github.com/Cerune-Lang/Cerune/issues/742) | 標準 API と実行・開発ツール | [在庫を集計する例](standard-library.ja.md#処理をどこに書くか)では、言語が評価順を決め、標準ライブラリが整数を読み、実行器が容量を検査する。出力先やログを追加するときは、アプリが書く内容、実行時の許可、開発ツールが表示する診断を確かめる。 |
| [#732](https://github.com/Cerune-Lang/Cerune/issues/732) | 生成先の確認 | [一覧と選択ビルド](architecture.ja.md#コード生成先の選択)で C・LLVM・QBE・WAT を確認できる。外部ツールでの起動は #731 で追う。 |
| [#694](https://github.com/Cerune-Lang/Cerune/issues/694) [#699](https://github.com/Cerune-Lang/Cerune/issues/699) | 複数の書き方と読みやすさ | [検索の例](../../examples/matching_rows.ceru)では、条件を満たす行の位置を出現順に集める。[計測](../../experiments/timing/README.md)でループと関数値を使った方法の出力、配列に必要な容量、時間を比較した。[待ち行列の例](../../examples/packet_fifo.ceru)では満杯のときに次のパケットを入れ直す順序を説明する。 |
| [#498](https://github.com/Cerune-Lang/Cerune/issues/498) | 公開判断 | [周辺プロジェクトの9項目](ecosystem.ja.md)が v0.12.0 の Windows・Linux キットで通った。次の候補で[移行と配布の試験](v1-readiness.ja.md#リリース判定に残す記録)を行い、必要な修正、提案の採否、研究の影響、未確認の件数を記録する。v1.0.0 の正式タグと公開にはプロジェクト責任者の明示的な承認が必要。 |
| [#610](https://github.com/Cerune-Lang/Cerune/issues/610) | 完了。出自付き Native 生成 | [100万1シンボルの検証](compiler-roadmap.ja.md)で Windows と Linux 両方の Object を生成し、リンク後に港の例を実行した。[本体への導入](https://github.com/Cerune-Lang/Cerune/pull/614)と[出自の照合](https://github.com/Cerune-Lang/Cerune/issues/610#issuecomment-7882987505)を参照。 |
| [#103](https://github.com/Cerune-Lang/Cerune/issues/103) [#133](https://github.com/Cerune-Lang/Cerune/issues/133) [#268](https://github.com/Cerune-Lang/Cerune/issues/268) | 実装と測定 | [2,000 件の宣言と SSA の検査](compiler-roadmap.ja.md)で時間とメモリを計測した。4経路で[出力の受け渡し](../../experiments/timing/README.md)に必要なメモリを正常終了時と停止時に比較した。[配列更新と文字列処理](../../experiments/timing/README.md)を実アプリでも計測し、停止位置と出力を比べる。[VM の関数呼び出し](../../experiments/timing/README.md#vm-の呼び出し領域の再利用)と [SSA の検証と再実行](../../experiments/timing/inventory_stages/README.md#検証と再実行の測定例)を計測した。 |
| [#60](https://github.com/Cerune-Lang/Cerune/issues/60) [#94](https://github.com/Cerune-Lang/Cerune/issues/94) | 変換の観測 | [4種類の SSA 変換](compiler-roadmap.ja.md)を一つずつ指定できる。[観測結果](observation-bundle.ja.md)に残す元の命令と変更理由を新しい変換でも検査する。 |
| [#131](https://github.com/Cerune-Lang/Cerune/issues/131) | 完了。差分試験 | [Parallax #19](https://github.com/Cerune-Lang/Parallax/pull/19) で添字エラー後の出力を検査し、[#36](https://github.com/Cerune-Lang/Parallax/pull/36) でバイナリ読取りの位置まで拡張した。[Fracta #4](https://github.com/Cerune-Lang/Fracta/pull/4) の変換失敗を含め、v0.12.0 の Windows・Linux で [Fracta](https://github.com/Cerune-Lang/Fracta/tree/284b03da80232c0d242d2bc4a7bd290c1a4af062) 7件と [Parallax](https://github.com/Cerune-Lang/Parallax/tree/c33e43501f94774395a1e2cccbf8dee0319eb32f) 29件がそれぞれ通った。 [引数 25 例と保存した IR・VM の検証](https://github.com/Cerune-Lang/Parallax/pull/53)も追加した。 |
| [#657](https://github.com/Cerune-Lang/Cerune/issues/657) | 完了。標準モジュールの定数 | [6 モジュールで 74 件を公開](https://github.com/Cerune-Lang/Cerune/pull/662)。[定数の型と単位](../reference/language.ja.md#標準モジュールの定数)を確認できる。[Cordette の比較試験](https://github.com/Cerune-Lang/Cordette/pull/15)で予約計算 33 例を 4 経路・3 条件で照合した。 |
| [#341](https://github.com/Cerune-Lang/Cerune/issues/341) | 完了。失敗の扱い | [件数を保存する例](../../examples/files/count_report.ceru)で入力の不備、保存後のゼロ除算、既存ファイルへの保存を比較した。[ポート番号の読取り](../../examples/modules/port.ceru)では、`"8x"` の形式エラーを `?` で呼出し元に返し、`match` で表示内容を選ぶ。 |
| [#342](https://github.com/Cerune-Lang/Cerune/issues/342) | 標準 API を検討中 | [操作ごとの判断表](error-handling.ja.md)を使い、書込みが途中で止まったときに、書き込めた量と残りの扱いを呼出し元へどう伝えるかを検討する（#677）。 |
| [#338](https://github.com/Cerune-Lang/Cerune/issues/338) [#339](https://github.com/Cerune-Lang/Cerune/issues/339) [#340](https://github.com/Cerune-Lang/Cerune/issues/340) | 一部実装。プロジェクト、テスト、CLI | [依存固定・権限・テスト行列・配布計画](project-core.ja.md)を使える。[更新試験](v1-readiness.ja.md)では C 関数を追加した後に古い承認値での起動を拒むことも検査する。 |
| [#104](https://github.com/Cerune-Lang/Cerune/issues/104) [#153](https://github.com/Cerune-Lang/Cerune/issues/153) | 継続。外部操作と記録 | [TLS と HTTPS](secure-clients.ja.md)は手元のテスト応答で照合する。取消後の回収と、受信した本文が記録に混じらないことを継続して検査する。 |
| [#81](https://github.com/Cerune-Lang/Cerune/issues/81) | 完了。実行・生成・配布の役割 | [30本の登録アプリを保存して読み込んだ結果](https://github.com/Cerune-Lang/Cerune/issues/81#issuecomment-8135173199)と[保存形式ごとの例](#保存したアプリで確かめたこと)を参照。 |
| [#728](https://github.com/Cerune-Lang/Cerune/issues/728) [#729](https://github.com/Cerune-Lang/Cerune/issues/729) [#733](https://github.com/Cerune-Lang/Cerune/issues/733) [#734](https://github.com/Cerune-Lang/Cerune/issues/734) | IR・VM の保存と配布 | [#728](https://github.com/Cerune-Lang/Cerune/issues/728) の配列・定数式に続き、[しきい値](../../examples/thresholds.ceru)を取り込む関数値を IR 70・VM 63 で再生した。v0.14.0 開発版では [`attempt` の公式例 9 本](owned-routes.ja.md#ゼロ除算を受け取って処理を続ける)を IR 71・VM 64 で再実行した。[`f32` への変換](owned-routes.ja.md#精度を保てる数だけを変換する)で精度を失う値、[借りた範囲を超える添字](owned-routes.ja.md#借りた範囲の長さを調べてから読む)、[代入時の評価順](owned-routes.ja.md#行と列を確認してから書き込む)を確認した。#733 では通信・DB・外部 C 関数を扱う。[配布の例](owned-routes.ja.md#保存したプログラムを配布する)で、同梱するソースと読み手の版を確認できる。 |
| [#730](https://github.com/Cerune-Lang/Cerune/issues/730) [#731](https://github.com/Cerune-Lang/Cerune/issues/731) | 操作の提案 | [操作ごとの使い方と検討状況](owned-routes.ja.md)を参照。`show` で型や評価順を読み、`run --via` で指定した外部ツールを使う案を検討する。 |
| [#736](https://github.com/Cerune-Lang/Cerune/issues/736) | 表示した式からソースを編集する提案 | #730 で読み取った式から元の行を探し、変更案とその影響を確認する。 |
| [#737](https://github.com/Cerune-Lang/Cerune/issues/737) | 相対 import を使うスクリプトの保存 | [登録アプリの保存手順](owned-routes.ja.md)と比較し、トップレベルに実行文を置いたまま保存する方法を検討する。 |
| [#738](https://github.com/Cerune-Lang/Cerune/issues/738) | 外部のアプリから呼ぶ共有ライブラリ | [Linux 用の生成 API](native-library.ja.md) で選んだ関数を、受け取った人が C から呼べるようにするためのリンク手順と配布物を検討する。 |
| [#472](https://github.com/Cerune-Lang/Cerune/issues/472) | v0.9.1 公開済み | [項目 4 の実機確認](language-roadmap.ja.md)が残る。IME の候補選択、複数画面、Retina、WSLg の結果を記録する。 |
| [#255](https://github.com/Cerune-Lang/Cerune/issues/255) [#256](https://github.com/Cerune-Lang/Cerune/issues/256) | OS とのコピーと貼付け | [現在の入力処理](gui.ja.md)では、Native は同じウィンドウ内でコピーできる。#255 は貼付けの要求と失敗時の選択範囲、#256 は表示先ごとの権限と取消を調べる。 |
| [#161](https://github.com/Cerune-Lang/Cerune/issues/161) [#258](https://github.com/Cerune-Lang/Cerune/issues/258) | 一部実装。Web と Native | v0.13.0 では [`emit-wat-library`](wat-library.ja.md) で `i32`・`f32`・`f64` を扱う関数を選べる。ほかの型と Tarot での利用例は引き続き検証する。 |
| [#88](https://github.com/Cerune-Lang/Cerune/issues/88) | 整数演算 | [加減乗算の wrapping](../../examples/wrapping.ceru) に対応。飽和演算と繰上がりを返す関数を検討する。 |
| [#105](https://github.com/Cerune-Lang/Cerune/issues/105) | 完了。型の推論と条件式 | v0.13.0 では [`infer` の省略](infer-omission.ja.md)、`else if`、[値を選ぶ `if` 式](../../examples/value_selection.ceru)を使える。 |
| [#646](https://github.com/Cerune-Lang/Cerune/issues/646) [#654](https://github.com/Cerune-Lang/Cerune/issues/654) | 完了。構文プロファイルと `let` | v0.13.0 では [CPS のカウンタ例](project-core.ja.md#プロジェクトで使う-let-の表記を選ぶ) で `let` と `infer` をそれぞれ指定できる。[四つの宣言](syntax-profile.ja.md)で `project check` と `project lsp` の診断、`project fmt` とエディタの整形結果を照合する。v0.14.0 開発版では `conditions` で `if`、`else if`、`while` の条件を囲む丸括弧の有無を選べる。[カウンタの例](project-core.ja.md#カウンタの条件に丸括弧を付ける)では `cerune fmt src/main.ceru --conditions parenthesized` で整形案を確認できる。 |
| [#306](https://github.com/Cerune-Lang/Cerune/issues/306) | 字下げでブロックを示す | v0.14.0 開発版では[入れ子の `if` と `else`](syntax-profile.ja.md)を波括弧と字下げで書ける。混在するソースを `fmt --blocks` で変換できる。[対話入力](syntax-profile.ja.md#対話入力で-else-を続ける)では、次の行に `else` を続け、`:run` で実行できる。 |
| [#775](https://github.com/Cerune-Lang/Cerune/issues/775) | 対話入力の構文プロファイル | v0.14.0 開発版の [`cerune repl syntax`](../reference/cli.ja.md#対話入力の表記を設定する) で、5 項目のうち選んだものを次の起動から適用できる。初期設定の Freeform では文法で認められた表記を自由に使える。プロジェクトには引き続き `Cerune.toml` の設定が適用される。 |
| [#763](https://github.com/Cerune-Lang/Cerune/issues/763) | 型の拡充 | 開発版では[型の別名](type-aliases.ja.md)で値の用途を示し、[型を指定した関数値](generic-functions.ja.md#型と長さを指定した関数値)で複数の型に同じ処理を使える。[配送伝票](generic-functions.ja.md#レコードの借用と操作の指定)では `T: Record` と借用引数を使い、同じ一覧から個数と重さを求める。[候補と試験案](type-choices.ja.md)では、操作に必要な条件の書き方や、単位の混同を型で検出する方法を検討する。 |
| [#92](https://github.com/Cerune-Lang/Cerune/issues/92) | 上流確認。QBE | [Windows の引数制約](qbe-windows.ja.md)を最小例で再検証する。上流版と対象コミットを記録して判断する。 |
| [#235](https://github.com/Cerune-Lang/Cerune/issues/235) [#249](https://github.com/Cerune-Lang/Cerune/issues/249) | 研究。セルフホスト | [Ribuné](compiler-roadmap.ja.md) で自身の関数をコンパイルする。Ouroboros では生成した世代、比較に選んだ経路、起動回数と時間を記録する。 |
| [#284](https://github.com/Cerune-Lang/Cerune/issues/284) [#244](https://github.com/Cerune-Lang/Cerune/issues/244) | 設計。CPU と OS | RV64 は Sashimi の符号化が先。LiseOS の I/O は対象機器、許可と観測方法から決める。 |
| [#93](https://github.com/Cerune-Lang/Cerune/issues/93) [#325](https://github.com/Cerune-Lang/Cerune/issues/325) | 研究。回路とリンク前の変換 | 回路には CPU の参照結果、Object の変換には元の命令と出自を用意し、個別に比較する。 |

## OS の関数と標準 API・言語機能の提案

右の列は検証の候補です。既存の機能や利用例を起点に、必要な変更を検討します。

| Issue・対象 | 現在使える機能と例 | 次に試す案 |
| --- | --- | --- |
| [#669](https://github.com/Cerune-Lang/Cerune/issues/669) OS の関数 | v0.13.0 の [Windows 例](../../examples/ffi/pid_windows.ceru)は `extern "C" from "kernel32"` で宣言した `GetCurrentProcessId` を[登録表](c-ffi.ja.md)の `kernel32::GetCurrentProcessId` と照合する。[Linux・macOS 例](../../examples/ffi/pid_posix.ceru)は `posix::getpid` を使う。両例を HIR・MIR・SSA・VM で実行できる。 | OS ハンドルの寿命、C のレコードのメモリ配置、対象 CPU ごとの呼出し規約を調べ、Native からの呼出しを検討する。 |
| [#671](https://github.com/Cerune-Lang/Cerune/issues/671) コレクションと探索 | v0.13.0 では[条件を満たす最初と最後の位置](../../examples/lookup_binding.ceru)や、[昇順の列で同じ値が続く範囲](ordered-lookup.ja.md)を探せる。[在庫の例](../../examples/lookup_field.ceru)で全行を調べた結果と比較できる。[名前順の添字](../../examples/symbol_order.ceru)で同名の行の出現順を保てる。[パケットの例](../../examples/packet_fifo.ceru)は、満杯になったら最初の 1 件を処理し、空いた枠に追加する。 | [通知の計測](../../experiments/timing/README.md#通知を受信順に処理する)をもとに、枠の読み書きと先頭位置の更新を一緒に扱う方法を検討する。 |
| #671 Arena（開発版） | [入口と本体が互いを参照するループ](../../examples/block_arena.ceru)を組み立てる。Ribuné の作業用コピーでは、探索の深さをファイル番号に代入すると型検査で分かる。 | [型付き番号の計測](../../experiments/timing/arena.ja.md)では整数を使う場合と同じ配列容量で、関数呼び出しなどに時間がかかる。次は異なる配列に同じ要素型が入る実例で、参照先をどう識別するか検討する。 |
| #671 両端キューとビット集合（開発版） | [次に調べるブロック](../../examples/reachable_blocks.ceru)を両端キューで管理し、ビット集合に訪問済みの番号を記録する。[連続するマウス移動](../../experiments/timing/deque.ja.md)では、直前に使った枠を再利用できる。 | [番号を 2 周する計測](../../experiments/timing/visited.ja.md)では、ビット集合の 1 件ごとの処理時間が長い。連続した番号をまとめて扱う操作が役立つか、実際の訪問順で確かめる。 |
| #671 配列の抽出と範囲検索（開発版） | [`map` と `fold`](collection-transform.ja.md) で借りた範囲の重さを計算して合計する。[荷物の例](../../examples/parcel_limits.ceru)では `filter` で 500 g を超える重さを入力順に集め、`any` で 1 個でも該当するか、`all` で全て該当するかを調べる。[名前順の一覧](../../examples/symbol_lookup.ceru)では `ordered::equal_range_by` に名前を比べる関数を渡す。 | 空の入力で `any` が `false`、`all` が `true` を返すことを確かめる。名前が一覧にないときは、[挿入位置](ordered-lookup.ja.md)と、先頭から順に調べた結果を照合する。 |
| #671・#342 辞書と集合（開発版） | [入出庫の記録](collection-map-set.ja.md)で未登録と増減 0 を見分ける。[更新・削除の例](../../tests/fixtures/dynamic-arrays/map-edits.ceru)で登録順、コピー、上限に達したときの値を確かめる。 | [配列と比べた計測](../../experiments/timing/README.md#在庫の記録を追加して倉庫番号で引く)をもとに、更新時のコピーを減らせるか検討する。|
| #763・#671 行と列の集計（開発版） | [5 箱の重さ](collection-transform.ja.md#箱ごとの記録と-2-列の表から同じ合計を求める)を合計するために必要な動的配列の上限は、行を値で渡すと 56 バイト、借りると 40 バイトです。2 列の長さが違う場合は両方の件数を返します。[集計中の検査](collection-transform.ja.md#最初のエラーで集計を終える)では軸の長さや層の接続を調べ、最初のエラーを返します。 | [ループと `try_fold_rows`](../../experiments/timing/README.md#借りた行の検査を途中で終える)に必要な動的配列の容量はどちらも 216 バイトでした。 [関数の呼び出し回数と所要時間](../../experiments/timing/calls.ja.md)では、0、1、4、16、64 行で直接呼び出し、関数値、`try_fold_rows` を比べます。次は、呼び出し先が複数あるときに条件分岐と取り込んだ値のコピーが占める時間を調べます。 |
| #763・#671 ハッシュ表（開発版） | [宣言の検索](collection-hash.ja.md)では、ハッシュ値を求める関数とキーを比べる関数を `KeyOps<K>` にまとめ、[表を借りて](borrowed-records.ja.md)読み取る。 | [倉庫の計測](../../experiments/timing/README.md#倉庫の記録を-4-周引く)と [Paletta の照合](../../experiments/timing/README.md#paletta-の公開関数を名前で照合する)をもとに、キーの件数と分布に応じて検索方法を選ぶ。 |
| [#672](https://github.com/Cerune-Lang/Cerune/issues/672) 資源の解放（完了） | [受信の完了と取消](../../examples/network/scoped_receive.ceru)で回収から切断までを確認した。[TCP の切断担当](tcp-client.ja.md)を交代すると、以前の担当が持つ番号は失効する。 | [#741 の検証記録](https://github.com/Cerune-Lang/Cerune/issues/672#issuecomment-8172982057)に沿って、再接続後に古い `defer` が実行される例を再現できる。 |
| [#673](https://github.com/Cerune-Lang/Cerune/issues/673) 複数の値の受け渡し（完了） | [桁を取り出す例](../../examples/tuple_bindings.ceru)で商とバイトを返し、タプルを分解する。入れ子と `_`、出力順、停止位置、配列のコピーを検査する。 | 配列を捨てる例の[必要容量は32 Bと64 B](product-types.ja.md)。[文字列を分割する例](../../examples/split_fields.ceru)で検索位置だけを使う場合と、前後の文字列を返す場合を比べる（#675）。 |
| [#675](https://github.com/Cerune-Lang/Cerune/issues/675) 文字列と書式 | v0.13.0 の [`join`](../../examples/string_join.ceru) で文字列をつなぎ、[`find_in` と `range_equals`](../../examples/string_range.ceru) で部分文字列を作らずに検索・比較できる。[1,000 件のコピー量と時間](strings.ja.md)を比較した。[Paletta の公開関数の照合](../../experiments/containers/README.md)は JSON 内の位置を使い、2 関数の例で配列上限が 5,280 B から 2,032 B に下がった。[桁の範囲](integer-parsing.ja.md)を渡すと元の行から直接整数を読める。[整数の書式](standard-library.ja.md#整数を文字列にする)で10進・16進の文字列を作れる。[`compare`](../reference/language.ja.md#文字列の順序を調べる) で UTF-8 のバイト順を調べられる。 開発版の[整数のゼロ埋め](../../examples/packet_log.ceru)では符号を除く最小桁数を選べる。 | 浮動小数点の精度・表示幅の指定、書記素単位の操作を検討する。 |
| [#676](https://github.com/Cerune-Lang/Cerune/issues/676) 並行処理と同期 | [子プロセスと TCP](async-io.ja.md) で、受付番号を使って結果を確認し、待機や取消を指定できる。 | 一般の関数を並行に実行するときの値の受渡し、同期、親の終了時に子を回収する方法を検討する。 |
| [#677](https://github.com/Cerune-Lang/Cerune/issues/677) ファイルとストリーム | [指定ディレクトリ](file-io.ja.md)でテキストやバイト列の読取り、新規ファイルへの保存ができる。 | 一覧取得、上書き、削除に必要な権限と、部分読取り・書込みの結果を OS ごとに調べる。 |
| [#678](https://github.com/Cerune-Lang/Cerune/issues/678) コンパイル時の計算（完了） | v0.13.0 の [`const fn`](constants.ja.md) で[送信長の表](../../examples/packet_sizes.ceru)を作り、実行時に同じ関数で照合できる。整数定数は[配列の長さ](constant-array-lengths.ja.md)にも使える。[PR #749](https://github.com/Cerune-Lang/Cerune/pull/749) の例は送信長の固定長配列から開始位置の配列を返す。[パケット名の例](../../experiments/images/packet_labels.ceru)は文字列とその固定長配列、[気温の記録例](../../experiments/images/packet_record.ceru)はレコードを引数や戻り値に使う。[受信状態の例](../../experiments/images/packet_status.ceru)では、列挙値に残りのバイト数を持たせ、`match` で読み取る（[#747](https://github.com/Cerune-Lang/Cerune/issues/747)）。 | [表引きと再計算](../../experiments/timing/README.md#表から送信長を読む場合と毎回計算する場合)を比べる。 |
| [#687](https://github.com/Cerune-Lang/Cerune/issues/687) TOML | [プロジェクトの設定](project-core.ja.md)を例に、アプリで扱いたい項目を調べる。 | 値の往復と、コメントや順序を保つ編集の需要を確認する。 |
| [#688](https://github.com/Cerune-Lang/Cerune/issues/688) CSV | 計測や数値計算の表を入力例にする。 | 引用符内の改行、空欄、先頭ゼロを含む表を読み、元の行・列とメモリ使用量を確認する。 |
| [#689](https://github.com/Cerune-Lang/Cerune/issues/689) CBOR・MessagePack | バイト列を含む検証記録で形式の候補を比較する。 | JSON で Base64 を使う場合も含めて、値の往復、出力サイズ、時間を測る。 |

## 保存したアプリで確かめたこと

CLI と Rust API は同じ [IR・VM ファイル](owned-routes.ja.md)を使います。表の番号は v0.13.0 が扱う保存形式の版です。アプリを保存するときは、使った機能と容量に応じて形式が決まります。

| IR / VM | 実行例と確認項目 |
| --- | --- |
| 40 / 34 | Symnexa の [`apply`](owned-routes.ja.md#大きな-ir-を保存する仕組み) で大きなプログラムを保存する |
| 41 / 35 | Sashimi の [`object-pair`](owned-routes.ja.md#列挙値の中の配列をコピーする) で列挙値の中の配列をコピーする |
| 42 / 36 | Symnexa の [`pair` と `pair-exec`](owned-routes.ja.md#標準モジュールを含めて32-kibを超える場合) で標準モジュールを含めて32 KiBを超えるプログラムを保存する |
| 43 / 37 | Symnexa の [`origins`](owned-routes.ja.md#機械語から元の式をたどるアプリを保存する) で機械語から元の式をたどる |
| 44 / 38 | [Paletta](owned-routes.ja.md#保存したアプリで子プロセスを実行する) で許可した子プロセスを起動する |
| 45 / 39 | `flush();` で[次の入力を待つ前に返信する](owned-routes.ja.md#次の入力を待つ前に返信する) |
| 46 / 40 | [Luve `4858a67` の3本](owned-routes.ja.md#複数ファイルのアプリを保存する) を保存する。利用者ソースの合計は64 KiBまで、1ファイルは32 KiBまで |
| 47 / 41 | [Ribuné の3,625関数](owned-routes.ja.md#複数ファイルのアプリを保存する)を保存し、Windows・Linux 向けのアセンブリと、不正な入力での診断を再現する |
| 48 / 42 | [Repolarium の画面](owned-routes.ja.md#git-の読取り中に画面を操作する)で Git の読取り中に選択を変更し、中断して再読込みする |
| 49 / 43 | [資料を指定して検索できる Luve](https://github.com/Cerune-Lang/Luve/pull/10) を保存する。IR 46・VM 40 の JSON が 2 MiB を超える経路で[最大 8 MiB](owned-routes.ja.md#複数ファイルのアプリを保存する)まで扱える |
| 62 / 55 | [商と余りを選ぶ例](../../examples/value_selection.ceru)で条件の位置、真偽と選んだ側の出力をたどる |
| 63 / 56 | [桁を取り出す例](../../examples/tuple_bindings.ceru)でタプルの型と要素の順序を保存し、分解後に `(12, 51)`、`[49, 50, 51]` を得る |
| 65 / 58 | [`const fn` で作った送信長の表](owned-routes.ja.md#関数で計算した表を読み戻す)を読み込むとき、初期化式を再計算して値と命令数を照合する |
| 66 / 59 | [送信待ちのパケット](../../experiments/images/packet_queue.ceru)で、[`match` が選んだ番号を `header` に渡し、読込み時に `[7, 2]` を再計算する](owned-routes.ja.md#選んだ整数を定数関数に渡す) |
| 67 / 60 | [パケット名の配列を読み戻す](owned-routes.ja.md#パケット名の配列を読み戻す)とき、NUL で観測所名と観測項目を区切った 2 個の名前と、合計 23 バイトの長さを再計算する |
| 68 / 61 | [気温を記録したパケットを読み戻す](owned-routes.ja.md#気温を記録したパケットを読み戻す)とき、`next_packet(FIRST, 21)` を再計算し、8 番のパケットに気温 `[20, 21]` が入ることを確認する |
| 69 / 62 | [受信状態を読み戻す](owned-routes.ja.md#届いたバイト数から残りを求める)とき、5 バイトと 8 バイトを受け取った場合に、残りが `[3, 0]` になることを確認する |

v0.13.0 では `inspect-image` で[同梱ソース、保存時の上限、入出力の命令](owned-routes.ja.md#保存した命令とソースを実行前に調べる)を実行前に確認できます。

[登録アプリの試験](../../tests/modules/project_images.rs)では停止理由、ソース位置、直前までの出力、実行記録を照合します。個々の機能は次の例で試せます。

- **値と型**　[配列のコピー](../../experiments/images/series.ceru)、[整数変換](../../experiments/images/instruction.ceru)、[標準モジュールの型と出自](../../experiments/images/optional_byte.ceru)。
- **区間の操作**　[関数に渡す読み取り専用スライス](../../experiments/images/borrowed_slice.ceru)、[NUL 検索](../../experiments/images/byte_search.ceru)、[UTF-8 の復号](../../experiments/images/utf8_slice.ceru)、[範囲の比較](../../experiments/images/section.ceru)。
- **実行時の入力**　[行入力](owned-routes.ja.md#保存したプログラムに行を渡す)は `--allow-stdin` で許可し、[引数](owned-routes.ja.md#保存したプログラムに引数を渡す)は `--` の後に渡します。Paletta の設定作成で[新規ファイルへの保存許可](owned-routes.ja.md#保存したアプリにファイル操作を許可する)を試せます。
- **行のコピー**　[2行の配列](../../experiments/images/rows.ceru)で元の行だけを書き換え、[31バイトと32バイトでの出力と停止位置](owned-routes.ja.md#長さの異なる行をまとめてコピーする)を確かめられます。
- **受信データのコピー**　[受信データの例](../../experiments/images/packets.ceru)では、元の配列の先頭を `Missing` に置き換えても、コピー先の `Data` から 6 を読めます。[実行試験](../../src/ir/image/tests/enum_arrays.rs)で保存前後の値とメモリの確保・保持・解放の回数を照合します。
- **レコードのコピー**　[CLI の試験](../../tests/main_entry/images.rs)では、文字列と数値の行を持つレコード、数値の行を2つ持つレコードをそれぞれコピーしてから、元の値を丸ごと置き換えます。前者のコピーには `"xy"` と `[[2]]`、後者には `[[3]]` と `[[2]]` が残ります。
- **送信待ちのパケット**　[キューの例](../../experiments/images/packet_queue.ceru)では、2バイトのヘッダーと可変長のデータを持つパケットを入れるため、キューに1件分の空きを予約します。追加の結果は1件目が `true`、2件目が `false` です。キューには1件目のヘッダー `[7, 2]` とデータ `[65, 66]` が残ります。

レコードのコピーとキューへの追加は、元のソースと保存した IR・VM で出力と実行履歴が一致します。[#728 で報告された例](https://github.com/Cerune-Lang/Cerune/issues/728#issuecomment-8161292636)のように、列挙値の `[string; 2]` に `concat("a", "b")` と `"B"` を入れた場合も、v0.13.0 で保存できます。どの実行方法でも `Some{names: ["ab", "B"]}` を表示します。

## 0.x で確かめる順序

1. 型と失敗の規則、標準 API、既存のテスト設定を同じ候補で確かめる。[公開版ごとの比較](ecosystem.ja.md)で各操作を使える版を確認する。
2. プロジェクトをビルドし、展開したアプリで旧版と同じ入力を試す。回帰は本体へ戻し、修正を使うプロジェクトで再現例を実行する。
3. 仕様案は採否と理由、外部ツールの制約は対象版と再現例、研究は検証方法と普段使う経路への影響を記録する。公開前に[親 Issue](https://github.com/Cerune-Lang/Cerune/issues/498)から全件を再確認する。

## 今回完了した調査と実装

- [#740](https://github.com/Cerune-Lang/Cerune/issues/740) では、[プロジェクトテストに複数行の期待出力を指定する機能](https://github.com/Cerune-Lang/Cerune/pull/750)を v0.13.0 に追加しました。`Cerune.test.toml` の `expect` に `stdout_lines = ["ready", "done"]` と書くと、各行末に LF を付けた出力と照合します。長い出力には `stdout_file = "expected/session.stdout"` を使えます。本文に違いがあると、最初に異なる行番号と行内のバイト位置が分かります。

- [#674](https://github.com/Cerune-Lang/Cerune/issues/674) では [Paletta の JSON ライブラリ](https://github.com/Cerune-Lang/Paletta/blob/072cfd822d2470ea866c3c5665e0d152781c3e5e/docs/json.ja.md)で空文字列、未指定、`null`、型違いを区別し、[名前付きの型に読み込む例](https://github.com/Cerune-Lang/Paletta/blob/072cfd822d2470ea866c3c5665e0d152781c3e5e/tests/json.ceru)を4経路で検証しました。[Luve](https://github.com/Cerune-Lang/Luve/blob/530f2b54efd6f37ac39489ee69ee2db8442eeafd/README.md) は検索再開の行番号を整数で受け取り、Native と WAT の公開関数を照合した結果を返せます。[配列の試験](../../experiments/containers/README.md)では1件ずつ読む効果と、入力を切り出すときに必要なメモリを調べました。

- [#198](https://github.com/Cerune-Lang/Cerune/issues/198) で[入れ子のブロックコメント](../../examples/formatting/comments.ceru)に対応。整形後も本文が残り、閉じ忘れた場合は一番外側の `/*` を指します。[VS Code 拡張](https://github.com/Cerune-Lang/Cerune-vscode/pull/2)でも入れ子の範囲を正しく強調表示できます。

- [#89](https://github.com/Cerune-Lang/Cerune/issues/89#issuecomment-7717075111) では[対話入力](line-input.ja.md)を確認しました。Linux で QBE、Windows で WAT を含め、入力を送る前に表示を受け取り、パイプを閉じると EOF になることを試しました。
- [#118](https://github.com/Cerune-Lang/Cerune/issues/118) の手順では、[観測記録を保存する例](observation-bundle.ja.md)を Git の対象外の `target/` にそろえました。
- [#254](https://github.com/Cerune-Lang/Cerune/issues/254#issuecomment-7716991953) と [#257](https://github.com/Cerune-Lang/Cerune/issues/257#issuecomment-7717008362) では[イベントと表示の担当](gui.ja.md)を決め、Windows の7作例で4実行器と Native の画素を比べました。
- [#173](https://github.com/Cerune-Lang/Cerune/issues/173#issuecomment-7716836111) は[引数で与えた seed の計算](dogfooding-inputs.ja.md)と、Parallax の独立した期待値、Fracta の停止位置を確認しました。
- [#243](https://github.com/Cerune-Lang/Cerune/issues/243#issuecomment-7716391755) では、[ELF ヘッダの読取りと整数の書込み](file-io.ja.md)を10経路、再配置の読取りを4実行器で照合しました。実行ファイルの生成と起動は Symnexa と LiseOS で追います。
- [#469](https://github.com/Cerune-Lang/Cerune/issues/469#issuecomment-7716427112) では、[Waves の計測](waves-measurements.ja.md)と[作例ごとの CI 計測](https://github.com/Cerune-Lang/Cerune/pull/470)を終えました。初回表示は4実行器とも個別送信が速く、Windows の Native で38画面を再生したときは一括送信が速くなりました。

[#337](https://github.com/Cerune-Lang/Cerune/issues/337)・[#371](https://github.com/Cerune-Lang/Cerune/issues/371)・[Repolarium の初期検証 #456](https://github.com/Cerune-Lang/Cerune/issues/456) は完了しました。

## 検証結果を追う Issue

- #498 では[型引数の検査](../../tests/support/generic_constraints.rs)を参照します。例えば整数を要求する関数に浮動小数点の値を渡すと、引数から型を推論した場合もその位置で理由が分かります。
- #338〜#340 では [v0.11.0 の移行試験](../distribution/compiler/README.md)を続け、[接続設定を変更する例](v1-readiness.ja.md)を更新します。
- #94 の変換、#268 の[コンパイル時間](../../experiments/timing/inventory_stages/README.md)、#469 の描画時間には、変更前の入力と比較手順を残します。

## 今後の検討項目

1. [C の通知試験](c-ffi.ja.md)で、登録解除と同時に届く値、満杯、終了順を確認できます。次は実アプリで受付順と停止位置を照合します。
2. [Linux 配布試験](../distribution/compiler/README.md)が記録する glibc の参照と実行環境を確認し、追加で試す OS を選ぶ。

## 関連プロジェクトの参照先

- [Sashimi#11](https://github.com/Cerune-Lang/Sashimi/issues/11) は RV64I と ELF、[Sashimi#2](https://github.com/Cerune-Lang/Sashimi/issues/2) は Cerune への移植。命令ごとのバイト照合を共有する。
- [Nerune#1](https://github.com/Cerune-Lang/Nerune/issues/1) はモデルの編集、[Nerune#2](https://github.com/Cerune-Lang/Nerune/issues/2) は操作列の差分検証、[Nerune#3](https://github.com/Cerune-Lang/Nerune/issues/3) はモデルの機能追加に使う容量の研究。Nerune 側で実験条件と反例を記録する。
- [stelle#17](https://github.com/Cerune-Lang/stelle/issues/17) は画像素材。ゲーム側で管理する。
