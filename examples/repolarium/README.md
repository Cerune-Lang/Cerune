# Repolarium で Git の状態を読む

[English](README.en.md) · [実行例](status.ceru) · [Issue #456](https://github.com/Cerune-Lang/Cerune/issues/456)

[Repolarium](https://github.com/Cerune-Lang/Repolarium) の開発先は独立リポジトリに移りました。ここではv0.8.0 の `borrow result.stdout` を Git の出力で試します。v0.7.0 では[移行時のアプリ](https://github.com/Cerune-Lang/Repolarium/tree/b1a8396)が動きます。

## 試す

1. [設定例](git.windows.example.json) をリポジトリの外にコピーします。`executable` は Git の絶対パス、`directory` は信頼できる作業ディレクトリの絶対パスに変更します。Windows では `SystemRoot` も環境に合わせます。
2. Linux では `platform` を `linux`、`environment` を `[]` に変更し、`linux_supervisor` に[監督プログラム](../../docs/design/subprocess-cli.ja.md)の絶対パスを指定します。
3. Cerune のルートから実行します。設定の場所は実際に保存したパスに変更してください。

```sh
cargo run --quiet -- run examples/repolarium/status.ceru --process-config ../git.json -- repo
```

```text
{repository: "repo", branch: "main", changes: 2}
```

`targets` に別の登録先を追加すると `-- repo tools` のように順番に調べられます。引数を省略すると `repo` を使います。設定がない場合は `Unconfigured`、未登録なら `Unregistered`、Git が失敗した場合は終了状態を表示し、次の名前に進みます。

[回帰試験](../../tests/process_cli/repolarium.rs)で Git と4経路の結果、HEAD、インデックス、追跡ファイルを確認します。[検索例](search.ceru)は動的配列の上限0バイトで動きます。[検索方法と測定結果](https://github.com/Cerune-Lang/Repolarium/blob/main/docs/bytes.md)も参照してください。
