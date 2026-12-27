# 検証実験

[English](README.en.md)

言語本体・通常のCerune実行サンプルとは分けて、モデル・変換・外部ツールによる検証を置きます。各フォルダに対象範囲、必要なツール、実行手順を記録します。

| 実験 | 内容 |
| --- | --- |
| [containers](containers/README.md) | Ubuntu・Debian・Alpine で配布キットの起動、FFI、生成物、再リンク後の出力を比較 |
| [lean](lean/README.md) | 有限例のHIR／MIR／SSAとLeanモデルの対応、プログラムの性質、実行比較 |
| [host_calls](host_calls/README.md) | 同じ関数をVM埋め込みと生成WATから呼び、値・停止・型変換・サイズを比較 |
| [call_depth](call_depth/README.md) | 4実行器と生成経路の深さ上限を比較。各表現の保存、物理スタックと意味上の深さを分けた実測 |
| [ssa](ssa/README.md) | SSA構築・観測・直接実行のRust API例。公開CLIの代わりに別の言語仕様を作るものではない |
| [subprocess](subprocess/README.md) | Windows/Linuxでargv・同時入出力・期限・子孫回収、Linuxで監督隔離を検証するOS試作。言語APIや本体の実OS接続とは区別 |

LIR直接実行の実験はありません。[全体の現状](../docs/design/development-status.ja.md)で実装・観測・証明範囲を区別します。

GitHubのLanguagesはソースの言語集計で、必要な実行環境の一覧ではありません。検証用のLean、CJS補助ツール、生成物の比較用fixtureは[.gitattributes](../.gitattributes)で集計対象から外します。証明や観測結果をレビューできるよう、diffを隠す設定は使いません。

将来のLean emitter本体はRust実装として集計し、比較用のLeanファイルは検証側へ置きます。
