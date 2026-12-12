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

## バイト列を検索する

[bytes.ceru](bytes.ceru) は Repolarium の通常モジュールです。Git のレコードは NUL で区切られます。たとえば `FF 00 0D 0A` から `00` を探すと位置は 1 です。`00 0D 0A` の範囲だけを渡すと 0 です。

| 関数 | 結果 |
| --- | --- |
| `find(borrow bytes, borrow needle)` | 最初に一致した相対位置を `Some` で返します。空の検索語は空配列でも位置 0、一致しなければ `None` です。 |
| `starts_with(borrow bytes, borrow prefix)` | 先頭が一致したら `true` です。空の接頭辞は常に一致します。 |

[検索例](search.ceru) は先頭の 11 行で `find`（表示上の `-1` は `None`）、続く 8 行で `starts_with` を確認します。NUL の連続、末尾ぴったりの一致、範囲の外にだけ一致する例、短すぎる入力を含みます。

```sh
cerune run examples/repolarium/search.ceru --array-heap-limit 0
cerune emit-ir examples/repolarium/search.ceru
```

## Cerune v0.7.0 で確認したこと

- **借用**。HIR では両引数に `borrow` と範囲の両端が現れます。固定長配列と長さ 0 の配列を使う上の例は動的配列の上限 0 バイトで動きます。[試験](../../tests/process_cli/repolarium.rs)では 1,024 要素の動的配列と、その末尾から借りた検索語も使います。上限 8,192 バイト（1 要素の計算幅 8 バイト）で成功し、8,191 では検索前の配列作成時に止まります。対象は Cerune が数える配列領域です。OS が確保した総メモリの測定には別の計測が必要です。
- **構文とコピー**。`borrow result.stdout` はドットの位置で構文エラーになります。`status.ceru` では名前付き変数 `bytes` に取り出します。`emit-ir` で `stdout` の読取りから `array.allocate-elements width=8` と要素コピーまで追えます。さらにブランチ名を UTF-8 へ変換するときは、その範囲を `array_copy_range` で取り出します。
- **実行時間**。1,023 個の `01` と末尾の `00` から `01 00` を探すと、先頭の `01` が何度も一致します。候補ごとに `starts_with` を呼ぶ版と、最初の 1 バイトを確認した後で残りを直接比べる版を交互に実行しました。後者を採用しました。

Windows x64 の公開版で、各方式を 2 回試した後の 7 回の中央値です。単位はミリ秒で、起動、ソースの処理、検索、末尾 2 バイトの先頭判定、結果表示を含みます。入力や機器によって値は変わります。

| 方式 | HIR | MIR | SSA | VM |
| --- | ---: | ---: | ---: | ---: |
| 候補ごとに関数呼出し | 132 | 78 | 98 | 57 |
| 残りを直接比較 | 61 | 41 | 54 | 32 |

長い検索語の末尾だけが違うと比較が増えます。今後は別の用途でも空の検索語、相対位置、借用の規則が使いやすいか確認し、`std:bytes` への採用を検討します。
