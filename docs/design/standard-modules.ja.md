# 仮想標準モジュール

[English](standard-modules.en.md)

標準モジュールのソースはコンパイラに同梱しています。たとえば `import "std:io" as io;` と書くと、`io::read_line(4096)` で最大 4096 バイトの行を読めます。`print` と `flush` は組込み文です。

次の名前を `import` に指定できます。

| 用途 | モジュール |
| --- | --- |
| 行入力・起動引数 | `std:io`・`std:env` |
| 数値・文字列・バイト列 | `std:num`・`std:num::float`・`std:string`・`std:bytes` |
| 値と失敗の扱い | `std:option`・`std:result`・`std:runtime` |
| ファイル | `std:fs`・`std:fs::bytes` |
| 子プロセス | `std:process`・`std:process::run` |
| データベース | `std:db`・`std:db::run` |
| TCP | `std:net::tcp`・`std:net::tcp::server` |
| C 関数 | `std:ffi` |
| 描画と GUI | `std:draw`・`std:draw::space`・`std:draw::batch`・`std:gui`・`std:gui::drag` |
| 非同期操作 | `std:task`・`std:process::task`・`std:net::tcp::task` |
| 経過時間 | `std:time` |

## 解決と同一性

- `std:` で始まる名前は上の一覧と完全一致で照合します。一覧にない場合は、その import の位置でエラーを報告します。
- 相対`.ceru`パスの解決規則は維持します。標準モジュールのための環境変数・検索パス・ネットワーク取得・一般的なパッケージ管理は追加しません。
- 1コンパイルにつき各標準モジュールを一度だけ登録し、別名や別ファイルからのimportでも同じ型定義へ解決します。公開型は通常の構造体・enumであり、backendごとの専用型を作りません。
- `modules::from_source`はメモリ中のソースと同梱標準モジュールだけを解決します。相対ファイルimportは明示的に拒否します。compile(&str)・compile_to_ir(&str)はこの処理を使い、暗黙のファイルI/Oを導入しません。単独のSourceFileを受けるcompile_source系は従来どおりimportを解決せず、標準ソースを含むSourceMapが必要な場合はmodules::from_sourceを使います。

子プロセスの実行モジュール名は `std:process::run` です。旧表記 `std:process/run` を使うソースは、import文字列を新表記へ置き換えてください。import文字列全体を予約名として照合し、型は `std:process`、実行関数は `std:process::run` から読み込みます。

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

`std:net::tcp` で接続・送受信・切断を行います。待受けと接続の受付には `std:net::tcp::server` を使います。[TCP の実行例](tcp-client.ja.md)

## std:draw / std:draw::space

`std:draw` は点や座標変換を計算し、図形を1画面ずつ送ります。`std:draw::space` はカメラの前で線と三角形を切り、平面へ投影して `std:draw` で描きます。[2D と 3D の実行例](../../examples/gui/README.md)

## std:draw::batch

[波面](../../examples/gallery/waves.ceru)は1行140命令を順番に送ります。`submit` は最大256命令を検査します。[転送の手順](gui.ja.md)

## std:gui

[カウンタ](../../examples/gui/README.md)は `std:io` でイベントを受け取り、画面を1枚ずつ出力します。[描画とイベントの順序](gui.ja.md)に終了までのやり取りをまとめています。

`std:gui::drag` は[ドラッグ中の項目と移動先](gui-interaction.ja.md)を追い、確定または取消の結果を返します。

## 応答を待ちながら入力を受け取る

`std:process::task` と `std:net::tcp::task` は `std:task` の受付番号を使います。[子プロセスと TCP の例](async-io.ja.md)で、進捗と取消後の結果を確認できます。

## 経過時間を読む std:time

`import "std:time" as time;` で使える `time::monotonic_ns()` は、その実行で初めて読んだ時点を 0 とする経過時間を `u64` のナノ秒で返します。時計の分解能によっては続けて同じ値を返します。逆行は `clock-reversed`、範囲超過は `clock-out-of-range` で停止します。

HIR・MIR・SSA・VM・C・LLVM・QBE・Native・[WAT ホスト](../../experiments/wat_host/README.md) は `time.monotonic_ns` を実行した順に読みます。短絡で飛ばした呼出しは次の読取りに時刻を残します。関数をエクスポートする WAT ライブラリでは時計を含む箇所を生成時に診断します。

生成 C は時計のコードを含みます。LLVM・QBE・Native は呼出し位置を `cerune_clock_v1_read` に渡し、[同じ C11 コード](../../src/codegen/clock/runtime.c.inc) をリンクして使います。Windows は `QueryPerformanceCounter`、POSIX は `clock_gettime(CLOCK_MONOTONIC)` を使い、取得失敗時は `clock-unavailable` で停止します。実時計の値は OS や実行条件により異なります。

`--trace` の `clock` イベントで `ns` と呼出し元の NodeId・ソース範囲を確認できます。記録の処理時間も実時計には現れます。観測の有無による結果の比較には [時刻列の再生](../reference/cli.ja.md) を使います。Rust からは `RunResources::new` で実行ごとの時計を用意し、再生時は `clock` に `Clock::replay` の結果を設定します。
