# プロジェクトに登録した入口を確認する

[English](project-core.en.md)

ターゲットは、製品・例・実験・テストとして開発者が名前を付けたプログラムです。[カウンタの例](../../examples/project/Cerune.toml)には製品とテストを1本ずつ登録しています。どちらも同じ計算関数をimportします。

```sh
cerune project list --manifest examples/project/Cerune.toml
```

| ターゲット | 用途 | 入口（設定ファイルからの相対パス） |
| --- | --- | --- |
| count（既定） | application | src/main.ceru |
| count-test | test | tests/count.ceru |

指定したUTF-8のTOMLファイル1個を読みます。上限は65,536バイトです。ターゲットは名前順で表示します。末尾に `--json` を指定すると、`cerune-project-list-v1` 形式でプロジェクト、ソースルート、ターゲットを取得できます。エラーは標準エラーと終了コード1で伝えます。

## 設定の書き方

- `schema = 1`、`[project].name`、`[sources].roots`、1件以上の `[targets.<名前>]` を指定します。プロジェクト名とターゲット名にはASCII英数字、ハイフン、アンダースコアが使えます。`project.version` は任意の文字列、`project.default-target` は登録済みの名前です。どちらも省略できます。
- 各ターゲットには `kind`（`application`、`example`、`experiment`、`test`）と `entry` を書きます。入口はルート内の `.ceru` の相対パスです。区切りは `/`。ルートに `.` を指定すると設定ファイルのディレクトリを表します。ルートや入口の表記の重複、親をたどるパス、未対応のキーはエラーになります。
- 一覧が示すのは設定に書かれた内容です。ソースがまだ存在しなくても表示できます。実ファイルと `main` の検査には `project check` を使います。実行に使えるファイルや外部ツールの許可は、実行する人が指定します。

## 全ターゲットを実行前に検査する

```sh
cerune project check --manifest examples/project/Cerune.toml --allow-read examples/project
```

`--allow-read` に設定ファイルを置いたディレクトリを指定します。この呼出しで、宣言されたルート内のソース本文を検査するための指定です。各ターゲットから相対importをたどり、共通フロントエンドで型検査します。仮想標準モジュールにはコンパイラ同梱の定義を使います。

| 調べる場所 | 確認する内容 |
| --- | --- |
| 各入口 | 非公開の `fn main() -> void` が1つあり、トップレベルの実行文がないこと |
| import先 | 直接・間接の参照先が登録済み入口でなく、共有モジュールが `main` を宣言していないこと |
| ソースファイル | ディレクトリハンドルを基準にリンクを解決し、宣言ルート内の通常ファイルを開くこと。複数のハードリンクを持つソースと、同じ実ファイルを指す入口の重複はエラー |

全ターゲットが通ると名前と入口を表示します。`--json` で `cerune-project-check-v1` の結果を取得できます。失敗時は標準エラーへ理由を表示し、終了コード1を返します。ソースの読込み上限は1ファイル8 MiB、1回の検査全体で64 MiB・1,024ファイル読込みです。共通ファイルを別のターゲットから読み直した場合も数えます。

この検査が対象とするのは登録した各入口と、そこから到達できるソースです。未参照ファイルの棚卸しや、検査後に変更されたソースの照合は今後の課題です。実行例や外部ツールを起動する権限は別の操作で指定します。

今の例を動かすコマンドは `cerune run examples/project/src/main.ceru` と `cerune run examples/project/tests/count.ceru` です。それぞれ `5` と `true` を出力します。いずれも従来のStandalone実行です。

[プロジェクト管理 #338](https://github.com/Cerune-Lang/Cerune/issues/338) · [テスト #339](https://github.com/Cerune-Lang/Cerune/issues/339) · [CLI #340](https://github.com/Cerune-Lang/Cerune/issues/340)
