# LIR の命令と出典を確認する

[English](lir-observation.en.md)

Native の生成で使う x86-64 LIR を、テキストで表示・保存できます。各命令がどの式から生成されたかを調べ、アセンブリやオブジェクトファイルの生成前に命令と出典を検査できます。[#123](https://github.com/Cerune-Lang/Cerune/issues/123)

## 実装した範囲

同じ `Module` を表示とコード生成に使います。通常の MIR と SSA を経た MIR が生成する命令は、それぞれ保存して比較できます。

| 操作 | 入力と結果 |
| --- | --- |
| `emit-lir <file> --target <triple> [-o <file>]` | HIR→MIR→LIRの観測テキスト |
| `emit-lir <file> --ssa --target <triple>` | HIR→元MIR→SSA→copy付きMIR→LIRの観測テキスト |
| `observe <file> --lir --target <triple> -o <new-directory>` | 既存のbundleに基準LIRを追加。schemaはv4 |
| `observe <file> --ssa --lir --target <triple> -o <new-directory>` | 基準LIRとSSA経由LIRを両方追加。schemaはv4 |
| `observe <file> --object --target <triple> -o <new-directory>` | LIR と命令、オブジェクト、位置表、出所を[一緒に保存](observation-bundle.ja.md)（v10） |
| `x86_64::lir::validate(&module)` | 命令の並び、参照先、出典を検査 |
| `x86_64::lir::emit(&module)` | 検証後に観測テキストを生成 |
| `emit_asm_from_lir`／`emit_object_from_lir` | 検証後、同じModuleからASM／自前Objectを生成 |

targetはWindows/Linuxのx86-64 tripleを明示します。ホストOSから補いません。既存のheap予算オプションを使えます。LIR変換自体も末尾で検証します。低水準API `x86_64::emit` も検証し、`Result<String, Diagnostic>`を返します。以前のString戻り値からの変更です。

観測テキストの見出しは`cerune-lir-observation-v1`です。target、heap予算、runtime利用、UTF-8バイト数付き文字列、浮動小数点定数のbit値、関数ID・名前・frameサイズ、命令番号・operand、SourceId/NodeId/Span、MIR block・命令・派生理由を含みます。命令・operand・出典は内部Rust型のDebug表記です。時刻や外部環境には依存せず、同じコンパイラ・同じsnapshotで決定的です。安定したserialization、load形式、配布Imageではなく、内部型の変更に伴い表示は変わり得ます。

名前解決済みの型宣言はMIRから保持します。型ID・フィールドID・型名・フィールド型・enumの宣言順に加え、各フィールドのslot番号と基準位置から負方向へのバイト変位を表示します。型の意味やenumタグをLIRで作り直しません。

子プロセスは`ProcessRun`として、評価済み要求と結果全体のstack位置、要求型ID・結果型ID、出自を保持します。基準MIRとSSA経由のMIRから観測できます。[NativeのASM・自前Object](subprocess-native.ja.md)にも変換できます。型・格納位置を検査し、元の操作の出自を要求と診断へ渡します。

命令番号は関数内の順番です。ASMの`cerune-mir`注釈のLIR番号と一致します。一つのLIR命令が複数のASM命令へ展開される場合があります。MIRに対応しないABI準備等は`mir: None`、ソースに直接対応しない操作は`Synthetic`です。幅0の値には、機械バイトを作らない`ObserveOnly`を残します。

## 検証することと限界

検証は破損した内部snapshotを早期に見つけるためのものです。

| 対象 | 検証 |
| --- | --- |
| 出典 | 命令と2種類の出典配列の長さ、MIR出典から得たソース出典との一致 |
| `i64` の演算 | 桁あふれ検査と除算の準備が正しい順序で並び、演算と同じソース・MIR 命令を指すこと |
| 関数・分岐 | 関数IDとindex、呼出先、block labelの重複と参照、展開用label IDの重複 |
| 型 | 型・フィールドIDとindex、参照先、enum名の重複、インライン型の循環、slot数のoverflow |
| 子プロセス | 要求・結果の全slotの範囲と非重複、型ID、ソース出自、文字列・配列runtimeの設定 |
| 定数 | 文字列index、f32/f64の種類別IDと重複 |
| frame | 16byte整列、signed 32-bit変位の範囲、負方向の8byte slot配置 |
| stack operand | 単一slot／集約値／固定配列の範囲、サイズ計算のoverflow、呼出引数領域との重なり |
| ABI | target別の受取register番号、stack引数の整列・shadow space・変位範囲 |
| runtime | 文字列・配列・writeに必要な設定、writeの種類、SysV出力命令のtarget |

値の初期化、pointer先の有効性、所有の寿命、呼出先との型・引数数の完全一致、元MIRに対する出典IDの存在、ASM展開・encoder・実ABIの意味の正しさは保証しません。元MIRやソース本文はLIRに重複保存しないため、出典の実在やUTF-8範囲の照合にはbundleの他段階も必要です。未信頼入力を安全に実行するloaderとしては使いません。

## 整数の計算と停止位置

`n = n + 1;` の右辺が桁あふれしたとき、どの式で止まったかは演算と検査の両方からたどれます。[LIR の検査](../../src/codegen/x86_64/lir.rs)では、次の各行の命令が連続し、出典が一致することを確かめます。

```text
加算・減算・乗算   I64Binary(Add / Subtract / Multiply) → TrapIfOverflow
符号反転           NegI64 → TrapIfOverflow
除算               TrapIfInvalidI64Division → SignExtendRax → DivideRaxByRcx
```

加算の直後に別の計算を挟むと、検査が読むフラグが変わることがあります。除算ではゼロ除算と最小値を −1 で割る場合を先に検査します。[回帰試験](../../tests/lir_observation.rs)は検査の欠落、順序の誤り、出典のずれを調べます。[Lean の証明](../../experiments/lean/CheckedI64.lean)は上表の 5 演算を扱います。任意の 64 ビット入力について値と停止条件を照合し、除算では 2 種類の停止理由も検査します。

## 浮動小数点の定数を探す

`LoadF32Constant(7)` は `f32` の定数 7 を読みます。同じ番号の `f64` を登録しても、`f32` が欠けていると `missing f32 constant` で検査が止まります。[試験](../../tests/lir_observation.rs)では定数の順番を入れ替え、関数内とトップレベルの両方から読みます。

```text
定数を登録        幅と番号で重複を検査        命令を検査
 f32 #7    ──→        (32, 7)     ←── LoadF32Constant(7)
 f64 #7    ──→        (64, 7)     ←── LoadF64Constant(7)
```

各命令で定数を先頭から探すと、定数と読取りの数が倍になるたびに比較回数がおよそ 4 倍になります。重複検査で作った一覧をすべての関数で使うと、各命令は幅と番号の組を 1 回検索すれば済みます。

### 計測例

`weights: [f64; N] = [0.25, 1.25, …];` に `i + 0.25` の値を 0 番から N−1 番まで並べ、最後の要素を表示するソースを用意しました。Windows x64（Ryzen 9 5950X、Rust 1.98.0）の Release ビルドで、`cerune emit-lir weights.ceru --target x86_64-pc-windows-msvc` の起動からファイルへリダイレクトした出力の完了までを測りました。毎回起動順を交替し、各版で準備 3 回に続く 10 回の中央値を使います。

| 定数の個数 | [8bed9a53](https://github.com/Cerune-Lang/Cerune/commit/8bed9a53834e8ee5c5c79f8f0d0813dc5e9d7110) | 一覧を再利用 |
| ---: | ---: | ---: |
| 32 | 17.70 ms | 18.20 ms |
| 2,048 | 45.02 ms | 41.24 ms |
| 8,192 | 179.56 ms | 129.37 ms |

出力は毎回 SHA-256 で照合しました。32 個では起動ごとのばらつきの方が大きく、短縮を確認できたのは定数の多い入力です。

## 比較例

[7引数と構造体戻り値](../../examples/ir_stages/lir_layout.ceru)は`6`、`22`、`LIR → ASM`を出力します。次の操作で引数のregister/stack配置、集約戻り値の保存先、元のソース位置を追えます。

```sh
cargo run --quiet -- run examples/ir_stages/lir_layout.ceru
cargo run --quiet -- emit-lir examples/ir_stages/lir_layout.ceru --target x86_64-pc-windows-msvc
cargo run --quiet -- emit-lir examples/ir_stages/lir_layout.ceru --target x86_64-unknown-linux-gnu
cargo run --quiet -- observe examples/ir_stages/lir_layout.ceru --ssa --lir --target x86_64-unknown-linux-gnu -o target/lir-observation
```

7個の整数引数のうち、Windowsでは5個目から、SysVでは7個目からstackに置きます。集約戻り値のポインタはCerune内部規約でRAXへ渡します。C向け公開ABIを宣言する例ではありません。

全実行exampleについて両target・基準／SSA経由の構造検証と決定性、同じLIRからのASM一致をテストします。破損例の拒否、既存bundleの内容維持、CLIとの一致も検証します。実行比較は[Native MIRテスト](../../tests/native_mir.rs)と[SSA Nativeテスト](../../tests/ssa_native.rs)で、出力・意図した停止・停止前出力・出典を確認します。Windows/Linuxそれぞれの実行は各OSのテストで扱います。

## LIR直接実行器の採否

**現段階では保留します。観測・検証が揃ったので、言語機能へ戻ります。**

LIRを直接実行するには、RAX/RCX等とXMMの値、stack frame、pointerとメモリ、内部呼出ABI、runtime補助操作を独立にモデル化する必要があります。MIR実行器へ戻して動かすだけではLIRを検証したことになりません。現在のLIRは検査・配列・文字列等の擬似命令も含み、prologueや補助runtimeの詳細はASM emitterで展開します。LIR Executorが一致しても、ASM展開、自前encoder、Object relocation、外部リンカ、OS上の実ABIの正しさまでは確認できません。

独立実行には、実機なしでのtarget別比較やMIR→LIRの差分局所化という利点があります。ただし現在はMIR/SSAの独立実行とNative実行比較があり、追加モデルの保守費用に対する具体的な検証不足がまだありません。今後、LIR特有の不具合を既存比較で局所化できない場合、または機械命令へ近づけた表現を設計する際に再検討します。

型付きmachine IR、汎用emulator、JIT、自前linkerは別件です。LIR Executorや最適化の完成を`array_repeat`・標準入出力・build/releaseの前提にはしません。
