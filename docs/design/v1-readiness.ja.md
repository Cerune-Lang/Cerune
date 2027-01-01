# v1.0.0 に向けて何を確かめるか

[English](v1-readiness.en.md) · [親 Issue #498](https://github.com/Cerune-Lang/Cerune/issues/498) · [作業一覧](issue-triage.ja.md) · [ロードマップ](language-roadmap.ja.md)

[v0.13.0 の変更点](../distribution/v0.13.0-notes.ja.md)で、インストール方法、プロジェクトの表記設定、標準 API、IR と VM の配布手順を確認できます。旧版からの移行には、更新前のソース、設定、保存済みのファイルを使います。

公開版 [v0.12.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.12.0) は [1cd4dd3a](https://github.com/Cerune-Lang/Cerune/commit/1cd4dd3aac3d781ace4eca598f0d480428bad7ce) から作成しました。[v0.11.0 からの変更](https://github.com/Cerune-Lang/Cerune/compare/v0.11.0...v0.12.0)には、バイト列の読取りと書込み、失敗を処理する binding-else があります。公開版は `cerune --version` と配布ファイルの SHA-256、[開発版](https://github.com/Cerune-Lang/Cerune/compare/v0.13.0...master)はビルドに使ったコミットで照合します。

**v1.0.0 の判断は保留です。** 例えば、非同期で Git を照会するアプリは `run` で動きますが、現在の `build native` は非同期操作を検出すると生成を止めます。利用者が選べる配布方法、対応する API、更新後も動く例をそろえてから、どこまで互換性を約束するか決めます。

## 着手順

[ロードマップ](language-roadmap.ja.md)の順に、候補ごとに次の試験を繰り返します。最初の調査は [3f2bb5d7](https://github.com/Cerune-Lang/Cerune/commit/3f2bb5d7f1f1442d8f3fd5a2d26e10f2b61938bb) を基準にしました。表の 1〜4 の最初の実装は [95122e4d](https://github.com/Cerune-Lang/Cerune/commit/95122e4d32150ed11bd554cdce9dccf77ba5f132) までに統合されました。配布候補は同じコミットからビルドし、実際に展開したキットの結果を [#498](https://github.com/Cerune-Lang/Cerune/issues/498) に記録します。

| 順序 | 何を試すか | 合否の見方 |
| --- | --- | --- |
| 1. 試験の再現 [#755](https://github.com/Cerune-Lang/Cerune/issues/755)・[#700](https://github.com/Cerune-Lang/Cerune/issues/700) | [生成結果の比較](verification.ja.md)で、34 例 × 5 形式の期待値を展開し、全文を比較する。配列のコピーを乱数の種と例番号で再現する。 | 命令やソース位置を 1 か所変えると、どの行が違うか分かる。元の配列を更新してもコピーには更新前の値が残る。 |
| 2. コード生成先 [#742](https://github.com/Cerune-Lang/Cerune/issues/742)・[#732](https://github.com/Cerune-Lang/Cerune/issues/732) | QBE を組み込む場合と省く場合で `cerune backends --json`、`emit-qbe`、`observe` を試す。 | 一覧で生成形式、対象環境、必要なツール、リンクと実行の確認状況が分かる。組込みを省いた QBE の要求は入力や出力を開く前に診断し、共通の生成先は同じ結果になる。 |
| 3. プロジェクトの表記 | [#646](https://github.com/Cerune-Lang/Cerune/issues/646)・[#654](https://github.com/Cerune-Lang/Cerune/issues/654) の `let` と `infer`、[#306](https://github.com/Cerune-Lang/Cerune/issues/306) の[ブロックの書き方](syntax-profile.ja.md)、[条件を囲む丸括弧の有無](syntax-profile.ja.md#条件全体を丸括弧で囲むか選ぶ)、[関数本体の式表記](syntax-profile.ja.md#関数の戻り値を式で書く)を CLI とエディタで比べる。 | `let` と `infer` の設定 9 組で 4 通りの宣言を試し、出力 `7` と `1 / x` の停止位置を確認する。ブロック、条件、関数本体の指定を加えた [243 通り](../../tests/modules/project_fmt.rs)で、呼出し順を表す `1`、`2`、`1`、合計の `3`、`else` 節の `4` が順に出ることと、再整形しても同じコードになることを確認する。 |
| 4. 標準 API [#671](https://github.com/Cerune-Lang/Cerune/issues/671)・[#675](https://github.com/Cerune-Lang/Cerune/issues/675)・[#694](https://github.com/Cerune-Lang/Cerune/issues/694) | 架空の時刻表で `港` を含む行をバイト列で探す方法、`contains` を直接呼ぶ方法、`positions_if` に `contains` を使う判定関数を渡す方法を比べる。 | 空の入力と 64 行中 0・4・64 件の一致で、添字が元の順に並ぶ。4 実行器で時間と必要な配列上限を記録する。 |
| 5. 更新と配布 [#498](https://github.com/Cerune-Lang/Cerune/issues/498)・[#729](https://github.com/Cerune-Lang/Cerune/issues/729) | [旧版の入力](#更新前のプログラムを試す)と展開した候補で、登録アプリと保存したファイルを試す。 | 出力と停止位置を照合し、古い許可、破損、読み手の対応版を確認する。[公開判断](#リリース判定に残す記録)に必要な修正と判断待ちの件数を記録する。 |

v0.14.0 開発版では、手順 3 と 4 に次の確認を加えます。

- [探索の例](../../tests/formatting/routes.rs)では、`Samples<Reading>` の表記を保ちながら、`if (reading > 18) {` と `if reading > 18:` を使います。ループと `position_if` が 17、19 の順に調べ、どちらも添字 1 を `Some{value: 1}` として返します。
- [荷物の重さ](../../examples/parcel_limits.ceru)を 500 g と比べます。`filter` は `[550, 700, 550]` を返し、`any` は 2 個目、`all` は 1 個目で判定を終えます。[名前順の一覧](../../examples/symbol_lookup.ceru)では、`ordered::equal_range_by` が `size` に一致する範囲 `(3, 5)` と、`remove` を入れる位置 `(3, 3)` を返します。
- [5 箱と外箱の合計](collection-transform.ja.md#箱ごとの記録と-2-列の表から同じ合計を求める)が `fold_rows` と `try_zip_fold` のどちらでも 1,650 g になることを確かめます。[配列の試験](../../tests/dynamic_arrays.rs)では、配列用ヒープの上限が 40 バイトなら、行を借りる `fold_rows` で集計できます。行を値で渡す `fold` に変えると、2 箱分の重さをコピーするために 16 バイト加わり、56 バイトで完了します。
- [軸の長さの検査と層の接続](collection-transform.ja.md#最初のエラーで集計を終える)では、最初の `Err` までに読んだ要素と、その後に呼び出し元で行った処理を確かめます。ゼロ除算や配列の容量超過では、実行が止まった式と直前までの出力を比べます。

各段階で [コンパイル時間とメモリ](compiler-roadmap.ja.md) も測ります。標準 API を検討するときは、Repolarium の Git レコードや Symnexa の ELF を読む操作で、空入力、NUL、途中で切れたデータ、容量上限を試します。

## 一つの候補で周辺プロジェクトを試す

[アプリの版](ecosystem.ja.md)、コンパイラのコミット、対象 OS を一緒に記録します。例えば Ribuné のパーサーの試験は v0.11.0 で通ります。生成した命令を検査するプログラムは Symnexa が `bytes::encode_u32_le` を使うため、v0.12.0 のキットで検査できます。次の候補も同じ手順で比較します。

| いつ | 確認すること |
| --- | --- |
| 開発中 | 例を固定して [9項目](ecosystem.ja.md)を同じ開発コミットで再実行する。原因を調べるときはコンパイラか依存ライブラリのどちらか一方だけを更新する。 |
| 0.x の候補を作ったとき | [配布キット](../distribution/compiler/README.md)と従来のコンパイラで同じプロジェクトを試す。新機能が必要な例には、使い始められる版と診断を添える。以前から動く例は出力、停止位置、出自を比べる。 |
| 公開後 | 通常の CI を検証済みのキットに切り替え、コンパイラをビルドしていた回数と所要時間を前後で比べる。経路の差分検証には、比較する版を明記して両方を使う。 |

[Issue 一覧](issue-triage.ja.md)の各項目について、安定版に必要な修正は実装と回帰試験まで、提案は採否と理由まで、研究は対象となる実験と互換性への影響まで確認します。次の候補を試すときは新たに報告された問題も加えます。

### 保存したアプリを検証する順序

[#81 の試験](https://github.com/Cerune-Lang/Cerune/issues/81#issuecomment-8135173199) では、公開 10 プロジェクトの登録アプリ 30 本を IR と VM の両方に保存して読み込みました。実行結果を比較した例には、再起動後のキーで応答が変わる Cordette と、[読取り先を省くと停止する Ribuné の照合器](https://github.com/Cerune-Lang/Cerune/issues/81#issuecomment-8141159639) があります。次の候補では、アプリごとに入力と許可を記録し、再実行まで確認した件数も示します。

v0.13.0 で [しきい値の例](../../examples/thresholds.ceru) を試すには、リポジトリのルートで新しい出力名を指定します。次の例は保存した命令を実行する前に内容を調べます。

```sh
cerune build ir examples/thresholds.ceru --include-sources -o thresholds.ir.json
cerune build vm examples/thresholds.ceru --include-sources -o thresholds.vm.json
cerune inspect-image ir thresholds.ir.json --json
cerune inspect-image vm thresholds.vm.json --json
```

[`inspect-image` の結果](owned-routes.ja.md#保存した命令とソースを実行前に調べる) で、`format_version` は IR が 70、VM が 63 です。`image_sha256` でファイル全体を、`sources.files` で同梱ソースを照合します。`operations` は未使用の関数も含む操作の一覧です。実行者は `limits` と必要な許可を確認します。新しいディレクトリに両ファイルを移し、`cerune run-image ir thresholds.ir.json` と `cerune run-image vm thresholds.vm.json` を実行すると、どちらも `4`、`2` の順に表示します。

この例では `count` から判定関数を呼ぶため、呼出し上限を 1 にして保存すると、最初の表示に先立って 10 行目の `invoke` で止まります。判定をループに直接書いた例と比べるときは、関数を 1 段深く呼ぶ分も確認します。[取り込んだ値の順序を入れ替えた試験](../../src/ir/image/tests/captured_dispatch.rs) では、読込み時の診断を確認できます。

[#728](https://github.com/Cerune-Lang/Cerune/issues/728) の [パケットの例](../../experiments/images/packet_queue.ceru) では、予約した 1 件分の枠に追加する結果が `true`、`false` の順になり、最初のヘッダー `[7, 2]` と本文 `[65, 66]` が残ります。[配布版 v0.12.0 での試験](https://github.com/Cerune-Lang/Cerune/issues/729#issuecomment-8181931033) では、当時の開発版 `e5ccb7d6` が保存した IR 66・VM 59 を読むと `invalid image`・`invalid VM image` で終了しました。この場合はまず読み手の対応版を調べます。同じ版番号を表示する開発版でも、[使用した標準モジュールの本文が変わる](https://github.com/Cerune-Lang/Cerune/issues/729#issuecomment-8165228968) と読込み時に停止する例があります。

次の表は、保存したファイルを配布するときに残る確認です。

| 課題 | 次の試験と判断 |
| --- | --- |
| [#729 配布内容と対応版](https://github.com/Cerune-Lang/Cerune/issues/729) | [配布と受取時の検査](owned-routes.ja.md#保存したプログラムを配布する)で、保存ファイル、目録、検査用ハッシュを照合する。実行器は梱包時に読み込めた版と SHA-256 を記録し、保存時のコンパイラは配布者のビルド記録で確かめる。[欠落、改変、許可の不一致](../../tests/main_entry/image_release.rs) と [旧版の実行器による再生](../../tests/modules/upgrade_v012.rs) を試す。配布元の認証には信頼できる署名が必要。 |
| [#734 関数値と `attempt`](https://github.com/Cerune-Lang/Cerune/issues/734) | v0.14.0 開発版で [`attempt` の公式例 9 本](owned-routes.ja.md#ゼロ除算を受け取って処理を続ける)を IR 71・VM 64 に保存し、ソースから実行したときと出力・観測記録が一致した。配布前に[配列の試験](../../src/ir/image/tests/runtime_attempt/arrays.rs)を使って、借りた範囲の外を読んだときの停止位置と、代入が失敗した後も次の呼出しが 32 バイトの上限内で動くことを確認する。 |
| [#733 通信・DB・外部 C 関数](https://github.com/Cerune-Lang/Cerune/issues/733) | 保存時と検査時には外部操作を起こさず、起動時に登録名、型、許可を照合する方法を確認する。試験用の応答、実行ごとの一時 DB、試験用 C 関数を使って、途中までの更新と解放の順序を比べる。 |

### 保存前後の実行を比べる

[Paletta の設定作成](https://github.com/Cerune-Lang/Paletta/blob/04659c29d52734bf7b2c46269787a452bddc55aa/src/configure.ceru)を例に、[開発版での測定結果](https://github.com/Cerune-Lang/Cerune/issues/81#issuecomment-7901171225)と候補を次の手順で比較します。

1. 同じソースと引数で HIR・MIR・SSA・VM を試し、保存した IR・VM でも実行します。[ファイル操作の許可](owned-routes.ja.md#保存したアプリにファイル操作を許可する)を毎回確認し、各実行に同じ初期状態のディレクトリを用意します。
2. 作成したバイト列、既存ファイルの内容、停止前の出力、理由と位置を比べます。観測を有効にして同じ入力からやり直し、実行結果と記録を確認します。
3. ソース合計と保存後の JSON のバイト数を測ります。VM の作成時も先に IR を検査するため、どの段階で止まったかを記録します。保存に成功した例では起動から終了までの時間と最大常駐メモリも比較します。

### Paletta で設定ファイルを作る

Windows x64 で v0.12.0 と [開発版 17f5318f](https://github.com/Cerune-Lang/Cerune/commit/17f5318f577ef0bbd54166df953a58452563f668) の配布キットを比較しました。上の Paletta の `configure` に、Windows 用と Linux 用の架空のパスを渡す場合、作成先に同名のファイルがある場合、引数が足りない場合の 4 通りです。実行ごとに空の作業場所か、`process.json` に `keep` と書いた作業場所を用意し、この名前への新規作成だけを許可しました。

- 2 版で延べ 10 経路、記録あり・なしの計 80 回で、出力とファイルの内容が期待値に一致しました。同名のファイルがある場合は `std:fs` の `190..237` バイトで `already-exists` となり、`keep` が残りました。
- 同じ版の記録は経路間で一致しました。版をまたぐと `std:string` の分岐 3 か所で `NodeId` が変わりました。ファイル名と本文、バイト位置、分岐の結果と順序で同じ処理を確認できます。
- 入力は標準モジュールを含めて 21,727 バイトです。開発版では IR が 1,564,409 バイト、VM が 1,252,733 バイトになりました。v0.12.0 は標準モジュールを含むアプリの保存時に停止するため、表の下 2 行は開発版だけを測りました。

表の各欄は **起動から終了までの時間（ms） / プロセスの最大ワーキングセット（KiB）** の中央値です。`windows`、`C:\example folder\cerune.exe`、`C:\example folder\empty` を渡し、記録をオフにして 1 回ずつ予備実行した後、順番を変えながら各 7 回測りました。開発版の MIR は最長 421.51 ms かかりました。次回は同じ条件でばらつきも確認します。

| 実行方法 | v0.12.0 | 17f5318f |
| --- | ---: | ---: |
| HIR | 63.58 / 16,820 | 64.57 / 16,852 |
| MIR | 73.26 / 21,080 | 75.24 / 21,036 |
| SSA | 119.89 / 33,832 | 125.76 / 33,900 |
| VM | 66.04 / 18,448 | 61.74 / 18,452 |
| IR 38 | — | 69.54 / 17,196 |
| VM 33 | — | 61.39 / 13,896 |

## 実装状況と優先度の案

「必須」は v1.0.0 で保証したい振る舞い、「目標」は実例を基に採否を決める追加機能、「研究」は独立に検証する課題です。右端に次の確認作業を示します。

| 分野 | v0.13.0 で使える機能 | 優先度 | 確認作業と担当候補 |
| --- | --- | --- | --- |
| 型・所有 | [型引数付き関数](generic-functions.ja.md)と [enum](sum-types.ja.md)、[読取り専用の引数](slice-parameters.ja.md)、[再帰呼出し](recursion.ja.md)は実装済み | 必須 | 評価順、コピー、借用終了後の値、呼出し深さ、容量不足を照合する。 |
| 型の別名 [#763](https://github.com/Cerune-Lang/Cerune/issues/763) | 開発版の[型の別名](type-aliases.ja.md)で、重さに `Mass`、重さの配列に `Batch<Mass>` と名前を付けられる。 | 目標 | [別名を使う試験](../../tests/modules/type_aliases.rs)で、元の型を直接書いたときと生成する命令を比べる。別名を使った位置を確かめ、保存した IR・VM でも同じ値が得られるか調べる。[ほかの候補](type-choices.ja.md)は使い道ごとに検討する。 |
| 型引数 | [`type Pair<T>`](../../examples/generic_pairs.ceru)、[型と長さの推論](../../examples/generic_inference.ceru)、[数値の型制約](../../examples/generic_constraints.ceru)に対応。 | 目標 | 省略しても明示指定と同じ関数が選ばれることを確かめる。[複数モジュールの試験](../../tests/modules.rs)で `Pair<string>` のコピーを更新した後、元の値「海」と新しい値「波」、型の定義と使用箇所を照合する。 |
| 関数値とパターン | [判定関数の受渡し](../../examples/count_matching.ceru)、値を取り込む[無名関数](../../examples/thresholds.ceru)、`invoke`、`match` のガードと網羅性検査に対応。 | 目標 | 利用者が定義する型制約、入れ子のパターン、再帰的な値の格納と解放は検討中。 |
| 型の推論・分岐・タプル | [#105](https://github.com/Cerune-Lang/Cerune/issues/105) の配列反復での `infer` 省略、`else if` と [`if` 式](../../examples/value_selection.ceru)、[#673](https://github.com/Cerune-Lang/Cerune/issues/673) の [入れ子の分解と `_`](../../examples/tuple_bindings.ceru) を v0.13.0 で使える。 | 目標 | `report(17, 0)` で割り算を飛ばし、`0` と `17` を表示する。タプルは右辺の評価回数と順序、取り出した配列を更新したときの元の値を [照合する](product-types.ja.md)。 |
| コンパイル時の計算 | v0.13.0 では [`const fn`](constants.ja.md) に文字列、固定長配列、レコード、列挙値を渡せる（[#678](https://github.com/Cerune-Lang/Cerune/issues/678)・[#747](https://github.com/Cerune-Lang/Cerune/issues/747)）。 | 目標 | [送信長の表](../../examples/packet_sizes.ceru) `[4, 4, 4, 8]` と実行時の計算を照合する。[上限超過や桁あふれの位置](../../tests/constants/functions.rs) と [保存した値や命令数を書き換えたときの診断](../../src/ir/image/tests/constant_records.rs) も確認する。 |
| 演算と失敗 | [#341](https://github.com/Cerune-Lang/Cerune/issues/341) では [型付き宣言の `?`](error-handling.ja.md) で `Err` や `None` を返す場合と、式の評価中に停止する場合を確認した。検査付き整数演算、v0.11.0 以降に追加した [桁あふれを許す加減乗算](../../examples/wrapping.ceru)、[対応する式の `attempt`](runtime-diagnostics.ja.md) を使える。 | 必須 | [`match` と `?` の試験](../../tests/support/propagate.rs)で、呼出し先が `before` を表示した後、同じ式のゼロ除算で停止することを確かめる。[#677](https://github.com/Cerune-Lang/Cerune/issues/677) では途中まで書き込めた量と再試行する範囲を確認する。 |
| 標準ライブラリ | [標準モジュール一覧](runtime-roadmap.ja.md)。文字列・バイト列、数値読取り、ファイル入出力などを提供。 | 必須 | #342 で公開する関数ごとに型・上限・失敗・対応経路・変更時の移行例を記録する。 |
| 追加ライブラリ | [集計・数値計算・時刻・疑似乱数・パス操作](standard-modules.ja.md)に対応。`std:test` で真偽・等値・不等・誤差を検査できる。開発版では[辞書・集合](collection-map-set.ja.md)を登録順に反復できる。 | 目標 | [整数の 10 進・16 進表示](../../examples/integer_format.ceru)を複数のアプリで照合する。桁揃え、小数の精度、文字コード変換は利用例から検討する。時刻と乱数は入力を固定して再生。JSON は外部パッケージ案と比較。 |
| 外部操作 | 同期 I/O は下表の範囲で実装。[非同期](async-io.ja.md)は子プロセスと TCP 各 1 件。[FFI](c-ffi.ja.md) はファイル指定と登録アプリに対応。 | 必須 | 対応を公表する操作で許可、時間切れ、部分送信、取消後の回収を検査。#89・#104・#153。 |
| 取消と解放 | [#672](https://github.com/Cerune-Lang/Cerune/issues/672) では [受信を取り消して回収する例](../../examples/network/scoped_receive.ceru) と [TCP の切断用の票](tcp-client.ja.md) を確認した。 | 必須 | [再接続の試験](../../tests/tcp_client/lease.rs)で、古い `defer` が切断を試みた後も新しい接続で通信できることを確認する。実行時停止で残る登録と、通常の `return` で解放した回数を記録する。 |
| 接続先の拡張 | [TLS 接続と HTTPS GET](secure-clients.ja.md) は `tls` が必要。Rust ホストは [C から届いた通知](c-ffi.ja.md)を受付順に取り出せる。 | 目標 | 通知の終了順、取消後の接続、証明書エラーを実例で確認する。再入と生成経路での非同期処理は検討中。 |
| 最適化と観測 | 下表の SSA 変換 4 種から 1 つを指定。[変換前後を保存](observation-bundle.ja.md)できる。 | 必須 | #60・#94・#131 で入力、変換理由、出自と反例を保存。新しい変換の採用には[速度とメモリの比較](compiler-roadmap.ja.md)も使う。 |
| GUI・描画 | [入力と再生](gui-interaction.ja.md)、[CPU/GPU 比較](gpu-rendering.ja.md)を実装。実機確認は一部。 | 目標 | #472 の IME、倍率の異なる画面、Retina、WSLg を実機で試す。安定対象に選ぶ操作には回帰試験を付ける。 |
| 開発と配布 | [CPS](project-core.ja.md) の依存固定、テスト、[Native ビルド](native-build.ja.md)と配布は実装済み | 必須 | #338〜#340 で旧プロジェクトを読み込み、依存の変更、権限不足、破損した配布物を検出する。外部から呼べる [共有ライブラリの配布](https://github.com/Cerune-Lang/Cerune/issues/738) は検討中。 |
| 保存した計算 | [IR・VM](owned-routes.ja.md)で単一ファイルと登録アプリを保存。数値、真偽値、文字列、最大 8 次元の配列、`type`、`enum` に対応。v0.13.0 ではタプル、関数値の呼出し、`attempt` の公式例 6 本を保存できる。v0.14.0 開発版では [9 本すべて](owned-routes.ja.md#ゼロ除算を受け取って処理を続ける)を保存できる。 | 目標 | [読込み試験](../../tests/main_entry/images.rs)で型、参照先、停止位置を比較。[VM の初期化検査](../../experiments/lean/README.md#分岐の後で読める変数)で各経路の代入を確認。[配布時の試験](#保存したアプリを検証する順序)で読み手の対応版を記録する。 |
| 編集と調査 | [LSP の起動方法](../reference/cli.ja.md)に応じて単一文書または登録したターゲットの保存前の編集を検査。`debug-trace` で実行記録を DAP からたどれる。開発版の [`cerune repl`](../reference/cli.ja.md#対話入力で一つずつ実行する) では、次の行に `else` を書き、`:run` で実行できる。 | 目標 | [版と位置](../../tests/support/editor_session.rs)、[参照先の編集と依存の固定](../../tests/support/editor_project.rs)を試験。Tint* と VS Code で編集した例を使い、[ファイルと対話入力](../../tests/formatting/repl.rs)で同じ `if` に `else` が対応することを確かめる（#306）。 |
| 並列計算 | [CPU 並列実行と WGSL](compute.ja.md)は対象を限定して実装。Metal 実機は未確認。 | 目標 | Nerune・Quantelia で数値誤差、最初の失敗、準備と転送を含む時間を測る。 |
| 長期研究 | [個別の実験と提案](compiler-roadmap.ja.md) | 研究 | Ouroboros、RISC-V・FPGA、JIT、独自 GPU 接続、学習型最適化、Lean・K、ニューラルネットワーク向け生成。反例は本体の試験に戻す。 |

## 操作ごとの対応表

○ は記載した操作を実装済み、診 は生成時に位置付きで拒否、― はその変換を通らない経路です。C・LLVM・QBE は外部ツール、WAT はホストを使います。

| 操作 | HIR | MIR | SSA | VM | C | LLVM | QBE | WAT | Native | 条件・確認先 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| [関数値](../../examples/count_matching.ceru) | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | 同じ配列に偶数の判定と正数の判定を順に渡すと、4 と 2 が出る。[呼出し先と評価順](../../tests/support/function_refs.rs) |
| [値を取り込む関数](../../examples/thresholds.ceru) | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | 同じ5件のうち、18を超えるのは4件、22を超えるのは2件。[呼び出した関数と位置](../../tests/support/closures.rs) |
| [型付き宣言の `?`](../../examples/modules/port.ceru) | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | 成功値を取り出し、失敗なら呼出し元に返す。[展開と停止位置](../../tests/support/propagate.rs) |
| [binding-else](../../examples/modules/total.ceru) | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | 整数として読めた行だけ合計し、残りの行は `continue` で飛ばす。[分岐の試験](../../tests/support/binding_else.rs) |
| [行入力](standard-modules.ja.md)・[ファイル](file-io.ja.md) | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | 行の上限、ファイル用の許可ディレクトリ、[標準入力の試験](../../tests/standard_input.rs) |
| [同期の子プロセス](subprocess-execution.ja.md)・[TCP](tcp-client.ja.md)・[SQLite](sqlite.ja.md) | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | 接続先を明示。生成先に応じたランタイムのリンクまたはホストが必要。 |
| [TLS 接続と HTTPS GET](secure-clients.ja.md) | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | 同期。各ホストで `tls` を有効にして[ローカルで照合](../../tests/tcp_client/tls.rs)。 |
| [非同期の子プロセス・TCP 送受信](async-io.ja.md) | ○ | ○ | ○ | ○ | 診 | 診 | 診 | 診 | 診 | [取消と回収の試験](../../tests/tcp_client/tasks.rs)。接続と切断は同期。 |
| [登録した C 関数](c-ffi.ja.md) | ○ | ○ | ○ | ○ | 診 | 診 | 診 | 診 | 診 | [型と登録](../../tests/modules/ffi.rs)・[申告外の呼出しと停止位置](../../tests/modules/project_ffi.rs)。[生成時の検査](../../src/codegen/support.rs)・[Native の検査](../../src/codegen/x86_64/lower.rs)。 |
| [SSA の定数畳み込み](../../tests/ssa_cli/fold.rs) | ― | ― | ○ | ― | ― | ― | ― | ― | ○ | `--ssa --pass ssa-const-fold-v1` で指定。[Native 試験](../../tests/ssa_native.rs)。 |
| [整数と真偽値のコピー除去](ssa-copy-elimination.ja.md) | ― | ― | ○ | ― | ― | ― | ― | ― | ○ | `--ssa --pass ssa-copy-elim-v1`。[並列計算](compute.ja.md) でも指定可能。 |
| [合流点を通る定数伝播と分岐の簡約](ssa-sccp.ja.md) | ― | ― | ○ | ― | ― | ― | ― | ― | ○ | `--ssa --pass ssa-sccp-v1`。[回帰試験](../../tests/ssa_cli/sccp.rs) |
| [ループの前に移せる計算](ssa-licm.ja.md) | ― | ― | ○ | ― | ― | ― | ― | ― | ○ | `--ssa --pass ssa-licm-v1`。[回帰試験](../../tests/ssa_cli/licm.rs) |
| [4位置ずつの整数演算](compute.ja.md) | ― | ― | ○ | ― | ― | ― | ― | ― | ― | x86-64 SSE2 の `compute --backend compare-simd`。1ブロック内の `i32`・`u32` の加減乗算と明示的な wrapping を照合。[最初の停止位置と端数の試験](../../tests/compute/simd.rs) |
| [レジスタの再利用](native-encoder.ja.md) | ― | ― | ― | ― | ― | ― | ― | ― | ○ | `emit-asm`・`emit-obj` で `--reuse-registers` を指定。`observe` で元の命令と省いた読込みを照合。 |
| [呼出し深さの記録](observability.ja.md) | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | ○ | [深さ 1 と 3 の比較](../../tests/execution_output_cli/trace.rs)。上限に達した呼出し元の位置に `call`・`depth-limit` を残す。 |

- **配布と OS**　[v0.13.0 の配布対象](../distribution/compiler/README.md)は Windows x64、Linux x64・ARM64、macOS Apple Silicon。[v0.11.0 の試験](https://github.com/Cerune-Lang/Cerune/actions/runs/49169383107)には Intel Mac も含まれます。Native と子プロセス用ランタイムの検証対象は Windows x64 MSVC・Linux x86-64 GNU。[QBE の Windows 制限](qbe-windows.ja.md)を確認してください。
- **描画と計算**　GUI ホストは描画命令とイベントを扱います。`compute` は選んだ関数の SSA から各要素を計算します。呼出し、ループ、I/O は対象外で、`f32` は CPU または比較で使用します。[計算試験](../../tests/compute.rs)と機器別の記録を参照してください。

### 配布先を選ぶときに分かること

[v0.11.0](https://github.com/Cerune-Lang/Cerune/tree/v0.11.0/examples) と [v0.12.0](https://github.com/Cerune-Lang/Cerune/tree/v0.12.0/examples) は、それぞれのタグの例で試します。例えば v0.12.0 の TCP 例は新しく加わった `jobs::wait` を使います。Windows x64 で各版とも4例すべてが `check` を通りました。各例を `emit-c`、`emit-llvm`、`emit-qbe`、`emit-wat`、`emit-asm` に渡すと、どの経路も未対応の操作と位置を報告して生成前に停止しました。WAT 以外の対象は `x86_64-pc-windows-msvc` です。

| 例 | v0.11.0 | v0.12.0 |
| --- | --- | --- |
| [TCP](../../examples/network/async_echo.ceru) | `std:net::tcp::task:5:12` | `async_echo.ceru:10:9` |
| [子プロセス](../../examples/process_execution/async_registered.ceru) | `std:process::task:5:12` | `async_registered.ceru:8:15` |
| [静的な C 関数](../../examples/ffi/hypot.ceru) | `1:1` | `4:11` |
| [動的な呼出し](../../examples/ffi/dynamic.ceru) | `std:ffi:18:12` | `dynamic.ceru:5:11` |

位置は行と列で示します。v0.12.0 では[利用者が書いた呼出し](../../tests/modules/executor_sites.rs)を指します。配布計画の表示では設定ファイルだけを読みます。

## 更新前のプログラムを試す

まずリポジトリのルートで、同梱の入力を使う移行試験を実行します。

```sh
cargo test --locked --test modules upgrade_v011::
cargo test --locked --test modules upgrade_v012::
```

[旧版の公開キット](../distribution/compiler/README.md) と直接比較する場合は、アーカイブの SHA-256 を確認し、展開した実行ファイルの絶対パスを `CERUNE_V011_BIN` または `CERUNE_V012_BIN` に指定します。対応するコマンドの末尾に `-- --include-ignored` を加えます。v0.11.0 ではテスト計画、依存先の変更と許可の再確認を、v0.12.0 では 10 例について両版のソース実行、旧版で保存した IR・VM の再生、候補での再作成を照合します。旧版を使った結果にはキットの版と SHA-256 も記録します。

移行試験と周辺プロジェクトの比較では、次の出力と位置を確認します。

| 比較するもの | 試験で確かめること |
| --- | --- |
| [標準 API](standard-modules.ja.md#以前の版から使っている関数や型を確かめる) | v0.11.0 と v0.12.0 の計 33 モジュールを読み込み、公開宣言 240 件と別名 15 件を照合する。 |
| [v0.12.0 の IR 26・VM 21](../../tests/modules/upgrade_v012.rs) | 配列をコピーして片方を更新する。`朝\0\r\n\n8\n9\n` を出力し、3 番目の要素を読むと `array-index-out-of-bounds` で停止する。記録の有無を変えても終了コード 1、ノード 4、`84..97` バイトを示す。記録した回は [7 件](../../tests/fixtures/images/hours.jsonl) を照合する。 |
| [v0.11.0 のカウンタ](../../tests/modules/upgrade_v011.rs) | LF と CRLF の両方で通常の計数、引数付き実行、桁あふれを調べる。停止例は 6 通りの実行で `counting` の後、`src/counter.ceru` の 1 行 41 列に `integer-overflow` を示す。追加された標準モジュールを確認して新しい `--source-sha256` を渡すと、引数 `-2` で `-1` を表示する。 |
| [開発中の保存形式](owned-routes.ja.md#読み書きする形式の選び方) | [IR 6・VM 1 の保存例](../../tests/main_entry/images.rs)で停止前の出力 `7`、停止位置、履歴を照合する。[IR 10・VM 5 のループ](../../experiments/lean/for_control.ceru)では `continue` 後の更新と `break` 後の戻り値を確かめる。 |
| [C の関数を使うプロジェクト](../../examples/ffi/README.md) | [展開したコンパイラの試験](../../scripts/ffi-archive-smoke.cjs)で `probe` の申告書の SHA-256 と登録名を照合する。HIR・MIR・SSA・VM でファイル実行と同じ呼出し回数と計算結果を確認する。 |
| [Parallax の停止例](https://github.com/Cerune-Lang/Parallax/blob/99fbbec2afbcb8bbcb336331c758121312d6f4a8/cases/stop_after_loop.ceru) | ゼロ除算が2か所ある。正しくは `0`、`1`、`計測` の順に表示し、[指定した式](https://github.com/Cerune-Lang/Parallax/blob/99fbbec2afbcb8bbcb336331c758121312d6f4a8/cases/stop_after_loop.json)で止まる。HIR・MIR・VM・元の SSA・4種類の変換で、記録の有無、診断と停止イベントのバイト位置を照合する。 |
| [Whitebase の加算例](https://github.com/Hokutaka/Whitebase/blob/52a3777bf235fb1a8da2bd91edc2cf2dcf290ca7/crates/compute/whitebase-runner/examples/cerune_routes.rs) | Rust ホストが読み戻した関数を8通りで呼ぶ。4組の入力で戻り値の64ビット、呼出し深さ、出力を確かめてから36経路を計測する。 |

### v0.13.0 から v0.14.0 開発版へ移る

v1.0.0 より前は、同じ働きに同じ書き方を使えることを重視します。書き方を変えるときは、影響するソースや保存データを調べ、周辺プロジェクトと一緒に移行手順を試します。

- **空の配列**　`array_empty::<T>()` は要素型だけを指定し、長さと容量が 0 の配列を作ります。`array_repeat::<T>(x, 0)` は `x` を評価します。そこに出力や停止の可能性があるときは評価を残してください。
- **既存の名前**　関数、定数、ジェネリックの引数に `array_empty` を使っていたら、用途に合わせて改名します。[単独の 4 例](../../tests/dynamic_arrays.rs)と[読み込む関数の 2 例](../../tests/modules/collection_transform.rs)は、予約名に変わる影響を確かめるための入力です。整数定数、整数を返す関数、受け取った値を返す関数を使っています。
- **Rust で構文木を読む場合**　[`ast::Item`](../../src/ast.rs) の全項目を `match` するコードに `Item::TypeAlias(alias)` を加えます。`alias.name` は別名、`alias.target` はその名前が指す型です。
- **Rust からの整形**　`format::Style` と `project::Syntax` に `blocks` と `conditions` が加わりました。`..Default::default()` を使うと、条件には整形で `ConditionStyle::Preserve`、プロジェクトで `ConditionPolicy::Either` が入ります。`modules::ProjectInput` で `let_policy` と `infer_policy` を実装していた場合は、`syntax_for(path)` からそのファイルの `project::Syntax` を返します。
- **ツールで JSON を読む場合**　`Cerune.toml` に `[syntax]` を書くと、`cerune project list --manifest Cerune.toml --json` の `syntax` に `blocks` と `conditions` が加わります。型の別名があるときは `emit-sources` の `type_aliases` で宣言と使用箇所を確認できます。
- **保存した IR・VM**　v0.13.0 から本文が変わった標準モジュールは `std:collections`、`std:collections::ordered`、`std:collections::search`、`std:collections::select`、`std:string`、`std:num::format` です。以前の v0.14.0 開発版で保存した場合は `std:collections::transform` も確認します。ほかのモジュールから読み込む場合も、保存した本文と同梱の本文が違うと `inspect-image` と `run-image` が再作成を案内します。元のソースを確認し、古いファイルを残して新しい名前に保存します。

```sh
cerune build ir app.ceru --include-sources -o app-new.ir.json
cerune run-image ir app-new.ir.json
cerune build vm app.ceru --include-sources -o app-new.vm.json
cerune run-image vm app-new.vm.json
```

[移行試験](../../tests/modules/upgrade_v013.rs)には公開版の実行ファイルの絶対パスを `CERUNE_V013_BIN` に設定し、`cargo test --locked --test modules upgrade_v013:: -- --ignored` を実行します。本文が変わった 6 件の直接読み込みと `std:string::edit` 経由の 1 件は、再作成後の出力を照合します。`std:option` だけを使う例と、標準モジュールを使わない 2 例では、旧版の保存ファイルをそのまま実行できます。

### 変更を知らせるときの書き方（案）

更新前に使っているものから、利用者が次の操作を選べるようにします。対応を終了する場合は、対象、最後に使える版、切替時期、移行例を日英の配布手順とリリースノートに載せます。以下は v0.13.0 での例です。

| いま使っているもの | 更新するときに確かめること |
| --- | --- |
| Intel Mac 用の統合キット | [v0.11.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0) が最終版です。v0.13.0 を Mac で使う場合は Apple Silicon 上で `uname -m` が `arm64` と表示されることを確認し、`aarch64-apple-darwin` を選びます。 |
| `project test --json` の結果を読むツール | [カウンタの試験](../../tests/modules/upgrade_v011.rs)と同じ入力を両方の版で試します。`cerune-project-test-result-v2` の各項目と終了コードを比較します。 |
| ファイルのコピーを許可したアプリ | C 関数を追加する場合は先にコンパイラを更新します。v0.11.0 は `ffi-targets` の位置で停止します。申告を変更したら [`project plan` で内容を確認](project-core.ja.md)し、新しい `permissions-sha256` を指定します。 |
| 平文 TCP の設定ファイル | 通信先は v1、待受を含む場合は v2 の設定を引き続き使えます。TLS を追加するときは [v3 の例](secure-clients.ja.md)に沿って実行環境、許可先、呼出しを変更します。 |
| 開発中に保存した IR 6・VM 1 | 旧ファイルは `run-image` で試せます。新しい型を使うときは[元のソースから再作成](owned-routes.ja.md)し、ソース全文を含む新しいファイルを保存します。 |

変更の前後で同じ操作を試せるように、旧入力と期待値を残します。例えば、異常停止する例では停止前の出力、停止理由、ソース位置を確認します。CI が途中で取り消された場合の判定は[最後まで検査したコミット](ci.ja.md)に限ります。

## リリース判定に残す記録

1. **仕様と互換性**　安定対象の言語機能・標準 API・CLI・成果物形式ごとに、契約版、対象 OS、廃止の予告方法、旧版からの移行例を日英で公開する。
2. **実装と試験**　操作ごとにコミット、実行例、独立に求めた期待値、試験結果を対応表からたどれるようにする。正常時、上限の前後、異常時の停止理由・位置・先行出力、観測の有無を照合する。
   [Parallax](https://github.com/Cerune-Lang/Parallax/tree/c33e43501f94774395a1e2cccbf8dee0319eb32f) で通常の実行・SSA 変換・保存後の結果を照合し、[Fracta](https://github.com/Cerune-Lang/Fracta/tree/284b03da80232c0d242d2bc4a7bd290c1a4af062) で異常停止を試す。意図的な命令や条件の変更を検出できるか、[Lean と K](lean-k-verification.ja.md) でどの規則を確かめたかも添える。
3. **権限と安全性**　比較には経路ごとに隔離したデータか記録の再生を使う。実サービスへの書込みは 1 回に限る。取消後の回収、秘密値を含む記録の扱い、入力上限を検査する。
4. **実用例**　複数のアプリで編集から展開後の実行まで確認する。例えば stelle の操作順、Repolarium の照会取消、Symnexa の不正な入力を再現し、不一致の最小例を本体に残す。
5. **候補と配布物**　対象コミットごとに [CI](https://github.com/Cerune-Lang/Cerune/actions/workflows/ci.yml)・CodeQL・配布試験を確認する。検証した候補と公開物の一覧・SHA-256 を照合し、残件と担当 Issue を公開判断に添える。
6. **全件の確認と公開判断**　[#498](https://github.com/Cerune-Lang/Cerune/issues/498) に候補のコミット、対応表の変更、未確認項目、各 Issue の判断を記録する。必須項目の未解決件数と判断待ちの件数がともに 0 になったら、対象コミットの承認を求める。

v1.0.0 の正式タグ作成と公開には、対象コミットと配布試験の結果を提示し、プロジェクト責任者から明示的な承認を得ます。それまでは、検証を終えた機能を 0.x で順次届けます。
