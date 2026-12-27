# Native release初版

[English](native-release.en.md) · [Issue #81](https://github.com/Cerune-Lang/Cerune/issues/81)

## 操作と範囲

`cerune release native <build-directory> -o <new-directory>`は、成功済みの[Native build](native-build.ja.md)を配布ディレクトリにまとめます。ソースから再生成せず、Clang・実行ファイル・外部検査ツールを起動しません。buildとreleaseは独立した操作です。

| 項目 | 初版の契約 |
| --- | --- |
| 入力 | schema `cerune-native-build-v1` から `cerune-native-build-v6`、status `success`のbuildディレクトリ |
| 出力 | 新規ディレクトリ。親は事前に作成。既存先・入力配下への出力は拒否 |
| target・上限・SSA | buildの選択を保持。releaseで変更するオプションはない |
| runtime | 対象OSのシステムruntimeを要求。システムライブラリ・SDK・コンパイラは同梱しない。子プロセスと SQLite の静的アーカイブをリンク入力として保存 |
| 本文 | buildの`--include-sources`選択を保持。releaseで追加・削除しない |
| 最適化 | 再コンパイル・再リンク・strip・最適化を行わない |
| 対象外 | IR/VM Image、圧縮archive、installer、署名、自動公開、任意の依存ライブラリの同梱・探索 |

配布物の形式はディレクトリです。zip等への梱包は別ツールで行えますが、展開後の内容とLinux実行権限を保持してください。処理系自体のGitHub Releaseとは別の機能です。

時計を使う v6 では、`clock-runtime.c` のサイズと SHA-256 を照合します。さらに `manifest.json`、`runtime.json`、`link-plan.json` の記録と外部関数名を確認します。配布先では [経過時間の例](../../examples/time/elapsed.ceru) を `program --cerune-runtime-v1 --clock-samples-ns 0,19 --` のように再生できます。

## 保存内容

| パス | 内容 |
| --- | --- |
| `build/` | 元のbuildの全規定ファイル。実行ファイル、非最適化HIR/MIR、選択したSSA/LIR、型付き命令・Object、出自・リンク記録を同じバイト列で保持 |
| `release.json` | schema `cerune-native-release-v1`（子プロセスのみはv2、SQLiteはv3、TCPはv4、SQLiteとTCPの併用はv5、時計を使う場合は併用先を問わずv6）、status、target、入口の相対パス、本文同梱の有無、ファイル別サイズ・SHA-256。全書込みの最後に作成 |
| `runtime-requirements.json` | 実行ファイルを非実行で解析した直接のruntime要求と、buildから継承したファイル・子プロセス・SQLite 接続の要件 |
| `SHA256SUMS` | `release.json` のファイル一覧と同じ順に SHA-256 と相対パスを1行ずつ記載し、最後に `release.json` 自身の行を追加 |
| `README.md`・`README.en.md` | target、実行方法、依存条件、観測記録・ハッシュの意味 |
| `CERUNE-LICENSE-MIT`・`CERUNE-LICENSE-APACHE` | Ceruneのライセンス本文。利用者のプログラムのライセンスを設定する操作ではない |

梱包時に各ファイルのバイト列から SHA-256 を計算し、同じ値を `release.json` と `SHA256SUMS` に記録します。[配布試験](../../tests/native_build/release.rs)ではファイルを読み直し、一覧の順序、行数、計算した値を照合します。

起動するファイルは Linux では `build/program`、Windows では `build/program.exe` です。ビルド時の絶対パスやリンカの選択は履歴として残ります。ソース本文を省略しても、リテラル、ファイル名、ツールのパスが含まれる場合があります。

## runtime要求の確認範囲

| target | 実行ファイルから読む内容 | 明示的に拒否するもの |
| --- | --- | --- |
| Linux x86-64 | ELF64 PIE、入口、interpreter、DT_NEEDED、GNU symbol version要求（ライブラリ・版・flags） | 別architecture・非PIE・入口なし・欠落／不完全な版要求、RPATH/RUNPATH |
| Windows x64 | PE32+、入口、直接import DLLと名前＋hint／ordinal、headerのOS・subsystem版 | 別architecture・DLL・入口なし・delay import |

ELF/PEの読取りはGoblinを使用します（[ELF API](https://docs.rs/goblin/0.10.7/goblin/elf/struct.Elf.html)、[PE API](https://docs.rs/goblin/0.10.7/goblin/pe/struct.PE.html)）。OSからtargetを推定せず、別OSの成果物もバイト列として扱います。ELF解析ライブラリ内部の32-bit型依存は、Ceruneの32-bit対応を意味しません。

要求一覧はライブラリのインストール確認ではありません。推移的な依存先、動的ロード、対象環境での探索結果は解決しません。GNU版要求やPE headerの版を、そのまま「動作保証する最低OS」とはしません。`deployment_verified: false`と`transitive_dependencies_resolved: false`を保存します。対象環境への配置・実行確認は配布者が別途行います。

[Linux での起動比較](../../experiments/containers/README.md)では、Ubuntu でリンクした実行ファイルを Debian・Alpine に持ち込みます。同じ Object を各環境でリンクし直し、ELF が要求するローダーとライブラリ、実行時の出力を比べます。

## 入力確認と失敗

build manifestの形式・成功状態・target・選択オプションと規定ファイル一覧、リンク結果・終了コード・target、runtime方針を照合します。未知の成果物名、欠落・余分なファイル、symlink/reparse point、JSON不正、実行形式不正を拒否します。自由なパスをmanifestから読み出してコピーしません。

### ファイルの大きさと読み方

[梱包処理](../../src/native_release.rs)は、ファイルの用途に応じて次の上限を使います。各上限ちょうどまで読み取れます。

| 入力 | 1ファイル | 合計に含める先 |
| --- | ---: | --- |
| 機械語一覧、Object の位置表、注釈付きアセンブリ、CEIR・MIR・SSA・LIR の記録、リンクマップ | 2 GiB | 生成記録 4 GiB |
| `program.origins.json` | 256 MiB | 同じ 4 GiB |
| manifest・実行時設定・ソース一覧など、ほかの JSON | 16 MiB | その他の入力 512 MiB |
| 実行ファイル、リンク前の Object、静的アーカイブ、ログなど | 128 MiB | 同じ 512 MiB |

SSA の一覧と位置表には、最適化の前後とも同じ上限を適用します。例えば[定数畳み込み](ssa-constant-folding.ja.md)で出力する `program.folded.ssa.txt` と `program.folded.ssa-map.txt` はそれぞれ 2 GiB、変換理由を記録する `program.fold.json` は 16 MiB までです。

[生成記録](../../src/native_release/reports.rs)はファイルを開いたまま次の順に処理します。出自の JSON は各値を読み終えるたびに破棄し、最後の文字まで検査します。

```text
入力を開く → 長さ・SHA-256・JSON の検査 → 全入力の検査完了
                                                ↓
同じファイルの先頭に戻る → コピーしながら長さ・SHA-256 を照合
                                                ↓
                              SHA256SUMS → release.json
```

サイズ超過の診断にはファイル名、実際のバイト数、1ファイルの上限または残りのバイト数が入ります。最初の検査が通ると出力先を作ります。コピー中に内容が変わった場合や書込みに失敗した場合は、途中のファイルが残ることがあります。再試行には新しい出力先を使います。

配布中は入力を固定してください。配布の完了は `release.json` の `success` と全ファイルの SHA-256 で確認します。元のビルドの作成者を確かめるには署名などが必要です。

## 検証と次段階

Windows/Linuxでbuild→release→別ディレクトリへ移動→実行を試し、IR/MIR/VMと比較済みのexampleの期待値を確認します。通常MIR/SSA・本文あり／なし、全ファイルのバイト一致・SHA-256、直接依存物、記録の不整合・欠落・既存先保護を検証します。[example](../../examples/build_native/README.md)にコマンドを載せています。

対象システムruntimeを要求する配布初版までを本変更の区切りとします。IR/VM Image、より広い配布互換性・依存物同梱は別作業です。再帰と限定ファイルI/Oの進捗は[ロードマップ](language-roadmap.ja.md)を参照してください。
releaseはbuildのcall_depth_limitを変更せず引き継ぎます。旧buildで未記録なら既定値を補わず、release.jsonではnull（不明）とします。記録値が1〜128の整数でなければ拒否します。

## ファイル接続の継承と互換性

buildのmanifestとruntimeにある`file_connection`を照合し、targetに対応する既知の契約と完全に一致することを確認してから出力を作ります。検証した値は`release.json`と`runtime-requirements.json`へ保持し、元のbuildファイルもバイト列を変えずコピーします。

| 入力の記録 | 扱い |
| --- | --- |
| 両方に既知の同じ契約 | enabledとOS要件を検証して引き継ぐ |
| 両方に未記録（旧build） | 不明として両出力へnullを保存。未使用や既定設定を補わない |
| 片方だけ欠落、値の不一致、null、不正型、未知の版・フィールド、targetと異なるOS要件 | 出力を作る前に拒否する |

配布物の日英READMEにも、明示rootを使う起動例・未設定時の停止・OS要件を載せます。ファイル・子プロセスとも未使用の場合は起動マーカーを解釈しないこと、旧buildでは要件が不明なことを明記します。rootの実パスは記録から作成・接続・探索しません。

procfsとNtCreateFileの要求はCeruneが生成時に記録した条件で、実行ファイルから抽出する直接依存一覧とは区別します。releaseは配布先OSを検証せず、`deployment_verified: false`を維持します。記録の整合性検証は、変更された実行ファイルと記録の意味対応や真正性を証明するものではありません。

検証では、通常MIR／SSAのファイルexampleをbuild・releaseして別ディレクトリへ移し、明示した新しいrootで実行します。HIR／MIR／SSA／VMと出力・保存バイトを比較し、未設定・既存ファイル拒否、出自付き停止、旧記録と不整合の扱いも確認します。

## 子プロセスを含むbuildの配布

v2 buildでは、manifest/runtime/link-planの `process_runtime` が一致することに加え、保存archiveのサイズ・SHA-256・target、ABI版、固定リンク引数と入力名、実行時設定・Linux監督の要求を検証します。不一致は出力作成前に拒否します。v1への子プロセス依存の後付けや、未記録情報の補完は行いません。

`process-runtime.a` または `process-runtime.lib` を `build/` にそのまま保持し、配布ファイル一覧とSHA256SUMSに含めます。元のarchiveを削除・移動してもreleaseできます。これは実行時に配置する動的ライブラリではなく、使用済みの静的リンク入力です。

`release.json` は `cerune-native-release-v2`、`runtime-requirements.json` は `cerune-native-requirements-v2` となり、同じ依存記録と `target-system-runtime+process-runtime-v1` 方針を保持します。`libraries_bundled: true` は静的archiveの保存を表し、`system_libraries_bundled: false` はOSライブラリを含まないことを表します。実行ファイルの直接依存は従来どおり非実行で解析します。

配布物の日英READMEには `--cerune-runtime-v1 --process-config <json> --`、未設定時のUnconfigured、ファイルrootとの併用、Linux監督を別途指定する手順を載せます。JSON・登録先プログラム・環境値・Linux監督は自動同梱しません。Linux では[配布パッケージ](../distribution/process-runtime/README.md)の `bin/cerune-process-supervisor` の絶対パスを設定 JSON の `linux_supervisor` に指定します。

Windows/Linuxの基準MIR・SSAで既存の子プロセスexampleをbuild/releaseし、移動した配布物を4実行器と比較します。元archiveの削除、記録・archiveの改変拒否、PATHなしのreleaseと移動後実行も検証します。

## SQLite を使うプログラムの配布

v3 のビルドでは、保存した SQLite アーカイブを `manifest.json`・`runtime.json`・`link-plan.json` の `db_runtime` と照合します。ターゲット、ABI、SHA-256、リンク引数を確かめてから配布物を作ります。配布先で使う `--db-config` は `runtime-requirements.json` で確認できます。SQLite と子プロセスに同じアーカイブを指定した場合は、両方の記録が `build/` 内の同じファイルを指します。[構築と実行の例](sqlite.ja.md)

## TCPを使うプログラムの配布

`release native` は `tcp_runtime` の対象OS・サイズ・SHA-256を、ビルド時に保存したアーカイブと照合します。同じ記録が `release.json` と `runtime-requirements.json` に入ります。起動時には配布先で用意した接続設定を指定します。[TCPアプリの配布手順](tcp-client.ja.md#tcpを使うアプリを配布する)

SQLiteとTCPを併用するv5の配布物には、`db_runtime` と `tcp_runtime` の両方を記録します。同じアーカイブを指定すると、2つの記録に同じファイル名とSHA-256が残ります。
