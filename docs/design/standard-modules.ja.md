# 仮想標準モジュール

[English](standard-modules.en.md) · [標準ライブラリの使い方と追加の基準](standard-library.ja.md)

標準モジュールのソースはコンパイラに同梱しています。たとえば `import "std:io" as io;` と書くと、`io::read_line(4096)` で最大 4096 バイトの行を読めます。`print` と `flush` は組込み文です。

表のモジュール名を `import` に指定します。v0.13.0 の公開後に加わったモジュールには「v0.14.0 開発版」と記しています。

| 用途 | モジュール |
| --- | --- |
| 行入力・起動引数 | `std:io`・`std:env` |
| [数値の範囲・数学定数・固定単位・ASCII](../reference/language.ja.md#標準モジュールの定数) | `std:num::limits`・`std:num::float::limits`・`std:math::constants`・`std:time::units`・`std:bytes::units`・`std:ascii` |
| 数値・文字列・バイト列 | `std:num`・`std:num::range`・`std:num::float`・[`std:num::format`](standard-library.ja.md#整数を文字列にする)・`std:string`・`std:string::order`・`std:string::split`・`std:string::edit`・`std:bytes` |
| 配列・数値計算・疑似乱数 | `std:collections`・[`std:collections::fifo`](standard-library.ja.md#配列の空いた位置を順に使う)・[`std:collections::arena`](standard-library.ja.md#arena-と基本ブロックの番号)・[`std:collections::bitset`](standard-library.ja.md#ビット集合)・[`std:collections::deque`](standard-library.ja.md#両端キュー)・`std:collections::ordered`・`std:collections::search`・`std:collections::select`・`std:collections::sort`・`std:math`・`std:random` |
| Unicode スカラー値を順に読む（v0.14.0 開発版） | [`std:string::scalars`](standard-library.ja.md#utf-8-の位置から一つ読む) |
| 配列を変換・集計する（v0.14.0 開発版） | [`std:collections::transform`](collection-transform.ja.md) |
| [辞書と集合](collection-map-set.ja.md)（v0.14.0 開発版） | [`std:collections::map`](../../src/standard/collections_map.ceru)・[`std:collections::set`](../../src/standard/collections_set.ceru) |
| [ハッシュ表とキーの照合](collection-hash.ja.md)（v0.14.0 開発版） | [`std:collections::hash`](../../src/standard/collections_hash.ceru) |
| パスの文字列操作 | `std:path` |
| 値と失敗の扱い | `std:option`・`std:result`・`std:runtime` |
| ファイル | `std:fs`・`std:fs::bytes` |
| 子プロセス | `std:process`・`std:process::run` |
| データベース | `std:db`・`std:db::run` |
| TCP | `std:net::tcp`・`std:net::tcp::server`・`std:net::tcp::lease` |
| HTTPS | `std:net::https` |
| C 関数 | `std:ffi` |
| 描画と GUI | `std:draw`・`std:draw::space`・`std:draw::batch`・`std:gui`・`std:gui::drag` |
| 非同期操作 | `std:task`・`std:process::task`・`std:process::session`・`std:net::tcp::task` |
| 経過時間 | `std:time` |
| 値の検査 | `std:test` |

## 計算結果を確かめる

[中点を調べる例](../../examples/modules/checks.ceru)を `cerune run examples/modules/checks.ceru` で実行します。0.2 と 0.4 の中点を `f64` で計算すると `0.30000000000000004` になります。期待値 0.3 との差が 0.000001 以内なら、次の検査にも実際の値を渡せます。

```cerune
import "std:test" as test;
print(test::near((0.2f64 + 0.4) / 2.0, 0.3f64, 0.000001, 0.0));
```

[検査関数](../../src/standard/test.ceru)は `Result<T, test::Failure>` を返します。成功時の `Ok` には第 1 引数が入ります。

| 呼出し | 合格条件 | 不一致の理由 |
| --- | --- | --- |
| `check(condition)` | 条件が真 | `Condition` |
| `equal(a, b)` | `a == b` | `ExpectedEqual` |
| `different(a, b)` | `a != b` | `ExpectedDifferent` |
| `near(a, b, absolute, relative)` | 絶対誤差か相対誤差が指定値以下 | `OutsideTolerance` |

`near` は 4 引数を同じ型（`f32` または `f64`）で計算します。許容差が負、無限大、NaN なら `InvalidTolerance`、続いて比較する値に無限大や NaN があれば `NonFinite` を返します。まず差の絶対値を調べ、両方がゼロならここで合格です。相対誤差は差の絶対値を 2 値の絶対値の大きい方で割ります。符号が異なるときは大きな値の差が無限大になり得るので、各絶対値を先に割って足します。

[`?`](error-handling.ja.md) で最初の `Err` を呼出し元に返せます。プロジェクトのテストでは、表示した結果を期待出力と照合します。引数の整数除算でゼロ除算が起きると、その式で停止します。[回帰試験](../../tests/modules/values.rs)で停止位置と直前までの出力を確認できます。

## 配列の一部分を集計・検索する

[測定値の例](../../examples/sample_window.ceru) は `cerune run examples/sample_window.ceru --array-heap-limit 0` で実行できます。固定長配列の一部を関数が読みます。

```text
元の添字                 0    1    2    3    4    5
samples                -1   10   12   12   25   90
borrow samples[1 .. 5]      10   12   12   25       → sum = 59
借りた範囲での添字           0    1    2    3       → 最初の 12 は位置 1
```

| 関数 | 戻り値と規則 |
| --- | --- |
| [`math::sum`](../../src/standard/math.ceru) | `T: Number` のゼロから順に加算。空ならゼロ。整数が型の範囲を超えると、その加算の位置で停止 |
| `math::min(a, b)`・`math::max(a, b)` | 同じ数値型の小さい方・大きい方。同値なら左の値を返し、ゼロの符号を保つ。NaN があれば最初の NaN を返す |
| `math::isqrt(n)` | `u64` の平方根の整数部分。二乗が `n` を超えない最大の整数を二分探索する |
| [`collections::get`](../../src/standard/collections.ceru) | 借りた範囲内の値を `Option<T>` で返す。負の位置や末尾以降なら `None` |
| `collections::position` | `==` で最初に一致した位置を `Option<i64>` で返す |
| `collections::lower_bound` | 昇順の整数列で、指定値以上の最初の位置を返す。全部小さければ長さ、空なら 0。呼出し前に昇順に揃える |
| `collections::without_at`（v0.14.0 開発版） | 指定した添字の要素を取り除き、残りを元の順に並べた配列を返す。添字が範囲外なら全要素をコピーする |

配列を `borrow` で渡すと、型の推論には元の要素型を使います。添字の計算、範囲の検査、関数呼出しの順は明示指定と同じです。`get` から返った値には通常のコピー規則が適用されます。

公開版 v0.13.0 では `for` で各組の重さを外箱の重さに足せます。v0.14.0 開発版の[荷物の例](collection-transform.ja.md)では、`map` で各組の重さを求め、`fold` に外箱の重さと足し算の関数を渡します。

合計だけが必要なら、[入力に合わせて集計方法を選べます](collection-transform.ja.md#箱ごとの記録と-2-列の表から同じ合計を求める)。組ごとに箱の重さを配列に記録している場合は、`fold_rows` でその行を借りて読みます。箱数と 1 箱の重さが 2 列に並ぶ場合は、`try_zip_fold` で同じ位置の値を組にして計算できます。

`map_rows` は 1 行ごとの戻り値を配列に並べます。[最初のエラーで集計を終える](collection-transform.ja.md#最初のエラーで集計を終える)には、`try_fold` や `try_fold_rows` に渡す関数 `step` から `Result` を返します。`step` の第 1 引数は、初回は初期値、次からは直前の `Ok` に入っていた値です。`Err` が返ると、そのエラーを呼び出し元に返します。

| `std:collections::transform` の関数 | 渡す関数の型（`res` は `std:result`） | 作例 |
| --- | --- | --- |
| `map_rows`（`T: Record`） | `fn(borrow T) -> U` | `weigh` が[荷物のレコード](collection-transform.ja.md#荷物ごとの重さを記録する)を 1 件ずつ借り、中身の重さを足します。 |
| `try_fold` | `fn(A, T) -> res::Result<A, E>` | [各軸の長さ](../../examples/shape_product.ceru)を値で受け取り、長さが負になる最初の軸の番号を報告します。 |
| `try_fold_rows`（`T: Record`） | `fn(A, borrow T) -> res::Result<A, E>` | [各層のレコード](../../examples/layer_chain.ceru)を借りて、必要な入力数と直前の層の出力数を比べます。 |

### 倉庫番号で入出庫を調べる

公開版 v0.13.0 の[在庫検索](../../examples/lookup_field.ceru)は、昇順の倉庫番号から `equal_range` で一致する行を探します。v0.14.0 開発版で `cerune run examples/inventory_map.ceru` を実行すると、[同じ 6 件](../../examples/inventory_map.ceru)を入出庫の順に読みます。

- `std:collections::set` を `set` として読み込み、集合 `seen` に倉庫番号を登録します。最初に登場した順に `[10, 4, 12]` が残ります。`set::contains(borrow seen, 11u64)` は `false` です。
- `std:collections::map` を `dict` として読み込み、辞書 `stock` に番号ごとの件数と増減の合計を保存します。`dict::get(borrow stock, 11u64)` は `None`、2 個入庫して 2 個出庫した 12 番は `Some{value: (2, 0)}` です。

[辞書と集合](collection-map-set.ja.md)はどちらも `empty` で作ります。`try_insert` が成功すると `Ok` に更新後の辞書や集合が入り、失敗すると `Err` に `std:collections` の `InsertError` が入ります。`remove` は指定した番号を取り除いた結果を返し、元の値も引き続き読めます。

### 同じ数列を再生する

[`random::next_u31(state: u32) -> u32`](../../src/standard/random.ceru) は `(state × 48271) % 2147483647` を `u64` で計算します。次の入力は直前の戻り値です。[引数から始める例](../../examples/arguments/seed.ceru)で `-- 1337 3` を指定すると `64538327 → 1478294467 → 18110394` を得ます。変化する数列には 1〜2147483646 の初期値を選びます。0 と法の倍数からは 0 が続きます。用途は実験の再現やテストデータの作成です。

## 下位バイトから並んだ整数を読む

[ELF ヘッダー](../../examples/files/elf_header.ceru)や[再配置表](../../examples/files/elf_relocation.ceru)にある整数は、入力のバイト順を確かめてから読みます。たとえば `34 12` の 2 バイトを下位から読むと、`0x1234`、つまり 4660 です。

```cerune
import "std:bytes" as b;

packet: [u8; 4] = [99, 52, 18, 77];
print(b::read_le(borrow packet[1..3], 0, 2)); // Some{value: 4660}
print(b::read_le(borrow packet[1..3], 1, 2)); // None{}
print(b::encode_u16_le(4660));                // [52, 18]
```

`read_le` は借りた範囲の先頭を 0 とし、位置と幅を `i64` のバイト数で受け取ります。幅が 1〜8 で、指定した全バイトを読める場合に `Option<u64>` の `Some` を返します。負の位置、範囲外、幅の誤りは `None` です。幅を確かめてから「位置 ≤ 長さ − 幅」を調べるので、位置が `i64` の最大値でも足し算で桁あふれする前に判定できます。

[書込み例](../../examples/files/little_endian_fields.ceru)では、`encode_u16_le`、`encode_u32_le`、`encode_u64_le` にそれぞれ `u16`、`u32`、`u64` を渡します。戻り値は 2、4、8 バイトの固定長配列です。変換に使う動的配列の容量は 0 バイトで、呼出し側が保存先と位置を選べます。

## 文字列とパスを調べる

[レコードの例](../../examples/path_record.ceru)では `src/星.ceru` に NUL が続きます。`string::find` は NUL の位置を `Some(12)` として返します。位置は先頭が 0 の UTF-8 バイト数です。

- [`string::starts_with`・`string::ends_with`・`string::find`](../../src/standard/string.ceru) と [`bytes` の同名関数](../../src/standard/bytes.ceru) はバイト単位で照合します。空の検索語は先頭でも末尾でも一致し、最初の位置は 0 です。一致がなければ `find` は `None` を返します。
- [文字列にする範囲を選ぶ](strings.ja.md)には `string::try_from_utf8_slice(borrow bytes[start..end])` を使います。`string::validate_utf8_slice` は検査だけを行います。
- `string::slice(text, start, end)` は開始位置を含み終了位置を除く文字列を `Option<string>` で返します。負の位置、逆順、長さ超過、文字の途中なら `None` です。有効な同じ位置なら空文字列、全体なら元の値を返します。ほかの範囲は必要なバイトだけを一時配列へコピーします。配列や文字列の容量不足では通常どおり停止します。
- [`string::find_in` と `range_equals`](../../examples/string_range.ceru) は、元の文字列にある区切りの位置を使って項目を探します。`valid_range` で両端の位置を確認できます。
- [名前順にシンボルを読む例](../../examples/symbol_order.ceru)では、`std:string::order` で名前を比べ、`std:collections::sort` で添字を並べます。同名のシンボルはソースに現れた順に読めます。
- [店名から月の印を探す例](../../examples/scalar_positions.ceru)で、v0.14.0 開発版の `std:string::scalars` を試せます。`next` が返した範囲を使い、`🌙` の 4 バイトを読み取ります。
- [`std:string::split`](../../examples/split_fields.ceru) の `once` で最初の区切りの前後を取り出し、`range` で次の区切りの先頭と直後のバイト位置を調べます。
- v0.13.0 の [`std:num::float`](float-parsing.ja.md) では `parse_f32_in` と `parse_f64_in` で、区切りの間にある数値を元の文字列から直接読めます。
- [`string::join(borrow parts, separator)`](../../examples/string_join.ceru) は、借りた範囲の文字列を順につなぎます。区切り文字を `""` にすると、各要素の UTF-8 のバイトがそのまま続きます。
- [`path::file_name`・`path::extension`](../../src/standard/path.ceru) は文字列と `Separators::Slash {}`（`/`）または `Separators::SlashOrBackslash {}`（`/` と `\`）を受け取ります。末尾の名前が空なら `None`、最後の点が名前の先頭か末尾なら拡張子は `None` です。点のない名前も同様です。入力は文字列として扱い、実際のファイルを開くときの許可とパスの確認は `std:fs` が担います。

## 解決と同一性

- `std:` で始まる名前は上の一覧と完全一致で照合します。一覧にない場合は、その import の位置でエラーを報告します。
- 相対`.ceru`パスの解決規則は維持します。標準モジュールのための環境変数・検索パス・ネットワーク取得・一般的なパッケージ管理は追加しません。
- 1コンパイルにつき各標準モジュールを一度だけ登録し、別名や別ファイルからのimportでも同じ型定義へ解決します。公開型は通常の構造体・enumであり、backendごとの専用型を作りません。
- `modules::from_source`はメモリ中のソースと同梱標準モジュールだけを解決します。相対ファイルimportは明示的に拒否します。compile(&str)・compile_to_ir(&str)はこの処理を使い、暗黙のファイルI/Oを導入しません。単独のSourceFileを受けるcompile_source系は従来どおりimportを解決せず、標準ソースを含むSourceMapが必要な場合はmodules::from_sourceを使います。

子プロセスの実行モジュール名は `std:process::run` です。旧表記 `std:process/run` を使うソースは、import文字列を新表記へ置き換えてください。import文字列全体を予約名として照合し、型は `std:process`、実行関数は `std:process::run` から読み込みます。

## 以前の版から使っている関数や型を確かめる

v0.13.0 の [`std:string`](../../src/standard/string.ceru) には、文字列をつなぐ `join` や、元の文字列の一部を探す `find_in` が加わりました。既存の関数だけを呼ぶアプリでも、読み込むモジュールの本文が変わると `source_sha256` が変わります。更新前後に `cerune project check --manifest Cerune.toml --allow-read . --sources --json` を実行して、対象ごとの `files` で差が出たモジュールを調べてください。内容を確認したら、新しい値を [`--source-sha256`](project-core.ja.md) に指定します。

たとえば `std:net::tcp` の `receive(name: string, max: u64) -> Outcome` で、`max` を `u32` に変えると、従来の `u64` を渡すコードがコンパイルできなくなります。

[互換性の試験](../../src/modules/compatibility.rs)は、過去の版にあった名前で現在の標準モジュールを読み込み、型を検査します。`cargo test --locked --lib modules::compatibility` で実行できます。

| 版 | モジュール数 | 公開宣言の数 | 宣言中の別名の数 |
| --- | ---: | ---: | ---: |
| [v0.11.0 の一覧](../../tests/fixtures/standard-v0.11.0.txt) | 26 | 207 | 10 |
| [v0.12.0 の追加分](../../tests/fixtures/standard-v0.12.0-additions.txt)を含む合計 | 33 | 240 | 15 |

引数の名前や型、型引数の制約、配列の長さ、`borrow`、列挙型の要素が変わると、該当モジュールと以前の宣言が表示されます。関数の実装を変更したときは、[実行結果と停止位置の試験](../../tests/modules/upgrade_v012.rs)も使います。

## SourceIdと観測

SourceIdはコンパイル内での登録順の識別子です。入口を先に登録し、依存を宣言順に辿ります。std:io専用の固定数値IDは予約せず、別コンパイルの数値一致を前提にしません。

SourceMapには利用者ソースと標準ソースの種別を保持します。標準ソースには上記のimport名と契約版1を記録します。emit-sourcesに本文・SourceId・標準種別・識別子・版を出し、ファイルパスらしい偽の名前を使いません。標準モジュールを使わない既存の単一ソースの匿名Spanとmanifestは維持します。

入力命令のSpanは同梱関数内の操作を指します。呼出し側のHIR Callは利用者のSpanを保持し、生成過程から呼出し先と入力操作を辿れます。仮想ソースの診断を利用者ファイルの同じバイト位置へ誤って表示しません。

## 行／EOFと共通IR

公開型`ReadLine`は`Line { text: string }`と`End`の既存enumです。同梱関数の本体は観測できます。読取りそのものだけを共通IRの入力操作とし、通常のenum/matchと所有の展開を再利用します。

内部入力操作は厳密UTF-8の文字列を返します。空文字列は確認済みEOFの内部表現です。LF/CRLFを保持するため空行は必ず非空となり、同梱関数がこの表現をLine/Endへ変換できます。内部操作を利用者の名前として公開せず、標準ソース中の専用呼出しを内部AST名へ解決します。

[行入力契約](line-input.ja.md)の上限・消費数・失敗・予算・出自は変えません。生成経路までの実装状況は同文書で管理し、未対応を成功やEOFへ置き換えません。

## 実行と確認

HIR・MIR・SSAの `run_with_io` とVMの `run_bytecode_with_io` に、InputとOutputを明示的に渡します。従来の収集型APIは入力未設定を維持します。[CLIと生成C・LLVM・QBE・Native](stdin-connections.ja.md)は実stdinへ接続します。[WATの版付きhost接続](wat-input-host.ja.md)も実装済みです。Nativeは通常／SSA経由のMIRからLIR・ASM・自前Objectへ入力を展開します。未使用関数も除去しないため、std:ioのimportだけでも生成物に入力処理が含まれます。

[行入力のCerune例](../../tests/fixtures/line_input.ceru)は、print→flush→read_line→matchを実行します。[比較テスト](../../tests/standard_input.rs)が独立した同じ入力を4実行器へ供給し、[期待出力](../../tests/fixtures/line_input.stdout)・操作順・失敗・所有を確認します。[実stdinのexample](../../examples/stdin/README.md)も全経路で検証します。

```sh
cargo test --test standard_input
cargo run -- emit-sources tests/fixtures/line_input.ceru
cargo run -- emit-ir tests/fixtures/line_input.ceru
```

## プログラム引数 std:env

arg_count／arg／Argumentの宣言を同梱し、同じSourceMap・名前解決・enum展開を使います。HIR・MIR・SSA・VM・CLI・生成C・LLVM・QBE・WAT・Nativeを接続済みです。[契約と残件](dogfooding-inputs.ja.md)・[実行例](../../examples/arguments/README.md)を参照してください。

## 純粋な整数読取り

`std:num`は`parse_i64(string) -> ParseI64`を提供します。判定は同梱のCerune本文で行い、共通IRの内部バイト参照だけを各経路へ追加します。[書式・範囲・出自の契約](integer-parsing.ja.md)を参照してください。

## ファイル操作 std:fs

`read_text`／`write_new`の宣言も同梱仮想ソースです。共通IRを通じ、HIR・MIR・SSA・VMに明示したファイル接続を使います。Windows/LinuxのCLIは`--file-root`で実接続を指定します。生成C・LLVM・QBEは専用マーカー付き起動で接続を指定します。WATは版付きhost経由で対応し、Windows/Linuxの[実OS参照host](../../experiments/wat_host/README.md)も提供します。NativeのWindows/Linux実接続も実装済みです。[契約とRust API](file-io.ja.md)・[保存・読戻しのexample](../../examples/files/README.md)を参照してください。

バイナリデータには `std:fs::bytes` の `read_bytes` と `write_bytes_new` を使います。どちらも上限をバイト数で指定します。

## C 関数を呼ぶ std:ffi

[実行時に選んだ登録名と引数の型](c-ffi.ja.md)を照合し、成否と戻り値を返します。

## 子プロセスのデータ型 std:process

`std:process` で[要求と結果の型](subprocess-values.ja.md)を、`std:process::run` で実行関数を読み込みます。[値を扱う例](../../examples/process_results/README.md)と[実行経路ごとの接続方法](subprocess-execution.ja.md)を参照してください。

## SQLite と TCP

`std:db` に SQL の値、行、文、コミット・取消しを表す型があります。`std:db::run` の `run` に要求を渡します。[SQLite の実行例](sqlite.ja.md)

`std:net::tcp` で接続・送受信・切断を行います。待受けと接続の受付には `std:net::tcp::server` を使います。接続を閉じる担当を引き渡すには `std:net::tcp::lease` を使います。[TCP の実行例](tcp-client.ja.md)

暗号化して送受信するには `tcp::connect_tls`、登録したパスの本文を読むには `https::get` を使います。[TLS 接続と HTTPS GET](secure-clients.ja.md)

## std:draw / std:draw::space

`std:draw` は点や座標変換を計算し、図形を1画面ずつ送ります。`std:draw::space` はカメラの前で線と三角形を切り、平面へ投影して `std:draw` で描きます。[2D と 3D の実行例](../../examples/gui/README.md)

## std:draw::batch

[波面](../../examples/gallery/waves.ceru)は1行140命令を順番に送ります。`submit` は最大256命令を検査します。[転送の手順](gui.ja.md)

## std:gui

[カウンタ](../../examples/gui/README.md)は `std:io` でイベントを受け取り、画面を1枚ずつ出力します。[描画とイベントの順序](gui.ja.md)に終了までのやり取りをまとめています。

`std:gui::drag` は[ドラッグ中の項目と移動先](gui-interaction.ja.md)を追い、確定または取消の結果を返します。

## 応答を待ちながら入力を受け取る

`std:process::task` と `std:net::tcp::task` は `std:task` の受付番号で進捗と取消後の結果を調べます。`std:process::session` で[子プロセスの最初の1行を読む](async-io.ja.md#子プロセスの起動を最初の1行で確認する)と、同じ番号で標準入力を閉じ、`std:process::task` の `poll` で終了結果を受け取れます。

## 経過時間を読む std:time

`import "std:time" as time;` で使える `time::monotonic_ns()` は、その実行で初めて読んだ時点を 0 とする経過時間を `u64` のナノ秒で返します。時計の分解能によっては続けて同じ値を返します。逆行は `clock-reversed`、範囲超過は `clock-out-of-range` で停止します。

HIR・MIR・SSA・VM・C・LLVM・QBE・Native・[WAT ホスト](../../experiments/wat_host/README.md) は `time.monotonic_ns` を実行した順に読みます。短絡で飛ばした呼出しは次の読取りに時刻を残します。関数をエクスポートする WAT ライブラリでは時計を含む箇所を生成時に診断します。

生成 C は時計のコードを含みます。LLVM・QBE・Native は呼出し位置を `cerune_clock_v1_read` に渡し、[同じ C11 コード](../../src/codegen/clock/runtime.c.inc) をリンクして使います。Windows は `QueryPerformanceCounter`、POSIX は `clock_gettime(CLOCK_MONOTONIC)` を使い、取得失敗時は `clock-unavailable` で停止します。実時計の値は OS や実行条件により異なります。

`--trace` の `clock` イベントで `ns` と呼出し元の NodeId・ソース範囲を確認できます。記録の処理時間も実時計には現れます。観測の有無による結果の比較には [時刻列の再生](../reference/cli.ja.md) を使います。Rust からは `RunResources::new` で実行ごとの時計を用意し、再生時は `clock` に `Clock::replay` の結果を設定します。
