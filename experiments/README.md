# 実験の選び方

[English](README.en.md) · [実行サンプル](../examples/README.md) · [開発状況](../docs/design/development-status.ja.md)

同じプログラムを保存して実行すると、出力は変わるでしょうか。配布版 v0.12.0 で試せます。リポジトリのルートで、出力先に新しいファイル名を指定してください。

```sh
cerune run experiments/images/triangular.ceru
cerune build vm experiments/images/triangular.ceru --include-sources -o sum.vm.json
cerune run-image vm sum.vm.json
```

どちらも、反復が 0 回のときは `0`、1 から 10 まで足すと `55` と表示します。保存ファイルにはソース全文が含まれます。共有前に内容を確認してください。

## 実行と計測

| 実験 | 確かめること |
| --- | --- |
| [images](images/) | [保存した IR と VM](../docs/design/owned-routes.ja.md) を読み戻し、値のコピー、出力、停止位置を追う |
| [ssa](ssa/README.md) | Rust API で変換前の MIR を保存し、SSA の分岐や実行結果を比較する |
| [timing](timing/README.md) | [在庫集計](timing/inventory_stages/README.md)の書き方と構文設定を変え、コンパイルの各段階と実行の時間を測る。配列の使用量や文字列処理も比べる |
| [call_depth](call_depth/README.md) | 関数呼出しの深さをそろえて、各経路でスタックがどれだけ必要かを調べる |
| [gui](gui/README.md) | 周辺プロジェクトの 6 種類の画面に入力し、表示の変化を確認する |

## 外部のプログラムや OS との連携

| 実験 | 確かめること |
| --- | --- |
| [containers](containers/README.md) | Ubuntu・Debian・Alpine で起動、FFI、生成物、再リンク後の出力を比較する |
| [host_calls](host_calls/README.md) | C から Native の関数を呼び、VM と WAT では引数、戻り値、失敗の扱いを比べる |
| [wat_host](wat_host/README.md) | 生成した Wasm でファイル、標準入出力、子プロセス、TCP を使う |
| [subprocess](subprocess/README.md) | Windows と Linux で引数、同時入出力、時間切れ、子孫プロセスの回収を試す |
| [sqlite](sqlite/native_abi.rs) | Windows と Linux に向けて SQLite 呼出し用の命令を生成し、引数の渡し方を調べる |

SQLite の例は次のコマンドで、指定した新規ディレクトリに `calls.s` と `calls.o` を生成します。Windows 向けには `x86_64-pc-windows-msvc` を指定します。実際にデータを更新する例は [SQLite の使い方](../docs/design/sqlite.ja.md)を参照してください。

```sh
cargo run --locked --example sqlite_native_abi -- x86_64-unknown-linux-gnu sqlite-calls
```

## 規則と実行結果

| 実験 | 確かめること |
| --- | --- |
| [k](k/README.md) | 短絡評価で右辺を計算する条件と、ループ内で次に進む位置を追う |
| [lean](lean/README.md) | 対象の 4 関数について、HIR、MIR、SSA、SSA から戻した MIR の計算が Lean のモデルと一致するか調べる |

[Lean と K の検証範囲](../docs/design/lean-k-verification.ja.md)に、扱う式と比較方法をまとめています。GitHub の言語集計では、検証用の Lean ファイルや補助ツールに [`.gitattributes`](../.gitattributes) の設定を適用しています。レビューでは各ファイルの差分を読めます。
