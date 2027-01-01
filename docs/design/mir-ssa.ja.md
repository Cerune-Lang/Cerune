# MIRのSSA変換

[English](mir-ssa.en.md) · [IR段階](ir-stages.ja.md) · [Issue #94](https://github.com/Cerune-Lang/Cerune/issues/94)

## 状態と判断

SSA では、値番号ごとに定義が一つあります。たとえば `mut` で宣言した変数に再代入すると、新しい値番号が付きます。分岐の合流点では、実行時に通った辺からブロック引数へ値を渡します。

Cerune は元の MIR を保持したまま SSA に変換します。`--ssa` を選ぶと、SSA の表示、直接実行、MIR に戻してからのネイティブコード生成、変換記録の保存ができます。[ssa_values.ceru](../../examples/ir_stages/ssa_values.ceru) などの例で、HIR、元の MIR、SSA、VM の実行結果を比較しています。

| 決めること | 方針 | 理由 |
| --- | --- | --- |
| 変換の選択 | MIR から SSA を作り、指定した場合に最適化を適用 | 各変換の前後を比べられる |
| 合流値 | 型付きブロック引数と辺の実引数 | 条件分岐、短絡評価、ループでどの値を受け取るか追える |
| 値番号を付ける対象 | 真偽値、全整数型、`f32`、`f64` の局所変数と一時値 | 代入ごとに値を追える |
| その他の値 | 型付きの記憶場所（スロット）を使う | 文字列、配列、名前付きの型で元の所有権と寿命を保てる |
| 実行の比較 | 元の MIR と SSA をそれぞれの実行器で評価 | 命令や辺の変換が結果に与える影響を調べられる |
| ネイティブコード生成 | 検証後に SSA を MIR に戻し、既存の LIR に変換 | 辺で値を渡すために追加した命令を確認できる |

この方式を **スカラー SSA** と呼びます。配列は要素をまとめてスロットで扱い、ヒープの状態は実行器が管理します。スロットを使うことは、出力の冒頭と局所変数の一覧で確認できます。

合流値の表し方は、[MLIR のブロック引数](https://mlir.llvm.org/docs/LangRef/#blocks)や [LLVM の phi 命令](https://llvm.org/docs/LangRef.html#phi-instruction)と比べられます。Cerune はこの変換を Rust で実装しています。

## 既存実装との対応

最初の SSA 変換では、次のように MIR の命令と値を引き継ぎます。

| 現在の実装 | SSAでの扱い |
| --- | --- |
| [mir/mod.rs](../../src/mir/mod.rs)の`Assign`と空pathの`Store` | 昇格対象への書込みごとに新しいValueIdを定義。再代入も明示copyとして残す |
| `Operation::Copy` | 値を読む命令として残す。所有権を扱う複製や参照の保持は専用の命令で表す |
| `Store`の非空path、`CheckIndex` | 残存slotとSSA化した添字を使い、元の検査・右辺評価・更新順を維持 |
| `Call`、checked演算、確保、retain／release、出力 | 同じblock・同じ順序に残し、型・所有区分・停止出自を維持 |
| [validate.rs](../../src/mir/validate.rs) | 元MIRの型・確実な初期化・先行する添字検査を確認してから変換 |
| [mir_executor.rs](../../src/mir_executor.rs) | 数値・heap等の意味実装を共有できる範囲で整理。制御・値参照はSSA側が評価 |
| [text.rs](../../src/mir/text.rs)、[観測bundle](observation-bundle.ja.md) | 元MIRの形式を維持し、SSA snapshotと変換対応を別に追加 |

`Assign`の右辺を評価してから新しい定義を登録します。`x = x + 1`の右辺は古いxを参照します。関数引数は入口の定義となり、所有区分を引き継ぎます。残存slotの引数準備に隠れた所有コピーを加えません。

SSA の値番号は、プログラム中の定義を指します。ループで同じ命令を繰り返すと、同じ値番号にその回の計算結果が入ります。

## 表現と変換

[`mir::ssa::Program`](../../src/mir/ssa/mod.rs) は、元の MIR の複製と、SSA の関数、値、ブロックを保持します。MIR と SSA は `mir::Operation<R>` と `mir::InstructionKind<R>` を共有します。MIR の `R` は局所変数の番号 `LocalId` です。SSA では `Operand::Value` が値番号を、`Operand::Slot` がスロットを指します。

Rust からは次の関数を使えます。

| 関数 | 処理と戻り値 |
| --- | --- |
| `mir::ssa::construct(&mir)` | 元の MIR を検証し、`scalar-ssa-v1` で変換した SSA を検証して返す |
| `mir::ssa::validate(&ssa)` | 元の MIR と SSA の定義、参照、型、辺、スロット、元の命令との対応を検査する |
| `mir::ssa::mapping::emit(&ssa)` | 元の MIR と SSA の対応表をテキストで返す。`merge-of` は、辺から渡した値がどの局所変数の値かを示す |
| `mir::ssa::text::emit(&ssa)` | 検証後、観察用の `Cerune scalar SSA v0.1` を `Result<String, mir::Error>` で返す |
| `ssa_executor::run(&ssa)` | プログラムを検証して一度実行し、標準出力を `Result<String, ExecutionError>` で返す |
| `ssa_executor::prepare(&ssa)` | 検証に成功すると、同じプログラムを繰り返し実行できる `PreparedProgram` を返す |
| `mir::ssa::lower(&ssa)` | 辺で渡す値を並列コピーに展開し、MIR と対応表を `Lowered { program, mapping }` で返す |

[検証器](../../src/mir/ssa/validate.rs)は、元の MIR を検証した後、到達可能なブロックと未到達の記録を照合し、各値の定義が使用箇所に先立つことを確認します。型、初期化、添字の検査には、SSA の値番号を一時変数に置き換えた検査用の MIR を使います。ブロック入口で引数を受け取るたびに、その値に関する前回の添字検査の結果を無効にします。

[最初の変換](../../src/mir/ssa/construct.rs)は次の順に進みます。

1. MIR を検証し、関数の入口から到達できるブロックを調べます。条件が定数でも両方の辺をたどります。
2. 値番号を付ける局所変数とスロットを決め、書き込みと読み取りの位置を調べます。
3. 入口から使用箇所までの全経路が同じ定義を通るとき、その定義は使用箇所を「支配する」といいます。異なる定義が合流し、次の代入より先に値を読む可能性がある場所にブロック引数を置きます。引数も新たな定義として、ループの戻り辺を含め、引数の追加が終わるまで調べます。
4. 支配関係を表す木に沿って各定義に値番号を付け、辺に実引数を加えます。引数、局所変数、ブロックを決まった順番で処理し、ブロック内の命令順を保ちます。
5. 生成した SSA を検証します。[変換テスト](../../tests/ssa_construction.rs)では、各読み取りが参照する定義と、元の命令、辺、ソース位置の対応も調べます。

この段階では元の計算とコピーを残し、各辺が同じ値を渡す場合も合流点の引数を保ちます。

### SSA直接実行

[SSA 実行器](../../src/ssa_executor.rs)は SSA の命令を読み、分岐先と呼び出す関数を選びます。元の MIR からは、型、関数の引数と戻り値、スロットの型、ヒープの上限、ソース位置を参照します。数値、文字列、配列、所有権を扱う[個々の演算](../../src/mir_executor/semantics.rs)は MIR 実行器と共通です。

`ssa_executor::run(&ssa)` と CLI の `run-mir <file> --ssa` は、毎回プログラム全体を検証してから実行します。検証に失敗すると、プログラムが最初の入出力を行う前にエラーが返ります。

Rust から同じプログラムを繰り返し実行する場合は、`ssa_executor::prepare` で一度検証します。次の例では、定数畳み込みを適用した SSA を 2 回実行し、毎回 1 行分の出力を受け取ります。

```rust
use cerune_lang::{compile_to_ir, mir, mir::ssa, ssa_executor};

fn main() {
    let hir = compile_to_ir("print(20 + 22);").unwrap();
    let mir = mir::lower(&hir).unwrap();
    let input = ssa::construct(&mir).unwrap();
    let optimized = ssa::Pass::ConstFold.apply(&input).unwrap();
    let prepared = ssa_executor::prepare(optimized.program()).unwrap();
    for _ in 0..2 {
        assert_eq!(prepared.run().unwrap(), "42\n");
    }
}
```

`PreparedProgram` は検証した `ssa::Program` を共有参照で保持します。Rust は最後にこの参照を使うまで、プログラムへの書き込みを制限します。プログラムを変更したら、変更後の内容で再び `prepare` を呼びます。

実行時エラーで停止した後も、次の実行は新しいヒープと呼び出しフレームを使って入口から始まります。フレームには実行中のブロック、次の命令、値、スロット、戻り先を記録します。正常終了時には所有する領域をすべて解放できたか調べます。`prepared.run_with_call_limit(limit)` では[関数の呼び出し深さ](recursion.ja.md)に上限を指定できます。

`prepared.run_with_resources(input, output, resources, options)` には、実行ごとに接続先と設定を渡します。記録を有効にすると、実行ごとに指定した件数まで記録を取ります。ファイルに書き込んだ内容は実行後も残ります。同じ入力接続を再利用すると、前回の続きから読みます。同じ行をもう一度読むには、その行から始まる入力を用意します。

停止したときは `ExecutionError` から次の情報を取得できます。

| メソッド | 調べられること |
| --- | --- |
| `kind()` | 検証エラー、入出力の失敗、呼び出し上限、実行時エラー、内部の不整合（`InvalidMir`）など |
| `origin()` / `runtime_failure()` | 停止した操作のソース位置と、該当する場合は停止コード、`NodeId`、`SourceId`、`Span` |
| `location()` | 実行中の関数と SSA ブロックの番号、対応する元の MIR ブロックと命令の番号 |
| `output()` | `run` など文字列を返す実行で停止前に集めた出力。`run_with_resources` は指定した出力先へ直接書き込む |

### 未到達block

関数の入口から到達できるブロックを SSA に変換します。未到達のブロックは、初期化済みの値が確定している範囲が異なるため、命令、辺、ソース位置を元の MIR に保持します。対応表の `reason=unreachable` から元のブロックをたどれます。検証器は、実行可能な各辺が SSA のブロックを指していることを確かめます。

[条件付き定数伝播（SCCP）](ssa-sccp.ja.md)で通る分岐が確定すると、新たに到達できなくなったブロックも未到達の一覧に加わります。SCCP 後に MIR に戻すときは、この一覧の各ブロックに元の番号を残し、命令列を空にして末尾に `Unreachable` を置きます。

### 辺の実引数

`jump join(a, b)`は、その辺を出る時点のaとbを**両方読んでから**、次のblockの引数へ同時に束縛します。辺の引数は既存の値番号だけで、式・call・slot読取りを埋め込みません。branchは選んだ辺だけを渡ります。then/elseが同じblockを指しても、辺の識別と実引数を区別します。

loopの`jump head(right, left)`を逐次代入すると、入替え前の値を失うことがあります。SSAを非SSAへ戻す場合は一時値を使って並列copyを実現します。SSAの定義とblock引数の保存先にはMIRのTemporaryを割り当てます。複数回書くblock引数をBindingの初期化と偽らず、元の束縛名は対応情報に残します。分岐元に複数の行き先があるときのcopyは、選んだ辺専用の補助blockへ置きます。そこで出力・確保・retain／releaseを追加しません。

### SSA→MIRとNative

[lower.rs](../../src/mir/ssa/lower.rs)はSSAを検証後、値ごとのTemporaryと辺の並列copyへ変換し、生成MIRも通常の検証器で検査します。元MIRの本体を実行用に選び直す処理ではありません。変換前のsnapshotは変更しません。

| 対象 | 変換と観測 |
| --- | --- |
| SSA値・block引数 | 値ごとに専用Temporaryを割り当て、元LocalIdとの対応を記録 |
| 関数引数 | signatureのBindingを保持し、追加の入口blockでSSA Temporaryへcopy。所有操作は増やさない |
| 実引数のある辺 | 辺ごとの補助blockで全入力を一時保存してから全出力を書き、元の行き先へjump |
| 元命令・停止位置 | 元InstructionIdとSourceOriginを維持。追加copyは`ssa-edge-copy`／`ssa-parameter-copy`として区別 |
| 未到達ブロック | 元の番号を保ち、通常は元の命令を復元する。SCCP 後は `Unreachable` で終える |
| Native | `Lowered.program`を既存MIR→LIR→ASM／Objectへ渡す |

引数なしの辺には補助blockを作りません。引数付きの辺はjumpでもbranchでも同じ並列copy規則を使い、同じ行き先のthen／elseも別blockです。局所領域の再利用やcopy削除はせず、stack使用量・命令数が基準経路より増える場合があります。文字列・配列のメモリ上限と所有操作は変わりません。

対応テキストは`Cerune SSA lowering mapping v0.1`、変換名は`ssa-lower-v1`です。SSA値からMIR局所値、SSA blockから元番号を保持したMIR block、辺から補助block・read/write命令、引数から入口copyを辿れます。その先は既存のMIR→LIR注釈とObjectシンボルに接続します。

## 比較用の表現

[ssa_values.ceru](../../examples/ir_stages/ssa_values.ceru)は、ifで選んだ値にloopで0と2を加え、別のloopで二つの値を3回入れ替えます。IR・非SSA MIR・SSA・VMでの期待出力は`14\n16\n20\n10\n`です。

次は合流の**説明用の略記であり、現在の生成物や確定したテキスト文法ではありません**。literalやcopy等の命令と出自注釈を省略しています。実際のSSA生成時は元の操作を残します。

```text
非SSA:
  then: total = checked_add(total, 2); jump join
  else: total = checked_add(total, 4); jump join
  join: ... use total ...

SSA案:
  then: v_then = checked_add(v_seed, 2); jump join(v_then)
  else: v_else = checked_add(v_seed, 4); jump join(v_else)
  join(v_total: u8): ... use v_total ...

loopの戻り辺:
  head(v_left: u8, v_right: u8, v_index: u8):
    ...
    jump head(v_right, v_left, v_next_index)
```

[Rust API例](../../experiments/ssa/README.md)は、引数なしなら手作りSSAを表示し、ソースを指定すると実際のMIRから自動変換します。どちらも`original-mir`と`ssa`を別区分で表示します。`--run source.ceru`を明示するとSSAを直接実行します。

```sh
cargo run --quiet --example ssa_model -- examples/ir_stages/ssa_values.ceru
cargo run --quiet --example ssa_model -- examples/ir_stages/owned_values.ceru
cargo run --quiet --example ssa_model -- --run examples/ir_stages/ssa_values.ceru
```

現在の`ssa_values`では、ifの両辺が`bb3(v13)`へ値を渡し、loop条件`bb4(v16, v17)`にtotalとindex、更新`bb7(v25)`にその回のtotalを渡します。`mir-iN`と`original-local`で元MIRへ戻れます。番号はこのソースと変換版での観測例であり、将来の版で同じ番号を保証しません。

Ceruneソースに現在利用できるコマンドは次のとおりです。

```sh
cargo run --quiet -- run examples/ir_stages/ssa_values.ceru
cargo run --quiet -- run-mir examples/ir_stages/ssa_values.ceru
cargo run --quiet -- run-mir examples/ir_stages/ssa_values.ceru --ssa
cargo run --quiet -- run-vm examples/ir_stages/ssa_values.ceru
cargo run --quiet -- emit-mir examples/ir_stages/ssa_values.ceru -o target/ssa_values.mir.txt
cargo run --quiet -- emit-mir examples/ir_stages/ssa_values.ceru --ssa -o target/ssa_values.ssa.txt
cargo run --quiet -- observe examples/ir_stages/ssa_values.ceru --ssa --target x86_64-unknown-linux-gnu -o target/ssa-observation
```

## 検証器と意味保存

[SSA の検証器](../../src/mir/ssa/validate.rs)は次の項目を調べます。

| 検査 | 拒否する例 |
| --- | --- |
| 一意な定義・同一関数内の参照 | 同じValueIdの二重定義、別関数の値、未知の値 |
| 支配とblock内の順序 | 片方のbranch内だけの値を合流後に直接使う、同じblockの後ろの値を先に使う |
| 引数と辺 | 引数の個数・型の不一致、入口引数と関数signatureの不一致、存在しないblock |
| 初期化と残存slot | 未初期化slotの読取り、検査前の添字更新、所有区分の不一致 |
| 元の命令との対応 | 元の命令番号やソース位置と一致しない命令、最適化を再現した結果と異なる命令列 |
| 未到達区分 | 実行可能な辺が未変換記録へ入ること |

ブロック引数は、受け取るブロックの入口で定義されます。渡す値の使用箇所は、送り出すブロックの末尾の命令です。自己ループもこの順で検査します。スロットの型、初期化、添字には MIR と同じ規則を適用します。

最初の変換は元の演算順と停止位置を保ち、合流点で値を受け渡します。値番号やブロック番号は変わることがあります。元の演算と同じ結果になるかは、[実行比較](../../tests/ssa_executor.rs)や後述の Lean の例で調べます。ヒープの参照関係や寿命を含む変換全体の証明は今後の課題です。

比較する項目には、戻り値、出力バイト列、停止コード、停止位置、停止前の出力、評価順、短絡評価、コピー後の値の独立性があります。文字列と配列の上限、確保と解放の時点、浮動小数点の計算順、NaN、負のゼロも対象です。

## 観測・CLI・導入順

`emit-mir <file> --ssa` は元の MIR と SSA を表示します。`run-mir <file> --ssa` は元の MIR と同じヒープ上限、通常の診断、`runtime-v1` 診断に対応します。`emit-asm` と `emit-obj` に `--ssa` を付けると、SSA を MIR に戻してからコードを生成します。対応するコマンドに `--ssa` を 1 回指定し、最適化を試すときは `--pass` に次の名前を一つ指定します。

`observe` の[出力形式](observation-bundle.ja.md)は既定で v1 です。`--ssa` だけを追加すると v3 になります。v3 は元の MIR、SSA、復元した MIR、両段階の対応表、元の経路と SSA 経由のアセンブリを保存します。`manifest.json` から `scalar-ssa-v1` と `ssa-lower-v1` の順序、入力、出力、対応表をたどれます。`--pass` を加えると次の記録も保存します。

| `--pass` で選ぶ変換 | 形式とファイル | 確認できること |
| --- | --- | --- |
| [`ssa-const-fold-v1`](ssa-constant-folding.ja.md) | v5 `program.fold.json` | 同じブロック内で演算を置き換えた定数とその根拠 |
| [`ssa-copy-elim-v1`](ssa-copy-elimination.ja.md) | v6 `program.copies.json` | 除去した整数と真偽値のコピー命令、参照先の値番号 |
| [`ssa-sccp-v1`](ssa-sccp.ja.md) | v7 `program.sccp.json` | 定数に置き換えた値、選んだ分岐、削除した命令、変換前後のブロック番号 |
| [`ssa-licm-v1`](ssa-licm.ja.md) | v8 `program.licm.json` | ループの前に移した命令、移動元と移動先のブロック |

コピー除去、条件付き定数伝播（SCCP）、ループ外への移動（LICM）を適用した SSA を検証するときは、元の MIR から変換を再現し、関数ごとに結果を照合します。未最適化の SSA と定数畳み込み後の SSA では、元のブロックごとに命令数、命令番号の順序、ソース位置を確認します。

上の Rust の例では `optimized.record()` で変換記録を取得できます。定数畳み込みの置換の根拠まで照合するには、`Optimized::Folded` が保持する値の `verify(&input)` に変換前の SSA を渡します。[4 種類の変換を確認する例](../../experiments/timing/inventory_stages/check.rs)では、各変換の `verify` で命令列と記録を照合し、出力も比較しています。

次の表に各段階の確認方法をまとめます。

| 順序 | 作業 | 完了条件 |
| --- | --- | --- |
| 1（実装済み） | 値と辺の表現、検証、テキスト出力 | 手作りの分岐、ループ、並列に渡す引数、スロットを使い、定義、辺、初期化の誤りを検出 |
| 2（実装済み） | MIR→SSA・変換対応 | 直列・分岐／短絡・loop、残存slotを扱う。実行用example全件で元snapshot不変、操作・辺・出自・最新定義、未到達記録、決定性を検査 |
| 3（実装済み） | SSA直接評価・CLI・bundle | 基準例と既存MIR/runtime testsでHIR・MIR・SSA・VMを比較。heap予算・先行出力・停止出自も比較 |
| 4（実装済み） | SSA→MIR・Native | 並列copy・辺の補助blockを観測し、Windows/LinuxでASM・Objectの結果を照合 |
| 5（有限例を実装済み） | Lean対応 | 具体例のMIR→SSA→MIR対応を独立したSSA制御モデルで検査。詳細は以下 |
| 6（実装済み） | 4 種類の SSA 最適化 | 元の MIR、変換前後の SSA、各変換の記録を照合 |

## Leanによる有限例の検証

[証明実験](../../experiments/lean/README.md#ssaの検証)で、実際の元MIR・SSA・変換後MIRをそれぞれLeanの項へ写します。SSAの値・選択した辺・全read後の同時束縛は独立したモデルで評価し、単一演算と命令列の評価は既存MIRモデルと共有します。SSAモデルから元MIRの評価やloweringは呼びません。

証明で確認した項目を次の表に示します。

| 項目 | 検証内容 |
| --- | --- |
| 具体的な入力プログラム | 既存7例（increment、if・短絡、while、break／continue、入れ子、for、更新overflow）と合流・3回の入替え。さらに入替えのbackedgeをheader引数同士の直接交換にしたSSA API例 |
| 対応と完了 | 各例の全u8入力256通りで元MIR＝SSA＝変換後MIR。戻り値またはoverflowのNodeId／SourceId／Spanを比較。全例について明示上限内の完了も別に要求 |
| 評価上限 | 元MIR／SSAは64、変換後MIRは128のblock訪問。上限探索や一般の停止性の証明ではない。3経路ともfuel不足になる変更を完了扱いしない |
| 独立仕様 | 合流例は0–127で+3、128–253で+2、254–255はreturn加算で停止。入替え例は全入力で元の値。SSAの性質を対応定理で変換後MIRへ移送 |
| 誤変換の拒否 | 合流引数、loop更新、SSAの並列束縛、lowering後の並列copy、停止出自、fuel、利用者仕様を意図的に壊して証明失敗を検査 |
| 実行との照合 | Leanの3モデルの実行をHIR・元MIR・SSA・変換後MIR・VMと全入力で照合。証明と同一の生成定義を使用 |
| 観測資料 | ソース、HIR、元MIR、SSA、変換後MIR、両対応表、Lean定義・定理・実行出力・拒否例を別々に保存 |

証明は固定Lean 4.34.1のkernelで検査し、標準公理`propext`だけへの依存を完全一致で確認します。`sorry`・独自公理・`native_decide`は使いません。RustからLeanへのexporterと共有した演算モデルは監査・実行比較が必要な信頼部分です。

選択した純粋なu8関数だけが証明対象で、呼出側のprint、一般の関数呼出し、残存slot、他の数値型、heap、出力trace、Native、変換アルゴリズム全体は未証明です。未対応操作は省かず拒否します。既定の非SSA経路・観測bundle・最適化pass列は変更しません。実行比較、有限例の証明、一般の意味保存証明を区別します。
