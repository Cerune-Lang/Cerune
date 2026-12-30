# テストで何を比べるか

[English](verification.en.md) · [CI の担当と実行方法](ci.ja.md) · [対応範囲の確認](v1-readiness.ja.md) · [検証方針の議論 #700](https://github.com/Cerune-Lang/Cerune/issues/700)

処理系を変更すると、同じプログラムから違う命令が出ることがあります。まず、利用者から見て何が保たれるべきかを具体的な入力で考えます。次に、変化を予想する箇所を決め、実際の差と照合します。以下は Cerune と関連プロジェクトの既存テストを使った検証の進め方です。

## 配列のコピーを確かめる

[この入力](../../tests/fixtures/dynamic-arrays/source.ceru)では、最後の 2 行に何が表示されるでしょうか。

```ceru
mut values: [i64] = array_copy([1, 2]);
saved: [i64] = values;
values[0] = 9;
print(values);
print(saved);
```

[動的配列の規則](../reference/language.ja.md)では、別の変数にコピーした値を独立に更新できます。したがって 1 行目は `[9, 2]`、2 行目は `[1, 2]` です。もしコピーの処理がすべての経路で同じ誤りを含むと、どの経路も 2 行目に `[9, 2]` を出して一致するかもしれません。ここで手計算した期待値が役立ちます。

リポジトリ直下で[配列のテスト](../../tests/dynamic_arrays.rs)を実行します。

```sh
cargo test --locked --test dynamic_arrays examples_and_generated_steps_match_checked_artifacts -- --nocapture
```

| 見るもの | 確かめられること |
| --- | --- |
| 上の 2 行と HIR・MIR・SSA・SSA から戻した MIR・VM の出力 | 変換の途中でも、元の配列とコピーの両方を意図した順に読めるか |
| 今回の生成結果と[保存済みの IR・バイトコード・C・LLVM・QBE・WAT](../../tests/fixtures/dynamic-arrays) | 命令、出自の表示、補助関数の呼び方など、生成したテキストのどこが変わったか |
| 外部ツールで実行した結果と HIR の出力 | 指定した環境で、コンパイルやリンクを経ても同じ値が出るか |

実行できた経路はログで確認します。例えば [C の試験](../../tests/support/c_arrays.rs)は既定のコンパイラが見つからないと理由を表示して実行を省きます。`CERUNE_TEST_CC` にコンパイラを明示すると、そのツールでの検査が必要になります。

[生成の再現性を調べるテスト](../../tests/observation_bundle.rs)では、同じ対象 OS を指定して一括出力を 2 回行います。双方のソース情報・HIR・MIR・アセンブリを個別の `emit-*` の出力ともバイト単位で比べます。[リンク後の実行ファイル](native-build.ja.md)まで比較するには、リンカや SDK の版なども確認します。

## コピー先が変わらないことを複数の入力で確かめる

[通常の試験](../../tests/dynamic_arrays/properties.rs)は長さ 1～4 の配列の全 10 位置を更新します。追加試験は 1～8 要素の 32 例を一つのプログラムにまとめます。Rust の `Vec` をコピーし、元とは必ず異なる値を一か所に書いた結果を期待値にします。次の例では、シード 755 の全 32 例を実行した後で、最後の 1 例を取り出します。

```sh
export CERUNE_TEST_ARRAY_SEED=755
cargo test --locked --test dynamic_arrays properties::seeded_copy_updates -- --ignored --exact --nocapture
export CERUNE_TEST_ARRAY_CASE=31
cargo test --locked --test dynamic_arrays properties::seeded_copy_updates -- --ignored --exact --nocapture
unset CERUNE_TEST_ARRAY_CASE CERUNE_TEST_ARRAY_SEED
```

番号は 0～31 です。1 例に絞るとそのまま実行できるソースが標準エラーに出ます。複数回の更新で初めて失敗するときは、番号を外して元の順序で再現します。Linux の定期・手動 CI では実行番号をシードに使います。報告にはコミット、実行環境とツールの版、シード、番号、コマンド、実行した経路と最初に違った出力を添えます。

## 生成コードの全文を読む

[整数加算](../../tests/fixtures/observation/i64-addition/expected)・動的配列・出自の注釈を読む例はファイルを直接開けます。他の 34 例の C、LLVM、QBE、WAT、アセンブリは[生成先ごとに圧縮](../../tests/fixtures/observation/snapshots)しました。[CLI の試験](../../tests/observation_cli.rs)は展開した全文と実際の出力を照合します。成功時の終了状態、標準エラー、UTF-8 も確認します。

```sh
node scripts/observation-snapshots.cjs check
node scripts/observation-snapshots.cjs unpack target/review-outputs
cargo test --locked --test observation_cli
```

`check` は展開した全ファイルの SHA-256 を一覧と照合します。`unpack` には既存の親フォルダの下に新しい保存先を指定します。例えば `target/review-outputs/functions/expected/c.c` を生成した C と比較できます。期待値を更新するときは、次の手順でレビューしたファイルを展開先で直し、`node scripts/observation-snapshots.cjs pack target/review-outputs` を実行します。変更したファイル名を `SHA256SUMS` の差分で確認し、上の試験を再実行します。展開・再圧縮には Git 履歴やコンパイラの実行が不要です。

## 期待値を更新するとき

1. **変更の意図を先に書く。** 例えば、余分なコピーを省く変更なら、どのコピーを省けると考えたか、元の値と更新後の値をいつ読み取るかを記します。
2. **差が出た最初の段階を探す。** 同じソース、入力、対象 OS、オプションで[各段階の出力](ir-stages.ja.md)を追います。最適化を使う場合は適用前も残し、[変換で変わる命令と残るソース位置](ssa-constant-folding.ja.md)を確認します。
3. **差を説明できるファイルだけ更新する。** 意図した生成の変更なら、従来の出力・停止条件で再実行します。言語の振る舞いを変更する場合は、合意した仕様と移行方法を示して期待値を再計算します。理由が分からない差は、元の期待値を残して入力を小さくし、再現する条件を探します。

以前の版が作ったファイルを読めるか試すときは、そのファイル自体が入力です。新しい書込み形式の例は追加で保存し、以前の入力も引き続き読みます。

## 同じ停止理由でも、どこで止まったか

```sh
cargo test --locked --test short_circuit
cargo test --locked --test ssa_executor runtime_failure_matrix_preserves_codes_origins_and_prior_output
cargo test --locked --test modules old_images_keep_copy_semantics_output_and_failure_origin
```

- [短絡評価](../../tests/short_circuit.rs)では、`false && (1 / 0 > 0)` は右辺を飛ばし、左辺を `true` にすると除算に進みます。型検査はどちらも右辺まで行います。呼出しの順序とバイトコードの分岐に残る出自も調べます。
- [SSA の実行試験](../../tests/ssa_executor.rs)では、失敗する例の前に `print(7);` を置きます。各経路の停止理由、位置、そこまでの出力を照合し、条件に応じた定数伝播の前後でも結果を比べます。
- [旧版のファイルの読込み](../../tests/modules/upgrade_v012.rs)では、v0.12.0 の [IR 26](../../tests/fixtures/images/hours.ir26.json) と [VM 21](../../tests/fixtures/images/hours.vm21.json) を使います。どちらも `朝\0\r\n\n8\n9\n` の出力後、`array-index-out-of-bounds` で停止します。記録の有無にかかわらず終了値 1、ノード 4、ソースのバイト位置 `84..97` を確認し、記録を有効にした回は[実行記録](../../tests/fixtures/images/hours.jsonl)も照合します。

[Lean と K の例](lean-k-verification.ja.md)では、短絡を壊して右辺を必ず計算する規則を試します。入力 254 ではどちらの規則でも桁あふれになりますが、失敗する加算が変わります。誤った規則を検出できるかを試すこの方法が変異テストの一例です。証明の範囲は対象にした関数と仮定から読み取れます。呼出し側の出力は実行試験で確認します。

## 実際のアプリから比較方法を選ぶ

| 知りたいこと | 実例と判断の根拠 |
| --- | --- |
| 命令の順序は正しいか | [Cisa](https://github.com/Cerune-Lang/Cisa/pull/8) のボタンが 2 進数の 011 から 110 に変わると、新たに押した分は 100、どちらかで押した分は 111。出力の 4、7 と、それぞれの出力命令の直後のレジスタを調べます。 |
| アドレスが違っても同じ場所から始まるか | [LiseOS の比較](https://github.com/Cerune-Lang/Cerune/issues/244#issuecomment-8123628595)では、二つのリンカで命令の配置が 4 KiB ずれました。無限ループの例ではコード先頭からの開始位置がともに 80 バイトで、117 バイトの命令列も一致しました。絶対アドレスを埋め込む例では参照先も調べます。実際に `main` に到達するかは [QEMU と GDB](https://github.com/Cerune-Lang/LiseOS/pull/7) で確認します。 |
| 動いたプログラムを保存して再実行できるか | [Nerune の調査](https://github.com/Cerune-Lang/Cerune/issues/81#issuecomment-8123246101)では小数の読取りに成功しても、保存時に配列長の検査で止まりました。保存と読込みを個別に試し、最初に止まった操作と版を記録します。 |

実際の入出力がある場合は、[プロジェクトのテスト](project-core.ja.md)で使う権限と入力を確認します。例えば DB は同じ初期データから経路ごとに作り直し、更新後の行とロールバックの結果を比べます。通信には機密情報を含まないテスト用の応答を使います。

## 次に増やす試験を決める

同じ入力でも、生成物の照合と実行試験は異なる誤りを検出できます。試験の重複を調べるときは、入力・実行経路・照合項目・期待値の根拠を並べ、取り除くと検出できなくなる誤りを考えます。

- 値の組合せが多い場合は、例えば「コピー後に元の配列だけを更新しても、保存した値が保たれる」という性質を、長さや更新位置を変えて試せます（性質に基づくテスト）。
- ファジングで入力を生成して想定外の停止を探す場合は、入力の大きさ・実行時間に上限を設けます。生成条件と再現に必要な入力を残し、失敗例を縮めて回帰試験に加えます。
- 実行時間やメモリを比べるときは、結果を確かめてから[計測区間と反復回数](../../experiments/timing/README.md)を決めます。コンパイルと実行、言語で指定した配列容量の上限と OS が測った使用量には、それぞれ測定対象と単位を添えます。
- PR には版、OS、入力、実行した経路、意図した差、未確認の項目と理由を記します。例えば「[Alpine](../../experiments/containers/README.md) で生成 C を現地の GCC でコンパイルして実行できた。GNU 配布キット自体はローダー不足で起動できなかった」と書くと、次に試す対象が分かります。
