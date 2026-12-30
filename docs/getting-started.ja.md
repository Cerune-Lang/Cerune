# はじめての Cerune

[English](getting-started.en.md) · [v0.13.0 の変更点](distribution/v0.13.0-notes.ja.md)

まずターミナルで `Hello, Cerune!` を表示し、次に小さなアプリを作って試します。必要なコマンドは配布版に入っています。

## 1. 自分の OS に合わせて導入する

[公式リリース](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.13.0)の本体と、隣の SHA-256 ファイルを空のフォルダーに保存します。そのフォルダーでターミナルを開きます。照合に失敗した場合は、配布元とファイル名を確認してください。

### Windows x64

[Cerune-0.13.0-Setup-x64.exe](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/Cerune-0.13.0-Setup-x64.exe) · [SHA-256](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/Cerune-0.13.0-Setup-x64.exe.sha256)

PowerShell で[ハッシュを照合](https://learn.microsoft.com/powershell/module/microsoft.powershell.utility/get-filehash)します。

```powershell
$file = 'Cerune-0.13.0-Setup-x64.exe'
$expected = ((Get-Content -LiteralPath "$file.sha256" -Raw) -split '\s+')[0]
(Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -eq $expected
```

`True` と表示されたら、取得した `.exe` を開きます。PATH の項目にチェックを付けたまま進むと、現在のユーザーの `%LOCALAPPDATA%\Programs\Cerune` と、その中の `gui` を登録します。ターミナルを一度終了して開き直します。

### Linux と macOS

| OS | `target` · SHA-256 |
| --- | --- |
| Linux x64 | [`x86_64-unknown-linux-gnu`](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/cerune-kit-0.13.0-x86_64-unknown-linux-gnu.tar.gz) · [SHA-256](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/cerune-kit-0.13.0-x86_64-unknown-linux-gnu.tar.gz.sha256) |
| Linux ARM64 | [`aarch64-unknown-linux-gnu`](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/cerune-kit-0.13.0-aarch64-unknown-linux-gnu.tar.gz) · [SHA-256](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/cerune-kit-0.13.0-aarch64-unknown-linux-gnu.tar.gz.sha256) |
| macOS Apple Silicon | [`aarch64-apple-darwin`](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/cerune-kit-0.13.0-aarch64-apple-darwin.tar.gz) · [SHA-256](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/cerune-kit-0.13.0-aarch64-apple-darwin.tar.gz.sha256) |

`uname -m` が `x86_64` なら x64、`aarch64` または `arm64` なら ARM64 です。表から選んだ名前に合わせて、次の 1 行目を書き換えます。

```sh
target=x86_64-unknown-linux-gnu
file="cerune-kit-0.13.0-$target.tar.gz"
if [ "$(uname -s)" = Darwin ]; then
  shasum -a 256 -c "$file.sha256"
else
  sha256sum -c "$file.sha256"
fi && tar -xzf "$file" &&
  ./cerune-kit/cerune install --user --path
```

`--path` は環境変数 `SHELL` に従い、Bash の `.bashrc` とログイン用ファイル、または Zsh の `.zshrc` に PATH の設定を加えます。ターミナルを開き直してください。今のターミナルで続けるなら `export PATH="$HOME/.local/share/cerune/bin:$PATH"` を一度実行します。

別のシェルを使う場合や、設定をリンクや専用のアクセス権で管理している場合は `--path` を省きます。コマンドの置き場所は `$HOME/.local/share/cerune/bin` です。[ファイルの選び方と手動導入](distribution/compiler/README.md)も参照できます。

**配布元の確認**　SHA-256 で確認できるのはファイルの一致です。v0.13.0 は Windows の発行元署名、macOS の Developer ID 署名・公証が未実施です。警告が出たら入手先と端末の利用規則を確認してください。[macOS の案内](https://support.apple.com/ja-jp/102445)

## 2. 版とファイルを確認する

```sh
cerune --version
cerune doctor
```

`cerune 0.13.0` に続き、`kit:` の行に対象名と検査したファイル数が出ます。旧版が起動するときは Windows で `where.exe cerune`、Linux・macOS で `type -a cerune` を実行し、先に見つかる場所を確認します。

## 3. 最初のプログラムを実行する

導入先の外に作業フォルダーを作ります。そこに次の 1 行を UTF-8 で `hello.ceru` として保存します。

```cerune
print("Hello, Cerune!");
```

同じ場所で実行すると `Hello, Cerune!` が表示されます。

```sh
cerune run hello.ceru
```

## 4. プロジェクトを作る

`hello` というフォルダーがまだない場所で実行します。

```sh
cerune project init hello
cd hello
cerune project list --manifest Cerune.toml
cerune project check --manifest Cerune.toml --allow-read .
cerune project run count --manifest Cerune.toml --allow-read .
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
```

`Cerune.toml` に登録された `count` は 4 に 1 を足し、`5` を表示します。`--allow-read .` は現在のフォルダーからソースを読む許可です。テストでは 3 つの入力を計 6 回試します。桁あふれの例は、停止前の出力、理由、位置がすべて予想どおりなら合格です。

| 次に試すこと | 使うもの |
| --- | --- |
| 作例を読む・整える | [作例集](../examples/README.md)、`cerune fmt`、`cerune project fmt` |
| エディタにつなぐ | [言語サーバー](design/formatting.ja.md)を `cerune lsp` で起動 |
| GUI を動かす | [Studio](../examples/gui/README.md) と `cerune-gui`。Linux は libxkbcommon、XKB 配列、フォントも用意。Windows は `cerune-print` も同梱 |
| 実行ファイルを作る | [Native の手順](design/native-build.ja.md)。Windows・Linux の x64 で Clang と対象 OS の開発ツールを使用 |

## 5. 更新する・削除する

作業中のファイルを保存し、使用中の Cerune を終了します。作例を直接編集した場合は、作業を外へコピーしてから導入時のファイルに戻します。

| 導入方法 | 更新 | 削除 |
| --- | --- | --- |
| Windows セットアップ | 新しい版のセットアップを実行 | [設定 → アプリ → インストールされているアプリ](https://support.microsoft.com/windows/4b55f974-2cc6-2d2b-d092-5905080eaf98) で Cerune を選ぶ |
| Linux・macOS の `--user` | 新版のキットを空のフォルダーへ展開し、同じ `install --user --path` を実行 | `cerune uninstall --user` |
| フォルダーを指定して導入 | 新しい場所へ入れて PATH を切り替える | 手動で追加した PATH の項目を外し、内容を確認して旧版のフォルダーを削除 |

自動登録した PATH は削除時に取り除きます。ターミナルを開き直して確認してください。WSL 1 で使用中のファイルを移動できないときは、展開元から `./cerune-kit/cerune uninstall --user` を実行します。

**v0.12.0 から移る場合**　手動で入れた旧版とプロジェクトを残して新しい版を導入し、手順 2 と既存プロジェクトのテストを実行します。必要なら旧版をフルパスで呼び出せます。保存した IR・VM の再作成や、読み込むソースが変わった場合の確認は[移行手順](distribution/v0.13.0-notes.ja.md)を参照してください。
