# 実行時停止の共通記録

[English](runtime-diagnostics.en.md)

## 最初に出力と停止位置を確かめる

[整数の桁あふれ](../../examples/runtime_failures/hello_cerune.ceru)を使います。リポジトリのルートで実行し、記録の出力先に新しいファイル名を指定してください。

```sh
cerune run examples/runtime_failures/hello_cerune.ceru --diagnostic-format runtime-v1 --trace stop.jsonl
```

| 調べたいこと | 読む場所 | この例で確認できること |
| --- | --- | --- |
| どこまで表示したか | 標準出力 | `print` が挨拶を 1 行、数値を 2 行表示し、`99` を表示する前に停止する |
| なぜ止まったか | 標準エラー | `runtime-v1` の `integer-overflow` と、`limit + 1` を指すノード番号とバイト範囲 |
| 実行がどう終わったか | CLI の終了コード | この例では 1 |
| どの操作で止まったか | `stop.jsonl` | `stop` に理由と位置が入る。末尾の `end` の `complete` は記録が最後まで書けたことを表す |

`run-mir`、`run-mir` に `--ssa` を付けた場合、`run-vm` でも試せます。まず `--trace stop.jsonl` を省き、次に記録を付けます。両方の標準出力、診断、終了コードを比べると、観測の有無がこの計算に影響したかを確認できます。

## 経路ごとの診断

| 経路 | 現在の実行時診断 |
| --- | --- |
| IR Executor | `run`／`run-ir`でソース位置付き診断、明示的な`runtime-v1`形式。CLI終了コード1 |
| MIR・SSA | `run-mir` と `run-mir --ssa` で停止理由と位置を確認。`--diagnostic-format runtime-v1` で上の例と照合 |
| VM | `run-vm`で既定の人向け診断と、明示的な`runtime-v1`形式 |
| Windows/Linux直接ASM | `runtime-v1`をstderrへ出し、Windowsはfast-fail、Linuxは不正命令で停止 |
| 自前エンコーダのCOFF/ELF | ASMと同じlowering・診断処理を符号化 |
| C | `runtime-v1`をC標準のstderrへ出し、`abort`で停止 |
| LLVM | 明示したWindows/Linuxの出力ABIで`runtime-v1`を出し、trapで停止 |
| QBE | 明示したWindows/Linuxの出力ABIで`runtime-v1`を出し、`abort`で停止 |
| WAT | `cerune.write_error_byte`へ`runtime-v1`の各バイトを渡し、`unreachable`で停止 |

IR Executor・VM・C・LLVM・QBE・WAT・直接ASM・自前オブジェクトで、言語の検査失敗の理由とソース位置を照合できます。OSやホストの終了コード自体を統一せず、各経路の意図した停止方法とレコードの両方を検証します。

## レコード

```text
cerune: runtime-v1 code=division-by-zero node=1 bytes=6..11
```

これは`print(1 / 0);`の除算の例です。形式はASCIIの1行で、次を保持します。

- `code`: 下表の停止理由。
- `node`: 対応するCerune IRのNodeId。呼び出し先で失敗した場合は、呼び出し元の式ではなく失敗した式を指す。
- `file`（任意）: `SourceMap`に登録したファイルの正の識別子。`node`と`bytes`の間に置く。省略時は従来の匿名ソース0。
- `bytes`: 元ソースのUTF-8バイト範囲。0起点、終端を含まない。行番号や表示上の文字数ではない。

[ファイル識別のAPI](source-files.ja.md)を使うと、例えば`cerune: runtime-v1 code=division-by-zero node=1 file=2 bytes=6..11`となります。`bytes`は識別されたファイル内の範囲です。既存の単一ソースAPIとimport/pubのないCLI入力のレコードは変わりません。受信側はこの任意フィールドに対応する必要があり、古い厳密なreaderは登録済みファイルのレコードを受理できません。付属の観測スクリプトとWAT検証ホストは両形式を検査します。`file=0`、先頭ゼロ、重複や不正な数値は拒否します。[モジュール](modules.ja.md)を使うCLI入力では入口を含めてfileを記録し、`emit-sources`の一覧と本文で照合します。

パス、ソース本文、実行時の値は含めません。元ソースとコンパイラ版を合わせて解釈します。NodeIdは編集や版の変更をまたぐ永続IDではありません。ネイティブ観測manifestは元ソースのSHA-256と使用ツールも記録します。

| code | 意味 |
| --- | --- |
| `integer-overflow` | 加算・減算・乗算・符号反転・左シフトの結果が型の範囲外 |
| `division-by-zero` | 整数のゼロ除算 |
| `division-overflow` | 整数の除算結果が型の範囲外 |
| `remainder-by-zero` | 整数の剰余演算の除数がゼロ |
| `invalid-shift-count` | シフト量が0未満または型のビット数以上 |
| `integer-conversion-out-of-range` | 整数型間の明示変換で範囲外 |
| `conversion-out-of-range` | 浮動小数点を含む変換で範囲外 |
| `conversion-inexact` | 変換で値が変わる |
| `conversion-not-finite` | NaNまたは無限大を整数へ変換できない |
| `conversion-nan` | floatの型変更でNaNを保持できない |
| `conversion-negative-zero` | 整数への変換で負のゼロの符号を保持できない |
| `array-index-out-of-bounds` | 配列の添字が範囲外 |
| `array-range-out-of-bounds` | 配列の範囲コピーで境界が不正 |
| `array-length-out-of-range` | `array_repeat`の個数が負 |
| `allocation-size-overflow` | 文字列・配列の長さや配置サイズを表現できない |
| `allocation-limit-exceeded` | 生存する文字列内容・配列要素領域がそれぞれの明示予算を超える |
| `allocation-failed` | 検査後の確保が失敗を返す |

配列への代入では、NodeId は添字を検査した代入文または検査命令を、バイト範囲は失敗した `[...]` を指します。入れ子の添字を左から検査し、すべて通ると右辺を評価します。整数からfloatへの変換で丸めにより範囲外へ出ても、元の整数値を保存できない理由は`conversion-inexact`です。

この形式はコンパイル診断、壊れたbytecodeの内部エラー、OSの資源不足、出力のI/O失敗を言語の検査失敗として分類しません。VMではそれらに既存の診断を使い、生成物に予期しないクラッシュが起きた場合も共通レコードを捏造しません。

## 使い方と出力の保持

```sh
cerune run examples/runtime_failures/function_division.ceru --diagnostic-format runtime-v1
```

`run`／`run-ir`は停止理由とソース位置、`run-vm`は従来のソース位置・bytecode位置付き診断を使います。`--diagnostic-format runtime-v1`で言語の検査失敗を共通形式にします。VMは終了コード1です。`ExecutionError::runtime_failure()`で構造化された理由と範囲を取得できます。

失敗より前に実行した`print`は取り消しません。収集型のVM APIは`VmError::output()`に出力を保持します。逐次出力APIでは接続先へ既に渡しているため`output()`は空です。CLIは逐次出力し、接続が失敗していなければ最後にflushします。終了時に再表示しません。[出力接続](standard-io.ja.md)の失敗は言語の検査失敗とは区別します。直接ASM・自前objectでは、失敗時に既存のstdoutバッファをflushしてからstderrへレコードを書きます。Linuxは`ud2`、Windowsは`FAST_FAIL_FATAL_APP_EXIT`（rcx=7、`int 0x29`、終了状態`0xc0000409`）で停止します。stdoutとstderrを混ぜた表示順までは保証しません。Windowsで文字列を含むプログラムのstdoutは従来通りバイナリ出力です。

書き込みは明示したターゲットのLinux `write` / Windows `_write`を使います。stderrの改行は比較時にCRLF/LFを揃えます。標準エラーが閉じられている、書き込みが途中で失敗する、等の場合にもターゲットに応じた停止を試みますが、完全な診断の配送までは保証しません。観測ツールは欠けたレコードを合格にしません。

Windowsの自前ASM/COFFは現時点で巻き戻し情報を出していません。深い生成スタックからの`ud2`では、元の不正命令例外の後にOS側で別の失敗へ変わる例を確認しました。言語の検査失敗は、例外ハンドラーを呼ばず直接停止する[fast-fail](https://learn.microsoft.com/en-us/cpp/intrinsics/fastfail?view=msvc-170)へ明示的に出力します（Windows 8以降）。コード7はOS側の停止理由で、Ceruneの具体的な理由・位置は`runtime-v1`が持ちます。終了コードだけで合格にせず記録と先行出力を照合します。デバッガでのスタック復元に必要な[巻き戻し情報](https://learn.microsoft.com/en-us/cpp/build/exception-handling-x64?view=msvc-170)の生成は別途必要です。

## 実装上の判断

Cでは検査関数へ不変の位置文字列を渡し、失敗時にC標準の`stderr`へコードと位置を出します。QBEとLLVMでも、読み取り専用のデータと検査関数の引数で位置を保持します。正常経路でグローバルな位置を書き換えたり、呼び出し元の位置で関数内の失敗を上書きしたりしません。

LLVMでは文字列に加え、失敗し得る演算・変換・添字検査を持つプログラムにも`--target`が必要です。たとえば`print(1 + 2);`も検査付き加算を生成します。未指定時は診断し、Windows/Linuxをホストから推測しません。QBEも明示ターゲットで診断ABIを選びます。文字列ではターゲットが必須で、数値だけの未指定呼び出しは従来のLinux/SysV前提を保ちます。Windowsは`_write`で記録後、CRTの追加メッセージとクラッシュ収集を無効にして`abort`で終了コード3を返します。詳細は[QBE Windows対応](qbe-windows.ja.md)を参照してください。

WATは失敗箇所ごとの静的な検査関数から`cerune.write_error_byte(i32) -> void`へASCIIバイトを渡します。このimportは診断を持つモジュールに必要です。ホストはこれをstderrとして保持・出力し、trapが起きても先行したstdoutを捨てません。メモリや可変の診断状態は公開しません。ホストが出力を捨てる、importから例外を投げる、またはOSのI/Oが失敗する場合の完全な配送は保証しません。

ソース由来の停止箇所ごとに、読み取り専用のレコードを生成します。生成物は大きくなりますが、失敗分岐だけが診断処理を呼び、正常経路に「現在位置」を書き換える可変状態を持ち込みません。レコードのための動的確保や、外部から書き換える診断変数はありません。数値変換で複数の失敗理由を区別するために必要な検査は、演算の意味を保つ検査として常に生成します。

`--annotate-origins`は引き続きコメント・シンボルによる観測だけを切り替えます。実行時診断を無効にはしません。注釈の有無で命令・データの内容と実行結果が一致することをテストします。検査のABIと書き込み処理は実行中のOSから推測せず、生成時のターゲットで決めます。

## 検証

`cargo test --test runtime_routes`は以下の外部ツールを使います。設定したツールが利用できない場合は失敗とします。このテストのQBE比較はLinux x86-64で行います。Windowsは`cargo test --test qbe_windows -- --include-ignored`で検証し、数値だけの場合もstdout/stderrの全バイトを一致させます。`runtime_routes`の既存C・LLVM経路では、Windowsの数値専用stdoutのCRLFを比較時にLFへ揃え、文字列を含む出力はNUL・CR/LFを含めて完全一致を要求します。

| 環境変数 | ツール |
| --- | --- |
| `CERUNE_TEST_CC` | CコンパイラとQBE生成ASMのリンカ（例: `clang`） |
| `CERUNE_TEST_LLVM_CLANG` | 生成LLVMを処理するClang |
| `CERUNE_TEST_QBE` | QBE 1.3の実行ファイル |
| `CERUNE_TEST_NODE` | Node.js |
| `CERUNE_TEST_WAT2WASM_JS` | WABTの`bin/wat2wasm`スクリプトへのパス |

CIは利用するツールをすべて指定します。ローカルで未設定のツールが見つからない場合やWATの変換ツールが未設定の場合は、その比較をスキップと明記します。未実行の経路を成功した実行として数えません。

[意図した停止の4例](../../examples/runtime_failures/README.md)で、桁あふれ、入れ子の配列代入、関数内のゼロ除算、同じ関数の正常・短絡・失敗の順序を辿れます。正常終了のサンプルと混ぜず、期待する停止理由を表で示しています。

`observe-native.cjs --run --expect-trap`はVMを共通形式で実行し、理由・NodeId・バイト範囲・停止前の出力をネイティブと比較します。さらにSIGILL / Windows fast-fail終了を確認します。診断だけ一致する通常終了、レコードなしのクラッシュ、追加エラー、タイムアウトは合格にしません。manifestの`runtimeFailure`には照合できたレコードを保持します。

49種類の失敗を既知の理由と比較し、Windows/Linux双方のASMと自前オブジェクトをVMと照合します。Unicode・CRLF、短絡評価、関数の呼び出し、既定フィールドの式、変換の境界値、出力の保持も含みます。通常の50サンプルと全既存テストも検証対象です。

C・LLVM・QBE・WATはこの49例に実行時停止のexampleと評価順のケースを追加して比較します。C・LLVMは`-O0`と`-O2`、QBEは生成ASMのリンクを両フラグで検証します。

この失敗テストはリンクを30秒、生成プログラムを10秒に制限し、時間切れは成功ではなくケース名と取得済み出力を伴う失敗にします。stdout/stderrは一時ファイルに取得し、子プロセスの終了とパイプのEOFを混同しません。`CERUNE_TEST_TRACE=1`でケースごとの開始・終了を記録します。Linux CIのテスト全体にも8分の上限（終了猶予10秒）、ジョブには15分の上限を設定し、テストログをartifactへ保存します。

Linux CIでは使い捨てrunnerの`kernel.core_pattern`をファイル型に変更し、テストのシェルで`ulimit -c 0`を設定します。pipe型のクラッシュ収集はcoreサイズ制限だけでは止まらないためです。これはCIの観測環境の設定であり、生成プログラムの`ud2`や診断の検証は変えません。coreファイルはこのテストの判定に使いません。トレースには照合成功と一時ディレクトリの後片付けも記録し、8分の制限はログ取得の`tee`を含むパイプライン全体に適用します。

## 呼出し先が停止したとき、どこまで実行されたか

[SQLite と TCP の試験](../../tests/sqlite/project.rs)では、登録アプリが次の順に処理します。HIR・MIR・SSA・VM はそれぞれ空いている TCP ポートと、同じ初期行を持つ専用のデータベースを使います。

```text
4 バイト受信 → SQLite に挿入・コミット → 同じ 4 バイトを返信 → 「4」と改行を表示
  → divide(0) を呼ぶ → divide.ceru の「8 / n」で停止
```

合格には、相手が受け取った4バイト、確定した2行、標準出力の `4\n`、除算の停止理由と式の位置がすべて一致する必要があります。同じ例で SQL の終了方法をロールバックに替えると、2行目が欠けるため試験は失敗します。

### 計算や変換の失敗を受け取る（v0.7.0）

`import "std:runtime" as rt;` を書くと、`rt::attempt::<i64>(n / d)` で `Result<i64, rt::Stop>` を受け取れます。`8 / 2` は `Ok` に 4 を格納します。`8 / 0` は `Err` に `division-by-zero` と除算の NodeId・SourceId・UTF-8 の開始／終了バイト位置を格納します。呼出し側は `match` で次の処理を選べます。[実行例](../../examples/runtime_capture.ceru)

数値のリテラル・変数・定数、単項の負号、四則演算、整数の剰余・ビット演算・シフト、数値変換に加え、`rt::attempt::<i64>(divide(8, 0))` のように関数を呼べます。呼出し先の `quotient: i64 = n / d;` で失敗すると、`Err` の位置は `divide` 本文の `n / d` です。引数は左から評価し、最初の失敗を呼出し側へ返します。SQLite の試験では、呼出し側が別ファイルの除算を捕捉して理由を表示し、コミット済みの行と送信済みの返信を保ったまま TCP を切断します。

`emit-ir` で `divide` を見ると、関数番号・宣言位置と、追加された引数 `$capture_failures` を確認できます。通常呼出しは `false`、`attempt` は `true` を渡します。どちらも同じ関数に入り、論理呼出し深さが1増えます。`quotient` の初期化では、除算の検査と `Err` を返す分岐が代入の前に現れます。戻り値の式を検査する補助関数は `stop-capture` と表示されます。深さ上限に達した場合は元の呼出し位置で停止します。

`attempt` から呼ぶ関数は整数・`f32`・`f64`・`bool` のいずれかを返します。引数にはこれらの値と、これらを要素に持つ固定長配列や読み取り専用スライスを使えます。引数なしでも呼び出せます。

変数の初期化・再代入、数値や真偽値の `print`、`return` の式で、対応する演算と関数呼出しを組み合わせられます。たとえば `print(8 / d);` で `d` が 0 なら、その行の出力前に呼出し元が `Err` を受け取ります。それまでの表示と `flush();` は実行済みです。分岐とループの本文でも同じ順序になります。`if`・`while`・`for` の条件、`for` の初期化と更新にも同じ検査が入ります。未対応の式はコンパイル時に位置を示します。

### 条件が偽のときと、計算が失敗したとき

[真偽値の例](../../examples/runtime_boolean.ceru)を `cerune run examples/runtime_boolean.ceru` で実行します。`positive(d)` は引数を表示してから `12 / d > 0` を判定します。先に引数を表示するので、関数が実行された回数を確認できます。

| `rt::attempt::<bool>(...)` に渡す式 | `positive` の出力 | 呼出し側が受け取る値 |
| --- | --- | --- |
| `false && positive(0)` | なし | `Ok` に `false` |
| `true || positive(0)` | なし | `Ok` に `true` |
| `positive(0)` | `0` | `Err` に `division-by-zero` と `12 / d` の位置 |
| `positive(3)` | `3` | `Ok` に `true` |

`cerune emit-ir examples/runtime_boolean.ceru` では、右辺の呼出しと失敗の検査が同じ分岐の中にあります。最初の2行では左辺だけで答えが決まります。

### スライスを渡す位置と読む位置を調べる

[実行例](../../examples/runtime_slice.ceru)では、`[10, 20, 30, 40]` の一部を `read` に渡します。`borrow values[1 .. 3]` で読めるのは 20 と 30 です。関数内では最初の要素に添字 0 を使います。

| `attempt` が評価する式 | 結果 | 失敗した式 |
| --- | --- | --- |
| `read(borrow values[1 .. 3], 0)` | `Ok` に 20 | — |
| `read(borrow values[1 .. 3], 2)` | `array-index-out-of-bounds` | 関数内の `values[index]` |
| `read(borrow values[1 .. 5], 0)` | `array-range-out-of-bounds` | 呼出し側の `borrow values[1 .. 5]` |

開始位置、終了位置の順に一度ずつ計算し、範囲が正しければ次の引数へ進みます。最後に配列全体を渡して添字 3 を読むと、元の 40 を表示します。

`cerune emit-ir examples/runtime_slice.ceru` で `slice-view` を探すと、範囲を検査する `$slice_range` と添字を検査する `$slice_index` が見つかります。`$capture_failures` が有効な呼出しでは、通常の停止と同じ NodeId・SourceId・バイト位置を `Err` に入れて返します。スライスをさらに切り出すときは、受け取った範囲の長さを使って検査します。

### 桁あふれが起きた式を調べる

[パケットの例](../../examples/runtime_arithmetic.ceru)では、要素数と 1 要素のバイト数を掛け、ヘッダーの 8 バイトを加えます。`max` は `u64` の最大値です。

| 呼出し | 結果 | 最初に失敗した式 |
| --- | --- | --- |
| `packet_size(3, 4)` | 20 | なし |
| `packet_size(max, 2)` | `integer-overflow` | `count * item_bytes` |
| `packet_size(max, 1)` | `integer-overflow` | `payload + 8` |
| `packet_size(max - 8, 1)` | `max` | なし |

`emit-ir` では、乗算の前に `item_bytes > 0 && count > max / item_bytes` を確認できます。右辺を評価するのは `item_bytes` が正のときだけです。加算の前には `payload > max - 8` を調べます。各オペランドを左から一度ずつ評価し、検査と計算に同じ値を使います。

シフト量は 0 以上、整数型のビット数未満が有効です。`1u8 << 8` は `invalid-shift-count`、`2u8 << 7` は結果の 256 が `u8` に収まらないので `integer-overflow` になります。

### 配列の要素を読むとき

[配列の例](../../examples/runtime_index.ceru)では、固定長配列を動的配列 `values` にコピーします。`rt::attempt::<i64>(values[1])` は `Ok` で 20 を返します。添字が負か、要素数以上なら `Err` に `array-index-out-of-bounds` と読み取り位置が入ります。たとえば容量を 3 に予約しても、要素が 1 個なら読めるのは `values[0]` だけです。

`rows[i()][j()]` を `emit-ir` で見ると、`i()` を一度呼んで行を確認し、行があれば `j()` を一度呼んで列を確認する順序を追えます。先に失敗した読み取りの NodeId と Span が結果に残ります。

例の動的配列は 8 バイトの整数 2 個を保持します。読み取り中はその 16 バイトを借りるので、上限が 16 バイトでも失敗を受け取った後で `values[1]` を 30 に更新できます。上限が 15 バイトなら、最初のコピーで `allocation-limit-exceeded` により停止します。

`array_copy([8])[0] / array_copy([2])[0]` では、左の値を読み終えると一時配列の領域が空きます。右の配列に同じ容量を使えるので、上限 8 バイトで結果は 4 になります。

### 配列の要素に代入するとき

[代入の例](../../examples/runtime_assignment.ceru)では、`rt::attempt::<i64>(update(row, col, divisor))` で次の代入を含む関数を呼びます。

```ceru
rows[row][column(col)] = replacement(divisor);
```

行と列には 0 または 1 を指定できます。`column` は呼ばれると `column` を、`replacement` は `value` を表示します。

| 引数 | 結果を返すまでの表示 | 呼出し元が受け取る結果 |
| --- | --- | --- |
| `2, 0, 0` | なし | `[row]` が範囲外 |
| `0, -1, 0` | `column` | `[column(col)]` が範囲外 |
| `0, 1, 0` | `column` → `value` | `24 / divisor` でゼロ除算 |
| `0, 1, 3` | `column` → `value` | 更新後の値 8 |

`emit-ir` で `update` を見ると、添字ごとに `array.check-index` があります。添字の式は一度だけ評価し、検査と書き込みに同じ値を使います。範囲外では通常呼出しがその検査で停止し、`attempt` は同じ NodeId とソース位置を `Err` で返します。

### 整数型を変換するとき

[変換の例](../../examples/runtime_conversion.ceru)は `rt::attempt::<u8>(convert<u8>(value))` で `i64` を `u8` に収めます。0 と 255 はその値を返し、−1 と 256 は変換式の位置と `integer-conversion-out-of-range` を返します。`u8(value)` と書いても同じです。

`emit-ir` では元の型のまま下限・上限を検査してから変換します。たとえば `u64` から `i64` へ変換するときは、上限の 9223372036854775807 を超えるかだけを調べます。引数の計算で先に失敗した場合は、その演算の理由と位置を受け取ります。

### 浮動小数点数を変換するとき

[変換の実行例](../../examples/runtime_float.ceru)では、同じ値を異なる方法で整数に変換します。`round<u8>(255.5)` は 256 に丸めるため、`attempt` は `conversion-out-of-range` を返します。`saturating_round<u8>(255.5)` は上限の 255 を返します。

| 変換 | 判定の順序 |
| --- | --- |
| 浮動小数点数 → 整数（正確な変換） | 非有限値 → 負のゼロ → 範囲外 → 小数部の有無 |
| 浮動小数点数 → 整数（丸め指定） | 非有限値 → 丸めた結果が範囲内か |
| 整数 → 浮動小数点数 | 有効桁に収まるか。`f32(16777216)` は成功し、`f32(16777217)` は `conversion-inexact` |
| `f64` → `f32` | NaN → 有限値の範囲 → 元の値を正確に表せるか |
| `f32` → `f64` | NaN なら `conversion-nan`。無限大は符号を保つ |

`emit-ir` で `byte` を見ると、引数を一度評価し、変換前に検査する順序を追えます。たとえば `byte(42.5)` は整数部分の 42 を元の型に戻して比較し、`conversion-inexact` と `convert<u8>(value)` の位置を返します。引数の評価中に先に失敗した場合は、その式の理由と位置が残ります。

### 条件と繰り返しの評価順

[条件式の例](../../examples/runtime_conditions.ceru)では、関数 `divide` に入るたびに割られる数を表示します。出力から、条件式と更新式のどちらで関数が呼ばれたかを追えます。

| 呼出し | 出力順 | 評価した式 |
| --- | --- | --- |
| `report(0, 2)` | `0` | `n == 0` が真なので `||` の右側を飛ばし、0 を返す |
| `report(8, 2)` | `8 → 4 → 2 → 8` | 条件で 8 を表示し、`continue` のたびに更新式で 4、2 を表示する。1 で `break` し、8 を返す |
| `report(8, 0)` | `4 → division-by-zero` | `d != 0` が偽なので `&&` の右側を飛ばす。最初の更新で 4 を表示してから除算に失敗する |

最後に呼出し元が `continued` を表示します。`emit-ir` では、右辺を評価する分岐と、更新後にもう一度条件を検査する順序を確認できます。
