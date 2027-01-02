# 標準ライブラリの使い方と追加の基準

[English](standard-library.en.md) · [全モジュールと宣言の読み方](standard-modules.ja.md) · [機能ごとの実行経路](v1-readiness.ja.md)

たとえば「CI に通ったコミットを調べる」プログラムでは、どの ID が合格かはアプリが決めます。証明書の検査や応答の受取りは、ほかのアプリでも使える処理です。

```text
[アプリ]   Repolarium が手元の HEAD と照合する
                    ↑ 状態、HTTP コード、受信量、完了、本文
[標準 API] https::get("checks", 4096u64)
                    ↓ 共通 IR の操作とソース位置
[実行環境] checks に許可したアドレス、名前、パス、時間、送受信量を検査する
                    ├ 証明書の検査に成功 → GET を1回送って応答を読む
                    └ 操作の結果を記録する（記録を指定した場合）
[記録]     呼出し位置、操作、登録番号、バイト数、状態、判明した HTTP コード
```

[この例を動かす](secure-clients.ja.md)ときは、起動時に接続先を登録します。単一ファイルからもプロジェクトからも同じ名前で関数を呼べます。[プロジェクト](project-core.ja.md)ではアプリが申告した名前と実行者が許可した名前の両方にあるものを使います。接続先を切り替えるには実行者が設定を変更します。診断と記録から URL、ヘッダー、本文を省きます。

## import から実行まで

1. **宣言を読む**　コンパイラは `std:` で始まる名前を[同梱ソース](../../src/standard)から解決します。未知の名前は import 行で診断します。ファイルの検索やパッケージの取得は不要です。
2. **生成先を選ぶ**　呼ばない関数も生成対象に残ります。例えば結果の型だけを使う場合は `std:process` で足ります。`std:process::run` を読み込んだ生成プログラムには、対応するランタイムまたはホストが必要です。
3. **操作を実行する**　ネットワークへの接続や子プロセスの起動はプログラムが該当する呼出しに達した時点で行います。観測記録はその結果を読み取るために使います。

[import の試験](../../src/modules/compatibility.rs)は各モジュールを一つずつ import して `print(true);` を実行します。接続設定が空でも HIR・MIR・SSA・VM の出力は `true` の1行です。既定のビルドでは Windows x64 MSVC と Linux x86-64 GNU 向けの C・LLVM・QBE・Native Object と、両 OS で共通の WAT を生成して確認します。v0.13.0 では `cerune backends` で QBE の組込み状態を確認できます。下表の「実行器のみ」は import だけでも生成時に理由を表示します。リンクと実際の入出力は各操作の試験で確かめます。

```sh
cargo test --locked --lib modules::compatibility
```

## 何を与え、何を確認するか

表の名前には `std:` を付けます。利用する機能によって OS、リンク先、ホストの条件があります。 [失敗時の判断表](error-handling.ja.md)で、戻り値から次の処理を選べる場合と、停止後に確認するファイルや送受信量を調べられます。

| モジュールと操作 | 入力、失敗時に残るもの、試験方法 |
| --- | --- |
| `num::limits`、`num::float::limits`、`math::constants`、`time::units`、`bytes::units`、`ascii` | [定数の型と値](../reference/language.ja.md#標準モジュールの定数)を調べ、必要な単位に換算します。 |
| `math`、`collections` | `sum` は要素型で先頭から加算し、整数の桁あふれで停止します。`get` は範囲外なら `None`。`lower_bound` には昇順の整数列を渡します。[集計例](../../examples/sample_window.ceru) |
| `collections::transform`（v0.14.0 開発版） | [荷物の例](collection-transform.ja.md)では、`map` で各組の重さを求め、`fold` で合計します。`try_zip_fold` は 2 列の長さがそろえば `Ok` に集計結果を、違えば `Err` に両方の長さを入れて返します。`filter` は上限を超えた重さを並べます。`any` で上限を超える荷物があるか、`all` ですべてが超えるかを調べます。 |
| `collections::transform` の `map_rows` と `fold_rows`（開発版） | どちらもレコードを 1 件ずつ借ります。作例では、`map_rows` は[荷物ごとの重さ](collection-transform.ja.md#荷物ごとの重さを記録する)を入力順に `[500, 550, 500]` と並べます。`fold_rows` は[外箱を含めた合計](collection-transform.ja.md#箱ごとの記録と-2-列の表から同じ合計を求める)を返します。 |
| `collections::transform` の `try_fold` と `try_fold_rows`（開発版） | `try_fold` は[軸の長さ](../../examples/shape_product.ceru)を 1 つずつ値で渡し、`try_fold_rows` は[各層のレコード](../../examples/layer_chain.ceru)を 1 行ずつ借りて渡します。どちらも[最初の `Err` で集計を終えます](collection-transform.ja.md#最初のエラーで集計を終える)。範囲が空なら初期値を `Ok` に入れて返します。 |
| `collections::map`、`collections::set`（開発版） | [在庫の例](collection-map-set.ja.md)では、辞書で倉庫ごとの件数と増減の合計を引き、集合で記録のある倉庫番号を初出順に並べます。[同名の宣言](#同じ名前の宣言を探す)を探すには `get_by`、名前ごとに最後の宣言を残すには `try_index_by` を使います。 |
| `collections::hash`（開発版） | [ハッシュ表](collection-hash.ja.md)はキーから検索の開始位置を求めます。`try_index_by` は行を名前などで引く辞書を、`try_collect` は最初に現れた順にキーを並べた集合を返します。 |
| `collections::select`、`string::edit` | [時刻表から「港」を含む行を探す](#時刻表から一致する行を集める)ときは、`contains` で各行を調べ、`positions_if` で添字を集めます。 |
| `bytes`、`string`、`string::scalars`、`string::split`、`path` | `bytes::find` は[渡した範囲の先頭からのバイト位置](error-handling.ja.md)を返します。文字列では `scalar_count` で Unicode スカラー値を数えます。NUL・CR・LF を保持します。パスの `extension` は区切り方を指定して文字列を調べます。[実行例](../../examples/path_record.ceru) |
| `bytes::read_le` と `encode_u16_le`・`encode_u32_le`・`encode_u64_le` | 読取りは範囲不足で `None`。書き出す値は固定長配列。[ELF の読取りとファイルへの保存](../../examples/files/README.md) |
| `num`、`num::float`、`option`、`result`、`runtime`、`test` | 数値の形式と範囲、値の不在、計算の誤差を戻り値で調べます。[失敗の扱い](error-handling.ja.md)に従って呼出し元へ返せます。[attempt](runtime-diagnostics.ja.md) の対象式で停止前に確定した変更は残ります。 |
| `random`、`time` | `next_u31` には前の結果を渡します。[経過時間の比較](../../experiments/timing/README.md)では `monotonic_ns` に同じナノ秒列を用意します。 |
| `env`、`io`、`draw`、`draw::space`、`draw::batch`、`gui`、`gui::drag` | 引数は起動時に固定します。[行入力](line-input.ja.md)は改行を含むバイト数を指定します。[画面の試験](gui.ja.md)では同じイベント列を渡し、出力した描画命令の順を照合します。 |
| `fs`、`fs::bytes` | 許可した場所で読み、新規に書きます。[作成後に書込みが止まった例](file-io.ja.md)では、空ファイルが残った場合も再実行時に `already-exists` で停止します。 |
| `process`、`process::run`、`db`、`db::run` | [子プロセス](subprocess-execution.ja.md)は登録名で起動し、終了と回収を調べます。[SQLite](sqlite.ja.md) は同じ初期状態から毎回独立した DB を用意し、行とトランザクションの結果を比べます。 |
| `net::tcp`、`net::tcp::server`、`net::tcp::lease`、`net::https` | 接続先と待受け先を登録します。[TCP](tcp-client.ja.md) では残った受信データと転送量を確認します。`transfer` で切断を引き継ぐと、以前の票は失効します。[TLS と HTTPS](secure-clients.ja.md) は `tls` を有効にし、テスト用応答で照合します。 |
| `task` と、実行器のみの `process::task`、`process::session`、`net::tcp::task` | `task` は受付番号と状態の型を提供します。[非同期呼出し](async-io.ja.md)では取消を要求した後も結果を回収し、完了した送受信量を確認します。`process::session` では標準入力を閉じて子プロセスの終了結果を受け取れます。 |
| `ffi`（実行器のみ） | [C 関数](c-ffi.ja.md)の名前と型を登録します。実行者が `--ffi-config` を指定します。[登録アプリ](../../examples/ffi/README.md)では `ffi-targets` の申告と `--permissions-sha256` の照合も必要です。 |

## どこで探索を終えるか

Cerune 0.12.0 で `std:collections` を使った例です。数値は各行に示した入力での結果です（[#671](https://github.com/Cerune-Lang/Cerune/issues/671)・[#699](https://github.com/Cerune-Lang/Cerune/issues/699)）。

| 探すもの | 探し方と結果 |
| --- | --- |
| [Nerune の最初の「日」](https://github.com/Cerune-Lang/Nerune/blob/ced9918ba12e1c62de559e85b57c3de874696ad0/examples/bpe_priority.ceru) | `A日A日` のトークン列 `[69, 262, 69, 262]` から `position` で 262 を探すと `Some{value: 1}` を返します。 |
| [Nerune の結合規則](https://github.com/Cerune-Lang/Nerune/blob/ced9918ba12e1c62de559e85b57c3de874696ad0/src/tokenizer.ceru#L160-L182) | 左の候補を探すたびに `position` を呼ぶ試作は、`A` が 32 個続く入力で VM の実行時間が延びました。規則を優先順に直接調べ、使える規則で探索を終えると、`A日A日` で隣接する組と規則を照合した回数は全件走査の 60 回から 26 回に減りました。 |
| [Paletta の JSON 項目](https://github.com/Cerune-Lang/Paletta/blob/f0372824b8ecdc2be2c4a39b1e737abb58a0643d/docs/json.ja.md) | `member` は名前の配列を借りて `position` で位置を求め、値の配列を借りて `get` で読みます。配列のコピーを省くと、4 行の入力を最後まで処理できる最小の配列ヒープ上限が Windows x64 の HIR・MIR・SSA・VM で 256 B から 208 B に下がりました。 |

## 借りた範囲から探す

昇順の整数列から同じ値をまとめて探すときは、[`std:collections::ordered`](ordered-lookup.ja.md) の `equal_range` を使います。開発版の[名前順の一覧](../../examples/symbol_lookup.ceru)では、`equal_range_by` にレコードと検索したい名前を比較する関数を渡します。`"size"` の検索結果は `(3, 5)` で、添字 3 と 4 の両方から定義行を読めます。

文字列の一部から検索キーを読むときは、[`std:num::range`](integer-parsing.ja.md) に開始位置と終了位置をバイト単位で渡せます。

次の 3 例では `import "std:collections::search" as items;` と書きます。位置は渡した範囲の先頭を 0 として数えます。

| 探すもの | 関数と結果 |
| --- | --- |
| [連続したバイト列](../../examples/line_sizes.ceru) | `items::find_range(borrow data, borrow newline)` は最初に一致した範囲の先頭と直後を `Option<(i64, i64)>` で返します。`sky` と `sea` の間に CRLF があれば `(3, 5)`、CR だけで終われば `None` です。 |
| [基準値を超える測定値](../../examples/first_alert.ceru) | `items::position_if(borrow readings, over(18))` は判定関数が初めて `true` を返した位置を `Option<i64>` で返します。先頭から一つずつ判定し、一致したところで呼出しを終えます。空なら呼出しは 0 回です。 |
| [同じ名前の変数](../../examples/lookup_binding.ceru) | `items::rposition_if(borrow scope, matches)` は末尾から調べ、最初に一致した位置を `Option<i64>` で返します。位置は借りた範囲の先頭を 0 として数えます。 |

`find_range` は要素の `==` を使います。空の列は空の入力でも `(0, 0)` に一致します。同じ検索を繰り返すときは、空の一致で次に調べる位置を決めてください。長さ n の列から長さ m の列を探すとき、比較は最大 `(n - m + 1) × m` 回です（m ≤ n）。入れ子の配列では要素同士の比較にも時間がかかります。

`position_if` と `rposition_if` は、調べる要素ごとに `fn(T) -> bool` を1回呼びます。空の範囲では呼出しは0回で、結果は `None` です。判定が途中で停止した場合は、その式までの出力と停止位置が残ります。

[実行試験](../../tests/modules/values.rs)では上の3例を配列用の上限 0 バイトで実行します。検索は列を借り、判定関数は要素を値で受け取ります。動的配列に `i64` が二つあるレコードを1件だけ調べる例では、前からでも後ろからでも、元の配列と引数を合わせて32バイトで動きます。

v0.13.0 では、上の 3 例を IR と VM の両形式で保存できます。判定関数を渡す 2 例には [IR 70 と VM 63](../reference/cli.ja.md#保存した計算を実行する) を使います。測定値を調べる `over(18)` はしきい値 `18` を、変数を探す `lookup` は `"color"` などの名前を無名関数に取り込みます。[再実行の試験](../../src/ir/image/tests/captured_dispatch.rs)では、保存後も同じ位置が見つかることを確かめます。

## レコードを借りて条件に合う位置を探す

v0.14.0 開発版の [`std:collections::search`](../../src/standard/collections_search.ceru) では、配列の中のレコードを 1 件ずつ借りて調べられます。[荷物の例](../../examples/search_rows.ceru)では、1 箱目に品物が 1 個、2 箱目に 3 個入っています。

```cerune
fn contains_at_least(borrow parcel: Parcel, count: i64) -> bool {
    return array_len(parcel.weights) >= count;
}

print(search::position_by(borrow parcels, 1, fn contains_at_least));
print(search::rposition_by(borrow parcels, 1, fn contains_at_least));
```

`import "std:collections::search" as search;` として、`position_by` で先頭から、`rposition_by` で末尾から探します。どちらの箱にも 1 個以上入っているので、前から探すと `Some{value: 0}`、後ろから探すと `Some{value: 1}` です。4 個以上を指定すると `None{}` が返ります。

探索を始める前に、検索条件を表す式を 1 回評価します。判定関数の型は `fn(borrow T, Q) -> bool` です。`T: Record` の各行を借り、条件 `Q` を値で受け取ります。条件に動的配列を含めると呼出しごとにコピーが生じます。この例の条件は整数なので、`--array-heap-limit 32` で 4 個分の重さを保存した配列をそのまま使えます。

### 一覧と検索条件の両方を借りる

[回収対象の商品を探す例](../../examples/recall.ceru)では、各箱の `products` に商品の番号を、`recall.affected` に回収対象の番号を記録しています。対象は 110 と 305 です。

```cerune
print(search::position_with(borrow parcels, borrow recall, fn needs_inspection));
print(search::rposition_with(borrow parcels, borrow recall, fn needs_inspection));
```

箱の中身は順に `[101]`、`[203, 110]`、`[101, 305]` です。前から調べると 110 を含む箱が最初に見つかり、`Some{value: 1}` を返します。後ろからなら 305 を含む箱が先に見つかり、`Some{value: 2}` を返します。

| 条件の渡し方 | 先頭から・末尾から | 判定関数の型 |
| --- | --- | --- |
| 数や文字列などを値で渡す | `position_by`・`rposition_by` | `fn(borrow T, Q) -> bool` |
| 配列を含むレコードなどを借りる | `position_with`・`rposition_with` | `fn(borrow T, borrow Q) -> bool` |

`T` と、借用する場合の `Q` は [`Record` の条件](generic-functions.ja.md#レコードの借用と操作の指定)を満たす型です。読み取り専用なので、たとえば同じ一覧の `borrow rows[1]` を条件にして、別の行と照合することもできます。添字は検索を始める前に一度だけ計算します。

どの関数も長さ *n* の範囲で判定は最大 *n* 回です。空なら 0 回で `None{}`、一致すればその範囲の先頭を 0 とした位置を返します。判定中に計算が止まると、そこまでの出力と停止した式の位置が残ります。

借用の場合、探索に使う作業領域は一定です。この例では商品 5 個と回収対象 2 個の番号に計 56 バイトを使います。条件を値で渡すと、検索関数と判定関数がそれぞれ 16 バイトの配列を受け取るので、同時に 88 バイト必要です。[計測手順と結果](../../experiments/timing/README.md#検索条件の配列を借りる)で確かめられます。

**保存済みの IR・VM を使う場合**　読込み時に、保存した標準モジュールの本文とコンパイラに同梱した本文を照合します。v0.13.0 や以前の開発版で `std:collections::search` を読み込んで保存したアプリは、[移行手順](v1-readiness.ja.md)に沿って、元のソースから開発版で保存し直してください。

## 時刻表から一致する行を集める

[時刻表の例](../../examples/matching_rows.ceru)では、[`std:collections::select`](../../src/standard/collections_select.ceru) を `select`、[`std:string::edit`](../../src/standard/string_edit.ceru) を `edit` として読み込みます。判定関数は検索語の「港」を取り込み、各行を `edit::contains(line, query)` で調べます。

| 操作 | 結果と読み方 |
| --- | --- |
| `select::positions_if(borrow lines, matches)` | 各要素を先頭から順に 1 回ずつ、値で判定関数 `matches` に渡します。結果は `true` を返した要素の添字を順に並べた `[i64]` です。時刻表全体では `[1, 3, 4]`、`lines[2 .. 5]` では範囲の先頭を 0 と数えて `[1, 2]` です。 |
| `edit::contains("空港", "港")` | UTF-8 のバイト列が一致する箇所があるので `true` です。空の検索語も `true` です。この例の `matching_rows` は検索欄を消すと選択を解除するため、判定を始める前に `[]` を返します。 |
| `edit::trim_ascii("\t港 08:30\r\n")` | 両端の ASCII 空白（`0x09`〜`0x0D` と `0x20`）を取り除き、`"港 08:30"` を返します。途中の空白や全角空白は残ります。 |
| `edit::replace_all("aaaaa", "aa", "x")` | 元の文字列を左から読み、一致した部分の直後から次を探します。結果は `Ok{value: "xxa"}` です。検索語が空なら `Err{error: EmptyNeedle{}}` を返します。 |

`positions_if` は一致した添字を追加するときに空きが足りなければ配列を広げます。一致が 0 件なら結果は `[]` です。空の範囲では判定も 0 回です。[試験](../../tests/modules/stable_order.rs)では IR・VM に保存した時刻表の出力を照合します。[64 行の計測例](../../experiments/timing/README.md#港を含む行の添字を集める)で、一致の件数によって変わる配列の使用量を調べられます。

`replace_all` の戻り値は `Result<string, ReplaceError>` です。出力のバイト数を先に数え、作業配列に書いた結果をまとめて文字列にします。UTF-8 の検査に失敗した場合は `InvalidUtf8` の `offset` に出力中のバイト位置が入ります。[上限の試験](../../tests/std_string.rs)では `"海x\0x\r\n"` の `x` を `🚀` に置き換えます。結果は 14 バイトです。配列用の上限を 112 バイトから 111 バイトに下げると、作業配列の確保で停止します。

## 同じ名前の宣言を探す

v0.14.0 開発版の [symbol_keys.ceru](../../examples/symbol_keys.ceru) では、`add` が `a.ceru` の 7 行目と `b.ceru` の 12 行目にあります。`dict::get(borrow files, second)` では名前と行番号の両方が 12 行目の宣言に一致し、`Some{value: "b.ceru"}` が返ります。

名前だけ分かっているときは、`dict::get_by(borrow files, "add", fn named)` で探します。内部で `dict::position_by` が最初に一致した添字を `Some{value: 0}` として返すので、結果は `Some{value: "a.ceru"}` です。`set::contains_by(borrow rows[0 .. 2], "add", fn named)` は、先頭の 2 件に 7 行目の宣言があるので `true` を返します。

次に、`rows` の先頭 3 件で作った辞書に 4 件目を含めると何が変わるかを考えてみましょう。行番号は入力順に 7、3、12、7 です。

| 呼出し | 残る宣言 |
| --- | --- |
| 作例の `dict::try_index_by(borrow rows[0 .. 3], fn name_of, 2)` | `add` は 12 行目、`size` は 3 行目 |
| 4 件とも渡す `dict::try_index_by(borrow rows, fn name_of, 2)` | `add` は最後に現れた 7 行目に戻り、`size` は 3 行目のまま |
| 作例の `set::try_collect(borrow rows, 3)` | 名前と行番号が両方同じ 4 件目だけを省き、7、3、12 行目が残る |

[検索条件と登録キー](collection-map-set.ja.md#検索条件と登録キー)では、名前を比べる `named` と、各行から名前を取り出す `name_of` の使い方を説明します。

## 元の番号でシンボルを参照する

[名前と行番号の例](../../examples/symbol_order.ceru)では、ソースを読んだ順にシンボルに番号を付けます。名前順の一覧が欲しいときは、比較関数を [`stable_indices_by`](../reference/language.ja.md#元の配列を保ったまま添字を並べる) に渡します。戻り値の `[1, 4, 3, 0, 2]` をたどると、番号 1 と 4 の `add` を出現順に読めます。

- `std:string::order` の [`less` と `compare`](../reference/language.ja.md#文字列の順序を調べる) は、異なるバイトが見つかるか短い方の末尾に達するまで進みます。共通の先頭部分が *k* バイトなら時間は O(*k* + 1)、追加の作業領域は O(1) です。
- `std:collections::sort` は *n* 件の添字を併合します。比較回数と添字の処理は O(*n* log *n*)、作業領域は O(*n*) です。比較関数には要素を値で渡すため、動的配列を含む要素ではそのコピーも見積もります。比較中のエラーでは、発生した式で停止し、そこまでの出力を保ちます。
- 現在の実装では、5 件の添字を返す際に元とコピーの計 80 バイトを同時に使います。併合用の配列はその前に解放します。[試験](../../tests/modules/stable_order.rs)では配列上限を 79 バイトにすると返却時に停止します。
- v0.13.0 では `by_name` を渡すこの例を IR 70・VM 63 で保存できます。[保存と再実行の試験](../../tests/main_entry/images.rs)では同名の行の順序と関数の呼出し記録を確かめます。

[SASHIMI のオブジェクト生成](https://github.com/Cerune-Lang/SASHIMI/blob/3da39eb3fc94be818f973e0bfa50d7482f1a1fa7/cerune/object.ceru)で、独自の名前比較と併合を開発版の 2 関数に置き換えて試しました。生成 C で 4 回の整列を計測すると、名前の比較はどちらも 10 回、添字配列全体のコピーは 10 回から 4 回になりました。HIR・MIR・SSA・VM で ELF 2 本と COFF 2 本が元の出力とバイト単位で一致しました。[64 件で挿入ソートと比べる](../../experiments/timing/README.md#64-件のシンボルを名前順に読む)と、入力がすでに整列済みのときは挿入ソートの方が少ない比較で済みます。

## 配列の空いた位置を順に使う

[`std:collections::fifo`](../reference/language.ja.md#配列を待ち行列に使う) で、先に入れた値から取り出す待ち行列を作れます。[パケットを届ける例](../../examples/packet_fifo.ceru)では、番号 7、8、9 のパケットを `packets` の添字 0、1、2 に置きます。待ち行列に使う `slots` には、パケットを指す添字が 2 件入ります。

| 操作 | `slots` の内容 | `head` | `len` | 待ち行列のパケット番号（取り出す順） |
| --- | --- | ---: | ---: | --- |
| 7 と 8 を受け付ける | `[0, 1]` | 0 | 2 | 7 → 8 |
| 9 を入れようとすると `Full` が返る | `[0, 1]` | 0 | 2 | 7 → 8 |
| 7 を届ける | `[0, 1]` | 1 | 1 | 8 |
| 9 の添字を `slots[0]` に書く | `[2, 1]` | 1 | 2 | 8 → 9 |

`cerune run examples/packet_fifo.ceru` を実行すると、最初に `("full", 9)` が表示されます。続く `(7, 2)`、`(8, 1)`、`(9, 3)` は、届けた順にパケット番号と本文のバイト数を示します。

空きがあるとき、`plan_push` は `head` から借りた範囲の末尾までの個数と `len` を比べ、末尾まで埋まっていれば先頭に戻って書く位置を求めます。`plan_pop` は `head` を読む位置として返します。残りの要素は元の位置に置いたまま、どちらの位置も O(1) で計算できます。

呼び出し側は、同じ配列の同じ範囲を使い続けます。`Cursor` が記録するのは先頭の位置、件数、容量です。同じ長さの別の範囲を渡しても容量の検査を通ります。読み書きが成功したら `next` に進み、次の操作では新しい位置を求めます。途中で見送った操作をやり直すときも、古い `Ready` を破棄して現在の `Cursor` から計算し直します。

要素を値で読み書きすると、要素に含まれる動的配列のコピーにも時間と領域を使います。取り出した値は、その位置を上書きするか配列を解放するまで配列に残ります。この例では、待ち行列の読み書きでコピーする要素は添字 1 件分の `i64` です。`deliver` はパケットの本文を `packets` から借りて長さを調べます。

## 両端キュー

両端キュー（deque）では、値を入れるときも取り出すときも、先頭と末尾のどちらを使うか選べます。開発版の [`std:collections::deque`](../reference/language.ja.md#両端キューの操作) は FIFO と同じ配列とカーソルを使います。

[仕事の順番を決める例](../../examples/task_deque.ceru)で、3 枠の配列に仕事 10 と 20 が入っているとします。急ぎの仕事 90 を先頭に入れるには、添字 0 の一つ前にあたる添字 2 に書き込みます。

| 操作 | 配列を添字順に見た値 | 先頭の添字 | 実行する順番 |
| --- | --- | --- | --- |
| 末尾に 10、20 を追加 | `[10, 20, 0]` | 0 | 10 → 20 |
| 先頭に 90 を追加 | `[10, 20, 90]` | 2 | 90 → 10 → 20 |
| 末尾の 20 を取り消す | `[10, 20, 90]` | 2 | 90 → 10 |
| 末尾に 30 を追加 | `[10, 30, 90]` | 2 | 90 → 10 → 30 |

`cerune run examples/task_deque.ceru` を実行すると、取り消した 20 に続いて 90、10、30 が表示されます。20 が配列に残っていても、取り消した時点で件数は 2 に減り、次の追加でその枠を使えます。

## ビット集合

ビット集合は、番号ごとに 1 ビットを使って、その番号が集合に入っているかを記録します。開発版の [`std:collections::bitset`](../reference/language.ja.md#ビット集合の操作) では、たとえば番号 0〜64 の 65 個を `u64` 2 個に記録できます。最初の値は 0〜63 番、次の値の最下位ビットは 64 番に対応します。

[ループをたどる作例](../../examples/reachable_blocks.ceru)では、次に調べるブロック番号を両端キューに入れ、調べた番号をビット集合に記録します。

```sh
cerune emit-mir examples/for_sum.ceru
cerune run examples/reachable_blocks.ceru
```

最初のコマンドで、[合計を求めるループ](../../examples/for_sum.ceru)を処理系がどのような手順に書き換えたかを確認できます。`bb` で始まるラベルは、順に実行する命令のまとまり（基本ブロック）を表します。作例の表 `targets` は各ブロックの行き先を並べたものです。分岐では真の行き先を先頭、偽の行き先を末尾に入れます。

| キューから取り出した番号 | 次に調べる順番 | その理由 |
| --- | --- | --- |
| 1 | 2 → 3 | ループを続ける 2 と、抜ける 3 が候補になる |
| 2 | 5 → 3 → 6 | 5 を先頭に入れ、6 はすでに待っている 3 の後に入れる |
| 5、4、再び 1 | 3 → 6 | 4 から戻った 1 は登録済みなので、3 へ進む |

最後に `("unreachable", 8)` と表示されます。5 の `continue` で 4 に戻るため、その直後の 8 へ入る経路がありません。この順番は、両方の行き先を調べるために選んだ順番です。実際にループを実行すると、分岐ごとに条件に合う一方へ進みます。

## Arena と基本ブロックの番号

繰り返しの入口からは本体へ、本体からは入口へ戻る道があります。どちらを先に作ればよいでしょうか。

開発版の [`std:collections::arena`](../reference/language.ja.md#arena-と型付きの番号) では、配列の各要素に型付きの番号を付けて参照できます。ここでは、末尾に要素を足しながら、各要素を同じ番号で参照し続ける配列を Arena と呼びます。基本ブロックを表す `Block` の中には、次のブロックの番号 `arena::Id<Block>` が入ります。同じ入口に何回戻っても、入口のブロックは一つで済みます。

[ループを組み立てる例](../../examples/block_arena.ceru)では、入口の条件を後から書き込みます。

| 手順 | 0 番（入口） | 1 番（本体） | 2 番（出口） |
| --- | --- | --- | --- |
| 2 枠を予約し、入口に仮の値を置く | `Pending` | 空き | 未予約 |
| 本体の戻り先を 0 番にする | `Pending` | `Count` → 0 | 未予約 |
| 容量を 3 枠に広げ、出口を追加する | `Pending` | `Count` → 0 | `Stop` |
| 入口の分岐先を決める | `Test` → 1 または 2 | `Count` → 0 | `Stop` |

`cerune run examples/block_arena.ceru` を実行すると、入口で `count < 3` を調べます。本体は `count` を表示し、1 増やして入口に戻ります。通る順番は 0 → 1 → 0 → 1 → 0 → 1 → 0 → 2 です。本体を通る 3 回だけ、それぞれ `0`、`1`、`2` が表示されます。

Ribuné がファイルを読み込むときは、探索の深さもファイル番号も 0 から始まります。[型付きの番号と整数の比較](../../experiments/timing/arena.ja.md)では、深さを誤ってファイル番号の欄に書いたときに、どこで誤りに気づけるかを調べました。

## UTF-8 の位置から一つ読む

v0.14.0 開発版では `import "std:string::scalars" as s;` と書くと、[`next` と `fold`](../../src/standard/string_scalars.ceru) を使えます。[店名から月の印を探す例](../../examples/scalar_positions.ceru)で、`"港のCafe\u{301}🌙"` の先頭を 0 として数えてみましょう。

| 読み始めるバイト位置 | `s::next` の結果 | 読み方 |
| --- | --- | --- |
| 9 | `Value` | `e` は `9..10`、次のアクセント記号は `10..12` を使います。 |
| 12 | `Value` | 🌙 の値は `127769u32`（U+1F319）、範囲は `12..16` です。 |
| 13、14、15 | `Inside` | 🌙 を表す 4 バイトの途中です。 |
| 16 | `End` | 文字列の末尾です。空文字列では位置 0 が末尾です。 |
| −1、17 | `OutOfBounds` | 位置が負か、文字列のバイト数を超えています。 |

`Value` の `scalar` には、Unicode スカラー値 `value: u32` と、元の文字列での開始位置 `start: i64`、直後の位置 `end: i64` が入ります。次の値を読むには `end` から進みます。途中で検索を終えたいときは、この進め方が便利です。`std:string` の `slice` に `start` と `end` を渡すと、見つけた部分だけを取り出せます。

全体を集計するには `s::fold(text, initial, fn step)` を使います。先頭から順に、直前の集計値と次の `Scalar` を `step` に 1 回ずつ渡します。空文字列では `initial` が答えです。途中で `step` が停止した場合は、その位置と停止までの出力を確認できます。

この店名は 16 バイトで、スカラー値は 8 個です。`e` とアクセント記号が一つに見えても、入力どおりの 2 個を読みます。1 回の `next` が読む範囲は最大 4 バイトです。`fold` は文字列を先頭から 1 回たどります。どちらも読み取り用に配列や部分文字列を作らずに進めます。集計値のコピーや `step` の中で作る値には通常のメモリと呼出し深さの規則が適用されます。

スカラー値の定義は [Unicode 第 3 章 3.9 D76](https://www.unicode.org/versions/Unicode17.0.0/core-spec/chapter-3/)、バイト列への対応は [RFC 3629 第 3 節](https://www.rfc-editor.org/rfc/rfc3629#section-3) にあります。

## 文字列を区切る

`import "std:string::split" as split;` で[二つの関数](../../src/standard/string_split.ceru)を使えます。[実行例](../../examples/split_fields.ceru)では `tags=海::🌙::::A::` を最初の `=` で区切り、右側を `::` ごとに読みます。各項目は順に 3、4、0、1、0 バイトです。

| 呼出し | 見つかったときの値 |
| --- | --- |
| `split::once(text, separator)` | `Option<(string, string)>` で最初の区切りの前後を返します。二つ目以降の区切りは右側に残ります。空の区切りなら `("", text)` です。 |
| `split::range(text, start, end, separator)` | `[start, end)` に収まる最初の区切りの先頭と直後を `Option<(i64, i64)>` で返します。どちらも元の文字列の先頭から数えたバイト位置です。 |

両方とも区切りが見つからなければ `None` です。`range` は `0 ≤ start ≤ end ≤ byte_len(text)` を満たし、両端が Unicode スカラー値の先頭か文字列の末尾にあるときに検索します。それ以外は `None` です。空の区切りは `(start, start)` に一致するので、実行例ではループに入る前に空かどうかを確認します。

照合は UTF-8 のバイト列どおりです。NUL・CR・LF も区切りに使えます。`e` と結合アクセントの間でも区切れます。`range` は文字列用と配列用の上限がともに 0 バイトでも動きます。`once` は `std:string` の `slice` を使い、空と全文以外の切り出しには一時配列と新しい文字列の領域を使います。上限を超えた場合はそこで実行が止まります。

## 整数を文字列にする

[コードの配置を表示する例](../../examples/integer_format.ceru)は、開始位置 6896 を `0x1af0`、前回との差を `-64` と表示します。`std:num::format` を `fmt` として読み込み、符号付きの 10 進数には `fmt::decimal_i64`、符号なしの 10 進数と 16 進数には `fmt::decimal_u64` と `fmt::hex_u64` を使います。`0x` や単位は呼び出し側で付けます。

[パケットのログ](../../examples/packet_log.ceru)では、[最小桁数を指定する関数](../reference/language.ja.md#整数を文字列に変換する)で `packet=0007 flags=0x0a delta=-003` と表示します。バイト数が 64 から 61 に減ったので、増減は −3 です。`decimal_i64_padded(-3, 3)` は数字を 3 桁にそろえてから、先頭に負号を付けます。

[標準モジュール](../../src/standard/num_format.ceru)は、21 バイトの固定長配列を使います。最大の `u64` を 10 進数で書いたときの 20 桁と、負号 1 文字が収まる大きさです。負の値には先に 1 を足してから符号を反転し、`u64` に変換して 1 を戻します。この順序なら `-9223372036854775808` の大きさも計算できます。配列の末尾から割り算の余りに対応する数字を書き、足りない桁に `0` を入れ、負の値には `-` を加えます。書いた範囲を借りて一度だけ文字列を作ります。

[実行試験](../../tests/modules/integer_format.rs)では配列用のヒープ上限を 0 バイトにして、次の結果を確かめます。

| 操作 | 文字列用のヒープ上限と結果 |
| --- | --- |
| 桁数を指定せず、符号付き最小値と符号なし最大値を続けて表示する | 20 バイトで両方を表示できます。19 バイトでは符号付き最小値の文字列を作るときに停止し、先に表示した 16 進数が残ります。 |
| `-3` の数字を 20 桁にそろえる | 負号を含めて 21 バイトで表示できます。20 バイトでは文字列を作るときに停止し、直前の出力が残ります。 |
| 最小桁数に負の値や 21 以上を渡す | 0 バイトでも `None` が返ります。 |

[桁ごとの連結と比べる手順](../../experiments/timing/README.md#整数を文字列にする)で所要時間を測れます。

保存した IR と VM を読み込むときは、標準モジュールの本文も照合します。旧版の `std:num::format` を含むファイルは、v0.14.0 で元のソースから[保存し直してください](../reference/cli.ja.md#保存した計算を実行する)。

## 共通の定数を選ぶ

Cordette の予約画面は時刻を分で扱い、Whitebase は計測したナノ秒をミリ秒やマイクロ秒で表示します。どちらも時間の換算に使う倍率は一定です。そこで [`std:time::units`](../../src/standard/time_units.ceru) に倍率を置き、時計を読まずに利用できるようにしました。予約できる最終日や、単位を切り替える表示ルールは各アプリが決めます。

[公開名と型の一覧](../reference/language.ja.md#標準モジュールの定数)にある値は、通常の `pub const` で定義します。たとえば Quantelia の角度計算と Nerune の乱数生成では、どちらも 1 周を 2π ラジアンとして扱うため [`F64_TAU`](../../src/standard/math_constants.ceru) が使えます。乱数の計算で法に使う 2147483647 は、`i32` の上限と同じ値でも、乱数のアルゴリズムに従って選びます。

[`std:num`](../../src/standard/num.ceru) は [`std:ascii`](../../src/standard/ascii.ceru) で数字と負号を識別し、[`std:num::limits`](../../src/standard/num_limits.ceru) で整数の範囲を調べます。`emit-ir` で[定義式と参照した位置](constants.ja.md)を確認できます。

`std:num::limits` には整数定数だけを置き、整数の範囲を使うプログラムを IR・VM ファイルに保存できるようにしました。[浮動小数点数の範囲](../../src/standard/num_float_limits.ceru)を使う場合は `std:num::float::limits` を指定します。

以前の `std:num` を含む [IR・VM の保存ファイル](owned-routes.ja.md)は、読込み時の同梱ソースとの照合で不一致になるため、元のソースから作り直してください。

## 処理をどこに書くか

[入出庫を集計する例](../../examples/lookup_field.ceru)を使うと、プログラムのどこを変えれば何が変わるかを試せます。リポジトリのルートから実行してください。

```sh
cerune run examples/lookup_field.ceru --array-heap-limit 0 --string-heap-limit 0
cerune emit-ir examples/lookup_field.ceru
```

| 目的 | この例の担当 |
| --- | --- |
| 読めない番号に出会ったら次へ進む | アプリの `match` が出力と次の操作を選びます。エラー時に集計を打ち切る方針にも変更できます。 |
| 整数を読み、同じ番号の行を集める | 同梱の Cerune 関数が読取りと探索を行います。`emit-ir` で比較と反復をたどれます。 |
| 引数を渡す順序や、借りた範囲の扱いを決める | [言語仕様](../reference/language.ja.md)に従います。引数を計算する関数が `print` する順や、範囲を超えたときの停止位置を各経路で比べられます。 |
| 計算に使える容量を決める | 実行者が起動時に上限を指定し、実行器が確保時に検査します。上の例は配列と文字列の追加確保がともに 0 B で完走します。 |
| 入出庫の集計を確かめる | 全件を調べる `scan` と、同じ番号の範囲を探す `equal_range` を使った集計を照合します。倉庫 11 と 12 はともに増減が 0 で、入出庫の件数は 0 件と 2 件です。 |

v0.14.0 開発版では、[同じ 6 件を 5 通りに集計](../../examples/inventory/README.md)できます。集計結果だけが必要なら、`fold` で次の行へ件数と合計を渡します。一致した行を後から表示するなら、`filter` でその行を配列に残せます。10 番の 3 件を残すとき、この例では[動的配列に 96 バイト](inventory-paradigms.ja.md)使います。

### 入出力や検査、ビルドを変更するとき

v0.13.0 で使える操作を例に、変更する処理を探します。

| 目的 | 実装と確認方法 |
| --- | --- |
| 入力を待つ前に案内を出す | [行入力の例](../../examples/stdin/lines.ceru)では組込み文 `print("line>");` と `flush();` の後に `io::read_line(64)` を呼びます。[実行器](../../src/runtime/input.rs)が改行を含む 64 バイトの上限を検査し、[`std:io`](../../src/standard/io.ceru) が行を `Line`、入力の終わりを `End` で返します。 |
| 検査に失敗しても次の例を試す | [中点の例](../../examples/modules/checks.ceru)で `check_midpoint(0.4, 0.2)` を呼ぶと、[`test::check(left <= right)`](../../src/standard/test.ceru) が `Err` を返します。`?` でエラーを返すと、呼出し元は失敗理由の `Condition` を表示して次の検査に進みます。 |
| 定数計算の効果を測る | [送信長の例](../../examples/packet_sizes.ceru)は `const fn packet_size` でコンパイル時に表 `[4, 4, 4, 8]` を作ります。[計測例](../../experiments/timing/README.md#表から送信長を読む場合と毎回計算する場合)では、実行時に表を読む時間と同じ関数で再計算する時間を比べます。 |
| 変換手順と対象 OS を選ぶ | [カウンタ](../../examples/project/Cerune.toml)の `project build native count` では、`--profile baseline` で MIR から LIR へ進み、`--profile inspect` で途中の SSA と対応表も保存します。対象 OS と CPU は `--target` で指定します。 |
| 接続先を許可する | [HTTPS の例](secure-clients.ja.md)では Cerune のビルド時に `--features tls` を指定します。実行者は起動時に `--tcp-config` で `checks` の接続先と送受信の上限を指定します。 |
| 停止した式を探す | [桁あふれの例](runtime-diagnostics.ja.md)を `--diagnostic-format runtime-v1` で実行すると、標準出力に 3 行、標準エラーに `integer-overflow` と `limit + 1` の位置が出ます。`--trace stop.jsonl` で記録した [`stop` のソース位置](observability.ja.md)を `cerune debug-trace stop.jsonl` で照合できます。 |

[#103](https://github.com/Cerune-Lang/Cerune/issues/103) のように実装を整理するときは、操作の順序も確かめます。[標準入力の試験](../../tests/standard_input.rs)は HIR・MIR・SSA・VM で最初の読取りより先に `flush` が行われ、`flush` が失敗すると読取りが 0 回になることを検査します。

### 警告や検査を追加する案

上の中点の例では現在、`test::check` が失敗しても呼出し元が次の検査に進めます。[#742](https://github.com/Cerune-Lang/Cerune/issues/742) で採否を判断するための試作案を示します。

| 用途 | 担当の案と確かめること |
| --- | --- |
| アプリの警告 | アプリが `std:io` に渡した文面を実行器が標準エラーへ書きます。`print(7);` の後に警告を出してゼロ除算を起こし、標準出力の `7` が残り、受け手が警告と CLI の停止診断を識別できるか調べます。 |
| ログ | アプリが項目を選び、実行プロファイルで「警告以上をファイルに保存」などと指定します。書込み許可がないときと途中で容量を使い切ったときに、実行器が理由と書けたバイト数を返せるか試します。 |
| 失敗時に停止するアサーション | 条件式の評価を 1 回と定め、偽のときは実行器が停止します。HIR・MIR・SSA・VM で停止までの出力を比べ、診断とトレースが同じ式を指すか調べます。 |
| 属性と条件付きコンパイル | 既存の `--target` と Cargo の機能選択で足りる間は導入を保留する案です。Windows 専用の処理をソース内で選ぶ必要が生じたら、Linux 向けビルドでもその部分の型を検査するか決めます。 |

[Go の `log/slog`](https://pkg.go.dev/log/slog) は記録を捨てる場合も引数を評価します。[Rust の `debug_assert!`](https://doc.rust-lang.org/std/macro.debug_assert.html) は常に型検査を受け、最適化ビルドでは既定で実行が省かれます。Cerune の試作では、引数や条件式の中で 1 行表示する関数を呼び、設定ごとに表示回数を数えます。

## 公開する API を決める

- 型・評価順・所有・停止位置は言語仕様に従います。複数のアプリで使う処理は通常の Cerune コードで試します。[Git と ELF の検索](runtime-roadmap.ja.md)から生まれた `bytes::find` のように、コンパイラと一緒に届ける関数は[同梱する標準モジュール](../../src/modules.rs)に置きます。サービス固有の認証や CI の判定はアプリに置き、利用者が版を選べるライブラリは [`project pack`](project-core.ja.md#ライブラリを1ファイルで渡す) で配布できます。
- 関数名は `snake_case`、型名は `UpperCamelCase`。入力を先に、上限・許容差を後に置きます。単位、範囲、借用期間、コピーの有無、失敗後に残る値を明記し、空入力と上限の前後を試します。新しい外部操作には許可の照合、部分的な成功、取消後の回収、記録に残す項目を決めます。
- [旧版の公開宣言](standard-modules.ja.md#以前の版から使っている関数や型を確かめる)を変更する場合は、旧ソースの実行結果、代替の呼出し、旧名を使える期間を記録します。生成物とランタイム間の引数や戻り値を変える場合は ABI の版を確認し、[保存したプログラム](owned-routes.ja.md)は旧版のファイルを実際に読み戻します。v1.0.0 で保証する期間と対象は [#498](https://github.com/Cerune-Lang/Cerune/issues/498) で検討中です。
