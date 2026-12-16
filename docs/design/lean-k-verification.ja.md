# Lean と K で短絡評価とループの進み方を確かめる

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

## 同じ加算で止まっても、通った道は同じか

[最初の advance](../../experiments/lean/for_control.ceru) は `index` が 0 なら `continue`、3 なら `break` を実行します。254 と 255 はどちらも本文の `current + 1` で止まります。K の記録を読むと、何回目の加算だったかが分かります。

```text
254 → continue → 更新 → 本文で 255 → 更新 → 本文で桁あふれ
255 → continue → 更新 → 本文で桁あふれ
```

[もう一つの advance](../../experiments/lean/for_update_failure.ceru) は、更新式で 254 に 2 を足します。入力 254 は `continue` からこの更新式に進んで停止します。255 はその前に本文で停止します。

K は更新式に入った時点で `enteredUpdate` を記録します。Cerune の `trace-v1` で読み取れるのは `if` の選択と復帰・停止の位置です。両方から読める項目を照合し、更新への進入順は K の証明条件で検査します。

## 内側の break でどこまで抜けるか

[入れ子の while](../../experiments/lean/nested_loop_control.ceru) は、外側を 2 回繰り返します。各回で `inner` を 0 に戻し、内側の条件 `inner < 2` が真なら `continue`、偽なら 1 を足して `break` します。

```text
入力 254    真 → 偽 → 255    真 → 偽 → 桁あふれ
入力 255    真 → 偽 → 桁あふれ
```

停止した式はどちらも `current + 1` です。条件の記録をたどると、254 では 2 回目、255 では 1 回目の加算で止まったと分かります。K の規則を一か所ずつ変えて、内側の操作で外側に飛ばすと、254 は `continue` の誤りで 254、`break` の誤りで 255 を返します。

## 何を確かめたか

```text
各例の .ceru → Cerune が名前と型を解決 → HIR
  ├─ Lean 用に HIR と変換後の MIR を書き出す → 仕様に合うことを証明
  ├─ K 用に HIR の関数本体を書き出す        → 規則を適用して分岐と結果を記録
  └─ Cerune で実行                         → 標準出力と trace-v1 を記録
```

| 検証 | 読み取れること |
| --- | --- |
| [Lean の定理](../../experiments/lean/BranchProperties.lean) | `branch_expected` は全入力 `x : Fin 256` について、HIR の評価結果が手書きの仕様に一致することを示します。`mir_branch_expected` は同じ結果まで MIR の評価が完了することを示します。桁あふれの位置も結果に含みます。 |
| [K の実行規則](../../experiments/k/choose.k) | [4 つの条件](../../experiments/k/choose-spec.k.in)で、右辺に進む回数と順序、分岐、復帰または停止を検査します。[照合プログラム](../../experiments/k/verify.py)は全 256 入力を実行して Lean の仕様と比べ、短絡を壊した規則で 128 と 254 の誤りも検出します。 |
| [Cerune の実行記録](../../tests/execution_output_cli/trace.rs) | HIR・MIR・SSA 経由の MIR・VM と 4 種類の SSA 最適化の出力と、分岐の選択、分岐・復帰・停止の位置を K と照合します。位置にはノード番号、ソース番号、バイト範囲を使います。生成 C・LLVM・QBE・WAT・Native（通常と SSA 経由）は、各ツールを有効にした回帰試験で HIR と照合します。 |

[IR と VM の保存試験](owned-routes.ja.md)でも、同じ 6 例の各 256 入力を実行します。保存した命令から得た分岐の順序、戻り値、停止理由、位置を、K と照合した HIR の記録と比べます。

証明の対象は `choose` と 5 つの `advance` の関数本体です。呼出し側の `print` やコンパイラ全体の正しさは対象外です。停止前の出力は実行試験で確認します。SSA 変換前後の命令と結果を調べるには [SSA の証明テスト](../../tests/lean_ssa.rs)を参照してください。

再現手順は [Lean](../../experiments/lean/README.md) と [K の証明・8 通りの実行・保存後の再実行](../../experiments/k/README.md)にあります。

## Lean の elaboration に近い仕事を K ではどう書くか

Lean の [elaborator](https://lean-lang.org/doc/reference/latest/Notations-and-Macros/Elaborators/) は、構文と期待される型などから Lean の項を作ります。通常の `.lean` 出力にもこの処理が働きます。今回の `elab` は、証明に書いた `u8` の数値を検査します。

K では `syntax` で項の書き方を決め、略記が必要なら [`macro`](https://kframework.org/k-distribution/k-tutorial/2_intermediate/01_macros/) で展開できます。`choose` の実験では[変換器](../../experiments/k/main.rs)が HIR から直接 `andThen` などの項を作り、`rule` が評価順を決めます。名前解決や型検査には両方とも Cerune の結果を使います。

例えば `value < 128` は `lt(argument, num(128))` になります。これが偽なら次の規則が働きます。`_` に対応する右辺は、矢印の右側に残らないため、加算に進みません。

```k
rule andThen(truth(false), _) => truth(false)
```

## 検証の進み具合と次の実験

1. **K で 1 回の呼出しを検証済み。** [`claim` と `kprove`](https://kframework.org/k-distribution/k-tutorial/1_basic/22_proofs/) で `choose` の 4 条件を検査しました。128 が 131 を返すと仮定した場合は、`else` を通って 130 を返す反例を確認しました。
2. **Lean で入力の書き間違いを検出。** [証明用の記法](../../experiments/lean/README.md) `ceru8%` で [increment](../../experiments/lean/increment.ceru) に 254 と 255 を渡し、通常の Lean と同じ定理を使って戻り値と桁あふれの位置を確認しました。256 では [式の検査](../../experiments/lean/U8Literals.lean)が誤った数字を指摘します。記法を使うのは手書きの証明だけです。
3. **for の更新を検証済み。** [6 つの条件](../../experiments/k/for-spec.k.in)で、更新に進む順序と、本文・更新式・復帰時のどの加算で止まるかを確認しました。
4. **while の反復を検証済み。** [9 つの条件](../../experiments/k/while-spec.k.in)で、4 回の加算、途中で抜けるループ、入れ子のループの分岐と結果を確認しました。

[コンパイラの研究計画](compiler-roadmap.ja.md)では、公開コマンドの採否を実験結果から判断します。`emit-lean` は Lean の定義、`emit-k` は K の項と適用する規則の版を書き出す案です。どちらも未実装です。再現用にソースと IR の識別情報、位置の対応表、ツールの版、検証条件、結果と反例を残します。
