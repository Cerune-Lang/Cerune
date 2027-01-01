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
| [v0.13.0](../distribution/v0.13.0-notes.ja.md) | 表記の設定、標準 API、実行前の検査と配布 | [`let` と `infer`](syntax-profile.ja.md) を選び、[時刻表の検索](standard-library.ja.md#時刻表から一致する行を集める)を試す。[IR・VM の配布物](owned-routes.ja.md#保存したプログラムを配布する)を受取側で検査する。 |
| v0.14.0 開発中 | 字下げと条件の丸括弧、型の別名、値から始める関数呼出し、配列の変換と検索、整数の桁揃え、文字列の走査、関数本体の式表記、辞書と集合、対話入力 | [空席を探す例](../../examples/formatting/blocks.ceru)で `fmt --blocks` と `--conditions` を組み合わせる。[荷物の合計](collection-transform.ja.md)をループと `map`・`fold` で比べ、[パケットの番号](../../examples/packet_log.ceru)を 4 桁で表示する。[店名の中の月](../../examples/scalar_positions.ceru)をバイト位置から読む。 |
| 続く 0.x | 型と標準 API、実行環境、配布の安定化 | [開発の順序](#開発の順序と完了の目安)に沿って型と標準 API を検討し、[保存したアプリの検証結果](#保存したアプリで確かめたこと)を使って[旧版からの移行](v1-readiness.ja.md)を試す。 |
| v1.0.0 目標 | 言語仕様・公開 API・互換性・信頼性 | [全 Issue の判断](issue-triage.ja.md)と実機試験を揃え、互換性を約束する範囲を公開する。正式タグと公開にはプロジェクト責任者の明示的な承認が必要。 |

v0.10.0 では [Waves の画素と転送時間](gpu-rendering.ja.md)、[Git の読取りと TCP 送受信の取消](async-io.ja.md)を追えます。v0.11.0 では[配列の計算を WGSL に変換](compute.ja.md)し、CPU と照合できます。[映像2本](https://cerune.hokutaka.dev/examples/gallery/#one-star)の制作記録はギャラリーに残します。

## 開発の順序と完了の目安

v0.14.0 の開発では、[荷物を選ぶ例](../../examples/parcel_types.ceru)を使って三つの選択を確かめます。[型](type-choices.ja.md)は、どの値を渡せるかを決めます。[プログラミングパラダイム](https://github.com/Cerune-Lang/Cerune/issues/694)を比べると、ループで個数を数える場合と、判定関数を渡して配列を作る場合で、必要なメモリの違いが分かります。[構文プロファイル](syntax-profile.ja.md)では、どちらの処理にも同じ表記の設定を使えます。

次の表は、v0.14.0 から始める開発の優先順です。各版の配布範囲は、実装と検証の結果をもとに決めます。

| 順序 | 取り組むこと | 次へ進む目安 |
| --- | --- | --- |
| 1 | 型システム、プログラミングパラダイム、構文プロファイルを公式サイトで学べるようにする（[#763](https://github.com/Cerune-Lang/Cerune/issues/763)・[#694](https://github.com/Cerune-Lang/Cerune/issues/694)・[#654](https://github.com/Cerune-Lang/Cerune/issues/654)）。 | 日英の教材から同じ作例を実行できる。型の誤り、集計方法による確保量の違い、表記を変えても同じ結果になる理由を、公開版と開発版の対応範囲とともに確認できる。 |
| 2 | 開発版の[辞書と集合](collection-map-set.ja.md)を[在庫の例](../../examples/inventory_map.ceru)で使う（[#671](https://github.com/Cerune-Lang/Cerune/issues/671)・[#342](https://github.com/Cerune-Lang/Cerune/issues/342)）。 | 記録のない倉庫と増減の合計が 0 の倉庫を見分ける。同じキーの更新、削除、反復順、コピー後の独立性、上限に達したときに残る値を確かめる。[配列との比較](../../experiments/timing/README.md#在庫の記録を追加して倉庫番号で引く)で登録・検索の時間と使用量を測る。 |
| 3 | [型ごとに必要な操作](type-choices.ja.md#型ごとに必要な操作を指定する)（#763・#671） | [宣言の検索](../../examples/symbol_keys_by_type.ceru)では、型を指定した `key<T>` で同名の宣言をファイル番号ごとに探す。[配送伝票](../../examples/borrowed_operations.ceru)では、`T: Record` と `fn(borrow T) -> i64` で個数と重さを集計する。[荷物](../../examples/search_rows.ceru)と[回収対象](../../examples/recall.ceru)の検索では、行に加えて検索条件も借りたときの使用量を比べる。[ハッシュ表](collection-hash.ja.md)にハッシュ値の計算とキーの照合を行う関数を保存し、[表を借りて](borrowed-records.ja.md)衝突時の結果、コピー回数、失敗した式を確かめる。 |
|   | 集計の結果とエラーの型（#763・#671） | [行と列の集計](collection-transform.ja.md#箱ごとの記録と-2-列の表から同じ合計を求める)でコピーに必要な容量と列の長さが違うときの戻り値を比べる。[最初のエラーで集計を終える例](collection-transform.ja.md#最初のエラーで集計を終える)で、関数の戻り値から型を推論し、エラーを返した要素とその後に実行する処理を確かめる。[荷物ごとの重さ](../../examples/parcel_weights.ceru)で、行を借りて配列を返す `map_rows` と合計だけを求めるループの[使用量と呼び出し順](../../experiments/timing/calls.ja.md)を確かめる。 |
| 4 | [在庫の集計を 5 通りに書く](inventory-paradigms.ja.md)（#694） | ループ、値からの呼び出し、`fold`、列ごとの配列、抽出後の集計で、記録のない倉庫と増減が 0 の倉庫を区別できます。計算の順序と呼出し先を追い、243 通りの構文設定で出力と桁あふれの位置を照合し、コピー回数、確保量、[コンパイルと実行の所要時間](../../experiments/timing/inventory_stages/README.md)を比べます。 |
| 5 | [関数の戻り値を式で書く](syntax-profile.ja.md#関数の戻り値を式で書く)（[#306](https://github.com/Cerune-Lang/Cerune/issues/306)） | `function_bodies` を `let`、`infer`、ブロック、条件の丸括弧と組み合わせます。整形前後で型、評価順、停止理由を照合し、CLI とエディタでそれぞれの原文の位置を確認します。[対話入力](syntax-profile.ja.md#対話入力で-else-を続ける)では次の行に `else` を書けます。[REPL の設定](../reference/cli.ja.md#対話入力の表記を設定する)（[#775](https://github.com/Cerune-Lang/Cerune/issues/775)）を変え、同じプログラムをプロジェクトで実行したときと結果を比べます。 |
| 6 | [周辺プロジェクト](ecosystem.ja.md)で試す | [Repolarium の差分検索](../../experiments/timing/README.md#repolarium-の差分検索を比べる)では同じ行を同じ順に選択でき、例を最後まで実行するために必要な動的配列の容量は 328 バイトから 128 バイトに減りました。公開版と開発版で移行手順とテスト結果を確認します。 [Paletta](../../experiments/timing/README.md) では公開関数の一覧を逆順にして、最初に報告する差異と名前の比較回数を確認しました。 |

**候補を選ぶ手がかり**　[型ごとの検討例](type-choices.ja.md)では、`char`、`unit`、`never`、再帰型などについて、今の型で書ける例と、型検査や実行時に追加で確かめたいことを挙げています。まず既存の型と標準ライブラリで例を書き、どの誤りを防ぐために新しい規則が必要かを調べます。

次に検討する表記には、文末のセミコロン、クロージャや関数呼び出しの短縮形、よく使う設定の組み合わせがあります。たとえば、記号を省くと引数の評価回数が変わる案には、言語機能として評価規則を定める必要があります。

### 開発中に続ける検証と配布の準備

機能ごとに実装、回帰試験、日英の解説をそろえます。実行結果は[同じ処理を複数の方法で書いた例](#同じ処理をどう書けるか)と、手計算などで独立に求めた期待値で確かめます。関連する課題と再現手順は [Issue 一覧](issue-triage.ja.md)に記録します。

| 対象 | 作業 | 確認すること |
| --- | --- | --- |
| 容量管理 | 未統合のコミットと作業中のファイルを保護し、統合済みで変更のない作業ツリーを片付ける。 | Cargo の共有キャッシュと自動回収の対象を確認する。Git の再梱包前後でブランチやタグの参照先が一致し、固定した依存先を引き続き使える。 |
| 回帰試験 | 固定例のファイルを小さくする。[配列のコピー](verification.ja.md)では、長さや更新位置を変えた入力を生成し、元の配列を更新してもコピーに以前の値が残るか調べる（[#755](https://github.com/Cerune-Lang/Cerune/issues/755)・[#700](https://github.com/Cerune-Lang/Cerune/issues/700)）。 | 全バックエンドで従来と同じ誤りを検出できる。失敗した入力を乱数の種から再現し、縮めた例を単独でも再実行できる。 |
| 生成先 | Cerune のリポジトリ内で、必要な[コード生成先](owned-routes.ja.md)を選んで組み込めるようにする（[#742](https://github.com/Cerune-Lang/Cerune/issues/742)・[#732](https://github.com/Cerune-Lang/Cerune/issues/732)・#103）。 | 型と評価順は共通の処理で決まり、生成・リンク・起動の各段階で必要なツールが分かる。生成先を増減しても、共通の経路で出力・停止位置・実行記録が一致する。 |
| 標準 API | [作例](#同じ処理をどう書けるか)から[標準 API](standard-library.ja.md)に加える操作を選ぶ（[#342](https://github.com/Cerune-Lang/Cerune/issues/342)）。 | 空入力、容量の上限付近、途中で止まる入出力を試す。[経路ごとの対応表](v1-readiness.ja.md#操作ごとの対応表)に戻り値、処理済みの量、再試行の条件、未対応時の診断を記す。 |
| 配布 | [同じ配布候補で旧版からの移行と安全性・信頼性を確認する](v1-readiness.ja.md#リリース判定に残す記録)（[#498](https://github.com/Cerune-Lang/Cerune/issues/498)）。 | 旧設定、保存した IR・VM、展開したキットで動作を照合し、権限不足・配布物の破損・取消後の解放を検査する。必須の修正と判断待ちがともに 0 件になったら、候補のコミットと試験結果を示して承認を求める。 |

## 同じ処理をどう書けるか

各段階と並行して、[同じ処理を複数の書き方で試します（#694）](https://github.com/Cerune-Lang/Cerune/issues/694)。たとえば、数列から条件に合う値を数えるとき、ループに判定を直接書くことも、[判定関数を渡す](../../examples/thresholds.ceru)こともできます。入力と呼出し上限をそろえると、関数をもう1段呼べるときに結果が一致し、上限が低いとどの呼出しで止まるかを確かめられます。

| 完了した課題で学べること | 比較する例 | 応用例と次の課題 |
| --- | --- | --- |
| 複数の値を渡して取り出すには（#673） | [桁を取り出す例](../../examples/tuple_bindings.ceru)と名前付きの値を比較する。分解する式の評価回数と取り出した配列の独立性を調べる | [検索結果の位置](../../examples/line_sizes.ceru)（#671）から[文字列の分割](../../examples/split_fields.ceru)（#675）へ。改行位置だけを使う例と、両側の文字列を使う例を比べる |
| 条件から一つの値を得るには（#105） | `if` 文と式で、条件を調べる順と実行した側を比べる | v0.13.0 の [`const fn`（#678 完了）](constants.ja.md) で[送信長の表](../../examples/packet_sizes.ceru)を作る。同じ関数を実行時に呼び、4 件とも `[4, 4, 4, 8]` と一致することを確かめる |
| 失敗を呼出し元へ返すには（#341） | [ポート番号の読取り](../../examples/modules/port.ceru)で `?` を同じ失敗を返す `match` に書き換え、戻り値と出力順を比べる。途中で止まる例では原因の式も確かめる | [ファイル](file-io.ja.md)の読み書きが途中で止まったとき、処理済みのバイト数と再開位置を確かめる（#677） |
| 取得済みの資源をいつ解放するか（#672） | [予約の例](scope-exit.ja.md)で2件目の取得に失敗した場合の解放順を確かめ、次の呼出しで使える容量を調べる | [受信を途中で取り消す例](../../examples/network/scoped_receive.ceru)で結果の回収と切断の順を追う（#676）。OS のハンドルでも取得と解放を追う（#669） |

各例では名前と単位から値の意味が読めるようにし（[#699](https://github.com/Cerune-Lang/Cerune/issues/699)）、実行とは独立に期待値を求めます（#700）。同じソースを複数経路で動かすときは、値、外部操作の順、停止理由と位置を照合します。書き方を変えたときは、[生成した命令](ir-stages.ja.md)から対応する式をたどり、コピー回数、確保量、コンパイル時間と実行時間の差を調べます（#103・#133・#268）。

### 型に名前を付けて検索結果を読む

v0.14.0 開発版では、[型の別名](type-aliases.ja.md)で、数値や関数が何を表すかを示せます。[型の候補を比べる資料（#763）](type-choices.ja.md)と合わせて、[配列の検索（#671）](https://github.com/Cerune-Lang/Cerune/issues/671)で試せます。

- [荷物の重さ](../../examples/parcel_types.ceru)では `type Mass = i64;` と書き、`Predicate<Mass>` で 500 g を超えるか調べます。ループで数えた 3 個と、`filter` が返す `[550, 700, 550]` の長さが一致します。[同じ重さを使う例](../../examples/parcel_limits.ceru)では、`any` は最初の 550 g で `true`、`all` は先頭の 500 g で `false` を返します。
- [名前順に並べた関数の一覧](../../examples/symbol_lookup.ceru)では `Line` がソースの行番号です。`ordered::equal_range_by` が `size` に返す `(3, 5)` は、配列の添字 3 から 5 の手前までを表します。その 2 件の行番号は 3 と 10 です。

### 時刻表の行を選ぶ二つの書き方

[構文プロファイル](syntax-profile.ja.md)で宣言、ブロック、条件の書き方を選んだ後も、ループに判定を書く方法と、関数を渡す方法を一つのプログラムで使えます。どの生成先でも、型・評価順・値の受け渡しは[言語仕様](../reference/language.ja.md)に従います。

v0.13.0 の[時刻表](../../examples/matching_rows.ceru)では、検索語の「港」を取り込んだ `fn(string) -> bool` を [`positions_if<T>`](../../src/standard/collections_select.ceru) に渡します。借りた行の要素型と関数の引数型から `T` は `string` に決まります。判定関数は先頭から各行を値で 1 回ずつ受け取ります。

データの置き方にも注目します。行の本文は元の配列に置き、表示する行の添字 `[1, 3, 4]` だけを結果に保存します。`borrow lines[2 .. 5]` で一部を渡すと、添字はその先頭から数えた `[1, 2]` です。元の配列で表示するときは各添字に 2 を足します。

- [64 行の計測](../../experiments/timing/README.md#港を含む行の添字を集める)の `sparse` では、3通りの書き方で `[3, 19, 35, 51]` が見つかります。`bytes` は全行分の添字を先に予約し、ループで各行をバイト列にして探します。`select` は `contains` を使う判定関数を渡し、見つかった添字を保存する空きが足りなくなると配列を広げます。所要時間と配列の使用量には、バイト列のコピーと予約する容量も影響します。
- [判定が途中で止まる試験](../../tests/modules/stable_order.rs)では、`[2, 7, 0, 1]` を順に調べ、各値を表示してから `6 / n > 1` を判定します。HIR・MIR・SSA・VM と各 SSA 最適化後で、命令の並びが変わっても、出力が `2`、`7`、`0` の順で終わり、`6 / n` のゼロ除算で止まることを照合します。
- 同じループで `contains` を直接呼ぶ `direct` と、判定関数を渡す `select` はともに88バイトの配列容量で成功しました。87バイトでは戻り値を作るときに停止します。[通常の LIR と SSA から作った LIR](lir-observation.ja.md)で呼出し先を調べ、どちらのソースで容量が必要になったか確かめられます。

### 書き方を選ぶときに試すこと

新しい記法を提案するときは、今の例から省ける手順、型検査で見つけられる誤り、診断やコード生成に必要な変更を並べて採否を考えます。

| 検討する書き方 | いま使える例 | 次に照合すること |
| --- | --- | --- |
| 値に操作を続けて書く | [点の移動](../../examples/point_path.ceru)で `start.move_right(5).climb(2)` と `climb(move_right(start, 5), 2)` はどちらも `(15, 22)` を返す。元の点は `(10, 20)` のまま | 名前を指定した関数を呼ぶ方式で、引数の評価回数と順序を確認した。型ごとに呼出し先を選ぶ必要があるときは、同名の関数の見つけ方と診断を検討する。 |
| 宣言型の検索 | [SQLite の例](../../examples/sqlite/app/table_count.ceru)で `WHERE` に選ぶ条件、`ORDER BY` に順序を書く | 時刻表の元の添字を保存し、その順に「港」を含む行を取得する。同じ文面の行が複数あっても添字が一致するか調べる |
| 並列計算 | [画素の差](compute.ja.md)を 1 件ずつ、または SIMD で 4 件ずつ計算する | 5 画素で CPU の `--workers 1` と `--workers 2` を試し、結果の並びを SIMD と照合する。複数の画素で桁あふれを起こし、報告する位置を比べる |
| 専用言語（DSL）とコード生成 | [試験の設定](../../examples/project/Cerune.test.toml)に期待する出力と停止位置を書ける。[計測用の Rust コード](../../experiments/timing/matching_rows.rs)は入力表から Cerune のソースを作る | 同じ入力表から試験を生成する。生成した式に型エラーがあれば、診断から入力表の該当欄をたどれるか確かめる |

## 次の配布版で何を揃えるか

1. **周辺プロジェクトで必要な操作を確かめる。** [型引数付きの宣言](../../examples/generic_pairs.ceru)や[関数値](../../examples/thresholds.ceru)を試す。Sashimi が書いた Object を Symnexa で読み、Ribuné が生成した命令から元の式をたどる。[Paletta の保存例](owned-routes.ja.md#保存したアプリで子プロセスを実行する)で起動を許可した対象と実行結果を確かめ、Luve で同じ記録を読む。
2. **本体を修正し、元の例を再実行する。** 不具合を再現する短い例を残す。Parallax で経路間の差、Fracta で停止位置を検査する。命令や条件を意図的に変え、試験が誤りを検出できるか確かめる。[Lean と K で調べた規則](lean-k-verification.ja.md)には、証明や比較が及ぶ範囲を添える。
3. **同じ候補で旧版からの移行を試す。** [公開版と開発版](v1-readiness.ja.md)で同じ入力を使い、実行結果と[コンパイル時間・メモリ](compiler-roadmap.ja.md)を比べる。関連するコードを整理し、日英の説明と Issue に再現手順、結果、残件を記録する。
4. **検証した 0.x を配布する。** 候補の CI、CodeQL、展開後の実行、旧版からの移行を確認する。公開後は [setup-cerune](https://github.com/Cerune-Lang/setup-cerune) で版を指定して通常の試験を実行する。開発版が必要な試験には、使ったコミットと理由を残す。

[親 Issue #498](https://github.com/Cerune-Lang/Cerune/issues/498) に候補ごとの結果と残件を集めます。次の 0.x の内容は、実アプリで必要になった操作と回帰試験の結果から決めます。

## 保存したアプリで確かめたこと

開発版で保存したアプリを読み戻し、元のソースから実行した結果と比べました。

- [保存した IR・VM](owned-routes.ja.md) で行入力、引数の取得、[ファイルの読取りと新規保存](owned-routes.ja.md#保存したアプリにファイル操作を許可する)を試せる。[複合値の比較](../../experiments/images/section.ceru)も再生できる。
- Symnexa の `apply` を[上限の 2 MiB 以内で保存](owned-routes.ja.md#大きな-ir-を保存する仕組み)できた。Sashimi の [Object](owned-routes.ja.md#列挙値の中の配列をコピーする) を読み、[Symnexa で再配置した命令と ELF](owned-routes.ja.md#標準モジュールを含めて32-kibを超える場合) を再現できた。[機械語と式の対応](owned-routes.ja.md#機械語から元の式をたどるアプリを保存する)を1,141関数のアプリでも再現できた。
- Paletta の検証アプリ3本を保存し、許可したコンパイラで検証を再実行できた。stelle と Tocori で[次の入力を待つ前の返信](owned-routes.ja.md#次の入力を待つ前に返信する)を確認した。
- [資料検索を拡張した Luve の3本](owned-routes.ja.md#複数ファイルのアプリを保存する)は IR 49・VM 43 を使った。[Paletta #19 採用後](https://github.com/Cerune-Lang/Luve/blob/4c96835d9c723ef32d5b9dfabc901b767adc54d1/README.md#サーバーを保存して起動を確かめる開発版)は3本とも関数が 2,048 個を超え、IR 50・VM 44 を使った。`luve-exports` はソースが合計 64 KiB を超え、IR 47・VM 41 を使った。
- [Ribuné](owned-routes.ja.md#複数ファイルのアプリを保存する) では保存した IR・VM から Windows・Linux 向けに同じアセンブリを生成できた。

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
