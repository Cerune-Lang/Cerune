# 限定的なファイル入出力

[English](file-io.en.md)

**状態：std:fs・共通IR・HIR／MIR／SSA／VMを実装済み。Windows/Linuxの実OS接続とCLIの接続指定も実装済み。生成C・LLVM・QBEの実接続・起動設定も実装済み。WATの版付きhost接続も実装済み。Nativeの意味処理・Windows/Linux実OS接続・起動設定も実装済み。WATのWindows/Linux実OS参照hostも実装済み。** 2026-10-26に「明示した作業範囲での上限付きUTF-8全文読取り＋新規保存」から進めることを合意しました。既存ファイルの置換は初版に含めません。生成実行ファイルの起動形式は合意済みです。[WATの版付き接続契約](wat-file-host.ja.md)に沿う生成命令と意味処理を実装しました。[#89](https://github.com/Cerune-Lang/Cerune/issues/89)・[#173](https://github.com/Cerune-Lang/Cerune/issues/173)の保存・再読込みを扱い、比較時の外部作用は[#104](https://github.com/Cerune-Lang/Cerune/issues/104)に従って分離します。

## 実装済みの共通部品

[runtime::files](../../src/runtime/files.rs)の`Files<B>`に、実行前に選んだBackendを渡します。`std:fs`の操作は4実行器からこの部品へ接続します。Windows/Linuxでは`Directory::open(&Path)`で選んだ作業ディレクトリを接続できます。 既存の行入力・出力・引数のAPIは引き続き使えます。

| 項目 | 実装した契約 |
| --- | --- |
| 読取り | `read_text(name, max_bytes, available_bytes, origin)`。上限0〜2147483647、上限分をopen前に予約、最大4096バイトの転送単位、上限後の確認は別の1バイト。EOF後のcloseに成功してからUTF-8を検証 |
| 新規保存 | `write_new(name, text, max_bytes, origin)`。長さを作成前に確認し、空内容でも作成。短い書込みは残りから続け、割込み以外の失敗を再試行しない |
| 接続 | Backendが固定した作業範囲、通常ファイルの検査、排他的作成を担当。返すHandleは先頭位置。通常のopenエラーは作成・変更なしを保証し、不明な応答はInvalidResponse。実行時のOS接続を明示して渡す。生成物のtargetをホストOSから暗黙に選ばない |
| close | Handleを消費して一度だけ呼ぶ。先行失敗を主診断に保ち、close失敗はcleanup=failed。再試行・削除・再送をしない。hostのpanic等はこの結果契約の対象外 |
| 停止 | 最初のFailureを保持し、後続呼出しでは引数再検査・open・転送・close・追加記録をせず同じFailureを返す。内部の転送結果と停止方針は分離 |
| 所有 | available_bytesは呼出し側が渡す文字列使用量の残量。open前の所有情報準備に対応し、失敗時に破棄、成功時に文字列とともに返す。返却後の寿命・使用量管理は呼出し側。capacityの縮小は未実装 |
| 観測 | `with_trace_limit`、`events()`、`trace_truncated()`、`failure()`。本文・名前・OSエラー文なし。記録なし／上限到達／確保失敗でも実行・転送結果を変えない。into_innerは追加操作なしで接続を返す |

名前の共通規則は、UTF-8で1〜255バイト、直下の1要素です。NUL〜U+001F、U+007F、`< > : " / \ | ? *`、末尾のASCII空白・ピリオド、`.`・`..`を拒否します。先頭のピリオド、内部の空白、日本語・結合文字は保持します。

ASCIIの大文字小文字を区別せず、CON／PRN／AUX／NUL／CONIN$／CONOUT$、COM・LPTに1〜9または¹／²／³を付けた名前を拒否します。最初のピリオドより前の末尾空白を除いて同じ検査を行い、拡張子付きも拒否します。これは検査のための比較であり、受け付けた名前を変換しません。[Windowsの命名規則](https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file)を参照し、OSに依存しない初版の名前集合を定義しています。全ファイルシステムで作成できる保証や、作業範囲の保証ではありません。

Windowsの新規一時ディレクトリとLinuxの/tmpで、日本語・合成済み／結合文字・補助平面文字・隠し名・空白・255バイト境界の8例を作成・読戻ししました。これは名前集合の初期試作です。現在のdirectory相対openの検証は後述します。

FailureはcodeとDetailsを保持し、Eventは順序番号とDetails・成功／失敗を持ちます。転送数は接続が確認した消費／受理数であり、永続保存量ではありません。readのrequestedはEOFまでunknown、writeでは本文の長さです。不正な転送応答のprogressはunknownとし、transferredはその前までの確認済み数です。openの不正応答で新規作成の有無が不明ならcreated=unknownとします。

```text
file-v1 operation=write-new phase=write code=write-failed limit=3 requested=3 transferred=1 progress=known created=yes cleanup=closed node=7 bytes=10..22
```

phaseはvalidate／reserve／open／read／write／close／decode、createdはno／yes／unknown、cleanupはnot-attempted／closed／failedです。匿名SourceIdではfileを省略し、名前付きソースでは`file=N`を付けます。このRust部品は必ず操作のOriginを受け取り、起動時の接続診断は`origin=host`で区別します。

[テスト](../../src/runtime/files/tests.rs)ではメモリ上の独立接続を使い、UTF-8の各位置での分割、4096バイト前後、上限確認時の失敗、close失敗の優先順、既存・部分ファイル、出自と情報非表示、所有準備の破棄・移動、観測の不干渉をWindows/Linuxで確認します。

```sh
cargo test --lib runtime::files
```

### 保存が途中で止まったとき

`fs::write_new("a.txt", "港", 3)` は「港」の UTF-8 表現 `E6 B8 AF` を書きます。引数の `3` はプログラムが許すバイト数です。次の例では毎回空のディレクトリから始め、OS がファイルに書き込めるバイト数だけを変えます。

| OS の上限 | 初回の結果 | 残るバイト（16進） |
| ---: | --- | --- |
| 0 | `write-failed`、`transferred=0` | 空ファイル |
| 1 | `write-failed`、`transferred=1` | `E6` |
| 2 | `write-failed`、`transferred=2` | `E6 B8` |
| 3 | 成功 | `E6 B8 AF` |

どの行でも、同じ場所でもう一度起動すると `phase=open code=already-exists` で止まり、初回の内容が残ります。1〜2バイトでは文字が途中で切れているため、確認には `std:fs::bytes` の `read_bytes` を使えます。一方、引数を `2` にすると作成前に `limit-exceeded` で止まります。

**`progress=unknown` の読み方**　初めの1バイトを受理した後、残り2バイトに対して接続先が「3バイト受理した」と答えたとします。WAT の試験では、残りを保存するホストと保存しないホストの両方からこの応答を返します。どちらも `invalid-response` で停止し、`transferred=1` を記録します。実際のファイルは1バイトまたは3バイトです。保存を再開する位置は、ファイルの中身を調べて判断します。

[回帰試験](../../tests/file_io/partial_write.rs)では `00 FF 0A` のバイナリでも同じ操作を繰り返します。4実行器では記録の有無を変え、[WAT](../../tests/file_io/wat.rs) では最初のホストに残ったバイトを次のホストに渡します。Linux では [CLI](../../tests/file_io/os.rs) と[生成プログラム](../../tests/file_io/generated.rs)を子プロセスで実行します。GNU coreutils の `timeout` と `env`、util-linux の `prlimit` を使い、子にだけファイルサイズの上限を設定します。生成経路には[各ツール](ci.ja.md)も必要です。

```sh
cargo test --locked --test standard_input partial_write
```

## バイナリファイルの読取りと新規保存

Rust の `Files<B>` で ELF オブジェクトを複製するには、`read_bytes` の戻り値をそのまま `write_bytes_new` に渡します。NUL、`FF`、CR/LF を含む全バイトが元の順序で保存されます。

| 操作 | 呼出し側が指定する量 | 結果と記録 |
| --- | --- | --- |
| `read_bytes(name, max_bytes, available_bytes, origin)` | ファイルサイズの上限と、読取り先に使えるバイト数 | 開く前に上限分を予約し、EOF と close 成功後に実際に読んだ長さの `Vec<u8>` を返す。上限ちょうどなら追加の1バイトを要求し、データがあればその1バイトも消費数に含めて停止する |
| `write_bytes_new(name, bytes, max_bytes, origin)` | 保存するバイト列とサイズ上限 | 長さを検査してから新規作成する。途中で失敗した場合、ファイルにはそれまでに書けたバイトが残り、診断にはそのバイト数が残る |

診断の操作名は `read-bytes` と `write-bytes-new` です。名前の検査、同名ファイルの保護、短い転送の継続、失敗時の NodeId とソース位置にはテキスト入出力と同じ処理を使います。[実ファイルの試験](../../tests/file_io/os.rs)では `factorial.ceru` から生成した x86-64 ELF64 オブジェクトのヘッダを読み、別名で保存したファイルを元の全バイトと照合します。

Cerune ソースでは `import "std:fs::bytes" as fs;` と書き、`fs::read_bytes(name, max_bytes) -> [u8]` と `fs::write_bytes_new(name, bytes, max_bytes) -> void` を使います。標準モジュールの宣言と出自は `emit-sources` で、命令 `file.read_bytes` と `file.write_bytes_new` は HIR・MIR・SSA・バイトコードで確認できます。従来の `std:fs` はテキスト操作を提供します。

読取りはファイルを開く前に、上限の要素数だけ動的配列を予約します。各 `u8` が配列の使用量に占めるのは8バイトです。たとえば上限4で1バイトを読んだ場合、配列長は1、予約した使用量は32バイトで、配列の解放時に戻ります。残量不足なら `phase=reserve code=budget-exceeded` で停止します。保存時は長さと上限を検査し、バイト列を用意してから新規作成します。

[ELFヘッダの例](../../examples/files/README.md)は HIR・MIR・SSA・VM、生成 C・LLVM・QBE・WAT・Native で実行できます。LLVM・QBE・Native では Windows または Linux の x86-64 を指定します。[WAT のファイルホスト](wat-file-host.ja.md)は1回に最大8バイトを受け渡します。

### Native で長いファイルを読む

x86-64 では、配列に加えて最大4,096バイトの作業領域を用意し、受け取った分を毎回配列に移します。例えば最初の要求で5バイトだけ届いたら、次の読取りでも同じ作業領域を使い、配列の添字5から続きを書きます。上限に達したら専用の1バイトで EOF を確かめます。余分に読めた場合は、その1バイトを転送量に含めて上限超過を報告します。

呼出し元が配列を受け取るのは `close` が成功した後です。途中で失敗したら配列と作業領域を解放します。[Lean の検査](../../experiments/lean/FileRead.lean)で位置の計算を、[ASM・Object の実行試験](../../src/codegen/x86_64/files/tests.rs)で要求順・全バイト・診断を確かめます。

### バイナリ入出力の試験で確かめること

| 試験 | 実行する経路 | 合格条件 |
| --- | --- | --- |
| [ELF64ヘッダの読取りと新規保存](../../tests/file_io/generated.rs) | HIR・MIR・SSA・VM、C・LLVM・QBE、WAT実ファイルホスト、Native ASM・Object | `factorial.ceru` から作ったオブジェクトで、型・版・入口アドレスを順に `1`、`1`、`0` と表示する。保存した全バイトが入力と一致する。再実行では同名のコピーを保持して停止する。 |
| [空ファイル、上限、途中で失敗する読書き](../../tests/file_io/binary.rs) | 4実行器と各生成経路。WATでは[応答を指定できるホスト](../../tests/file_io/wat.rs)も使う | 空ファイルと上限ちょうどの読取りは成功する。上限を1バイト超えた場合と、転送途中に接続がエラーを返した場合は、それぞれの停止理由・ソース位置・停止前の出力を照合する。部分書込みでは保存済みのバイトも調べる。 |
| [63バイトに切り詰めたELFヘッダ](../../experiments/wat_host/tests/os.rs) | 4実行器、WAT実ファイルホスト | 63バイトの読取りは成功する。例がヘッダ不足を表示して正常終了し、保存先のファイルは作られない。 |
| [再配置からシンボル名を読む例](../../tests/file_io/binary.rs) | 4実行器 | 同じオブジェクトをRustのELFリーダー `goblin` で読んだ結果と照合する。表の位置や名前の終端を壊した入力も試す。 |
| [整数を指定位置に書き込む例](../../examples/files/little_endian_fields.ceru) | 4実行器、C・LLVM・QBE、WAT実ファイルホスト、Native ASM・Object | [共通試験](../../tests/file_io/field_example.rs)で元ファイルと保存先の全バイトを照合する。17バイトなら最後の値が末尾に収まり、18バイトなら後続の `ff` も残る。16バイトでは例が必要な長さを表示して終了し、保存先を作らない。 |

## 公開APIと実行器への接続

生成したテキストを新しいファイルに保存し、読み戻した文字列を元の値と比較します。内容のUTF-8・NUL・CR/LF・結合文字をそのまま保持し、正規化・改行変換・BOM除去をしません。

| 公開API | 成功 | 失敗 |
| --- | --- | --- |
| `fs::read_text(name: string, max_bytes: i64) -> string` | 開いたファイルの先頭からEOFまで読む。空ファイルは空文字列 | 欠落、上限超過、不正UTF-8、読取り／close失敗等で停止 |
| `fs::write_new(name: string, text: string, max_bytes: i64) -> void` | 新規作成し、全バイトを渡してcloseする | 同名の対象が既にあれば変更しない。作成／書込み／close失敗で停止 |

`import "std:fs" as fs;`で予約済み仮想標準モジュールを明示します。新しいResult型、公開ファイルhandle、seek、追記、削除、置換、ディレクトリ作成、子プロセスは初版に含めません。異常時停止の公開APIと、進捗を返す内部処理は分離し、将来の回復APIを妨げません。

次は実装済みAPIの例です。[roundtrip.ceru](../../examples/files/roundtrip.ceru)はメモリ接続で4実行器を比較し、真偽値と16バイトの長さを確認します。

```cerune
import "std:fs" as fs;
text: string = "日本語\0\r\né\n";
fs::write_new("sample.txt", text, 4096);
saved: string = fs::read_text("sample.txt", 4096);
print(saved == text);
```

期待値は`true`とLF、および元の文字列と完全一致するファイル内容です。実行ごとに空の保存先を用意し、2回目を同じ保存先で実行した場合は既存ファイルを変えず停止させます。

各実行器のRust APIは次のとおりです。

| API | 接続と結果 |
| --- | --- |
| `run_with_files(program, &mut Files<B>)` | ファイル接続を明示し、stdoutを文字列で返す。stdinと引数は未設定 |
| `run_with_io_files_arguments_and_call_limit` | stdin・stdout・ファイル・引数・呼出し深さを同じ実行へ明示指定 |
| 既存の`run`等 | ファイル接続は未設定。操作時に`file-v1 code=unconfigured`相当の診断で停止。cwd・環境変数から補わない |

HIRの`FileReadText`はstringを返し、`FileWriteNew`は値を返さない文です。MIR／SSA／bytecodeにも`file.read_text.utf8`・`file.write_new.utf8`を残します。引数を左から一度ずつ評価し、操作と標準ソースのNodeId／Spanを保持します。読取り結果はStringHeapへ移し、予約はopen前、失敗時は解放します。ファイル名・保存内容は借用し、操作のための本文コピーを増やしません。生成補助関数は呼出し深さに数えず、`std:fs`のソース関数は数えます。

[経路比較テスト](../../tests/file_io/mod.rs)は独立したメモリ接続でexample、評価順、短絡、所有、標準入出力・引数との組合せ、部分転送・異常停止と出自を比較します。生成C・LLVM・QBEはWindows/Linuxの読取り・新規保存に対応します。WATは版付きhost importへ接続します。Nativeも明示したWindows/Linux targetで実接続に対応します。未使用関数内にファイル操作がある場合も起動設定を生成します。`emit-ir`／`emit-mir`／`emit-bytecode`は操作を実行せず観測できます。CLIの`--file-root <directory>`で実ファイルを接続できます。

```sh
cargo test --test standard_input file_io
```

## 既存実装から共有するもの

| 部品 | 現在の実装 | ファイル操作での方針 |
| --- | --- | --- |
| 標準宣言・型・出自 | [modules.rs](../../src/modules.rs)、同梱Ceruneソース、SourceMap | `std:fs`にも同じ解決・SourceId規則を使う。import時に対象ファイルを読まない |
| 入力・所有 | [input.rs](../../src/runtime/input.rs)、StringHeap | UTF-8検査と領域予約を共有候補とする。行／EOFの状態は流用しない。空ファイルは成功値 |
| 出力・進捗 | [output.rs](../../src/runtime/output.rs) | 短い書込みと確認済み受理数の規則を揃える。stdoutへ転送する実装にはしない |
| 共通IR・実行 | [HIR](../../src/ir/mod.rs)、[MIR](../../src/mir/mod.rs)、bytecode | read／write-newを明示操作にし、4実行器はそれぞれ元の表現を実行する |
| 生成 | C・LLVM・QBE・WAT・LIR→ASM／Object | 同じ検査・順序・所有・停止を直接loweringする。NativeはCを経由しない |

標準ソース内の操作はそのSourceId/Spanを保持し、利用者の呼出し位置は通常のCallに残します。元HIR・非SSA MIR・SSAと対応表を保存し、ファイル操作を省略・複製・並べ替え・定数化しません。`check`・`compile`・`emit-*`・`observe`はプログラムのファイル操作を実行しません。ソースimportの既存の明示読込みとは区別します。

## 作業範囲と実行接続

作業範囲は実行前にホストが明示して固定します。未設定をカレントディレクトリに置き換えません。相対import、ソースの場所、標準モジュールの探索規則とは独立です。

| 項目 | 現在の契約と後続の設計 |
| --- | --- |
| ファイル名 | 初版は作業ディレクトリ直下の1要素。空・`.`・`..`・絶対パス・区切り・NUL・Windowsのstream/device名を拒否する。Unicodeは正規化しない。共通の禁止文字・255 UTF-8バイト上限は前述のとおり実装済み |
| 名前の同一性 | 大文字小文字・Unicodeの照合規則はファイルシステムにも依存する。文字列が異なれば別ファイルという保証はしない。同一名衝突は新規作成の応答で判定する |
| 対象 | 通常ファイルだけ。symlink・reparse point・directory・device・FIFOは専用の未対応診断で拒否する。検査のためにFIFO等のopenで待ち続けないことも確認する |
| 解決 | 作業ディレクトリのhandleに基づく相対openを実装した。文字列prefix検査や、存在検査→通常openだけで範囲制限が成立したとしない |
| CLI／埋込み | CLIの`--file-root`と、Rust APIへの明示接続注入を実装。既存APIは未設定のまま。記録を読むAPIから接続を変更しない |
| 生成実行ファイル | 先頭マーカー付きの起動設定を合意し、生成C・LLVM・QBE・Nativeへ実装した。マーカーなしのargvを維持し、生成時の絶対パスや環境変数から暗黙設定しない。Native build/releaseは接続契約の版・起動形式・OS要件を記録する。実行時のrootは埋め込まない |
| WAT | 版付きhost接続で名前とバイトを転送する。内部memory・所有ポインタを公開しない。[v1契約](wat-file-host.ja.md)と生成処理を実装済み。Windows/Linuxの[実OS参照host](../../experiments/wat_host/README.md)も検証済み |

Linuxではdirectory fdを用いる`openat`と、新規作成の`O_CREAT | O_EXCL`を採用しました。`O_NOFOLLOW`の効果は末尾要素に限られるため、多段パスまで安全と見なしません。[Linux open(2)](https://man7.org/linux/man-pages/man2/open.2.html)

Windowsではユーザーモードの`NtCreateFile`のRootDirectory・排他的作成・reparseを追わない指定をRust接続で採用しました。生成C・LLVM・QBE・NativeのASM／自前Objectからも利用します。[Microsoft NtCreateFile](https://learn.microsoft.com/en-us/windows/win32/api/winternl/nf-winternl-ntcreatefile)

作業ディレクトリはOS全体のsandboxではありません。hard link、他プロセスによる変更、ネットワークファイルシステム、OS権限は別の条件です。初版の実OS比較は管理されたローカルの一時ディレクトリで行い、同時に第三者が変更した場合の同一結果を保証しません。必要な範囲制限を満たせない接続は未対応とし、制約を黙って緩めません。

## 共通部品の読取りと新規保存

言語接続では引数を左から一度ずつ評価します。共通部品は受け取った値を上限→名前→接続の順に検査します。上限は0〜2147483647バイトです。0は空内容だけを許可します。OS操作前の失敗と、外部状態が変わった後の失敗を区別します。

| 操作 | 順序と条件 |
| --- | --- |
| read_text | 文字列上限分の使用量・領域を予約してからopenする。EOFまで読み、上限ちょうどなら1バイトを追加要求してEOF／超過を判定する。最大消費は上限+1。ファイルサイズの事前取得だけで成功を決めない |
| 読取り成功 | EOF→close→厳密UTF-8検査の順。全て成功した場合に所有文字列を返し、使用量を実長へ縮める。読取りごとに新しくopenし、過去のEOFを別操作へ持ち越さない |
| write_new | 内容のバイト数が上限以下であることを作成前に検査する。排他的な新規作成→順次書込み→close。空文字列でも新規ファイルを作る |
| 部分書込み | 正の受理数は残りから続ける。消費0の割込みだけ再試行。0進行・要求超過の数・書込み失敗は別コードで停止する |
| 後始末 | open成功後は成功／失敗ともcloseを一度行う。closeを盲目的に再試行しない。先行失敗があれば主診断を維持し、close失敗は付帯結果にする |
| 失敗後 | 後続のソース操作、再open、書込みの再送、暗黙の削除はしない。作成済みファイルと受理済み内容が残り得る。巻戻し・原子的公開を保証しない |

内部接続は短い読取りをEOFと扱わず、0バイトをEOFとして返します。読取りの割込みは消費0の場合だけ再試行します。上限超過・読取り失敗・close失敗はUTF-8検査より先に決まります。不正な応答では、その応答の消費／受理数を推測せず不明と記録します。

成功は全バイトの受理とcloseの成功を意味し、障害後の永続保存を保証しません。closeの再試行と永続化は別問題です。[Linux close(2)](https://man7.org/linux/man-pages/man2/close.2.html) `flush();`は引き続き標準出力だけを対象とします。

読取り上限・文字列ヒープの使用量・物理確保失敗を分けます。既存文字列ヒープ同様、使用量は物理capacityの保証ではありません。書込みのmax_bytesは1回の量を制限し、総ディスク使用量や実行時間を保証しません。同期OS操作の時間上限と回復は後続設計であり、比較テストは外側のprocess timeoutで管理します。

## 失敗と観測

Rust共通部品に`file-v1`の診断形式を実装しました。既存io-v1のwrite／flush／read-lineは変更しません。

| 記録項目 | 意味 |
| --- | --- |
| operation / phase / code | read-text／write-new、検査・open・read/write・close、失敗理由を区別 |
| limit / requested / transferred | 指定上限、論理的な要求量、確認できた消費／受理数。読取りの全長はEOFまで未知であり、上限を既知の全長と表示しない |
| progress / created / cleanup | 進捗数が完全か不明か、新規作成の有無、closeの結果。契約外応答は作成状態も不明になり得る |
| NodeId / SourceId / Span | 元の共通IR操作の出自。起動時の接続設定失敗はorigin=hostとして区別 |

未設定・不正名・不正上限・予算超過・確保失敗・欠落・既存対象・未対応対象・open/read/write/close失敗・0進行・契約外応答・不正UTF-8・上限超過を区別します。コード集合と検査優先順は共通部品の異常系テストで固定しています。既存対象の作成失敗は、その実体を追跡して種類を判定せず、変更なしで報告します。

診断・通常の記録にファイル内容、絶対パス、OSエラー本文を入れません。順序番号と出自から操作を追い、本文比較には実行前に用意した専用接続・保存先を使います。観測は不変記録の取得だけとし、入力差替え・再実行・接続変更を行いません。記録なし／上限到達／記録用確保失敗でも実行結果を変えません。全生成経路の成功操作の共通記録は既存I/Oでも未実装であり、今回の計画と実装済み機能を混同しません。

## 実装単位と検証の完了条件

| 順番 | 作業 | 次へ進む条件 |
| --- | --- | --- |
| 1 | この設計と、純粋な名前検査・進捗／失敗契約 | API・名前の範囲・異常停止・診断fixtureを確定。OS接続を必須にしない |
| 2 | 共通runtime部品、std:fs、HIR→MIR／SSA／bytecode、4実行器 | 独立したメモリ上の接続で結果・作用順・失敗・所有・出自を比較。既存APIは未設定。動くexampleを追加 |
| 3 | Windows/Linuxの実接続とCLI | directory相対open、通常ファイル検査、同名競合・リンク・Unicode・close失敗の扱いを検証。元の入力・出力契約を維持 |
| 4 | C・LLVM・QBE・WAT・Native | 起動時の接続指定とWAT ABIを先に確定し、各経路に同じ検査・停止を追加。未対応を成功に偽装しない |
| 5 | Native build/release・全経路のexample | 元HIR／非SSA MIR／SSA／LIR／生成物と出自を確認し、完成状態をロードマップへ反映 |

必須ケースは、空内容・日本語・NUL・CR/LF・結合文字・上限ちょうど／+1・0上限・不正UTF-8・短いI/O・割込み・0進行・契約外応答・全バイト受理後のclose失敗・作成後の部分失敗です。名前と接続の検証順、未設定、同名既存ファイルの不変性、予算不足で外部操作0回、所有値のコピー後の独立性、早期return、再帰、短絡も含めます。

比較は同じ初期内容・応答列を持つ独立接続／ディレクトリで行い、stdoutだけでなく要求順・転送数・停止理由・残ったファイルを照合します。同じ実保存先で全経路を順次実行しません。OS接続試験と意味論の注入試験を分け、独立したRust／Python等の期待値計算を維持します。汎用record/replayやeffect systemは前提にしません。

1〜3と4の生成C・LLVM・QBEを実装しました。意味処理を試験接続で比較し、Windows/Linuxの実接続・起動設定も検証しました。[WATの版付き契約](wat-file-host.ja.md)に沿って意味処理を生成し、メモリ接続で比較しました。Nativeの意味処理をASM／自前Objectと試験接続で比較しました。Nativeの実OS接続と起動設定も検証しました。Native build/releaseの接続契約記録も実装しました。WATのWindows/Linux実OS参照hostも検証しました。生成経路の成功操作の共通観測APIは残件です。

## Windows/Linux接続とCLI

実装は[Directory](../../src/runtime/files/directory.rs)にあります。実行前に開いたディレクトリを保持し、後から元のパスが移動・置換されても接続先を変えません。rootの最終要素のリンク／reparse pointを拒否します。明示したrootの親要素の解決はOSに従い、親全体のリンク禁止やOS全体の隔離は保証しません。

| OS | 読取り | 新規保存 |
| --- | --- | --- |
| Linux | O_PATH・O_NOFOLLOW・O_CLOEXECで対象を固定し、通常ファイルと確認後、保持中のfdを/proc/self/fd経由で読取り用に開く。inodeとdeviceの同一性も検査 | openatのO_CREAT・O_EXCL・O_NOFOLLOW。modeは0666をumaskで制限。既存対象には書き込まない |
| Windows | NtCreateFileのRootDirectoryとFILE_OPEN_REPARSE_POINTを使い、非directory・disk handle・非reparseを確認 | FILE_CREATEで排他的に作成。共有はread/write/deleteを許可し、既定のセキュリティ属性を継承 |

Linuxの読取りには利用可能なprocfsが必要です。再openに失敗しても元の名前を通常openする代替処理はありません。通常ファイル確認前にFIFOやdeviceをデータ入出力用に開きません。[proc_pid_fd(5)](https://man7.org/linux/man-pages/man5/proc_pid_fd.5.html) Windowsの属性確認は[GetFileInformationByHandleEx](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-getfileinformationbyhandleex)を使います。closeは所有権を取り出して一度だけ呼び、失敗でも再試行しません。root用handleは接続の破棄時に解放します。

CLIの指定例は次のとおりです。sample-outputは事前に用意したディレクトリです。

~~~sh
cerune run examples/files/roundtrip.ceru --file-root sample-output
cerune run-mir examples/files/roundtrip.ceru --ssa --file-root another-empty-output
~~~

run/run-ir/run-mir（SSAを含む）/run-vmが対応します。相対rootは接続時の作業ディレクトリから解決し、その後はhandleを使います。省略時は未設定です。重複・値なしは起動前に拒否します。引数区切りの後に置いた--file-rootはプログラム引数であり、接続を設定しません。emit/check/build/releaseにはこのオプションを追加しません。

rootの不在・不正指定・未対応対象・open失敗は、操作のNodeIdを作らず、実行前にfile-v1 operation=connect phase=open-root code=... origin=hostで停止します。ソース操作の失敗には従来のNodeId/Spanを残します。診断にrootの絶対パスやOSエラー本文を追加しません。Windows/Linux以外の接続はunsupported-platformです。

[OS接続テスト](../../tests/file_io/os.rs)は独立した一時ディレクトリで、exampleの16バイト、空／上限ちょうど／上限+1、不正UTF-8、出力後の停止と出自を4実行器で比較します。同名作成の競合、rootの移動・置換、directory・link・Windows junction・Linux FIFOの拒否も検証します。子プロセスには20秒の上限を設けます。部分転送・割込み・close失敗の注入は共通部品のテストで検証し、実OSでclose失敗を発生させた検証とは区別します。Linuxの特殊ファイル試験はLinuxの一時領域を使います。WSLのWindowsドライブではFIFO作成を利用できないためです。


## 生成実行ファイルの起動契約（C・LLVM・QBE実装済み）

2026-10-27に、先頭の専用マーカーがある場合だけランタイム設定を解釈する方式を合意しました。

~~~sh
program --cerune-runtime-v1 --file-root output -- user-argument
program --cerune-runtime-v1 -- --cerune-runtime-v1
~~~

- マーカーなしでは全引数を従来どおりプログラムへ渡し、ファイル接続は未設定にします。
- マーカーありでは終端の--が必須です。その前は--file-rootと値だけを受け付け、重複・欠落・空値・未知の設定を起動時に拒否します。root省略は未設定を表します。
- --以降は空文字列・マーカー・オプション風文字列もプログラム引数として保持します。設定部分は引数snapshotの個数・バイト数へ含めません。
- 設定を全て検証してからrootを接続します。rootの存在確認や範囲制限は引数解析の責務ではなく、既存のOS接続の責務です。cwdや環境変数から接続を補いません。
- 初版ではファイル操作を含む生成物がこの起動契約を持ちます。ファイル操作を含まない既存生成物の起動・argvの意味は変更しません。

生成C・LLVMへ接続し、Windows/Linux、最適化なし／あり、独立した作業ディレクトリで4実行器と比較しました。QBE 1.3でも同じ起動契約を検証しました。Nativeでも同じ起動契約を検証しました。WATはargvの専用マーカーではなく、版付きhost契約で接続を明示します。[実OS参照host](../../experiments/wat_host/README.md)もWindows/Linuxで検証済みです。


## 生成Cの検査と比較

[生成Cのruntime](../../src/codegen/c/files.rs)に名前・上限・予約・転送・close・UTF-8検査を展開し、[OS接続](../../src/codegen/c/files/connection.rs)と[起動解析](../../src/codegen/c/files/entry.rs)を分離しています。起動設定→プログラム引数の検証とsnapshot→root接続→ソース実行の順です。設定エラーはfile-v1のphase=configure、root接続エラーはphase=open-rootで、いずれもorigin=hostです。引数snapshotの失敗は従来のarguments-v1を使います。

設定エラーはunknown-setting・duplicate-setting・invalid-root・missing-delimiterに分かれます。起動設定を省略したソース操作はunconfiguredです。Cコンパイル対象の_WIN32／__linux__で接続を選び、生成器を動かしたOSからtargetを推定しません。他OSの明示接続はunsupported-platformです。Linuxの読取りはRust接続同様に/proc/self/fdを必要とします。

読取りは上限分をopen前に予約し、返却値を既存の文字列所有管理へ移します。書込み引数は順番を持つ局所値へ展開し、Cの引数評価順に任せません。各操作に元のNodeId/Spanを残します。出力済みの内容をflushして診断し、後続のソース操作を実行せず終了します。観測用の生成操作ではファイルを開きません。

[実接続比較](../../tests/file_io/generated.rs)と[応答注入テスト](../../tests/file_io/c.rs)はO0/O2でexample、UTF-8と上限、既存ファイル、名前、使用量上限、未設定、起動設定、プログラム引数、評価順・短絡・再帰・コピー後の独立性を確認します。独立した接続へ短い転送・割込み・0進行・不正受理数・転送失敗・close失敗を注入し、4実行器とfile-v1全体・先行出力・残存内容を比較します。WindowsのjunctionとLinuxのlink/FIFOも拒否します。LinuxではAddressSanitizer/UndefinedBehaviorSanitizerでも比較します。Cに成功操作の共通観測APIを追加したものではありません。

## LLVMの意味処理と実接続

LLVMへのlowering・名前検査・転送・所有管理・file-v1診断を実装しました。[比較テスト](../../src/codegen/llvm/files/tests.rs)では、既存のroundtrip.ceruをLLVMへ直接展開し、独立した試験接続で4実行器と比較します。C生成物やVMを経由して実行する方式ではありません。

**emit-llvmは、明示したx86_64-unknown-linux-gnu／x86_64-pc-windows-msvc向けの実接続を生成します。** [OS接続](../../src/codegen/llvm/files/connection.rs)と[起動処理](../../src/codegen/llvm/files/entry.rs)を意味処理から分離しています。生成器を実行するOSは接続の選択に使いません。ファイル操作を含む生成物では、未使用関数内の操作も含めて既存の引数snapshotに起動設定を接続します。設定検査→引数検査→root接続→実行の順序と、引数上限から設定を除く規則は生成Cと同じです。

内部の接続関数は次の責務だけを持ちます。これは安定した外部ABIの宣言ではありません。

| 接続関数 | 応答と責務 |
| --- | --- |
| configured | 接続の有無。省略時にcwdや環境変数から補わない |
| open | 名前のUTF-8バイト列・長さ・read/write指定を受ける。0は成功、1〜4は欠落・既存・未対応対象・open失敗、それ以外は契約外応答。成功時だけ所有handleを返す |
| read / write | 要求バイト数に対する転送数を返す。-2は未消費の割込み、その他の負値は失敗。要求を超える応答は進捗不明。再試行と停止の判断は生成LLVMが行う |
| close | handleを一度だけ消費する。0は成功、それ以外は失敗。先行失敗の主診断を変更しない |

読取りは4096バイト以下で要求し、上限到達後の1バイト確認を独立した領域へ行います。書込みは残り全体を要求します。EOF前のrequestedはunknownであり、UTF-8検査はclose成功後です。読取り結果は既存のLLVM文字列所有管理へ移し、コピー・再帰・反復後に解放します。引数は左から一度ずつ評価し、NodeId/SourceId/Spanを保持します。

比較対象は通常の出力だけでなく、要求列・close回数・残存内容・停止前出力・file-v1全文です。短い転送、割込み、0進行、契約外応答、転送とcloseの複合失敗、空内容、上限ちょうど／+1、4096バイトをまたぐ転送、不正UTF-8、未設定、名前検査、使用量上限を含みます。LLVM内の確保失敗も注入し、open前に停止することを確認します。O0/O2、両ターゲットのObject生成とWindows/Linuxでの実行を検証します。成功後は文字列の使用量と所有者リストが空であることも試験します。

試験用Cコードは固定データの転送・応答列・試験ログだけを担当します。ファイル名の意味検査、UTF-8検査、予算、診断、再試行を代行しません。これらの応答注入テストとは別に、実OS接続を検証します。

### LLVMのOS接続と検証範囲

OS操作は生成LLVMに直接残します。WindowsはntdllのNtCreateFileを明示的に取得し、UTF-16のrootを開いたhandleに対して子ファイルを開きます。Linuxは上記のopenatと/proc/self/fdを使います。x86-64 GNUのstat、Win64のNT構造体など、対象ABIの配置は接続モジュールに固定し、別ABIへ流用しません。

[共通の実接続テスト](../../tests/file_io/generated.rs)をC・LLVMに適用します。O0/O2の保存・読戻し、既存ファイルの保護、Unicode名と空ファイル、起動設定の欠落・重複・不正値、設定を除いた引数上限を比較します。引数の件数超過・不正Unicodeがroot接続より先に停止すること、標準入力待機中にrootを移動・置換しても保持したディレクトリへ読み書きすること、Windows junction・Linux link/FIFOの拒否も検証します。read/write/close失敗の注入比較は引き続き独立した試験接続で行います。

通常終了時にroot handleと引数snapshotを解放します。root解放は接続寿命の終了処理であり、ソースのread/writeに伴うclose診断とは区別します。既存I/O同様、成功操作の共通観測APIは生成経路へ未追加です。Native build/releaseへの接続契約記録は実装済みです。WATのWindows/Linux実OS参照hostも実装済みです。

## QBEの意味処理と実接続

既存のファイル操作をQBE内部IRのFileReadText／FileWriteNewへloweringし、名前・上限の検査、転送、close、UTF-8検査、所有とfile-v1診断をQBE ILへ直接展開します。C生成物やLLVM IR、VMを経由しません。元のIRを変更せず、各操作のNodeId/SourceId/Spanと引数の左からの評価順を保持します。

**emit-qbeは、明示したx86_64-unknown-linux-gnu／x86_64-pc-windows-msvc向けの実接続を生成します。** [OS接続](../../src/codegen/qbe/files/connection.rs)と[起動処理](../../src/codegen/qbe/files/entry.rs)を意味処理から分離しています。生成器の実行OSからターゲットを選びません。内部の試験接続は安定した外部ABIとして公開しません。

内部接続の責務・状態値はLLVM節の表と同じです。QBEの文字列は長さと内容が連続した領域であり、読取り結果は既存の所有者リストへ登録します。上限分をopen前に予約し、成功後は実長へ使用量を調整します。空文字列は既存の静的値を返します。読取りは最大4096バイトと独立した1バイトのEOF確認、書込みは残り全体を要求します。closeは一度だけで、先行失敗を上書きしません。

[QBE比較](../../src/codegen/qbe/files/tests.rs)とLLVM比較は[同じ応答注入fixture](../../tests/file_io/compiled_connection.rs)を使います。fixtureのCはバイト転送・応答列・ログだけを担当し、意味検査・診断・再試行は各生成経路が行います。4実行器と要求列、close回数、保存内容、停止前出力、file-v1全文を比較します。

roundtrip.ceru、短い転送、割込み、0進行、過大応答、転送とcloseの複合失敗、上限ちょうど／+1／0、不正UTF-8、名前、未設定、確保失敗、評価順、短絡、再帰、コピー・反復後の解放を検証します。成功後は文字列使用量と所有者リストが空であることも確認します。公開APIの明示ターゲット必須診断と、両ターゲットの生成も試験します。

QBE 1.3のamd64_sysv／amd64_winでassemblyを生成し、Windows/Linuxで実行比較します。試験接続のCをClangのO0/O2でコンパイルしますが、QBE自体の最適化段階を切り替える試験ではありません。Linuxでは試験接続CにASan/UBSanも適用します。QBE生成assembly自体を計装した検証ではありません。古い非Windows assemblerがCOFFのsection書式に非対応の場合、Windows Objectの検証はWindowsで行います。CIの両OSのQBE jobで比較を必須実行します。

### QBEのOS接続と起動設定

Linuxは保持したdirectory fdからopenatし、O_PATHで通常ファイルを検査して/proc/self/fdから読取り用に開き直します。WindowsはNtCreateFileをntdllから取得し、UTF-16へ変換した名前を保持したRootDirectoryに対して開きます。排他的な新規作成、rootの最終成分や対象のlink/reparse拒否、対象ABIの固定配置はC・LLVMと同じ条件です。OS呼出しと検査は生成QBE ILに残ります。

ファイル操作を含む生成物だけで先頭の専用マーカーを解釈します。未使用関数内の操作も対象です。設定検査→引数検査とsnapshot→root接続→実行の順を守り、設定文字列を引数件数・バイト上限に数えません。マーカーなしのargv、区切り後のマーカー・空文字・オプション風文字列を維持します。起動失敗はorigin=hostのfile-v1、引数検査はarguments-v1、ソース操作はNodeId/SourceId/Span付きfile-v1です。正常終了でrootとsnapshotを解放します。

[実接続テスト](../../tests/file_io/generated.rs)の共通ケースをC・LLVM・QBEに適用します。独立ディレクトリでの保存・読戻し、既存ファイルの保護、不正UTF-8、空・上限、Unicode名、未設定、設定の欠落・重複・不正値、引数上限からの設定除外を比較します。入力待機中のroot移動・置換後も同じディレクトリへ接続すること、Windows junctionとLinux link/FIFOの拒否、引数検査がroot接続より先であることも確認します。

CIのWindows/Linux QBE jobで意味処理と実接続の両方を必須実行します。Linux読取りにはprocfs、WindowsのリンクにはMSVC互換の環境が必要です。Native成果物の接続契約記録は実装済みです。WATのWindows/Linux実OS参照hostも実装済みです。生成経路の成功操作の共通観測APIは後続です。

## Nativeの意味処理とOS接続

**MIR→LIR→型付き機械命令の意味処理とWindows/Linuxの実OS接続・起動解析を実装しました。** emit-asm／emit-obj／build nativeから利用できます。内部の接続ABIは安定した公開ABIではありません。

[共通実装](../../src/codegen/x86_64/files.rs)から、同じSASHIMI ProgramをASMと自前COFF/ELFへ生成します。CやLLVMの生成物をコンパイルせず、ASM文字列の再解析も行いません。LIRのFileReadText／FileWriteNewに局所値と出自を残し、型付き命令とObjectの対応からソース操作を追えます。LIR検証は操作の出自、stack内の値の位置、文字列所有管理の有効化を要求します。

名前・上限の検査、予約、部分転送、割込みの再試行、close、UTF-8検査、file-v1診断をNative自身が実行します。内部接続の責務と応答値はLLVM節と同じです。読取りは最大4096バイトと独立した1バイトのEOF確認を使い、成功時だけ既存の文字列所有者リストへ渡します。使用量は予約した上限から実長へ変更し、空文字列は静的値を返します。先行失敗を保ってcloseを一度だけ行い、確保済みの予約領域を解放して停止します。

[比較試験](../../src/codegen/x86_64/files/tests.rs)はWindows/LinuxのASMと自前Objectをそれぞれリンク・実行し、HIR／MIR／SSA／VMと出力、file-v1全文、要求列、close回数、残存内容を比較します。試験用Cはバイト転送・応答注入・記録だけを担当します。roundtrip.ceru、短い転送、割込み、0進行、契約外応答、転送とcloseの複合失敗、UTF-8・名前・各上限、確保失敗、評価順、短絡、再帰、コピーと反復を確認します。正常終了時に文字列の使用量と所有者リストが空であることも検査します。読取り失敗時の予約領域解放は、独立した確保・解放カウンタでも確認します。

ターゲット別OS接続と起動マーカー解析を実装し、共通の実接続テストへASM／自前Objectを加えました。[Native build](native-build.ja.md)・[release](native-release.ja.md)への接続契約記録と移動後の実行比較も実装しました。WATのWindows/Linux実OS参照hostも検証しました。生成経路の成功操作を読む共通観測APIは別の残件です。

~~~sh
CERUNE_TEST_ASM_CLANG=clang cargo test --lib native_files
~~~

### Nativeの実OS接続

[接続実装](../../src/codegen/x86_64/files/connection.rs)は明示targetからOS APIを選びます。

| 対象 | 接続と検証 |
| --- | --- |
| Linux GNU | rootをO_PATHで保持し、相対openatと型検査を使う。読取りは/proc/self/fdから開き直し、device/inodeと通常ファイル種別を再確認する |
| Windows MSVC | rootをUTF-16の絶対パスへ変換し、NTのRootDirectory相対で開く。reparse pointと通常ファイル／ディレクトリ種別を検査する。NtCreateFileへの間接callはSASHIMIの型付き命令から生成する |

起動は、設定解析→プログラム引数の検証・snapshot→root接続→実行の順です。先頭の専用マーカーだけを解析し、`--`以降はそのままプログラム引数にします。接続設定は引数の上限に含めません。root省略時は未設定とし、ファイル操作時に停止します。通常終了時はrootと引数snapshotを解放します。

[共通の実接続テスト](../../tests/file_io/generated.rs)へ、通常MIRのASMとSSA経由の自前Objectを追加しました。両OSで保存・再読取り、UTF-8・容量上限、起動設定、所有・再帰、rootの移動後の接続維持、リンク／特殊ファイルの拒否を比較します。WindowsのjunctionとLinuxのFIFOも対象です。

```sh
CERUNE_TEST_ASM_CLANG=clang cargo test --test standard_input file_io::generated::native
```
