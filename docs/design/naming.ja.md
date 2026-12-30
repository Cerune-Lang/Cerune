# 言語名・拡張子・形式名

日本語 | [English](naming.en.md)

Cerune という名前は、青を表す英語の cerulean に由来します。言語名は Cerune、ターミナルで実行するコマンドは `cerune` です。[Cargo パッケージ](../../Cargo.toml)の名前は `cerune-lang` で、Rust のコードからは `cerune_lang` として参照します。

## ソースと命令のファイル名

| 拡張子 | 内容 | 用途 |
| --- | --- | --- |
| `.ceru` | Cerune のソース | プログラムの記述、相対パスによるモジュールの読み込み |
| `.ceir` | Cerune IR（HIR）のテキスト | 名前の参照先と式の型の確認 |
| `.cebc` | バイトコードのテキスト | VM の命令と実行順序の確認 |

次の例では、同じソースから HIR とバイトコードを書き出します。`-o` の後に保存するファイル名を指定します。

```sh
cerune emit-ir examples/modules/main.ceru -o main.ceir
cerune emit-bytecode examples/modules/main.ceru -o main.cebc
```

命令を保存して後から実行する場合は [`build ir` または `build vm`](owned-routes.ja.md) で実行用の JSON ファイルを作ります。C・LLVM IR・QBE IL・WAT・Native の拡張子は[出力経路とターゲット](targets.ja.md)で確認できます。

## ツールから参照する名前

| 参照先 | 名前 |
| --- | --- |
| `cerune emit-sources <file>` の JSON | `cerune-sources-v1` |
| [Native の観測スクリプト](../../scripts/observe-native.cjs)が作る JSON | `cerune-native-observation-v1` |
| WAT がホスト関数を読み込むモジュール | `cerune` |
| [実行時診断](runtime-diagnostics.ja.md)の形式を選ぶオプション | `--diagnostic-format runtime-v1` |

`emit-sources` の出力には、読み込んだファイルのパスやソース全文が含まれます。共有する前に内容を確認してください。
