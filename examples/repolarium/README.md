# Repolarium で Git の状態を読む

[English](README.en.md) · [実行例](status.ceru) · [Issue #456](https://github.com/Cerune-Lang/Cerune/issues/456)

Cerune v0.7.0 の子プロセス機能で、登録したリポジトリのブランチ名と変更件数を表示します。

## 試す

1. [設定例](git.windows.example.json) をリポジトリの外にコピーします。`executable` は Git の絶対パス、`directory` は信頼できる作業ディレクトリの絶対パスに変更します。Windows では `SystemRoot` も環境に合わせます。
2. Linux では `platform` を `linux`、`environment` を `[]` に変更し、`linux_supervisor` に[監督プログラム](../../docs/design/subprocess-cli.ja.md)の絶対パスを指定します。
3. Cerune のルートから実行します。設定の場所は実際に保存したパスに変更してください。

```sh
cerune run examples/repolarium/status.ceru --process-config ../git.json -- repo
```

```text
{repository: "repo", branch: "main", changes: 2}
```

`targets` に別の登録先を追加すると `-- repo tools` のように順番に調べられます。引数を省略すると `repo` を使います。設定がない場合は `Unconfigured`、未登録なら `Unregistered`、Git が失敗した場合は終了状態を表示し、次の名前に進みます。

## 数え方

`git --no-optional-locks -c core.fsmonitor=false status --porcelain=v2 --branch -z --no-renames --untracked-files=normal --ignore-submodules=all` を起動します。シェルを介さず、作業ディレクトリと実行ファイルは登録先から取得します。Git はローカルの設定やフィルターを使うことがあるため、管理しているリポジトリで試してください。

- NUL ごとに 1 レコードを読み、`# branch.head` の値だけを UTF-8 に変換します。ファイル名の空白や改行は件数に影響しません。
- 通常の変更、競合、未追跡の各レコードを 1 件と数えます。未追跡ディレクトリはまとめて 1 件、名前変更は削除と追加です。サブモジュールの変更は集計対象外です。
- 1 回の上限は標準出力 64 KiB、標準エラー 4 KiB、10 秒です。上限超過時は失敗理由を表示し、途中までの出力から件数を推測しません。

[回帰テスト](../../tests/process_cli/repolarium.rs)では一時リポジトリで Git の結果と各経路の集計を比べ、HEAD、インデックス、作業ファイルの内容を確認します。
