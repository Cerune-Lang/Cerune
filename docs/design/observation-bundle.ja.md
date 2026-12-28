# 観測ファイルの一括保存

[English](observation-bundle.en.md)

## 目的と範囲

[`cerune observe`](https://github.com/Cerune-Lang/Cerune/issues/60) は、1 回のコンパイルで入力の全文、HIR、最適化前の MIR、注釈付きアセンブリを保存します。`manifest.json` から、各ファイルの名前と選択した変換を確認できます。

```text
cerune observe <file> [--ssa [--pass <name>]] [--emit <name>]... [--reuse-registers] [--lir] [--object] --target <triple> -o <new-directory>
```

`--target` には `x86_64-unknown-linux-gnu` または `x86_64-pc-windows-msvc` を指定します。文字列と配列のヒープ上限、呼出し深さの上限も指定できます。

### 観測結果を共有する前に

Cerune のリポジトリで試すときは、Git の対象外になっている `target/` に保存します。親の `target/` を先に用意し、`-o target/observe-demo` のように毎回新しい名前を選びます。 [Native 用スクリプト](../../scripts/observe-native.cjs)でも `--output-dir target/observe-native` を指定できます。

- `sources.json` と Native の `source.ceru` には入力の全文が入ります。共有用には公開できる小さな例を用意し、もう一度実行してください。
- `program.o` や機械語一覧にもシンボル名や文字列定数が残ります。共有するファイルを選ぶ際は、これらの値も確認してください。
- `manifest.json` とログでは絶対パス、ツールの引数、環境に関する情報、失敗時の標準出力と標準エラーを確認します。
- [回帰試験用の期待値](../../tests/fixtures/observation/)を更新するときは必要なファイルを選び、`git diff --cached` で公開する内容を確認します。

### 基本の保存内容

| ファイル | 内容 |
| --- | --- |
| `manifest.json` | `cerune-observation-v1`、Cerune の版、生成先、両方のヒープ上限、呼出し深さの上限、最適化の一覧（v1 では空）、実行していないこと、成果物の相対パス |
| `sources.json` | ファイル名・正確な本文・SourceId。既存の`emit-sources`と同じ形式 |
| `program.ceir` | 完成済みHIR |
| `program.mir.txt` | 同じHIRから一度だけ変換・検証したMIR |
| `program.origins.s` | 同じMIRから生成したASM。HIR出自とMIR→LIR対応を注釈として保持 |

## SSAを選んだ場合

`--ssa`を付けると同じ非最適化MIRからSSAを構築し、次の5ファイルを追加します。元の4成果物は指定なしとバイト単位で同じです。

| 追加ファイル | 内容 |
| --- | --- |
| `program.ssa.txt` | `emit-mir --ssa`と同じ観測テキスト。元MIRの全文とSSAを別区分で保持 |
| `program.ssa-map.txt` | `Cerune SSA mapping v0.1`。関数・引数・値／slot・block・命令・terminator・辺の受渡し・未到達保持の対応 |
| `program.ssa-lowered.mir.txt` | SSAから専用Temporary・並列copyへ戻したMIR |
| `program.ssa-lowered-map.txt` | SSA→MIRの値・block・辺上のcopy・関数引数・未到達保持の対応 |
| `program.ssa.origins.s` | 変換後MIRを入力とする、注釈付きNative ASM |

対応の値番号は関数内、命令indexはblock内で解釈します。then／elseが同じ行き先でも辺を別に記録し、合流先の値と元局所値を示します。元命令IDと出自は元MIRのsnapshotへ戻る参照です。対応表は意味保存の証明やload形式ではありません。

`--ssa` だけを指定すると `manifest.json` は `cerune-observation-v3` になります。v2 で保存した SSA に加え、MIR への変換と Native の生成も追えます。

| v3の追加項目 | 内容 |
| --- | --- |
| `transformations` | 0からの順序、`kind=representation`、版付きpass名、`options={}`。`scalar-ssa-v1`: `mir`→`ssa`／`ssa_mapping`、`ssa-lower-v1`: `ssa`→`ssa_lowered_mir`／`ssa_lowering_mapping`のartifact key |
| `artifact_inputs` | 各生成物の入力。基準の`assembly`は`mir`、追加の`ssa_assembly`は`ssa_lowered_mir`から生成 |
| `artifacts`の追加key | `ssa`・`ssa_mapping`・`ssa_lowered_mir`・`ssa_lowering_mapping`・`ssa_assembly`と上記ファイルの相対パス |

`--ssa` だけを選ぶと `optimization_passes` は空で、`executed` は `false` です。元の MIR と SSA 経由の MIR から作ったアセンブリを比較できます。

## 生成と保存

コンパイラは入口と import 先を一度読み込み、同じ HIR と MIR を各変換に渡します。結果を再現するときは、コンパイラの版、入力パスの表記とソース本文、生成先、上限値、変換の指定をそろえます。

出力先には、既存の親ディレクトリの下に新しい名前を指定します。既存のファイル、ディレクトリ、シンボリックリンクを指定するとエラーになります。保存の最後に `manifest.json` を書きます。書き込みに失敗すると、今回作成したファイルを片付けます。強制終了や削除失敗でディレクトリだけが残った場合は、新しい名前でやり直します。

`observe` は外部ツールの起動、リンク、プログラムの実行を伴わずに生成過程を記録します。実行ファイルを作る場合は [`build native`](native-build.ja.md)、実行中の入出力を比較する場合は [#104](https://github.com/Cerune-Lang/Cerune/issues/104) を参照してください。

## LIR と最適化の記録

`--lir`を明示するとv4形式で`program.lir.txt`を追加します。`--ssa --lir`では`program.ssa.lir.txt`も追加し、合計12ファイルです（SSAなしは6ファイル）。それぞれのLIRとASMは同じModuleから生成します。manifestの`mir-lir-v1`と`artifact_inputs`にMIR→LIR→ASMを記録します。指定なしのv1と`--ssa`のみのv3は維持します。[形式と検証範囲](lir-observation.ja.md)を参照してください。

`--ssa --pass ssa-const-fold-v1` を指定すると v5 で[定数畳み込みの前後と置換の根拠](ssa-constant-folding.ja.md)を記録します。SSA と復元した MIR、対応表、ASM、置換記録の7件を追加し、`--lir` があれば置換後の LIR も保存します。

`--ssa --pass ssa-copy-elim-v1` は v6 で[整数と真偽値のコピー除去](ssa-copy-elimination.ja.md)を記録します。`program.copies.json` の `value_map` で元の値番号を引き、`program.coalesced.ssa.txt` の参照先を確認できます。

v7 では [合流点を通る定数伝播と分岐の簡約](ssa-sccp.ja.md)を記録します。`--ssa --pass ssa-sccp-v1` を付けると、`program.sccp.json` の `decisions` から元の条件式と真偽を確認できます。

v8 は[ループの前に移せる計算](ssa-licm.ja.md)を記録します。`--ssa --pass ssa-licm-v1` で `program.licm.json` を開き、`moves` から各命令の元の位置と移動先を確認できます。

v9 は [レジスタの再利用](native-encoder.ja.md) を記録します。`--reuse-registers` を選ぶと、比較に使う LIR と元の ASM を残し、`reused_assembly` と `register_record` を追加します。

## オブジェクトから命令とソースをたどる

`--object` は `--lir` の保存内容に次の 4 件を加えます。`--emit` を省いた場合は `cerune-observation-v10` を使います。表のキーを `artifacts` で引くと、ファイル名が分かります。

| キー | ファイル | 調べられること |
| --- | --- | --- |
| `machine` | `program.machine.txt` | 選択した命令、ラベル、定数とその並び |
| `object` | `program.o` | 出所を示すシンボルを含むオブジェクト。Linux は ELF、Windows は COFF |
| `object_map` | `program.object-map.txt` | 命令やシンボルのセクション内の位置と参照先 |
| `origins` | `program.origins.json` | 出所の番号とソース位置、MIR・LIR の対応 |

```sh
cerune observe examples/ir_stages/lir_layout.ceru --ssa --object --target x86_64-unknown-linux-gnu -o target/observe-object
```

この例では、元のアセンブリを残して SSA 経由の命令をオブジェクトにします。`artifact_inputs.machine` は `ssa_lir`、同じ命令から作ったアセンブリを示す `object_assembly` は `ssa_assembly` です。`artifact_inputs` で `object`、`object_map`、`origins` を引くと、いずれも `machine` を指します。[位置表と出所の読み方](native-build.ja.md)に沿って、命令から元の式までたどれます。

`--ssa --pass <name>` を指定すると変換後の LIR を使います。`--reuse-registers` を併用すると `object_assembly` は `reused_assembly` になります。比較用の変換前の記録も残り、`program.o` は最後に選んだ命令から 1 件だけ作ります。同じ入力・生成先・上限・変換指定で `emit-obj --annotate-origins` を実行したときとバイト単位で一致します。

## 同じソースから複数の出力を比べる

条件分岐がバイトコード、LLVM IR、アセンブリでどう表されるかを比べてみましょう。

```sh
cerune observe examples/ir_stages/control_flow.ceru --ssa --emit bytecode --emit llvm --emit asm --target x86_64-unknown-linux-gnu -o target/observe-flow
```

`--emit` を一つでも指定すると、`manifest.json` は `cerune-observation-v11` になります。省略すると従来の形式とファイルが保たれます。`emissions` は選んだ名前を表の順で一度ずつ記録します。表のキーで `artifacts` を引くとファイル名が、`artifact_inputs` を引くと生成に使った入力が分かります。

| `--emit` | キー | ファイル | 入力 |
| --- | --- | --- | --- |
| `bytecode` | `bytecode` | `program.cebc` | `hir` |
| `bytecode` | `bytecode_map` | `program.bytecode-map.json` | `bytecode` |
| `c` | `c` | `program.c` | `hir` |
| `llvm` | `llvm` | `program.ll` | `hir` |
| `llvm` | `llvm_origins` | `program.origins.ll` | `hir` |
| `qbe` | `qbe` | `program.qbe.ssa` | `hir` |
| `wat` | `wat` | `program.wat` | `hir` |
| `asm` | `plain_assembly` | `program.s` | 最後に選んだ注釈付きアセンブリと同じ入力 |
| `obj` | `object` | `program.o` | `asm` と同じ入力 |
| `obj-origins` | `object` | `program.o` | `asm` と同じ入力 |

セクションやシンボルを調べるときは、`--emit obj` で通常の `emit-obj` と同じファイルを追加できます。ソース位置を示すシンボルも必要なら `--emit obj-origins` を選びます。これは `emit-obj --annotate-origins` と同じ内容です。命令ごとの位置表まで保存する場合は上記の `--object` を使います。どれも `program.o` を作るため、一度に選べるのは一つです。

たとえば `--ssa --emit obj-origins` では `artifact_inputs.object` が `ssa_lowered_mir` を指します。ここに `--lir` を加えると、さらに一段先の `ssa_lir` をたどれます。`object_assembly` は同じ命令から作った一覧のキーです。出所付きなら `ssa_assembly`、`--ssa --emit obj --emit asm` なら `plain_assembly` です。`--emit obj` で `--emit asm` を省くと対応する一覧がないため、このキーも省きます。どの指定でも基本の記録にはソース全文と注釈付きアセンブリが含まれます。

`program.cebc` は `emit-bytecode` の命令一覧です。`program.s` は注釈なしの `emit-asm` と同じです。`--ssa`、`--pass`、`--reuse-registers` の選択を反映します。HIR から直接生成する出力には変換前の HIR を使います。LLVM IR は `emit-llvm` と、出所を示す `--annotate-origins` を付けた版の両方を保存します。

`--target` は Native・C・LLVM・QBE に適用します。WAT とバイトコードは両方の生成先で共通です。どの組み合わせでも Native の生成を含むため、生成先の指定が必要で、実行器専用の非同期タスクや FFI 呼出しはエラーになります。選んだ出力の生成に失敗すると標準エラーに理由を示し、保存全体を取り消します。

個別の `emit-*` と比較するときは `--with-trace` を省き、ヒープと呼出し深さの上限をそろえます。`emit-bytecode` では `--call-depth-limit` を省きます。v11 にはプログラム引数の既定の上限も記録します。`argument_count_limit` は 4096 件、`argument_byte_limit` は UTF-8 で合計 1048576 バイトです。

異なる環境で比べるときは、まず `sources.json` のファイル番号と本文を照合します。相対パスで読み込んだファイルの `files[].name` には、その環境の絶対パスが入ることがあります。フォルダーの共有前にパスと本文を確認してください。

### バイトコードの分岐から条件式を探す

`program.bytecode-map.json` の `schema` は `cerune-bytecode-map-v1` です。`instructions` は各関数の命令、続いてトップレベルの命令を、コンパイラが補った命令も含めて並べます。`function` は 0 から始まる関数番号で、トップレベルでは `null` です。`pc` は関数ごとに 0 から始まり、トップレベルでも 0 に戻ります。

上の例では `function` が `null` の命令を調べます。`if` の分岐命令には `if_condition` に条件式のノード番号があり、ほかの命令では `null` です。`source.node` は命令の元になったノードを示します。`source.file` で `sources.json` の SourceId を引き、本文の `source.start` から `source.end` の直前までを UTF-8 バイト単位で読むと元の記述を確認できます。ソース位置を持たない命令は `source` が `null` です。

## 確認

[IR の各段階を試す例](../../examples/ir_stages/README.md)を使い、対応する個別コマンドの出力とバイト単位で比較します。バイトコードの対応表は命令番号とソース位置を照合します。両方の生成先、複数ファイル、文字列のバイト列、ヒープ上限、再現性、入力エラー、出力先の衝突を確認します。実行すると異常停止する例でも、観測時は生成までで終わることを確かめます。
