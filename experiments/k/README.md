# K で短絡評価と for の更新を確かめる

[English](README.en.md) · [Lean・K と実行器の比較](../../docs/design/lean-k-verification.ja.md)

## 右辺を計算するのはいつか

[choose](../lean/branch.ceru) の条件は `value < 128 && value + 128 < 255` です。128 以上で右辺に進むと加算で桁あふれが起きます。[4 つの証明条件](choose-spec.k.in)では、右辺に入った瞬間に記録する `enteredRight` の回数と順序も検査します。

| 入力 | 右辺の評価回数 | 選ぶ側 | 結果 |
| --- | ---: | --- | --- |
| 0〜126 | 1 | then | 入力 + 1 |
| 127 | 1 | else | 129。右辺の `255 < 255` が偽 |
| 128〜253 | 0 | else | 入力 + 2 |
| 254・255 | 0 | else | `value + 2` で `integer-overflow` |

## continue と break の後に何が起きるか

[通常の for](../lean/for_control.ceru) は `index = 0` で始まります。入力 0 で順にたどると、`current` が 2、`index` が 3 になり、戻り値は 5 です。

```text
index 0    continue ────→ index + 1
index 1    current + 1 → index + 1
index 2    current + 1 → index + 1
index 3    break ───────→ return current + index
```

[更新で失敗する for](../lean/for_update_failure.ceru) は `index = 254` で始まります。`continue` から更新式に進むと、最初の `index + 2` で停止します。[6 つの証明条件](for-spec.k.in)では、更新式を計算する直前に `enteredUpdate` を記録するため、失敗した更新も 1 回に数えます。

| 例 | 入力 | 更新式に入る回数 | 結果または桁あふれの位置 |
| --- | --- | ---: | --- |
| 通常 | 0〜250 | 3 | 入力 + 5 |
| 通常 | 251〜253 | 3 | 復帰時の `current + index` |
| 通常 | 254 | 2 | 本文の 2 回目の `current + 1` |
| 通常 | 255 | 1 | 本文の 1 回目の `current + 1` |
| 更新失敗 | 0〜254 | 1 | 更新式の `index + 2` |
| 更新失敗 | 255 | 0 | 本文の `current + 1` |

## 証明と実行記録の読み方

[変換器](main.rs)が各関数の HIR を K の項に写します。[CHOOSE-CALL](choose.k) は束縛番号ごとに値を保持し、本文の後に `afterBody` を置きます。`continue` はそこまでの残りの文を捨てて更新に進み、`break` は更新も飛ばします。`endCall` で 1 回分の記録が揃うと、実行用の `CHOOSE` が局所変数を空にして次の入力に進みます。

`kprove` は各関数の 1 回の呼出しを検査します。成功条件は終了コード 0 と `#Top` です。位置は HIR 実行器から取得し、ノード番号、ソース番号、バイト範囲と原文を確認します。証明器の時間制限は各 300 秒です。証明の対象は表の 3 例と今回の評価規則です。

[照合プログラム](verify.py)は 3 例それぞれの全 256 入力で、`krun` の結果を Lean の仕様（[短絡](../lean/BranchProperties.lean)・[通常の for](../lean/ForProperties.lean)・[更新失敗](../lean/ForFailureProperties.lean)）と比較します。K が記録した右辺と更新式への進入順を確認し、`if` の選択、復帰、停止の位置を Cerune の `trace-v1` と照合します。

| 検査 | 入力と出力 |
| --- | --- |
| HIR・MIR・SSA 経由の MIR・VM、定数畳み込み・コピー除去・SCCP・ループ不変式の移動を個別に適用した計 8 通り | 3 例とも全入力で記録の有無による終了状態、出力、診断の一致を確認します。停止する入力は 1 件ずつ起動します。短絡と通常の for は元の 5 回と 4 回の出力、更新失敗は呼出し前に出力した 17 を確認します。 |
| [生成経路の試験](../../tests/execution_output_cli/trace.rs) | 各ツールを有効にして C・LLVM・QBE・WAT・Native（通常と SSA 経由）の記録と出力を HIR と比較します。短絡と通常の for は全入力、更新失敗は 0・254・255 を実行します。 |

誤りを見つけられるかも試します。右辺を必ず計算させると、128 は `value + 128` で止まり、254 は停止位置が変わります。通常の for で `break` を `continue` にすると 0 の戻り値は 6 になります。更新失敗の例で逆に置き換えると 254 が返ります。誤った主張「128 は 131 を返す」では、反例に入力 128、`else`、戻り値 130 が現れることを求めます。

## 再現

Linux では K 7.1.337、Z3、Lean 4.34.1、プロジェクトの Rust ツールチェーン、Python 3.10 以降を使います。リポジトリのルートで実行します。`CERUNE_TEST_LEAN` で Lean の実行ファイルを指定できます。

```sh
python3 experiments/k/verify.py --prove
```

Windows では Rust・Lean・Python で記録を作り、指定した WSL の Linux で Python・K・Z3 を使って照合できます。両方の環境から同じ作業ディレクトリを読み書きできるようにします。

```powershell
python experiments/k/verify.py --prove --wsl Ubuntu-24.04
```

`--prove` を省くと具体的な入力だけを照合します。`target/k-choose-*/` の例ごとのフォルダに HIR から写した項、K の最終状態、Lean の結果表、各経路の JSON Lines を保存します。証明時は `proof/` に規則、展開した条件、`kprove.txt`、`for-kprove.txt`、`counterexample.txt` も残ります。[Linux の実行手順](../../.github/workflows/k-choose.yml) · [初期の 4 実行器での記録](https://github.com/Cerune-Lang/Cerune/actions/runs/45371871146)
