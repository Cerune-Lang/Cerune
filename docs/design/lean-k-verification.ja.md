# Lean と K で短絡評価を確かめる

[English](lean-k-verification.en.md)

「右辺を計算すると桁あふれになる。左辺が偽なら、そのまま先に進めるか」。[choose](../../experiments/lean/branch.ceru) は、この問いを 1 つの関数で試せます。

```ceru
fn choose(value: u8) -> u8 {
    if value < 128 && value + 128 < 255 {
        return value + 1;
    } else {
        return value + 2;
    }
}
```

| 入力 | `&&` の右辺 | 結果 |
| --- | --- | --- |
| 0〜126 | 真 | `value + 1` を返す |
| 127 | `255 < 255` は偽 | 129 を返す |
| 128〜253 | 飛ばす | `value + 2` を返す。128 なら 130 |
| 254・255 | 飛ばす | `else` の `value + 2` で `integer-overflow` |

128 と 254 を対にすると評価順の誤りが見つかります。右辺を必ず計算するように K の規則を変えると、128 で `value + 128` が桁あふれします。254 では誤った規則でも停止理由が同じになるため、**どの加算で止まったか**まで照合します。

## 何を確かめたか

```text
branch.ceru → Cerune が名前と型を解決 → HIR
  ├─ Lean 用に HIR と変換後の MIR を書き出す → 仕様に合うことを証明
  ├─ K 用に HIR の関数本体を書き出す        → 規則を適用して分岐と結果を記録
  └─ Cerune で実行                         → 標準出力と trace-v1 を記録
```

| 検証 | 読み取れること |
| --- | --- |
| [Lean の定理](../../experiments/lean/BranchProperties.lean) | `branch_expected` は全入力 `x : Fin 256` について、HIR の評価結果が手書きの仕様に一致することを示します。`mir_branch_expected` は同じ結果まで MIR の評価が完了することを示します。桁あふれの位置も結果に含みます。 |
| [K の実行規則](../../experiments/k/choose.k) | `andThen` は左辺を先に評価し、偽なら右辺を捨てます。[照合プログラム](../../experiments/k/verify.py)は全 256 入力で K を実行し、戻り値または停止理由・位置を Lean の仕様関数と照合します。短絡を壊した規則で 128 の誤りも検出します。 |
| [Cerune の実行記録](../../tests/execution_output_cli/trace.rs) | HIR・MIR・SSA 経由の MIR・VM の出力と、分岐の選択、分岐・復帰・停止の位置を K と照合します。位置にはノード番号、ソース番号、バイト範囲を使います。生成 C・LLVM・QBE・WAT・Native（通常と SSA 経由）は、各ツールを有効にした回帰試験で HIR と照合します。 |

証明の対象は書き出した `choose` の関数本体です。呼出し側の `print` やコンパイラ全体の正しさは対象外です。停止前の出力は実行試験で確認します。SSA 変換前後の命令と結果を調べるには [SSA の証明テスト](../../tests/lean_ssa.rs)を参照してください。

再現手順は [Lean](../../experiments/lean/README.md) と [K・4 実行器の照合](../../experiments/k/README.md)にあります。

## Lean の elaboration に近い仕事を K ではどう書くか

Lean の [elaborator](https://lean-lang.org/doc/reference/latest/Notations-and-Macros/Elaborators/) は、構文と期待される型などから Lean の項を作ります。通常の `.lean` 出力にもこの処理が働きます。独自の `elab` が役立つ候補は、証明を書く人が Cerune の値や式を短く書きたい場面です。

K では `syntax` で項の書き方を決め、略記が必要なら [`macro`](https://kframework.org/k-distribution/k-tutorial/2_intermediate/01_macros/) で展開できます。`choose` の実験では[変換器](../../experiments/k/main.rs)が HIR から直接 `andThen` などの項を作り、`rule` が評価順を決めます。名前解決や型検査には両方とも Cerune の結果を使います。

例えば `value < 128` は `lt(argument, num(128))` になります。これが偽なら次の規則が働きます。`_` に対応する右辺は、矢印の右側に残らないため、加算に進みません。

```k
rule andThen(truth(false), _) => truth(false)
```

## 次に試す順序

1. **K で 1 回の呼出しを検証する。** 現在の 256 回の反復から 1 回分の規則を取り出し、[`claim` と `kprove`](https://kframework.org/k-distribution/k-tutorial/1_basic/22_proofs/) で、128〜253 は `else` を通って `x + 2` を返し、254・255 は同じ加算で止まることを調べます。右辺へ進む規則の適用も記録し、短絡を壊すと 128 で反例が得られるか確認します。時間切れや未証明の条件を記録し、終了性を主張する場合はその根拠を示します。
2. **Lean で値の書き方を試す。** [increment](../../experiments/lean/increment.ceru) の同じ定義に対し、通常の Lean と独自の `elab` で同じ性質を証明します。254 は 255、255 は加算で停止、入力値 256 は式の検査で拒否します。Lean 4.34.1 では `#eval (256 : Fin 256).val` が 0 になるため、`Fin` を作る前に `u8` の範囲を検査します。誤りの位置が分かりやすくなるか、証明が読みやすくなるかで採否を決めます。
3. **ループと最適化へ広げる。** [Lean の実験](lean-verification.ja.md)にある `advance` で、`continue` から更新式へ進む回数と桁あふれの位置を K でも追います。最適化の比較では変換前の命令を残し、観測の有無で出力・停止理由・位置が変わらないことを確認します。

[コンパイラの研究計画](compiler-roadmap.ja.md)では、公開コマンドの採否を実験結果から判断します。`emit-lean` は Lean の定義、`emit-k` は K の項と適用する規則の版を書き出す案です。どちらも未実装です。再現用にソースと IR の識別情報、位置の対応表、ツールの版、検証条件、結果と反例を残します。
