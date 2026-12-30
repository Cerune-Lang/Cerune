# コンパイラ配布物の起動試験

[English](README.en.md)

GitHub Releaseに載せるコンパイラは、cargo-dist 0.32.0で作成します。PRでも同じアーカイブを作り、展開した `cerune` で短いプログラムを実行します。

## ユーザーごとに導入する

[はじめての Cerune](../../getting-started.ja.md) にダウンロード、版の照合、最初の実行、プロジェクトの作成、更新と削除を順に載せています。v0.13.0 の導入先と PATH の変更は次のとおりです。

| 方式 | コマンド・ファイル | 更新時と削除時の確認 |
| --- | --- | --- |
| Windows セットアップ | `%LOCALAPPDATA%\Programs\Cerune` の直下と `gui` をユーザー PATH に追加。チェックを外すと手動設定 | 前回の一覧と SHA-256 で編集した作例を検出。自動追加した PATH の項目を記録し、その項目だけを削除 |
| Linux・macOS の `install --user` | `~/.local/share/cerune/kit` に配置し、同じ階層の `bin` に `cerune` と `cerune-gui` のリンクを作成 | 前回のファイル、リンクと設定を検査。追加ファイルや編集した作例があれば退避してから再実行 |

`--path` は [Bash](https://www.gnu.org/software/bash/manual/html_node/Bash-Startup-Files.html) では `.bashrc` と、`.bash_profile`・`.bash_login`・`.profile` の順で最初に見つかるファイル（全部ない場合は `.bash_profile`）を使います。[Zsh](https://zsh.sourceforge.io/Doc/Release/Files.html) は `ZDOTDIR` が未設定または `HOME` と同じ場合に `.zshrc` を使います。`Cerune PATH` と記した範囲を削除時に照合するため、自分の設定は範囲の外に書いてください。リンク、独自の ACL、拡張属性がある起動ファイルには `--user` のみで導入し、PATH を手動で設定してください。

## インストール先を指定する

[配布一覧](https://github.com/Cerune-Lang/Cerune/releases)から自分の OS と CPU に合う `cerune-kit-0.13.0-<target>.tar.gz` と同名の `.sha256` ファイルを空の作業ディレクトリに保存します。開発中の版を検証するときは、同じ配布試験の `artifacts-kit-<target>` にあります。信頼できる配布元を選び、展開前にファイルの破損を調べます。

| OS | x64 | ARM64 |
| --- | --- | --- |
| Windows | `x86_64-pc-windows-msvc` | 対象外 |
| Linux | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | — | `aarch64-apple-darwin` |

v0.12.0 から macOS は Apple Silicon が対象です。Intel Mac では [v0.11.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0) の `x86_64-apple-darwin` 用キットを使えます。

Windows の PowerShell では次のように実行します。

```powershell
$file = 'cerune-kit-0.13.0-x86_64-pc-windows-msvc.tar.gz'
if ((Get-FileHash $file -Algorithm SHA256).Hash -ne (Get-Content "$file.sha256" -Raw).Split(' ')[0]) { throw 'SHA-256 mismatch' }
tar -xzf $file
if ($LASTEXITCODE) { throw 'Extraction failed' }
.\cerune-kit\cerune.exe install .\cerune-0.13.0
if ($LASTEXITCODE) { throw 'Installation failed' }
.\cerune-0.13.0\cerune.exe doctor
```

Linux と macOS では `target` を表から選んで実行します。

```sh
target=x86_64-unknown-linux-gnu
file="cerune-kit-0.13.0-$target.tar.gz"
if [ "$(uname -s)" = Darwin ]; then
  shasum -a 256 -c "$file.sha256"
else
  sha256sum -c "$file.sha256"
fi && tar -xzf "$file" &&
  ./cerune-kit/cerune install ./cerune-0.13.0 &&
  ./cerune-0.13.0/cerune doctor
```

`install` は空いている名前のディレクトリを作ります。`--without-gui` で GUI と作例を、`--without-process-runtime` で子プロセス用の静的ライブラリなどを省けます。`doctor` は隣の `cerune-kit.json` に載る各ファイルの SHA-256 を再計算します。コンパイラ単体には記録がないため、照合できない旨を表示します。

- `gui/` に `cerune-gui` と `gallery/` が入ります。Windows には `cerune-print.exe` も入ります。[Studio の手順](../../../examples/gui/README.md)を使うときは `gui/` に移動し、`--program` に一つ上のディレクトリの `cerune` を指定します。
- Windows と Linux の x64 では `process-runtime/` に[子プロセス用ランタイム](../process-runtime/README.md)も入ります。Linux の監督プログラムの場所は起動時に指定します。
- 更新時は新しい場所に導入してから、利用する実行ファイルのパスを切り替えます。PATH は手元で設定できます。自分のソースや設定は導入先の外に保存しておくと、不要になった版のディレクトリだけを削除できます。途中で書込みに失敗した場合は新しい場所でやり直してください。

## コンパイラだけを使う

[公式配布物](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.13.0)から `cerune-lang-<target>.zip`（Windows）または `.tar.xz`（Linux・macOS）と同名の `.sha256` を取得し、照合して空の場所に展開します。実行ファイルのあるフォルダーを PATH に入れます。従来の cargo-dist の `.ps1` と `.sh` もコンパイラ単体を導入します。共用の Cargo フォルダーに置いた場合、更新・削除は Cerune の実行ファイルだけを対象にしてください。

## ソースからコンパイラと GUI を作る

リポジトリのルートで次のコマンドを実行します。Linux では libxkbcommon の開発用ファイルと XKB 配列も用意します。

```sh
cargo build --locked --release --features sqlite,gpu --bin cerune
cargo build --locked --release --manifest-path tools/gui/native/Cargo.toml --features gpu --bin cerune-gui
```

既定の出力先は `target/release/` と `tools/gui/native/target/release/` です。

## Linux の glibc

v0.6.0 と v0.7.0 の Linux x64・ARM64 向けコンパイラは `GLIBC_2.34` のシンボルを参照します。インストール先で `getconf GNU_LIBC_VERSION` を実行してください。たとえば glibc 2.31 の環境では、このシンボルが見つからず起動できません。Ubuntu 24.04 x64（glibc 2.39）では両版の実行を確認しました。

配布ファイルごとに、展開した実行ファイルのパスを指定して `readelf --version-info ./cerune` で参照する版を調べられます。起動試験では対象の OS と CPU で実際にプログラムを実行します。

## 実行する順序

```mermaid
flowchart LR
    P[配布対象を決定] --> B[4対象のアーカイブを作成]
    B --> S[同じOS・CPUで展開して実行]
    B --> I[インストーラを作成]
    S --> H[タグ実行時だけReleaseへアップロード]
    I --> H
```

[配布計画](../../../scripts/release-matrix.cjs)で4対象のアーカイブ、チェックサムと実行機を確認します。[CI の選択条件](../../design/ci.ja.md)で Mac を省略した PR では、Linux 2対象と Windows でビルドと展開試験を行い、共通インストーラもこの3対象に合わせます。週次・手動試験とリリースタグでは Apple Silicon を含めます。正式版はタグと同じコミットの通常 CI、全対象の試験、公開ファイル一覧の照合に成功すると公開できます。

| 実行のきっかけ | 成果物の保存先 |
| --- | --- |
| PRの作成・更新 | GitHub Actionsのartifact |
| バージョンタグのpush | 試験成功後にGitHub Releaseへ公開 |

## 各アーカイブを実行する場所

| target | runner | 形式 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `windows-2022` | zip |
| `x86_64-unknown-linux-gnu` | `ubuntu-22.04` | tar.xz |
| `aarch64-unknown-linux-gnu` | `ubuntu-22.04-arm` | tar.xz |
| `aarch64-apple-darwin` | `macos-26` | tar.xz |

試験スクリプトはplanに4対象がそろっていることを確認し、runnerの指定を検査します。実行前にはOS・CPUも確認します。macOS では Apple Silicon 上で実行します。この表はCIで試す環境を示しています。Windowsの配布候補はWindows 11 Home 10.0.26100でも起動・実行を確認しました（[試験記録と公開準備](../release-readiness.ja.md)）。最低対応OS版は公開準備で確定します。

## 成功と判断する条件

1. planから該当targetのCeruneアーカイブを1個選ぶ。存在しない場合や複数候補がある場合は失敗する。
2. 同じビルドで作ったSHA-256ファイルを読み、アーカイブの内容を照合する。
3. checkout外の新規ディレクトリへ展開する。WindowsではGit Bashから起動してもOS付属のtarを使う。
4. 展開した実行ファイルに `--help` を渡し、planに記録されたCerune版が表示されることを確認する。
5. `print(7);` を書いたファイルを `cerune run` で実行し、終了コード0、標準出力 `7\n`、空の標準エラーを確認する。

6. 同梱のカウンタを `project init` で作り、登録テストと起動計画を確認して `count -2` に相当する呼出しで `-1\n` を照合する。

展開したコンパイラは絶対パスで起動します。通常はPATHを空にし、NativeビルドのときだけClangとシステムリンカが動作する環境を渡します。各コマンドには60秒の上限を設け、アーカイブ名・SHA-256・実行コマンド・終了状態・標準出力・標準エラーを `observations.json` に保存します。欠落や破損を検出したら、その理由を記録して失敗します。

## 展開したコンパイラで確かめること

[起動試験](../../../scripts/compiler-archive-smoke.cjs)は、配布する4対象で `cerune --version` と配布計画の版を照合し、次の例を実行します。

| 入力 | 確認する結果 |
| --- | --- |
| [名前の長さを読む](../../../examples/packet_fields.ceru) | HIR・MIR・SSA・VM で「港」、不正な文字の切れ目、短いヘッダーの順に表示する。 |
| [パケットのコピー](../../../examples/packet_counter.ceru) | IR と VM 命令を保存してから元のファイル名を変更する。読み戻したときに `u64` の桁、日本語、NUL、CR/LF まで一致する。 |
| [配列と文字列の上限](../../../examples/project_limits/Cerune.test.toml) | 最適化を選んだ SSA を含む8通りで、ちょうど収まる場合の出力、1バイト足りない場合の停止理由・位置・直前までの出力を照合する。 |

## v0.12.0 の保存ファイルを使う

[移行試験](../../../tests/modules/upgrade_v012.rs)では、v0.12.0 が書いた [IR 26](../../../tests/fixtures/images/hours.ir26.json) と [VM 21](../../../tests/fixtures/images/hours.vm21.json) を新しいコンパイラで読みます。配列のコピー元から 8、変更後の配列から 9 を出力し、3 番目の要素を読んだときに停止します。展開した各コンパイラでも出力、停止理由、ソース位置、[実行記録](../../../tests/fixtures/images/hours.jsonl)を照合します。

```sh
cargo test --locked --test modules upgrade_v012::
```

[公開キット](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.12.0)の SHA-256 を照合したら、展開した実行ファイルの絶対パスを `CERUNE_V012_BIN` に設定し、上のコマンドの末尾に `-- --include-ignored` を加えます。旧版で作った IR・VM をバイト単位で照合します。[保存例 9 本](https://github.com/Cerune-Lang/Cerune/tree/v0.12.0/experiments/images)と[パケットの例](../../../examples/packet_counter.ceru)で、両版のソース実行、旧版の保存ファイルの再生、新しい版での再作成を比べます。

**標準モジュールを使う場合**は、v0.12.0 ではソースから実行できます。v0.13.0 では、読込み時に同梱の版と本文を照合します。たとえば `std:num` の更新前に保存したファイルを更新後のコンパイラで開くと、`run-image` と `inspect-image` が再作成を案内します。信頼できる元のプロジェクトから新しいファイルを作り、移行前の結果と比べてください。

## v0.11.0 のプロジェクトを新しい版で試す

[カウンターの移行試験](../../../tests/modules/upgrade_v011.rs)では、[v0.11.0 の6ファイル](https://github.com/Cerune-Lang/Cerune/tree/v0.11.0/examples/project)の内容を SHA-256 で確認し、LF 版と CRLF 版を一時領域に作ります。

```sh
cargo test --locked --test modules upgrade_v011::
```

| 入力 | 判定 |
| --- | --- |
| `Cerune.toml` と `Cerune.test.toml` | テスト計画のハッシュが同じで、通常の計算・引数付き実行・桁あふれの計6件が合格 |
| `tests/overflow.ceru` | `counting` を表示し、`src/counter.ceru` の1行41列で `integer-overflow`。記録の有無で標準出力、診断、終了コードが一致 |
| `trace-v1` | `main` → `next` → 停止を照合。改行を CRLF にすると、2行目以降の呼出し位置に CR の分が加わる |
| [コピーアプリの申告書](../../../examples/project_permissions/Cerune.permissions.toml)（Windows・Linux） | 日本語・NUL・CRLF を保存。申告に `ffi-targets` を加えると、以前の SHA-256 ではコピー先を作る前に停止。再確認した値で同じ内容を保存 |

[公開版](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0)のコンパイラも照合する場合は、検証済みの実行ファイルの絶対パスを環境変数 `CERUNE_V011_BIN` に設定し、上のコマンドの末尾に `-- --include-ignored` を加えます。`project test --json` では `next-negative` の `source_sha256` が変わります。開発版の `std:num` は `std:num::limits` と `std:ascii` を読み込みます。試験は両版の確認値を改行ごとに照合し、残る項目の一致を確認します。古い確認値で `project run count` を実行すると出力前に止まります。`project check --manifest Cerune.toml --allow-read . --sources --json` で追加されたファイルと内容の確認値を点検し、承認した値を `--source-sha256` に渡すと、引数 `-2` に対して `-1` が表示されます。Windows・Linux ではファイルだけを申告したアプリの `project plan --json` も比較します。v0.11.0 で新しい申告書を読むと、エラー位置は `ffi-targets` の先頭になります。

### Linux でコンパイラが起動する前に止まったとき

`getconf GNU_LIBC_VERSION` で実行環境を確認します。Linux 配布試験は起動前に `readelf --version-info --wide` で展開済みのコンパイラを調べ、`observations.json` の `glibc` に試験機の版、参照名の一覧、数値で最も新しい参照名を保存します。

v0.11.0 の x64 と ARM64 はどちらも `GLIBC_2.34` を参照します。x64 版は WSL の glibc 2.31 で起動時に停止し、Ubuntu 24.04 の glibc 2.39 で移行試験に合格しました。対応を公表する OS は[実際に起動した環境](../release-readiness.ja.md)を基に判断します。

## v0.8.0 の C 関数呼出し

[配布試験](../../../scripts/ffi-archive-smoke.cjs)では、各実行環境で [C の試験用関数](../../../tests/fixtures/ffi/probe.c)をコンパイルし、展開した Cerune に登録します。HIR・MIR・SSA・VM で数値の受渡し、4バイトの成功、2バイト処理後の失敗、解放1回を確認します。`observations.json` の `ffi` に4経路で一致した呼出し記録を保存します。

## v0.7.0 の SQLite と TCP

4対象とも、展開したコンパイラで SQLite の5種類の値とテーブル数を確認します。さらに [パケット保存例](../../../examples/sqlite/app/checked_packet.ceru) を HIR・MIR・SSA・VM で実行し、各経路で依存ロック、ソース、保存した行の SHA-256 を照合します。

## v0.6.0 以降の配布試験

WindowsとLinuxのx64では、同じ配布コンパイラで各アプリの計画表示、Nativeビルド、候補検証、梱包・展開後の実行まで試します。

| アプリ | 必須テスト | 候補と展開先で一致する結果 |
| --- | --- | --- |
| `count` | 計6回。オーバーフローの4経路では `counting\n` と停止理由、`src/counter.ceru` の2行12列を照合 | 引数 `-2` で `-1\n` |
| `line-size` | 計3回。UTF-8の行とEOFを確認 | 標準入力 `桜\r\n` で `5\n` |

どちらも終了コード0、標準エラーは空です。Releaseワークフローの `project-distributions-<target>` に各アプリの候補記録・配布記録・tar.gzを保存します。`distribution.json` には、候補記録・アーカイブ・展開した実行ファイル・ビルド記録のSHA-256が入ります。

公開候補を選ぶ際は、同じコミットのReleaseワークフローで、コンパイラ4対象の `Compiler archive`、上の2対象のアプリ配布記録、子プロセスruntime 2対象のリンク・実行結果と配布目録を確認します。[runtimeの配布試験](../process-runtime/README.md)

## 手元で試す

Rustの版はリポジトリの `rust-toolchain.toml` に従います。cargo-dist 0.32.0、Node.js 24、tarを用意し、リポジトリ内で実行してください。以下はWindows x64の例です。

```text
dist build --artifacts=local --target=x86_64-pc-windows-msvc
node -e "require('fs').writeFileSync('compiler-plan.json',require('child_process').execFileSync('dist',['plan','--output-format=json']))"
$env:CERUNE_SMOKE_CLANG = (Get-Command clang -CommandType Application | Select-Object -First 1).Source
node scripts/compiler-archive-smoke.cjs compiler-plan.json x86_64-pc-windows-msvc target/distrib C:/Temp/cerune-compiler-smoke
```

Linux x64では `export CERUNE_SMOKE_CLANG="$(command -v clang)"` でClangの絶対パスを指定します。

最後の引数には新しく作成するディレクトリ名を指定します。Linux/macOSでは、表から実行環境に合うtargetを選び、出力先も変更してください。保存先を変更した場合は、`dist build --output-format=json` が出力する `upload_files` でアーカイブの場所を確認し、そのディレクトリを渡します。

### 配布手順を変更するとき

[release.yml](../../../.github/workflows/release.yml) は cargo-dist 0.32.0 の生成結果に PR の対象選択と週次検査を加えたものです。`dist-workspace.toml` の `allow-dirty = ["ci"]` で編集内容を保ちます。Release の `plan` ジョブは一時ディレクトリでこの指定を外して元のワークフローを再生成し、SHA-256 を照合します。

cargo-dist や対象を更新するときは、一時コピーで同じ指定を外し、`dist generate --mode ci` を実行します。以前の生成結果との差分を確認し、必要な変更を取り込んでから `plan` の照合値を更新します。`node --test scripts/release-matrix.test.cjs scripts/compiler-archive-smoke.test.cjs` をリポジトリのルートで実行し、統合後は Actions から Release を手動実行して全対象を確認できます。子プロセス用ランタイムには[専用の手順](../process-runtime/README.md)があります。

## v0.9.0 の Windows 用 GUI

[配布試験](../../../scripts/package-gui.ps1)では追加の ZIP を展開し、同じ実行で作ったコンパイラと組み合わせます。Studio を観測あり・なしで再生して2枚ずつ比較し、静止画用プログラムで96×54の PNG を作ります。[操作方法](../../../examples/gallery/README.md)

## v0.13.0 の GUI 配布物

GUI は CPU で起動します。GPU を指定するには[比較手順](../../design/gpu-rendering.ja.md)を参照してください。インストールしたコンパイラで[同期版と非同期版の TCP](../../../examples/network/README.md)を各4経路で実行します。

[配布試験](../../../.github/workflows/compiler-archive-smoke.yml)では、展開した GUI と同じ回に作ったコンパイラで Studio を再生します。観測の有無を変えて、昼と夜の各画面を照合します。さらに[インストール後の試験](../../../scripts/package-kit.cjs)で Pulse の全 96 コマを描き、入力が最後のコマで途切れたときの出力と診断を確認します。

| 対象 | ファイルと試験内容 |
| --- | --- |
| Windows x64 | [ZIP](../../../scripts/package-gui.ps1) に `cerune-print` も収録。静止画用の PNG 出力も確認 |
| Linux x64・ARM64、macOS Apple Silicon | [tar.gz](../../../scripts/package-gui-unix.py) の SHA-256 と展開後のファイルを検査。画面表示を使わずに PNG と保存した設定を比較 |

[Studio の再生手順](../../../examples/gui/README.md)に各 OS のコマンドがあります。実機で確認が必要な操作は [#472](https://github.com/Cerune-Lang/Cerune/issues/472) で追跡します。

## 実行ファイルとセットアップのアイコン

Windows の MSVC ビルドでは Windows SDK の `rc.exe` が [ICO](../../../scripts/windows/cerune.ico) をコンパイラと GUI ツールに組み込みます。[Inno Setup](https://jrsoftware.org/isinfo.php) 6.7 系でも同じ ICO を使い、[猫のアイコン](../../images/assets/OrganizationIcon.png)をセットアップ画面に表示します。

[製品ロゴ](../../images/assets/favicon.svg)を更新するときはリポジトリのルートで次のコマンドを実行します。[変換処理](../../../scripts/windows/product-icon.cjs)は 16～256 px の 9 サイズを一つの ICO にまとめます。変更した原画と ICO を一緒にコミットしてください。

```sh
npm install --prefix target/icon-tools --ignore-scripts --no-save --no-package-lock sharp@0.35.6
node scripts/windows/product-icon.cjs
```

[Windows セットアップの生成](../../../scripts/windows/package.ps1)には検査済みキット、Inno Setup と LLVM の `llvm-readobj` を使います。[Windows の導入試験](../../../scripts/windows/smoke.ps1)は使い捨ての GitHub ホストランナーで実行します。[Linux・macOS の試験](../../../scripts/test-user-install.cjs)は一時 HOME を作り、どの OS でも[新規プロジェクト](../../../scripts/first-project.cjs)を実行します。

## 公開するファイルを確認する

[cargo-dist](https://axodotdev.github.io/cargo-dist/book/reference/config.html) の host ジョブが目録を保存すると、[検査ジョブ](../../../.github/workflows/release-inventory.yml)が公開時と同じ指定でファイルを取得します。43件の名前、目録の版、コンパイラとソースのハッシュ、インストーラーの有無、アーカイブの SHA-256、ランタイム一覧とコミットを照合します。不足があれば公開前に停止します。配布物を変更するときは[目録の到着が遅れた場合の試験](../../../scripts/release-inventory.test.cjs)も確認してください。
