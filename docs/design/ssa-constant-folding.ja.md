# SSA の定数畳み込み

[English](ssa-constant-folding.en.md) · [SSA](mir-ssa.ja.md) · [観測ファイル](observation-bundle.ja.md) · [Issue #94](https://github.com/Cerune-Lang/Cerune/issues/94)

## 何が変わるか

[constant_candidates.ceru](../../examples/ir_stages/constant_candidates.ceru) の `6 * 7` は、実行前に両辺の値が分かります。`--ssa` に `--pass ssa-const-fold-v1` を加えると、コンパイラが乗算を同じ型の定数に置き換えます。

```text
前  mir-i2 v2 = binary.Multiply v0, v1 ; hir=#13 source=0 bytes=281..286
後  mir-i2 v2 = 42                     ; hir=#13 source=0 bytes=281..286
```

命令番号、値番号、元の式の位置が共通です。バイト位置は LF で保存した場合の値です。出力先には新しいディレクトリを指定します。

```sh
cerune run-mir examples/ir_stages/constant_candidates.ceru --ssa --pass ssa-const-fold-v1
cerune observe examples/ir_stages/constant_candidates.ceru --ssa --pass ssa-const-fold-v1 --lir --target x86_64-unknown-linux-gnu -o folded
```

8行の出力は順に `42 / 18446744073709551615 / true / false / true / 4 / 10 / 7` です。2行目は u64 の最大値です。6行目の 4 は関数呼出しによる出力で、その後に加算の結果 10 が続きます。短絡で飛び越える関数には桁あふれする式があります。

## 計算できる式

[実装](../../src/mir/ssa/fold.rs)は検証済みの SSA を複製し、各関数の基本ブロックに入るたびに空の表を用意します。命令を順に一度読み、次のように処理します。

| 命令 | 表に記録するもの | 生成する命令 |
| --- | --- | --- |
| 8種類の整数型と bool の定数 | 型と値 | 元の定数 |
| 既知の値のコピー | コピー元の番号、型と値 | 元のコピー |
| 整数の加減乗算（通常と明示した wrapping）、6種類の比較、bool の等値・非等値比較 | 両辺が表にあり計算が成功した場合の結果 | 成功なら定数、それ以外は元の演算 |
| 引数、他のブロックから来た値、その他の操作 | 未知 | 元の命令 |

算術には実行器と同じ `runtime::value::binary` を使います。[constant_overflow.ceru](../../examples/runtime_failures/constant_overflow.ceru) の `limit + 1` は u8 の範囲を超えるため、加算を残します。実行すると 7 を出力し、その式で `integer-overflow` が発生します。型や参照先が壊れた SSA は変換前後の検査で拒否します。

言語の `const` はフロントエンドで評価します。今回の指定は実行時の式に作用します。単項演算、除算、剰余、ビット演算、型変換、浮動小数点演算、関数呼出し、文字列・配列・所有・入出力の操作は元の順序で残ります。

## 変換を追う

```text
HIR → 元の MIR ───────────────────────────→ 基準の ASM
         └→ SSA ┬→ MIR ──────────────────→ SSA 経由の ASM
                └→ ssa-const-fold-v1 → SSA → MIR → 最適化後の ASM
```

`observe` の v5 では、従来のファイルに次の記録を追加します。`manifest.json` の `transformations` に実行順、名前、設定、入力と出力があり、`artifact_inputs` から各段階の入力を引けます。

| ファイル | 内容 |
| --- | --- |
| `program.folded.ssa.txt` | 置換後の SSA |
| `program.folded.ssa-map.txt` | 元の MIR との対応 |
| `program.fold.json` | 定数の型、値、入力と出自 |
| `program.folded.mir.txt` | 置換した SSA を戻した MIR |
| `program.folded-map.txt` | SSA の値と MIR の局所変数の対応 |
| `program.folded.lir.txt` | `--lir` を指定した場合の LIR |
| `program.folded.origins.s` | 最適化した経路のアセンブリ |

実例では6件を置換します。`program.fold.json` の `replaced` が true の行から `inputs` をたどると、同じ関数・ブロック内の定数とコピー元に戻れます。元の MIR ブロック、命令、型、NodeId、SourceId とバイト範囲も確認できます。整数値は u64 を正確に読めるよう10進文字列です。置換が0件でも指定した処理と件数が残ります。

`emit-mir`、`run-mir`、`emit-lir`、`emit-asm`、`emit-obj`、`observe`、`build native` でこの組合せを使えます。指定は各1回です。Native ビルドでは `program.ssa.txt` と置換の記録を残し、`program.ssa-lowered.mir.txt` 以降は指定した SSA から生成します。`release native` はビルドのファイルと指定をそのまま梱包します。

## 検証と実測

Rust API の `mir::ssa::fold::fold` は入力を借り、変換後の SSA と根拠を返します。`verify` は入力から再計算し、出自や値を含めて照合します。再適用時は同じ SSA で置換0件です。[実行器の比較](../../tests/ssa_executor.rs)では、実行可能な作例、異常終了、配列・文字列の使用上限について、元の MIR、SSA、変換後の MIR、HIR と VM の出力や停止を比べます。[Native 試験](../../tests/ssa_native.rs)では ASM と Object から作った実行ファイルも調べます。

[Lean の例](../../experiments/lean/ssa_fold.ceru)では、全256入力について変換前後の SSA、元の MIR、変換後の MIR の完了と結果を確認します。128未満は入力に20を足した値、128以上は指定した加算位置での桁あふれです。値・型・停止位置を変えた3例を拒否することも確認します。証明対象はこの u8 関数です。

```cerune
mut total: i64 = 0;
for (mut i: i64 = 0; i < 200000; i = i + 1) {
    total = total + (13 * 5 + 7 * 9);
}
print(total);
```

Windows x64 のリリースビルドで `run-mir --ssa` と定数畳み込みを比較しました。各1回の予備実行後、順番を交互に入れ替えて各7回測りました。起動から終了までの中央値は 256.95 ms → 228.63 ms、3 ms ごとに取得したピークワーキングセットの中央値は 8,196 KiB → 8,272 KiB でした。両方とも出力は 25600000 です。繰返し回数が少ない場合は変換の時間が上回ることがあります。

## 次に検討する変換

[整数と真偽値のコピー除去](ssa-copy-elimination.ja.md)で合流点とループでの値の受渡しを検証しました。未使用命令の除去には停止・確保・解放・出力の有無、分岐の簡約には短絡と到達可能性の検査が必要です。これらは個別の名前と記録を持つ変換の候補です。
