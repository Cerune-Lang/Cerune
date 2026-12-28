# Native build初版

[English](native-build.en.md) · [Issue #81](https://github.com/Cerune-Lang/Cerune/issues/81)

## 完成成果物と範囲

`build native`は、Ceruneの自前ObjectをClang driverでリンクし、実行ファイルと生成・リンク記録を新規ディレクトリへ保存します。プログラムは実行しません。`emit-obj`は引き続きObjectだけを生成します。IR/VM Imageと自作リンカは対象外です。配布は別操作の`release native`で行います。

```sh
cerune build native app.ceru --target x86_64-unknown-linux-gnu --linker /usr/bin/clang -o app-build
```

| 選択 | 契約 |
| --- | --- |
| `native`・`--target`・`--linker`・`-o` | 必須。OSからtargetを補わず、PATHからClangを探索しない。linkerは実ファイルへの絶対／相対パス |
| target | `x86_64-unknown-linux-gnu` → `program`（ELF64 PIE）、`x86_64-pc-windows-msvc` → `program.exe`（PE32+） |
| `--tcp-runtime <archive>` | TCP操作を含むプログラムで必須。指定した対象用の静的ライブラリをリンクし、ファイル名・バイト数・SHA-256を保存 |
| `--process-runtime <archive>` | 子プロセス操作を含むプログラムで必須。対象targetの静的archiveを明示し、未使用時の指定は拒否 |
| `--db-runtime <archive>` | `db.run` を含むときはターゲット用 SQLite 静的アーカイブを指定する。[構築と実行の例](sqlite.ja.md) |
| `--ssa` | 明示的なSSA変換。基準MIRも残す。暗黙の最適化passはない |
| `--ssa --pass ssa-const-fold-v1` | [定数畳み込み](ssa-constant-folding.ja.md)の前後と根拠を保存し、置換後の SSA から Object を生成 |
| `--ssa --pass ssa-copy-elim-v1` | [整数と真偽値のコピー除去](ssa-copy-elimination.ja.md)の前後と値番号の対応表を保存し、変換後の SSA から Object を生成 |
| `--ssa --pass ssa-sccp-v1` | [合流点を通る定数伝播と分岐の簡約](ssa-sccp.ja.md)。変換前後の SSA と、分岐の結果・値番号・ブロック番号の対応表を保存 |
| `--ssa --pass ssa-licm-v1` | [ループの前に移せる計算](ssa-licm.ja.md)。変換前後の SSA と、命令ごとの移動元・移動先を保存 |
| `--include-sources` | 正確なソース本文を`sources.json`へ追加。既定でも出自のファイル名・生成コード中のリテラルは記録される |
| `--link-timeout-seconds` | version照会とリンクそれぞれの上限。既定60秒、1〜3600 |
| heap・argument上限 | 既存emit-objと同じ4オプション。生成物とmanifestへ固定 |

出力先の親ディレクトリは事前に用意します。既存の出力先（ファイル・ディレクトリ・リンク）は拒否し、上書きしません。任意のlinker引数、sysroot指定、一般の追加Object／ライブラリ入力は提供しません。SQLite と子プロセスのアーカイブは専用オプションで指定します。targetのSDK・CRT・リンカが使えるClang環境を指定してください。

## 責務と観測

同じ命令から注釈付きアセンブリとオブジェクトを作ります。たとえば計算結果が予想と違うときは、下の表の `program.origins.json` で命令に対応するソース位置を調べられます。

```text
HIR → MIR → LIR → NativeProgram ┬→ program.origins.s
                               └→ program.o → Clang → 実行ファイル
```

`native_build::generate` が `program.o` までを作ります。`native_build::link::Request` は、入力ファイル、ターゲット、ドライバ、引数、作業ディレクトリ、制限時間を受け取り、Clang を起動して結果を確認します。

| 保存物 | 内容 |
| --- | --- |
| `manifest.json` | schema `cerune-native-build-v1`（子プロセスのみはv2、SQLiteはv3、TCPはv4、SQLiteとTCPの併用はv5、時計を使う場合は併用先を問わずv6）、building/success/failed、Cerune版、target、予算、SSA選択、成果物一覧。成功は最終確認後だけ記録 |
| `clock-runtime.c` | `std:time` の読取りがある場合に Clang がコンパイルして `program.o` とリンクする C11 ソース。ファイル名、サイズ、SHA-256 と起動引数を `clock_runtime` に記録 |
| `program.ceir`・`program.mir.txt` | HIRと基準の非SSA MIR |
| `program.ssa*`（選択時） | SSA、その出自map、SSAから戻したMIRとmap |
| `program.lir.txt`・`program.machine.txt` | 実際にObjectへ渡すLIR・型付き命令 |
| `program.origins.s`・`program.o` | 同じ命令から生成した注釈付きASMと自前Object。外部アセンブラは呼ばない |
| `program.origins.json`・`program.object-map.txt` | OriginId→NodeId/SourceId/Span・MIR/LIR、および命令・symbol・relocationのObject内位置 |
| `source-index.json`・任意の`sources.json` | ファイルID・名前・ユーザー／標準モジュールの出自・UTF-8サイズ、選択時は本文も保持 |
| `runtime.json` | 外部参照symbol、targetのruntime条件。Cerune runtimeはObject内に生成。子プロセス・SQLite の操作は指定した静的アーカイブも使用 |
| `link-plan.json` | driverの解決済みパス、明示target、入力、引数配列、cwd、stdinと環境の方針 |
| `version.*`・`link.*` | stdout/stderrの生ログと終了コード／終了理由・経過時間。Clangの`-v`で実際の下位リンカ選択・引数も記録 |
| `program.link.map`・`link-result.json` | 下位リンカのmapとリンク全体の結果 |

### 命令の位置と元のソースを調べる

`program.machine.txt` の `entries` は命令、ラベル、定数などを生成順に並べます。先頭を 0 として数えると、同じ番号の `EntryId` が `program.object-map.txt` にあります。`section` が示すセクション内で、`start` から `end` の直前までがその項目のバイト範囲です。ラベルのように位置だけを表す項目では `start` と `end` が同じ値になり、セクションを切り替える項目では `range` が `None` になります。

たとえば `print("星星星星星星星星星星\0\r\n");` の定数は、星 10 個の UTF-8 表現と末尾の 3 バイトで計 33 バイトです。命令や記号は 1 件 1 行、長い `Data` は 16 バイトずつ表示します。この例では 16、16、1 バイトの 3 行をまとめて 1 件と数えます。Windows x64 で確認した例では `EntryId(14)` が `ReadOnlyData` のオフセット 40 から 72 までを指します。

ソースに対応する命令では、`provenance.origins` 内の `OriginId` と同じ番号の `id` を `program.origins.json` で探すと、ファイル番号やソース位置を確認できます。リンク後のアドレスは `program.link.map` で出自シンボルを探します。機械命令と位置表は人が確認するためのテキストで、版によって書式が変わることがあります。

オブジェクトと注釈付きアセンブリの生成に成功すると、出力先を新規作成します。`program.machine.txt`、`program.object-map.txt`、`program.origins.json` は順に、1ファイルずつ 64 KiB のバッファを通して書きます。最後にバッファに残った分まで書けたことを確認してからリンクに進みます。書込みに失敗すると、途中までのファイルが出力先に残ることがあります。[Ribuné での測定結果](compiler-roadmap.ja.md) を参照してください。

## リンクと実行条件

Linuxは明示target・`-pie`・`--no-undefined`・map・`-lm`を指定します。Windowsは明示MSVC targetとmapを指定します。Clangのversionを照会し、Clang driverであることを確認します。shellコマンド文字列は組み立てず、引数配列で起動します。環境はtoolchainへ引き継ぎます。SDK・下位リンカ・ライブラリの選択はClangに委ね、verboseログに残します。ログは環境全体の記録ではなく、再現可能ビルドや別環境での動作保証ではありません。

Clangが終了0でも、選択targetのx86-64実行形式ヘッダと空でないmapが確認できなければ失敗です。これは成果物の最低限の形式確認で、任意の実行ファイルの安全性・意味の証明ではありません。build成功は、このホスト上で実行できることを意味しません。

Windowsは選択toolchainのMSVC/UCRT・Win32、Linuxは選択toolchainのglibc・libm・ELF loaderに依存します。OSライブラリや再頒布runtimeを同梱せず、最低OS／glibc版も初版では確約しません。[Native release初版](native-release.ja.md)で直接のruntime要求と配布構成を別途記録します。

## 失敗と検証

オプション・コンパイル・Object生成の失敗は、外部ツールを起動せず出力先も作りません。出力作成後のI/O失敗は不完全なディレクトリを残す場合があります。driver起動失敗、version不一致、リンク非0終了、timeout、成果物不正を区別し、リンク段階の失敗はObject・ログ・failed manifestを残します。途中中断や記録の書込み失敗ではbuildingのまま残る場合があり、success以外は完成品として扱いません。再実行には新しい出力先を指定します。

stdinはnullです。timeout時は専用プロセスグループ（Unix）／driverの子孫（Windows）を終了させ、driverを回収します。toolchainを隔離するsandboxではなく、明示したローカルツールを信頼します。

Windows/Linuxで、通常MIR／SSAのbuild→実行、既存emitとの一致、引数・予算・失敗理由と出自を比較します。異常系はdriverの失敗・timeout・成功を装う未生成出力、構文／型エラーと既存出力保護を検証します。[実行example](../../examples/build_native/README.md)を参照してください。

buildは `--call-depth-limit N`（既定128・範囲1〜128）を生成LIR・検査・manifestのcall_depth_limitへ保持します。物理stack／memoryの安全保証ではありません。

## ファイル接続の記録

`manifest.json`と`runtime.json`の`file_connection`に、同じ`cerune-native-file-connection-v1`オブジェクトを保存します。実際に生成へ渡すLIRを調べ、未使用関数内も含めてファイル操作があれば`enabled: true`、なければ`false`とします。OS接続の生成と同じ判定を共有し、ソース文字列やimport名から推測しません。

接続を生成する場合の記録は次のとおりです。

| フィールド | 意味 |
| --- | --- |
| `startup` | `marker: --cerune-runtime-v1`、`file_root_option: --file-root`、`argument_delimiter: --`、`recognition: leading-marker-only` |
| `root_binding` | `execution-time-argument`。接続先は実行時の引数だけで選ぶ |
| `missing_root` | `unconfigured-on-file-operation`。設定省略だけでは停止せず、ファイル操作時に停止する |
| `diagnostic_schema` | `file-v1` |
| `os_requirements`（Linux） | `connection: openat-directory-fd`、`read_reopen: /proc/self/fd`。読取りにはprocfsが必要 |
| `os_requirements`（Windows） | `connection: nt-root-directory-handle`、`dynamic_library: ntdll.dll`、`dynamic_symbol: NtCreateFile`。PEの直接import一覧とは別の動的な要求 |

`enabled: false`の場合はschemaとenabledだけを保存します。build時の保存先、実行時のroot、環境変数を接続設定として埋め込みません。buildはファイル操作を実行せず、rootをopenしません。記録を読むことは実行設定の変更ではありません。生成過程・Object・出自は従来どおり保持します。

[release](native-release.ja.md)はこの記録を検証・引継ぎします。[ファイルexample](../../examples/files/README.md)で、通常MIR／SSAのbuild→release→移動後実行を試せます。

## 子プロセスruntimeの明示リンク

子プロセス操作があれば、未使用関数内も含めて `--process-runtime <archive>` を要求します。[Native子プロセスの実行例](subprocess-native.ja.md)を参照してください。archiveの自動探索はしません。

| 保存・確認対象 | 処理 |
| --- | --- |
| 入力archive | 128 MiB以下の通常ファイル。symlink/reparse point、thin archive、空archive、不完全なヘッダ、異なるtargetのObjectを拒否 |
| リンク入力 | 読み取った同じバイト列をLinuxでは `process-runtime.a`、Windowsでは `process-runtime.lib` として保存し、Clangへ渡す |
| `process_runtime` | ABI名 `cerune-process-v1`、版1・Report 32語、target、元の絶対パス、保存名・サイズ・SHA-256、OS別リンク引数、実行時設定・Linux監督の要求を記録 |
| 記録の版 | 追加アーカイブなしはv1、子プロセスのみはv2、SQLiteを使うとv3、TCPを使うとv4、SQLiteとTCPを併用するとv5。時計もリンクするとv6。manifest・runtime・link-planに各アーカイブの記録を保存する |
| リンク確認 | 必要なABI symbolの解決はClangに委ね、終了結果・実行形式・mapを確認。archiveのヘッダ確認だけでABIの実装が正しいとは判断しない |

OS別ライブラリ引数は[ASM・Objectのリンク手順](subprocess-native.ja.md)と同じ固定一覧です。一般の追加リンク引数は受け付けません。リンク失敗時もarchive・生成物・ログ・failed manifestを残します。

buildはプログラムや子を実行しません。接続JSON、登録先実行ファイル、環境値を埋め込まず、Linux監督も同梱しません。実行時に `--cerune-runtime-v1 --process-config <json> --` を指定し、LinuxではJSONに別途用意した監督のパスを明示します。元のarchiveパスは履歴であり、release時に再読込みしません。

`build native` はTCP操作を含むプログラムに `--tcp-runtime <archive>` を要求します。接続先は実行時に指定します。対象OSの確認、保存したバイト列、Clangに渡した引数は [TCPアプリの配布手順](tcp-client.ja.md#tcpを使うアプリを配布する) からたどれます。
